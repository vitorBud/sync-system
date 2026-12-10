use std::{
    fs::{self, Metadata, ReadDir},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use super::{
    fold, inventory, list_sources, source, Entry, IndexKind, IndexSource, MAX_ENTRIES, SOURCES,
};
use crate::memory::{
    collection_store,
    collectors::filesystem,
    db,
    models::{MemoryError, MemoryResult},
    repository,
    service::MemoryService,
};

const BATCH: usize = 48;

fn stamp(time: SystemTime) -> Option<i64> {
    i64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

pub(super) fn file_identity(path: &Path, metadata: &Metadata) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        (metadata.nlink() == 1).then(|| format!("{}:{}", metadata.dev(), metadata.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let _ = metadata;
        // FILE_FLAG_OPEN_REPARSE_POINT and access_mode(0) keep this to attributes on the leaf.
        let handle = fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(7)
            .custom_flags(0x00200000)
            .open(path)
            .ok()?;
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(handle.as_raw_handle().cast(), &mut info) } == 0
            || info.dwFileAttributes & 0x400 != 0
            || info.nNumberOfLinks != 1
        {
            return None;
        }
        Some(format!(
            "{}:{}:{}",
            info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
        ))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, metadata);
        None
    }
}

fn indexed_file(root: &Path, relative: &Path, metadata: &Metadata) -> Option<Entry> {
    let name = relative.file_name()?.to_str()?.to_owned();
    let path = root.join(relative);
    let identity = file_identity(&path, metadata)?;
    // Revalidate after taking the native ID. The action path is revalidated independently on every use.
    let after = filesystem::index_metadata(root, relative).ok()??;
    if !after.is_file() || file_identity(&path, &after).as_deref() != Some(&identity) {
        return None;
    }
    let extension = relative
        .extension()
        .and_then(|part| part.to_str())
        .map(str::to_lowercase);
    let classification = match extension.as_deref() {
        Some("pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md") => "Documento",
        Some("png" | "jpg" | "jpeg" | "heic" | "webp" | "gif") => "Imagem",
        Some("csv" | "xlsx" | "ods" | "tsv") => "Planilha",
        Some("rs" | "ts" | "tsx" | "js" | "py" | "go" | "swift" | "css" | "html") => "Código",
        _ => "Arquivo",
    };
    Some(Entry {
        key: filesystem::path_key(relative),
        name,
        relative: Some(relative.to_str()?.to_owned()),
        path_key: Some(filesystem::path_key(&path)),
        native_key: Some(identity),
        extension,
        bytes: i64::try_from(after.len()).ok(),
        created: after.created().ok().and_then(stamp),
        modified: after.modified().ok().and_then(stamp),
        metadata: serde_json::json!({"format":classification}),
    })
}

