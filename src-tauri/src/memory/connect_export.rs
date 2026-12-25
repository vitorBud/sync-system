use rusqlite::{named_params, params, OptionalExtension};
use std::{
    fs::File,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use crate::connect::shared::{Category, Choice, Choices, Gap, Grant, Item, Scope, FILE_LIMIT};

use super::{
    collection_store,
    collectors::filesystem,
    db, insights,
    models::{HistoryQuery, MemoryError, MemoryResult},
    repository,
    service::MemoryService,
};

const PROJECT_ALLOWED: &str =
    "p.revoked=0 AND NOT EXISTS (SELECT 1 FROM privacy_exclusions x WHERE x.kind='folder'
    AND memory_under(p.path_key,memory_file_key('',x.value)))";
const SOURCE_ALLOWED: &str = "s.state<>'unavailable' AND NOT EXISTS (SELECT 1 FROM privacy_exclusions x WHERE x.kind='folder'
    AND memory_under(s.root_key,memory_file_key('',x.value)))";

fn clean(value: &str, limit: usize) -> String {
    let mut out = String::new();
    for ch in value.chars().filter(|c| {
        !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }) {
        if out.len() + ch.len_utf8() > limit {
            break;
        }
        out.push(ch);
    }
    out.trim().into()
}

fn export_stamp(db: &rusqlite::Connection, grant: &Grant) -> MemoryResult<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let has = |options: &[Category]| options.iter().any(|item| grant.categories.contains(item));
    let index = has(&[
        Category::Files,
        Category::Applications,
        Category::Device,
        Category::Games,
    ]);
    let projects = !grant.projects.is_empty();
    let history = projects && has(&[Category::Continuity]);
    let sessions = has(&[Category::Activities]);
    let mut stamp = DefaultHasher::new();
    let mut marks =
        db.prepare_cached("SELECT part,revision FROM memory_export_marks ORDER BY part")?;
    let mut rows = marks.query([])?;
    while let Some(row) = rows.next()? {
        let part: String = row.get(0)?;
        let relevant = match part.as_str() {
            "index" => index,
            "projects" => projects,
            "history" => history,
            "sessions" => sessions,
            _ => true,
        };
        if relevant {
            (part, row.get::<_, i64>(1)?).hash(&mut stamp);
        }
    }
    // Janelas de tempo e o horário da última consulta ao Git andam sem nenhuma gravação nova.
    if projects || sessions {
        (db::utc_now_ms()? / 3_600_000).hash(&mut stamp);
    }
    // Zero é reservado para quem não compartilha nada.
    Ok(stamp.finish().max(1))
}

fn read_choice(row: &rusqlite::Row<'_>) -> rusqlite::Result<Choice> {
    Ok(Choice {
        scope: Scope {
            id: row.get(0)?,
            authorized_at_utc_ms: row.get(1)?,
        },
        label: row.get(2)?,
    })
}

