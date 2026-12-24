//! Uma lista só de pastas autorizadas, com o que cada uma permite. O histórico e a busca continuam
//! guardados separados: ligar um nunca liga o outro, e o compartilhamento depende da busca.

use std::{collections::BTreeMap, path::Path};

use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    collection_store,
    collectors::{self, filesystem, filesystem::Selected},
    db,
    models::{CollectorKind, MemoryError, MemoryResult},
    personal_index::{self, IndexSource, Skipped},
    repository,
    service::MemoryService,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FolderUse {
    History,
    Search,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Folder {
    id: String,
    path: String,
    label: String,
    other_disk: bool,
    history: bool,
    /// O histórico desta pasta registra só downloads concluídos.
    downloads: bool,
    search: Option<IndexSource>,
    skipped: Vec<Skipped>,
    /// Por que a pasta não pode ser lida agora.
    problem: Option<MemoryError>,
}

struct Located {
    path: String,
    key: String,
    watched: Option<String>,
    source: Option<String>,
}

fn list(tx: &Transaction<'_>, home: Option<&Path>) -> MemoryResult<Vec<Folder>> {
    let files = collection_store::policy(tx, home.map(Path::to_owned))?.files;
    let mut skipped = personal_index::skipped(tx)?;
    let mut merged = BTreeMap::new();
    let blank = |id: &str, path: &str| {
        let root = Path::new(path);
        let key = filesystem::path_key(root);
        Folder {
            id: id.to_owned(),
            path: path.to_owned(),
            label: personal_index::folder_label(root),
            other_disk: files.volumes.iter().any(|(path, _)| *path == key),
            history: false,
            downloads: false,
            search: None,
            skipped: Vec::new(),
            problem: files.validate_root(root).err(),
        }
    };
    for source in personal_index::list_sources(tx)? {
        let Some(root) = source.root().map(str::to_owned) else {
            continue;
        };
        let folder = merged
            .entry(filesystem::path_key(Path::new(&root)))
            .or_insert_with(|| blank(source.id(), &root));
        folder.skipped = skipped.remove(source.id()).unwrap_or_default();
        folder.search = Some(source);
    }
    for watched in collection_store::folders(tx)? {
        let folder = merged
            .entry(filesystem::path_key(Path::new(&watched.path)))
            .or_insert_with(|| blank(&watched.id, &watched.path));
        folder.history = watched.enabled && files.collects(watched.kind, tx)?;
        folder.downloads = watched.kind == CollectorKind::Downloads;
    }
    Ok(merged.into_values().collect())
}

impl filesystem::Policy {
    fn collects(&self, kind: CollectorKind, tx: &Transaction<'_>) -> MemoryResult<bool> {
        Ok(collection_store::permissions(tx)?[kind.index()].0)
    }
}

fn locate(tx: &Transaction<'_>, id: &str) -> MemoryResult<Located> {
    if Uuid::parse_str(id).is_err() {
        return Err(MemoryError::InvalidFolder);
    }
    let (path, key): (String, String) = tx
        .query_row(
            "SELECT root, root_key FROM memory_index_sources WHERE id=?1 AND kind='files'
             UNION ALL SELECT path, path_key FROM watched_folders WHERE id=?1 LIMIT 1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(MemoryError::FolderUnavailable)?;
    let find = |query: &str| tx.query_row(query, [&key], |row| row.get(0)).optional();
    Ok(Located {
        watched: find("SELECT id FROM watched_folders WHERE path_key=?1")?,
        source: find("SELECT id FROM memory_index_sources WHERE root_key=?1 AND kind='files'")?,
        path,
        key,
    })
}

/// Liga o histórico de uma pasta. O aceite vale só para ela: se a coleta desse tipo estava desligada,
/// as outras pastas continuam sem histórico.
fn enable_history(
    tx: &Transaction<'_>,
    path: &Path,
    downloads: Option<&Path>,
    now: i64,
) -> MemoryResult<()> {
    if !collectors::supported() {
        return Err(MemoryError::CollectorUnavailable);
    }
    let key = filesystem::path_key(path);
    let known = collection_store::folders(tx)?
        .into_iter()
        .find(|folder| filesystem::path_key(Path::new(&folder.path)) == key);
    let kind = match &known {
        Some(folder) => folder.kind,
        None if downloads.is_some_and(|folder| filesystem::path_key(folder) == key) => {
            CollectorKind::Downloads
        }
        None => CollectorKind::Files,
    };
    if !collection_store::permissions(tx)?[kind.index()].0 {
        tx.execute(
            "UPDATE watched_folders SET enabled=0 WHERE kind=?1",
            [kind.as_str()],
        )?;
        collection_store::set_permission(tx, kind, true, now)?;
    }
    if known.is_none() {
        collection_store::add_folder(tx, path, kind, now)?;
    }
    tx.execute(
        "UPDATE watched_folders SET enabled=1 WHERE path_key=?1",
        [&key],
    )?;
    Ok(())
}

/// Esquece a autorização do disco quando nenhuma permissão usa mais a pasta.
fn forget_volume(tx: &Transaction<'_>, key: &str) -> MemoryResult<()> {
    tx.execute(
        "DELETE FROM memory_volumes WHERE path_key=?1
         AND NOT EXISTS (SELECT 1 FROM watched_folders WHERE path_key=?1)
         AND NOT EXISTS (SELECT 1 FROM memory_index_sources WHERE root_key=?1)",
        [key],
    )?;
    Ok(())
}

pub(super) fn remember_volume(tx: &Transaction<'_>, selected: &Selected) -> MemoryResult<()> {
    if let Some(volume) = &selected.volume {
        tx.execute(
            "INSERT INTO memory_volumes (path_key, volume) VALUES (?1, ?2)
             ON CONFLICT(path_key) DO UPDATE SET volume=excluded.volume",
            params![filesystem::path_key(&selected.path), volume],
        )?;
    }
    Ok(())
}

impl MemoryService {
    pub(crate) fn folders(&self) -> MemoryResult<Vec<Folder>> {
        self.with_connection(|connection| list(&connection.transaction()?, self.home.as_deref()))
    }

    /// Autoriza uma pasta para os usos escolhidos. Numa pasta já autorizada, só acrescenta.
    pub(crate) fn add_folder(
        &self,
        path: &Path,
        uses: &[FolderUse],
        other_disk: bool,
        downloads: Option<&Path>,
    ) -> MemoryResult<Vec<Folder>> {
        if uses.is_empty() {
            return Err(MemoryError::InvalidConsent);
        }
        let home = self.home.as_deref().ok_or(MemoryError::FolderUnavailable)?;
        let selected = filesystem::select_folder(path, home, other_disk)?;
        self.change_privacy(|tx| {
            if !repository::preferences(tx)?.enabled {
                return Err(MemoryError::MemoryDisabled);
            }
            remember_volume(tx, &selected)?;
            for item in uses {
                self.enable_use(tx, &selected.path, *item, downloads)?;
            }
            list(tx, Some(home))
        })
    }

    fn enable_use(
        &self,
        tx: &Transaction<'_>,
        path: &Path,
        item: FolderUse,
        downloads: Option<&Path>,
    ) -> MemoryResult<()> {
        collection_store::policy(tx, self.home.clone())?
            .files
            .validate_root(path)?;
        match item {
            FolderUse::History => enable_history(tx, path, downloads, db::utc_now_ms()?),
            FolderUse::Search => personal_index::add_folder(tx, path).map(|_| ()),
        }
    }

    pub(crate) fn set_folder_use(
        &self,
        id: &str,
        item: FolderUse,
        enabled: bool,
        downloads: Option<&Path>,
    ) -> MemoryResult<Vec<Folder>> {
        let folders = self.change_privacy(|tx| {
            let folder = locate(tx, id)?;
            if enabled {
                if !repository::preferences(tx)?.enabled {
                    return Err(MemoryError::MemoryDisabled);
                }
                self.enable_use(tx, Path::new(&folder.path), item, downloads)?;
                return list(tx, self.home.as_deref());
            }
            match item {
                // O registro da pasta fica: é ele que liga o histórico antigo ao arquivo.
                FolderUse::History => tx.execute(
                    "UPDATE watched_folders SET enabled=0 WHERE path_key=?1",
                    [&folder.key],
                )?,
                FolderUse::Search => tx.execute(
                    "DELETE FROM memory_index_sources WHERE id=?1",
                    params![folder.source],
                )?,
            };
            forget_volume(tx, &folder.key)?;
            list(tx, self.home.as_deref())
        })?;
        if !enabled {
            self.forget_copies();
        }
        Ok(folders)
    }

    /// Retira todas as permissões. Os arquivos e o histórico já registrado ficam.
    pub(crate) fn remove_folder(&self, id: &str) -> MemoryResult<Vec<Folder>> {
        let folders = self.change_privacy(|tx| {
            let folder = locate(tx, id)?;
            tx.execute(
                "DELETE FROM memory_index_sources WHERE id=?1",
                params![folder.source],
            )?;
            if let Some(watched) = &folder.watched {
                collection_store::remove_folder(tx, watched)?;
            }
            forget_volume(tx, &folder.key)?;
            list(tx, self.home.as_deref())
        })?;
        self.forget_copies();
        Ok(folders)
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use std::{fs, path::PathBuf};

    use super::*;
    use crate::memory::models::{COLLECTOR_CONSENT_VERSION, CONSENT_VERSION};

    fn setup(names: &[&str]) -> (tempfile::TempDir, MemoryService, Vec<PathBuf>) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap().join("perfil");
        let folders = names
            .iter()
            .map(|name| {
                fs::create_dir_all(home.join(name)).unwrap();
                home.join(name)
            })
            .collect();
        let service = MemoryService::new().with_home(Some(home));
        service.initialize(Ok(temp.path().join("dados"))).unwrap();
        service.enable(true, CONSENT_VERSION).unwrap();
        (temp, service, folders)
    }

    fn uses(folder: &Folder) -> (bool, bool) {
        (folder.history, folder.search.is_some())
    }

    #[test]
    fn each_use_is_granted_and_withdrawn_on_its_own() {
        let (_temp, service, paths) = setup(&["Documentos"]);
        assert!(service.add_folder(&paths[0], &[], false, None).is_err());
        let listed = service
            .add_folder(&paths[0], &[FolderUse::Search], false, None)
            .unwrap();
        assert_eq!((listed.len(), uses(&listed[0])), (1, (false, true)));
        let id = listed[0].id.clone();
        let listed = service
            .set_folder_use(&id, FolderUse::History, true, None)
            .unwrap();
        assert_eq!((listed.len(), uses(&listed[0])), (1, (true, true)));
        // Escolher de novo só acrescenta: não apaga o que já valia.
        let listed = service
            .add_folder(&paths[0], &[FolderUse::Search], false, None)
            .unwrap();
        assert_eq!(uses(&listed[0]), (true, true));
        let listed = service
            .set_folder_use(&id, FolderUse::Search, false, None)
            .unwrap();
        assert_eq!(uses(&listed[0]), (true, false));
        assert!(service.sharing_choices().unwrap().folders.is_empty());
        assert!(service.remove_folder(&listed[0].id).unwrap().is_empty());
        assert!(paths[0].is_dir());
    }

    #[test]
    fn turning_history_on_for_one_folder_does_not_turn_it_on_for_others() {
        let (_temp, service, paths) = setup(&["A", "B", "Downloads"]);
        // Estado herdado: duas pastas escolhidas, com o coletor desligado.
        for path in &paths[..2] {
            service
                .authorize_folder(path, CollectorKind::Files)
                .unwrap();
        }
        let listed = service.folders().unwrap();
        assert!(listed.iter().all(|folder| !folder.history));
        let listed = service
            .set_folder_use(&listed[0].id, FolderUse::History, true, None)
            .unwrap();
        assert_eq!(
            listed.iter().map(|f| f.history).collect::<Vec<_>>(),
            [true, false]
        );
        let policy = service.policy(service.control.epoch()).unwrap().unwrap();
        assert_eq!(policy.files.folders.len(), 1);
        assert_eq!(policy.files.allowed, [false, true, false]);
        let listed = service
            .add_folder(&paths[2], &[FolderUse::History], false, Some(&paths[2]))
            .unwrap();
        assert!(listed[2].downloads && !listed[1].history);
    }

    #[test]
    fn migration_keeps_history_off_where_the_collector_was_off() {
        let (temp, service, paths) = setup(&["A", "Downloads"]);
        service
            .authorize_folder(&paths[0], CollectorKind::Files)
            .unwrap();
        service
            .authorize_folder(&paths[1], CollectorKind::Downloads)
            .unwrap();
        service
            .set_collector(
                CollectorKind::Downloads,
                true,
                true,
                COLLECTOR_CONSENT_VERSION,
            )
            .unwrap();
        drop(service);
        // Volta o banco ao formato anterior, como a 0.2.3 deixaria.
        let database =
            rusqlite::Connection::open(temp.path().join("dados").join(db::FILE_NAME)).unwrap();
        let triggers = database
            .prepare("SELECT name FROM sqlite_schema WHERE type='trigger'")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        for name in triggers {
            database
                .execute_batch(&format!("DROP TRIGGER {name}"))
                .unwrap();
        }
        database
            .execute_batch(
                "DROP TABLE memory_export_marks; DROP TABLE memory_index_skipped;
                 DROP TABLE memory_volumes; ALTER TABLE watched_folders DROP COLUMN enabled;
                 PRAGMA user_version=5;",
            )
            .unwrap();
        drop(database);
        let service = MemoryService::new().with_home(Some(paths[0].parent().unwrap().to_owned()));
        service.initialize(Ok(temp.path().join("dados"))).unwrap();
        let listed = service.folders().unwrap();
        assert_eq!(
            listed.iter().map(uses).collect::<Vec<_>>(),
            [(false, false), (true, false)]
        );
    }

    #[test]
    fn a_refused_folder_says_why() {
        let (temp, service, paths) = setup(&["Fotos/node_modules", "Fotos/.oculta", "Fotos/Fora"]);
        let add = |path: &Path| {
            service
                .add_folder(path, &[FolderUse::Search], false, None)
                .err()
                .unwrap()
        };
        let home = paths[0].ancestors().nth(2).unwrap();
        assert_eq!(add(home), MemoryError::FolderRoot);
        assert_eq!(add(&paths[0]), MemoryError::FolderProtected);
        assert_eq!(add(&paths[1]), MemoryError::FolderProtected);
        // A pasta temporária do teste fica no disco do sistema, fora do perfil.
        assert_eq!(
            add(&temp.path().canonicalize().unwrap()),
            MemoryError::FolderOutsideHome
        );
        service
            .add_exclusion(crate::memory::models::Exclusion {
                kind: crate::memory::models::ExclusionKind::Folder,
                value: paths[2].to_str().unwrap().into(),
            })
            .unwrap();
        assert_eq!(add(&paths[2]), MemoryError::FolderExcluded);
        #[cfg(unix)]
        {
            let link = home.join("atalho");
            std::os::unix::fs::symlink(&paths[2], &link).unwrap();
            assert_eq!(add(&link), MemoryError::FolderLinked);
        }
        assert!(service.folders().unwrap().is_empty());
    }

    #[test]
    fn a_folder_on_another_disk_is_only_valid_on_the_disk_it_was_authorized_on() {
        let (temp, service, _) = setup(&["Documentos"]);
        let outside = temp.path().canonicalize().unwrap().join("Outro disco");
        fs::create_dir(&outside).unwrap();
        let selected = Selected {
            path: outside.clone(),
            volume: Some("disco-a".into()),
        };
        service
            .change_privacy(|tx| remember_volume(tx, &selected))
            .unwrap();
        // Existe autorização, porém o disco atual não é o autorizado.
        let policy = service.policy(service.control.epoch()).unwrap().unwrap();
        assert!(policy.files.validate_root(&outside).is_err());
        assert_eq!(
            policy
                .files
                .validate_root(&outside.with_file_name("Sem autorização"))
                .err(),
            Some(MemoryError::FolderOtherDisk)
        );
    }
}