fn permit(connection: &Connection, job: &IndexSource, states: &[&str]) -> MemoryResult<bool> {
    let settings = repository::preferences(connection)?;
    if !settings.enabled || settings.paused {
        return Ok(false);
    }
    let current = connection
        .query_row(
            "SELECT generation,state FROM memory_index_sources WHERE id=?1",
            [&job.id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?;
    Ok(current.is_some_and(|(generation, state)| {
        generation == job.generation && states.contains(&state.as_str())
    }))
}

fn claim(service: &MemoryService) -> MemoryResult<Option<IndexSource>> {
    service.with_connection(|connection| {
        let settings = repository::preferences(connection)?;
        if !settings.enabled || settings.paused {
            return Ok(None);
        }
        let tx = connection.transaction()?;
        let job = tx
            .query_row(
                &format!("{SOURCES} WHERE state='queued' ORDER BY authorized_at_utc_ms,id LIMIT 1"),
                [],
                source,
            )
            .optional()?;
        if let Some(job) = &job {
            tx.execute(
                "UPDATE memory_index_sources SET state='running', scanned=0 WHERE id=?1",
                [&job.id],
            )?;
        }
        tx.commit()?;
        Ok(job)
    })
}

fn store(connection: &Connection, job: &IndexSource, entry: Entry, now: i64) -> MemoryResult<()> {
    // A detectable rename within the same source keeps the ID. A different source never inherits it.
    if let Some(identity) = &entry.native_key {
        connection.execute(
            "UPDATE memory_index_entities SET entry_key=?2 WHERE id=(
                SELECT id FROM memory_index_entities WHERE source_id=?1 AND native_key=?3
                  AND (available=1 OR (?4 IS NOT NULL AND created_at_utc_ms=?4))
                ORDER BY available DESC, observed_at_utc_ms DESC LIMIT 1)
             AND NOT EXISTS(SELECT 1 FROM memory_index_entities WHERE source_id=?1 AND entry_key=?2)",
            params![job.id,entry.key,identity,entry.created])?;
    }
    let text = fold(
        &[
            entry.name.as_str(),
            entry.relative.as_deref().unwrap_or(""),
            entry.extension.as_deref().unwrap_or(""),
            job.label.as_str(),
            job.kind.label(),
            entry
                .metadata
                .get("format")
                .and_then(|value| value.as_str())
                .unwrap_or(""),
        ]
        .join(" "),
    );
    connection.execute(
        "INSERT INTO memory_index_entities
         (id,source_id,entry_key,name,search_text,relative_path,path_key,native_key,extension,byte_size,
          created_at_utc_ms,modified_at_utc_ms,discovered_at_utc_ms,observed_at_utc_ms,generation,available,metadata)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?14,1,?15)
         ON CONFLICT(source_id,entry_key) DO UPDATE SET name=excluded.name,search_text=excluded.search_text,
           relative_path=excluded.relative_path,path_key=excluded.path_key,native_key=excluded.native_key,
           extension=excluded.extension,byte_size=excluded.byte_size,created_at_utc_ms=excluded.created_at_utc_ms,
           modified_at_utc_ms=excluded.modified_at_utc_ms,
           observed_at_utc_ms=CASE WHEN available=0 OR modified_at_utc_ms IS NOT excluded.modified_at_utc_ms
              OR byte_size IS NOT excluded.byte_size OR name<>excluded.name OR metadata<>excluded.metadata
              THEN excluded.observed_at_utc_ms ELSE observed_at_utc_ms END,
           generation=excluded.generation,available=1,metadata=excluded.metadata",
        params![Uuid::new_v4().to_string(),job.id,entry.key,entry.name,text,entry.relative,entry.path_key,
            entry.native_key,entry.extension,entry.bytes,entry.created,entry.modified,now,job.generation,entry.metadata.to_string()])?;
    Ok(())
}

fn write_batch(
    service: &MemoryService,
    job: &IndexSource,
    entries: Vec<Entry>,
) -> MemoryResult<bool> {
    service.with_connection(|connection| {
        let tx = connection.transaction()?;
        if !permit(&tx, job, &["running"])? {
            return Ok(false);
        }
        let policy = collection_store::policy(&tx, service.home.clone())?.files;
        let now = db::utc_now_ms()?;
        let count = entries.len() as i64;
        for entry in entries {
            if entry.path_key.as_ref().is_some_and(|path| {
                policy
                    .excluded
                    .iter()
                    .any(|root| filesystem::under(path, root))
            }) {
                continue;
            }
            store(&tx, job, entry, now)?;
        }
        tx.execute(
            "UPDATE memory_index_sources SET scanned=scanned+?2 WHERE id=?1",
            params![job.id, count],
        )?;
        tx.commit()?;
        Ok(true)
    })
}

fn commit_scan(service: &MemoryService, job: &IndexSource, partial: bool) -> MemoryResult<()> {
    service.with_connection(|connection| {
        let tx=connection.transaction()?;
        if !permit(&tx,job,&["running"])? {return Ok(())}
        let now=db::utc_now_ms()?;
        if !partial {
            tx.execute("UPDATE memory_index_entities SET available=0,observed_at_utc_ms=?3
                WHERE source_id=?1 AND generation<>?2 AND available=1",params![job.id,job.generation,now])?;
        } else {
            tx.execute("DELETE FROM memory_index_entities WHERE id IN (SELECT id FROM memory_index_entities
                WHERE source_id=?1 AND available=1 ORDER BY (generation=?2) DESC,observed_at_utc_ms DESC,id LIMIT -1 OFFSET ?3)",
                params![job.id,job.generation,MAX_ENTRIES as i64])?;
        }
        prune_missing(&tx, &job.id, now)?;
        let status=if partial {"partial"} else {"ready"};
        tx.execute("UPDATE memory_index_sources SET state=?2,updated_at_utc_ms=?3 WHERE id=?1",params![job.id,status,now])?;
        tx.commit()?;
        Ok(())
    })
}