impl MemoryService {
    pub(crate) fn requested_shared_file<T>(
        &self,
        grant: &Grant,
        id: &str,
        revision: i64,
        open: impl FnOnce(&Path) -> std::io::Result<(File, T)>,
    ) -> MemoryResult<(File, T)> {
        let unavailable = MemoryError::IndexSourceUnavailable;
        if !grant.categories.contains(&Category::Files) {
            return Err(unavailable);
        }
        self.with_connection(|db| {
            if !repository::preferences(db)?.enabled { return Err(unavailable); }
            let folders = serde_json::to_string(&grant.folders).map_err(|_| MemoryError::Database)?;
            let (size, modified): (Option<u64>, Option<i64>) = db.query_row(&format!(
                "SELECT e.byte_size,e.modified_at_utc_ms FROM memory_index_entities e
                 JOIN memory_index_sources s ON s.id=e.source_id
                 WHERE e.id=?1 AND e.revision=?2 AND e.available=1 AND s.kind='files' AND {SOURCE_ALLOWED}
                 AND EXISTS(SELECT 1 FROM json_each(?3) scope WHERE json_extract(scope.value,'$.id')=s.id
                    AND json_extract(scope.value,'$.authorizedAtUtcMs')=s.authorized_at_utc_ms)"),
                params![id,revision,folders], |row| Ok((row.get(0)?,row.get(1)?)),
            ).optional()?.ok_or(MemoryError::IndexSourceUnavailable)?;
            let path = self.index_file(db, id)?.ok_or(MemoryError::IndexSourceUnavailable)?;
            let (file, value) = open(&path).map_err(|_| MemoryError::IndexSourceUnavailable)?;
            let metadata = file.metadata().map_err(|_| MemoryError::IndexSourceUnavailable)?;
            let timestamp = metadata.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .and_then(|time| i64::try_from(time.as_millis()).ok());
            if size != Some(metadata.len()) || modified.is_none() || modified != timestamp
                || self.index_file(db, id)?.is_none() {
                return Err(MemoryError::IndexSourceUnavailable);
            }
            Ok((file, value))
        })
    }

    /// Caminho de um arquivo dentro de uma pasta com busca autorizada. Confere tudo de novo a cada
    /// uso: pasta, exclusões, links e nomes protegidos.
    pub(crate) fn authorized_file(&self, folder: &str, relative: &str) -> MemoryResult<PathBuf> {
        self.with_connection(|db| {
            let unavailable = MemoryError::IndexSourceUnavailable;
            if !repository::preferences(db)?.enabled { return Err(MemoryError::MemoryDisabled); }
            let root: String = db.query_row(&format!(
                "SELECT s.root FROM memory_index_sources s WHERE s.id=?1 AND s.kind='files' AND {SOURCE_ALLOWED}"),
                [folder], |row| row.get(0),
            ).optional()?.ok_or(MemoryError::IndexSourceUnavailable)?;
            let (root, relative) = (Path::new(&root), Path::new(relative));
            let policy = collection_store::policy(db, self.home.clone())?.files;
            policy.validate_root(root)?;
            if policy.excluded_path(&root.join(relative)) { return Err(unavailable); }
            match filesystem::index_metadata(root, relative) {
                Ok(Some(item)) if item.is_file() => Ok(root.join(relative)),
                _ => Err(unavailable),
            }
        })
    }

    /// A pasta autorizada que contém o arquivo e o caminho dele dentro dela.
    pub(crate) fn locate_file(&self, path: &Path) -> MemoryResult<(String, String)> {
        let sources = self.with_connection(|db| {
            let mut sources = db.prepare_cached(&format!(
                "SELECT s.id,s.root FROM memory_index_sources s WHERE s.kind='files' AND {SOURCE_ALLOWED}"))?;
            let rows = sources.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })?;
        for (id, root) in sources {
            let Some(relative) = filesystem::relative_under(path, Path::new(&root)) else {
                continue;
            };
            let Some(relative) = relative.to_str() else {
                continue;
            };
            if self.authorized_file(&id, relative).is_ok() {
                return Ok((id, relative.to_owned()));
            }
        }
        Err(MemoryError::IndexSourceUnavailable)
    }

    pub(crate) fn sharing_choices(&self) -> MemoryResult<Choices> {
        self.with_connection(|db| {
            let mut sources = db.prepare_cached(&format!(
                "SELECT s.id,s.authorized_at_utc_ms,s.label FROM memory_index_sources s
                 WHERE s.kind='files' AND {SOURCE_ALLOWED} ORDER BY s.label,s.id LIMIT 24"
            ))?;
            let folders = sources.query_map([], read_choice)?.collect::<rusqlite::Result<_>>()?;
            let mut projects = db.prepare_cached(&format!(
                "SELECT p.id,p.authorized_at_utc_ms,p.name FROM memory_projects p WHERE {PROJECT_ALLOWED}
                 ORDER BY p.name,p.id LIMIT 24"
            ))?;
            let projects = projects.query_map([], read_choice)?.collect::<rusqlite::Result<_>>()?;
            Ok(Choices { folders, projects })
        })
    }

    pub(crate) fn sharing_gap(&self, grant: &Grant) -> MemoryResult<Option<Gap>> {
        if grant.categories.is_empty() {
            return Ok(None);
        }
        if !self.with_connection(|db| Ok(repository::preferences(db)?.enabled))? {
            return Ok(Some(Gap::MemoryOff));
        }
        Ok(self.sharing_choices()?.gap(grant))
    }

    /// Muda só quando algo que este par pode receber mudou.
    pub(crate) fn export_revision(&self, grant: &Grant) -> MemoryResult<u64> {
        self.with_connection(|db| export_stamp(db, grant))
    }

    pub(crate) fn export_shared(&self, grant: &Grant) -> MemoryResult<(u64, Vec<Item>)> {
        self.with_connection(|db| {
            let stamp = export_stamp(db, grant)?;
            if grant.categories.is_empty() || !repository::preferences(db)?.enabled { return Ok((stamp, vec![])); }
            let now = db::utc_now_ms()?;
            let mut items = Vec::new();
            let folders = serde_json::to_string(&grant.folders).map_err(|_| MemoryError::Database)?;
            for (category, kind, limit) in [
                (Category::Files, "files", FILE_LIMIT), (Category::Applications, "applications", 320),
                (Category::Device, "device", 1), (Category::Games, "games", 160),
            ] {
                if !grant.categories.contains(&category) { continue; }
                let mut statement = db.prepare_cached(&format!(
                    "SELECT e.id,e.name,e.extension,e.observed_at_utc_ms,e.revision,e.metadata
                     FROM memory_index_entities e JOIN memory_index_sources s ON e.source_id=s.id
                     WHERE e.available=1 AND s.kind=:kind AND {SOURCE_ALLOWED}
                       AND (:kind<>'files' OR EXISTS(SELECT 1 FROM json_each(:folders) scope
                            WHERE json_extract(scope.value,'$.id')=s.id
                              AND json_extract(scope.value,'$.authorizedAtUtcMs')=s.authorized_at_utc_ms))
                       AND NOT EXISTS (SELECT 1 FROM privacy_exclusions x WHERE
                            (x.kind='folder' AND memory_under(e.path_key,memory_file_key('',x.value)))
                         OR (x.kind='app' AND :kind='applications' AND (lower(e.name)=lower(x.value)
                            OR lower(e.entry_key)=lower(x.value) OR
                            CASE WHEN json_valid(e.metadata) THEN lower(json_extract(e.metadata,'$.identifier'))=lower(x.value) END)))
                     ORDER BY e.observed_at_utc_ms DESC,e.id LIMIT :limit"
                ))?;
                let rows = statement.query_map(named_params! {":kind":kind,":folders":folders,":limit":limit}, |row| {
                    let extension: Option<String> = row.get(2)?;
                    let extra: String = row.get(5)?;
                    let metadata: serde_json::Value = serde_json::from_str(&extra).unwrap_or_default();
                    let detail = match category {
                        Category::Files => extension,
                        Category::Applications => metadata.get("version").and_then(|value| value.as_str()).map(str::to_owned),
                        Category::Games => metadata.get("launcher").and_then(|value| value.as_str()).map(str::to_owned),
                        Category::Device => {
                            let fields = ["systemVersion", "processor"].into_iter().filter_map(|key| metadata.get(key).and_then(|value| value.as_str()));
                            Some(fields.collect::<Vec<_>>().join(" · "))
                        }
                        _ => None,
                    }.map(|text| clean(&text, 320)).filter(|text| !text.is_empty());
                    Ok(Item { id: row.get(0)?, category, title: clean(&row.get::<_,String>(1)?,240),
                        detail, observed_at_utc_ms: row.get(3)?, revision: row.get(4)? })
                })?;
                items.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
            }
            if !grant.projects.is_empty() {
                let selected = serde_json::to_string(&grant.projects).map_err(|_| MemoryError::Database)?;
                let mut statement = db.prepare_cached(&format!(
                    "SELECT p.id,p.name,p.authorized_at_utc_ms,p.git_consent_version,p.branch,p.head_hash,p.git_ok_at_utc_ms
                     FROM memory_projects p WHERE {PROJECT_ALLOWED} AND EXISTS(SELECT 1 FROM json_each(?1) scope
                     WHERE json_extract(scope.value,'$.id')=p.id AND json_extract(scope.value,'$.authorizedAtUtcMs')=p.authorized_at_utc_ms)"
                ))?;
                let rows = statement.query_map([selected], |row| Ok((
                    row.get::<_, String>(0)?, clean(&row.get::<_,String>(1)?,240), row.get::<_,i64>(2)?,
                    row.get::<_,Option<u16>>(3)?.is_some(),
                    row.get::<_,Option<String>>(4)?, row.get::<_,Option<String>>(5)?, row.get::<_,Option<i64>>(6)?,
                )))?;
                for project in rows {
                    let (id, title, at, git, branch, hash, checked) = project?;
                    let git_detail = if git && grant.categories.contains(&Category::Git) {
                        let detail = [branch.as_deref(), hash.as_deref().map(|hash| hash.get(..12).unwrap_or(hash))]
                            .into_iter().flatten().collect::<Vec<_>>().join(" · ");
                        (!detail.is_empty()).then(|| clean(&detail, 320))
                    } else { None };
                    if grant.categories.contains(&Category::Projects) {
                        items.push(Item { id: id.clone(), title: title.clone(), category: Category::Projects,
                            detail: None, observed_at_utc_ms: at, revision: at });
                    }
                    if let (Some(detail), Some(checked)) = (git_detail.as_ref(), checked) {
                        items.push(Item { id: id.clone(), title: title.clone(), category: Category::Git,
                            detail: Some(detail.clone()), observed_at_utc_ms: checked, revision: checked });
                    }
                    if grant.categories.contains(&Category::Continuity) {
                        let filter: insights::Filter = serde_json::from_value(serde_json::json!({"projectId":id,"newestFirst":true}))
                            .map_err(|_| MemoryError::Database)?;
                        let recent = insights::history(db, HistoryQuery { from_utc_ms: now.saturating_sub(14 * super::models::DAY_MS),
                            to_utc_ms: now + 1, limit: 4, after: None }, &filter)?;
                        if let Some(record) = recent.records.iter().find(|record| {
                            record.category.as_deref() != Some("git") || git_detail.is_some()
                        }) {
                            let observed = record.cursor.started_at_utc_ms;
                            let evidence = match record.category.as_deref() {
                                Some("git") => "Observação Git",
                                _ => "Atividade associada ao projeto",
                            };
                            let mut files = Vec::new();
                            if grant.categories.contains(&Category::Files) {
                                let mut by_key = db.prepare_cached(
                                    "SELECT e.id FROM watched_folders f JOIN memory_index_entities e
                                     ON e.path_key=memory_file_key(f.path,substr(?1,length(f.id)+2))
                                     WHERE substr(?1,1,length(f.id)+1)=f.id || '/' AND e.available=1 LIMIT 8"
                                )?;
                                for key in recent.records.iter().filter_map(|record| record.file_key.as_ref()) {
                                    let matches = by_key.query_map([key], |row| row.get::<_,String>(0))?;
                                    for candidate in matches {
                                        let id = candidate?;
                                        if let Some(file) = items.iter().find(|item| item.category == Category::Files && item.id == id) {
                                            if !files.contains(&file.title.as_str()) { files.push(file.title.as_str()); }
                                        }
                                    }
                                }
                            }
                            let related = (!files.is_empty()).then(|| format!("Arquivos relacionados · {}", files.join(", ")));
                            let detail = [Some(evidence), git_detail.as_deref(), related.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                            items.push(Item { id, title, category: Category::Continuity, detail: Some(clean(&detail,320)),
                                observed_at_utc_ms: observed, revision: observed });
                        }
                    }
                }
            }
            if grant.categories.contains(&Category::Activities) {
                let mut query = db.prepare_cached(
                    "SELECT u.id,u.started_at_utc_ms,u.ended_at_utc_ms FROM usage_sessions u
                     JOIN foreground_sessions f ON f.session_id=u.id
                     JOIN memory_settings s ON s.local_device_id=u.device_id
                     WHERE u.ended_at_utc_ms IS NOT NULL AND u.started_at_utc_ms>=?1
                      AND NOT EXISTS (SELECT 1 FROM privacy_exclusions x WHERE x.kind='app'
                        AND (lower(x.value)=lower(f.app_name) OR lower(x.value)=lower(f.app_key)))
                     ORDER BY u.started_at_utc_ms DESC,u.id LIMIT 40"
                )?;
                let rows = query.query_map(params![now.saturating_sub(14 * super::models::DAY_MS)], |row| {
                    let start: i64 = row.get(1)?;
                    let end: i64 = row.get(2)?;
                    Ok(Item { id: row.get(0)?, category: Category::Activities, title: "Sessão de aplicativo".into(),
                        detail: Some(format!("{} min registrados", end.saturating_sub(start) / 60_000)),
                        observed_at_utc_ms: start, revision: end })
                })?;
                items.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
            }
            Ok((stamp, items))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use uuid::Uuid;

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_automation_only_reaches_plain_files_inside_an_authorized_folder() {
        use std::fs;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let home = root.join("profile");
        let folder = home.join("Documentos");
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("sub").join("nota.txt"), b"x").unwrap();
        fs::write(folder.join(".env"), b"x").unwrap();
        fs::write(home.join("fora.txt"), b"x").unwrap();
        let memory =
            crate::memory::connect_test_index(&folder, home.clone(), root.join("m")).unwrap();
        let (source, relative) = memory
            .locate_file(&folder.join("sub").join("nota.txt"))
            .unwrap();
        let found = memory.authorized_file(&source, &relative).unwrap();
        assert_eq!(fs::read(found).unwrap(), b"x");

        assert!(memory.locate_file(&home.join("fora.txt")).is_err());
        let absolute = home.join("fora.txt");
        for path in [
            "../fora.txt",
            "sub/../../fora.txt",
            "sub",
            "",
            ".env",
            "nada.txt",
            absolute.to_str().unwrap(),
        ] {
            assert!(memory.authorized_file(&source, path).is_err(), "{path}");
        }
        assert!(memory.authorized_file("outra", &relative).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(home.join("fora.txt"), folder.join("atalho.txt")).unwrap();
            assert!(memory.authorized_file(&source, "atalho.txt").is_err());
        }
        // Com a Memória desligada, a autorização da pasta não vale.
        memory.disable().unwrap();
        assert!(memory.authorized_file(&source, &relative).is_err());
        assert!(memory.today(60).is_err());
    }

    #[test]
    fn file_limit_selects_recent_metadata_and_admits_a_new_file() {
        let storage = tempfile::tempdir().unwrap();
        let memory = MemoryService::new();
        memory.initialize(Ok(storage.path().to_owned())).unwrap();
        memory.enable(true, 1).unwrap();
        let source = Uuid::new_v4().to_string();
        let authorized = db::utc_now_ms().unwrap();
        memory.with_connection(|db| {
            db.execute("INSERT INTO memory_index_sources(id,kind,label,root,root_key,consent_version,authorized_at_utc_ms,state)
                VALUES (?1,'files','Fixtures','/fixture','/fixture',1,?2,'ready')", params![source, authorized])?;
            let tx = db.transaction()?;
            for i in 0..FILE_LIMIT + 1 {
                let title = format!("teste-{i}.txt");
                tx.execute("INSERT INTO memory_index_entities(id,source_id,entry_key,name,search_text,relative_path,
                    path_key,extension,discovered_at_utc_ms,observed_at_utc_ms,generation,available)
                    VALUES(?1,?2,?3,?3,?3,?3,?4,'txt',?5,?5,0,1)",
                    params![Uuid::new_v4().to_string(), source, title, format!("/fixture/{title}"), authorized + i as i64])?;
            }
            tx.commit()?;
            Ok(())
        }).unwrap();
        let grant = Grant {
            categories: BTreeSet::from([Category::Files]),
            folders: BTreeSet::from([Scope {
                id: source.clone(),
                authorized_at_utc_ms: authorized,
            }]),
            ..Grant::default()
        };
        let (before, initial) = memory.export_shared(&grant).unwrap();
        assert_eq!(initial.len(), FILE_LIMIT);
        assert!(initial.iter().any(|item| item.title == "teste-1.txt"));
        assert!(!initial.iter().any(|item| item.title == "teste-0.txt"));
        memory.with_connection(|db| {
            db.execute("INSERT INTO memory_index_entities(id,source_id,entry_key,name,search_text,relative_path,
                path_key,extension,discovered_at_utc_ms,observed_at_utc_ms,generation,available)
                VALUES(?1,?2,'novo.txt','novo.txt','novo txt','novo.txt','/fixture/novo.txt','txt',?3,?3,0,1)",
                params![Uuid::new_v4().to_string(), source, authorized + FILE_LIMIT as i64 + 1])?;
            Ok(())
        }).unwrap();
        let (after, updated) = memory.export_shared(&grant).unwrap();
        assert!(after > before);
        assert_eq!(updated.len(), FILE_LIMIT);
        assert_eq!(updated[0].title, "novo.txt");
        assert!(!updated.iter().any(|item| item.title == "teste-1.txt"));
    }

    #[test]
    fn export_requires_explicit_scope_and_never_serializes_the_original_path() {
        let directory = tempfile::tempdir().unwrap();
        let service = MemoryService::new();
        service.initialize(Ok(directory.path().to_owned())).unwrap();
        service.enable(true, 1).unwrap();
        let source = Uuid::new_v4().to_string();
        let entity = Uuid::new_v4().to_string();
        let observed = db::utc_now_ms().unwrap();
        service.with_connection(|connection| {
            connection.execute("INSERT INTO memory_index_sources(id,kind,label,root,root_key,consent_version,
                authorized_at_utc_ms,state) VALUES (?1,'files','Documentos','C:/fixture','c:/fixture',1,?2,'ready')",
                params![source, observed])?;
            connection.execute("INSERT INTO memory_index_entities(id,source_id,entry_key,name,search_text,relative_path,
                path_key,extension,discovered_at_utc_ms,observed_at_utc_ms,generation,available)
                VALUES(?1,?2,'opaque','edital.pdf','edital pdf','private/subfolder/edital.pdf',
                'c:/fixture/private/subfolder/edital.pdf','pdf',?3,?3,0,1)", params![entity, source, observed])?;
            Ok(())
        }).unwrap();
        let mut grant = Grant {
            categories: BTreeSet::from([Category::Files]),
            ..Grant::default()
        };
        assert!(service.export_shared(&grant).unwrap().1.is_empty());
        grant.folders.insert(Scope {
            id: source.clone(),
            authorized_at_utc_ms: observed,
        });
        assert!(service.sharing_choices().unwrap().allows(&grant));
        let value = service.export_shared(&grant).unwrap().1;
        assert_eq!(value.len(), 1);
        assert_eq!(value[0].id, entity);
        let encoded = serde_json::to_string(&value).unwrap();
        assert!(encoded.contains("edital.pdf"));
        assert!(!encoded.contains("private") && !encoded.contains("fixture"));
        service
            .with_connection(|connection| {
                connection.execute("DELETE FROM memory_index_sources WHERE id=?1", [&source])?;
                Ok(())
            })
            .unwrap();
        assert!(service.export_shared(&grant).unwrap().1.is_empty());
    }
}