fn prune_missing(connection: &Connection, source: &str, now: i64) -> MemoryResult<()> {
    connection.execute(
        "DELETE FROM memory_index_entities WHERE source_id=?1 AND available=0 AND
         (observed_at_utc_ms<?2 OR id IN (SELECT id FROM memory_index_entities
          WHERE source_id=?1 AND available=0 ORDER BY observed_at_utc_ms DESC,id LIMIT -1 OFFSET 2000))",
        params![source, now.saturating_sub(30 * crate::memory::models::DAY_MS)],
    )?;
    Ok(())
}

fn reader(root: &Path, relative: &Path) -> MemoryResult<ReadDir> {
    let dir = root.join(relative);
    if !relative.as_os_str().is_empty()
        && !filesystem::index_metadata(root, relative)?.is_some_and(|data| data.is_dir())
    {
        return Err(MemoryError::InvalidFolder);
    }
    let directory = fs::read_dir(&dir).map_err(|error| {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            MemoryError::FolderPermissionRequired
        } else {
            MemoryError::FolderUnavailable
        }
    })?;
    if !relative.as_os_str().is_empty()
        && !filesystem::index_metadata(root, relative)?.is_some_and(|data| data.is_dir())
    {
        return Err(MemoryError::FolderUnavailable);
    }
    Ok(directory)
}

fn scan_files(service: &MemoryService, job: &IndexSource) -> MemoryResult<()> {
    let root = Path::new(job.root.as_deref().ok_or(MemoryError::InvalidFolder)?);
    let policy = service.with_connection(|connection| {
        Ok(collection_store::policy(connection, service.home.clone())?.files)
    })?;
    policy.validate_root(root)?;
    let mut stack = vec![(PathBuf::new(), reader(root, Path::new(""))?)];
    let mut pending = Vec::with_capacity(BATCH);
    let mut partial = false;
    let mut counted = 0;
    let mut visited = 0;
    while let Some((parent, cursor)) = stack.last_mut() {
        if service.control.stopped() {
            return Ok(());
        }
        let Some(result) = cursor.next() else {
            stack.pop();
            continue;
        };
        let Ok(item) = result else {
            partial = true;
            continue;
        };
        visited += 1;
        if visited > MAX_ENTRIES * 3 || counted >= MAX_ENTRIES {
            partial = true;
            break;
        }
        if visited % BATCH == 0 {
            if !write_batch(service, job, std::mem::take(&mut pending))? {
                return Ok(());
            }
            std::thread::yield_now();
        }
        let relative = parent.join(item.file_name());
        if policy.excluded_path(&root.join(&relative)) {
            continue;
        }
        let metadata = match filesystem::index_metadata(root, &relative) {
            Ok(Some(data)) => data,
            Ok(None) | Err(MemoryError::InvalidFolder) => continue,
            Err(_) => {
                partial = true;
                continue;
            }
        };
        if metadata.is_dir() {
            if relative.components().count() >= 32 {
                partial = true;
                continue;
            }
            match reader(root, &relative) {
                Ok(cursor) => stack.push((relative, cursor)),
                Err(_) => partial = true,
            }
        } else if metadata.is_file() {
            if let Some(entry) = indexed_file(root, &relative, &metadata) {
                counted += 1;
                pending.push(entry);
            }
        }
    }
    if write_batch(service, job, pending)? {
        commit_scan(service, job, partial)?
    }
    Ok(())
}

fn scan(app: &AppHandle, service: &MemoryService, job: &IndexSource) -> MemoryResult<()> {
    if job.kind == IndexKind::Files {
        return scan_files(service, job);
    }
    let mut data = inventory::read(app, job.kind, service.home.as_deref())?.into_iter();
    loop {
        let batch = data.by_ref().take(BATCH).collect::<Vec<_>>();
        if batch.is_empty() {
            break;
        }
        if service.control.stopped() || !write_batch(service, job, batch)? {
            return Ok(());
        }
    }
    commit_scan(service, job, false)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn incremental(
    service: &MemoryService,
    job: &IndexSource,
    paths: &[PathBuf],
    reconcile: bool,
) -> MemoryResult<bool> {
    let Some(root) = job.root.as_deref().map(Path::new) else {
        return Ok(false);
    };
    let policy = service.with_connection(|connection| {
        if !permit(connection, job, &["ready", "partial"])? {
            return Ok(None);
        }
        Ok(Some(
            collection_store::policy(connection, service.home.clone())?.files,
        ))
    })?;
    let Some(policy) = policy else {
        return Ok(false);
    };
    let mut full = reconcile;
    let mut entries = Vec::new();
    let mut missing = Vec::new();
    policy.validate_root(root)?;
    for path in paths.iter().filter(|path| !policy.excluded_path(path)) {
        let Some(relative) = filesystem::relative_under(path, root) else {
            continue;
        };
        if relative.as_os_str().is_empty() {
            full = true;
            continue;
        }
        match filesystem::index_metadata(root, &relative) {
            Ok(Some(meta)) if meta.is_file() => {
                if let Some(entry) = indexed_file(root, &relative, &meta) {
                    entries.push(entry)
                }
            }
            Ok(Some(meta)) if meta.is_dir() => full = true,
            Ok(None) => missing.push(filesystem::path_key(&relative)),
            _ => {}
        }
    }
    service.with_connection(|connection| {
        let tx=connection.transaction()?;
        if !permit(&tx,job,&["ready","partial"])? {return Ok(false)}
        let now=db::utc_now_ms()?;
        let changed=full || !entries.is_empty() || !missing.is_empty();
        for path in missing {
            tx.execute("UPDATE memory_index_entities SET available=0,observed_at_utc_ms=?3 WHERE source_id=?1 AND available=1
                AND (entry_key=?2 OR memory_under(entry_key,?2))",params![job.id,path,now])?;
        }
        let mut count: i64 = tx.query_row("SELECT count(*) FROM memory_index_entities WHERE source_id=?1 AND available=1",
            [&job.id], |row| row.get(0))?;
        for entry in entries {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM memory_index_entities WHERE source_id=?1 AND available=1 AND (entry_key=?2 OR native_key=?3))",
                params![job.id,entry.key,entry.native_key], |row| row.get(0),
            )?;
            if !exists && count >= MAX_ENTRIES as i64 { continue; }
            store(&tx,job,entry,now)?;
            count += i64::from(!exists);
        }
        if changed { prune_missing(&tx, &job.id, now)?; }
        if full {
            tx.execute("UPDATE memory_index_sources SET state='queued',generation=generation+1 WHERE id=?1",[&job.id])?;
        } else if changed {
            tx.execute("UPDATE memory_index_sources SET updated_at_utc_ms=?2 WHERE id=?1",params![job.id,now])?;
        }
        tx.commit()?;
        Ok(changed)
    })
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn run(app: AppHandle, service: MemoryService) {
    use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
    use std::{
        collections::BTreeSet,
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc,
        },
    };
    let (tx, rx) = mpsc::sync_channel::<notify::Result<Event>>(256);
    let overflow = Arc::new(AtomicBool::new(false));
    let notify_overflow = overflow.clone();
    let mut watcher = RecommendedWatcher::new(
        move |event| {
            if tx.try_send(event).is_err() {
                notify_overflow.store(true, Ordering::Release);
            }
        },
        Config::default().with_follow_symlinks(false),
    )
    .ok();
    let mut watched = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut next = Instant::now() + Duration::from_secs(12);
    let mut recovered = false;
    let mut suspended = false;
    while !service.control.stopped() {
        let ready=service.with_connection(|connection| {
            if !recovered {
                connection.execute("UPDATE memory_index_sources SET state='queued',generation=generation+1 WHERE state='running'",[])?;
            }
            let status=repository::preferences(connection)?;
            if !status.enabled || status.paused {
                connection.execute("UPDATE memory_index_sources SET state='queued',generation=generation+1 WHERE state='running'",[])?;
                suspended=true;
                return Ok(Vec::new());
            }
            if suspended {
                connection.execute("UPDATE memory_index_sources SET state='queued',generation=generation+1
                    WHERE kind='files' AND state IN ('ready','partial')",[])?;
                suspended=false;
            }
            list_sources(connection)
        });
        if let Ok(sources) = ready {
            recovered = true;
            if let Some(watcher) = &mut watcher {
                let roots = sources
                    .iter()
                    .filter(|job| {
                        !matches!(job.state.as_str(), "paused" | "cancelled" | "unavailable")
                    })
                    .filter_map(|job| job.root.as_ref())
                    .map(PathBuf::from)
                    .collect::<BTreeSet<_>>();
                for removed in watched.difference(&roots).cloned().collect::<Vec<_>>() {
                    let _ = watcher.unwatch(&removed);
                    watched.remove(&removed);
                }
                for root in roots.difference(&watched).cloned().collect::<Vec<_>>() {
                    let authorized = service
                        .with_connection(|connection| {
                            collection_store::policy(connection, service.home.clone())?
                                .files
                                .validate_root(&root)
                        })
                        .is_ok();
                    if authorized && watcher.watch(&root, RecursiveMode::Recursive).is_ok() {
                        watched.insert(root);
                    }
                }
            }
            for message in rx.try_iter().take(256) {
                if let Ok(event) = message {
                    if !matches!(event.kind, EventKind::Access(_)) {
                        for path in event.paths {
                            if paths.len() < 256 {
                                paths.insert(path);
                            } else {
                                overflow.store(true, Ordering::Release);
                                break;
                            }
                        }
                    }
                } else {
                    overflow.store(true, Ordering::Release);
                }
            }
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_secs(12);
                let reconcile = overflow.swap(false, Ordering::AcqRel);
                let changes = std::mem::take(&mut paths).into_iter().collect::<Vec<_>>();
                let mut updated = false;
                for job in sources.iter().filter(|job| job.kind == IndexKind::Files) {
                    if !changes.is_empty() || reconcile {
                        updated |= incremental(&service, job, &changes, reconcile).unwrap_or(false);
                    }
                }
                if updated {
                    let _ = app.emit("memory:index-changed", false);
                }
            }
            if let Ok(Some(job)) = claim(&service) {
                if scan(&app, &service, &job).is_err() {
                    let _ = service.with_connection(|connection| {
                        connection.execute(
                            "UPDATE memory_index_sources SET state='unavailable'
                            WHERE id=?1 AND generation=?2 AND state='running'",
                            params![job.id, job.generation],
                        )?;
                        Ok(())
                    });
                }
                let _ = app.emit("memory:index-changed", false);
                continue;
            }
        }
        let epoch = service.control.epoch();
        service.control.wait(epoch, Some(Duration::from_secs(1)));
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn run(_: AppHandle, _: MemoryService) {}

#[cfg(all(test, any(target_os = "windows", target_os = "macos")))]
mod tests {
    use super::*;
    use crate::memory::{
        models::CONSENT_VERSION,
        personal_index::{IndexAction, IndexQuery, CONSENT},
    };

    fn setup() -> (tempfile::TempDir, PathBuf, MemoryService) {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("profile");
        let docs = home.join("Documentos");
        fs::create_dir_all(&docs).unwrap();
        let service = MemoryService::new().with_home(Some(home));
        service.initialize(Ok(temp.path().join("storage"))).unwrap();
        service.enable(true, CONSENT_VERSION).unwrap();
        (temp, docs, service)
    }

    #[test]
    fn explicit_indexing_is_searchable_and_revocation_invalidates_stale_work() {
        let (_temp, docs, service) = setup();
        let path = docs.join("Relatório.pdf");
        fs::write(&path, b"document-secret").unwrap();
        fs::write(docs.join(".env"), b"sample").unwrap();
        fs::write(docs.join("cred.yml"), b"sample").unwrap();
        let project = service.authorize_project(&docs).unwrap();
        assert!(service
            .authorize_index(IndexKind::Files, Some(&docs), false, CONSENT)
            .is_err());
        assert!(service
            .index_search(IndexQuery::default())
            .unwrap()
            .entities
            .is_empty());
        let source = service
            .authorize_index(IndexKind::Files, Some(&docs), true, CONSENT)
            .unwrap();
        let job = claim(&service).unwrap().unwrap();
        scan_files(&service, &job).unwrap();
        let found = service
            .index_search(IndexQuery {
                term: "RELATORIO".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(found.entities.len(), 1);
        let id = &found.entities[0].id;
        assert_eq!(
            found.entities[0].project_id.as_deref(),
            Some(project.id.as_str())
        );
        for term in ["document-secret", ".env"] {
            assert!(service
                .index_search(IndexQuery {
                    term: term.into(),
                    ..Default::default()
                })
                .unwrap()
                .entities
                .is_empty());
        }
        assert_eq!(
            service
                .with_index_file(id, |file| Ok(file.to_owned()))
                .unwrap(),
            path.canonicalize().unwrap()
        );
        let detail = service.index_detail(id).unwrap();
        assert_eq!(detail.relations[0].evidence, "explicitConsent");
        assert_eq!(detail.relations[1].evidence, "authorizedDirectory");
        service.revoke_project(&project.id).unwrap();
        assert_eq!(service.index_detail(id).unwrap().relations.len(), 1);
        let renamed = docs.join("Favorecidos.pdf");
        fs::rename(&path, &renamed).unwrap();
        let ready = service.index_sources().unwrap().remove(0);
        assert!(incremental(&service, &ready, &[path, renamed.clone()], false).unwrap());
        assert_eq!(
            service.index_detail(id).unwrap().entity.name,
            "Favorecidos.pdf"
        );
        fs::remove_file(&renamed).unwrap();
        assert_eq!(service.index_detail(id).unwrap().availability, "missing");
        service
            .index_action(&source.id, IndexAction::Refresh)
            .unwrap();
        let second = claim(&service).unwrap().unwrap();
        service
            .index_action(&source.id, IndexAction::Cancel)
            .unwrap();
        assert!(!write_batch(&service, &second, Vec::new()).unwrap());
        service
            .index_action(&source.id, IndexAction::Revoke)
            .unwrap();
        assert!(service
            .index_search(IndexQuery::default())
            .unwrap()
            .entities
            .is_empty());
        assert!(service.index_detail(id).is_err());
        assert!(service.with_index_file(id, |_| Ok(())).is_err());
        assert!(!write_batch(&service, &second, Vec::new()).unwrap());
    }

    #[test]
    fn indexed_files_page_through_a_synthetic_collection() {
        let (_temp, docs, service) = setup();
        for number in 0..2000 {
            fs::write(docs.join(format!("Documento-{number:04}.txt")), b"fixture").unwrap();
        }
        service
            .authorize_index(IndexKind::Files, Some(&docs), true, CONSENT)
            .unwrap();
        let job = claim(&service).unwrap().unwrap();
        let start = Instant::now();
        scan_files(&service, &job).unwrap();
        let scan_duration = start.elapsed();
        let start = Instant::now();
        let first = service
            .index_search(IndexQuery {
                term: "documento".into(),
                ..Default::default()
            })
            .unwrap();
        println!(
            "Personal Index, 2.000 arquivos sintéticos: scan {scan_duration:?}, pesquisa {:?}",
            start.elapsed()
        );
        assert_eq!(service.index_sources().unwrap()[0].scanned, 2000);
        assert_eq!(first.next_offset, Some(24));
        let second = service
            .index_search(IndexQuery {
                term: "documento".into(),
                offset: first.next_offset,
                ..Default::default()
            })
            .unwrap();
        assert!(second
            .entities
            .iter()
            .all(|item| !first.entities.iter().any(|other| other.id == item.id)));
    }
}
