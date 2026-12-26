#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::collections::BTreeSet;
use std::{
    collections::BTreeMap,
    fs::{self, Metadata, ReadDir},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::{
    fold, inventory, list_sources, source, Entry, IndexKind, IndexSource, MAX_ENTRIES, MAX_TOTAL,
    SOURCES,
};
use crate::core::metrics::{self, Timing};
use crate::memory::{
    collection_store,
    collectors::filesystem::{self, Skip},
    db,
    models::{MemoryError, MemoryResult},
    repository,
    service::MemoryService,
};

const BATCH: usize = 48;
/// Uma pasta que chegou inteira é lida sozinha até este tamanho. Acima, a raiz é reconciliada.
#[cfg(any(target_os = "windows", target_os = "macos"))]
const ARRIVED: usize = 512;
/// Espera entre duas releituras completas pedidas por excesso de avisos.
#[cfg(any(target_os = "windows", target_os = "macos"))]
const RECONCILE_EVERY: Duration = Duration::from_secs(120);
const SKIP_EXAMPLES: usize = 20;
const OFFLINE_RECONCILE_DELAY_MS: i64 = 15_000;
const UNAVAILABLE_RETRY_MS: i64 = 120_000;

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
            GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION,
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
        let mut resolved = [0u16; 4096];
        let length = unsafe {
            GetFinalPathNameByHandleW(
                handle.as_raw_handle().cast(),
                resolved.as_mut_ptr(),
                resolved.len() as u32,
                0,
            )
        } as usize;
        if length == 0 || length >= resolved.len() {
            return None;
        }
        let resolved = String::from_utf16(&resolved[..length]).ok()?;
        if filesystem::path_key(Path::new(&resolved)) != filesystem::path_key(path) {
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
    let extension = relative
        .extension()
        .and_then(|part| part.to_str())
        .map(str::to_lowercase);
    let classification = match extension.as_deref() {
        Some("pdf") => "PDF",
        Some("doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "pages") => "Documento",
        Some("png" | "jpg" | "jpeg" | "heic" | "webp" | "gif") => "Imagem",
        Some("mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v") => "Vídeo",
        Some("mp3" | "aac" | "m4a" | "wav" | "flac" | "ogg" | "opus") => "Áudio",
        Some("csv" | "xls" | "xlsx" | "ods" | "tsv" | "numbers") => "Planilha",
        Some("ppt" | "pptx" | "odp" | "key") => "Apresentação",
        Some("zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2") => "Arquivo compactado",
        Some(
            "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "swift" | "css" | "html" | "java"
            | "kt" | "c" | "cpp" | "cs" | "rb" | "php" | "sql" | "sh",
        ) => "Código-fonte",
        _ => "Outro arquivo",
    };
    Some(Entry {
        key: filesystem::path_key(relative),
        name,
        relative: Some(relative.to_str()?.to_owned()),
        path_key: Some(filesystem::path_key(&path)),
        native_key: Some(identity),
        extension,
        bytes: i64::try_from(metadata.len()).ok(),
        created: metadata.created().ok().and_then(stamp),
        modified: metadata.modified().ok().and_then(stamp),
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
        let now = db::utc_now_ms()?;
        tx.execute(
            "UPDATE memory_index_sources SET state='queued', generation=generation+1, reconcile_after_utc_ms=NULL
             WHERE kind='files' AND state IN ('ready','partial','unavailable') AND reconcile_after_utc_ms<=?1",
            [now],
        )?;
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
    // Keep the ID within one source. Probe the native key directly: otherwise SQLite
    // may use the recency index and scan most of the source for every discovered file.
    if let Some(identity) = &entry.native_key {
        connection.execute(
            "UPDATE memory_index_entities SET entry_key=?2 WHERE id=(
                SELECT id FROM memory_index_entities INDEXED BY memory_index_identity
                WHERE source_id=?1 AND native_key=?3
                  AND (available=1 OR (?4 IS NOT NULL AND created_at_utc_ms=?4))
                ORDER BY available DESC, observed_at_utc_ms DESC LIMIT 1)
             AND NOT EXISTS(SELECT 1 FROM memory_index_entities WHERE source_id=?1 AND entry_key=?2)",
            params![job.id,entry.key,identity,entry.created])?;
    }
    let query_metadata = [
        "format",
        "launcher",
        "platform",
        "identifier",
        "publisher",
        "version",
        "processor",
        "system",
    ]
    .into_iter()
    .filter_map(|key| entry.metadata.get(key).and_then(serde_json::Value::as_str))
    .collect::<Vec<_>>()
    .join(" ");
    let text = fold(
        &[
            entry.name.as_str(),
            entry.relative.as_deref().unwrap_or(""),
            entry.extension.as_deref().unwrap_or(""),
            job.label.as_str(),
            job.kind.label(),
            &query_metadata,
        ]
        .join(" "),
    );
    connection.execute(
        "INSERT INTO memory_index_entities
         (id,source_id,entry_key,name,search_text,relative_path,path_key,native_key,extension,byte_size,
          created_at_utc_ms,modified_at_utc_ms,discovered_at_utc_ms,observed_at_utc_ms,generation,available,metadata,name_folded)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,?14,1,?15,?16)
         ON CONFLICT(source_id,entry_key) DO UPDATE SET name=excluded.name,search_text=excluded.search_text,
           relative_path=excluded.relative_path,path_key=excluded.path_key,native_key=excluded.native_key,
           extension=excluded.extension,byte_size=excluded.byte_size,created_at_utc_ms=excluded.created_at_utc_ms,
           modified_at_utc_ms=excluded.modified_at_utc_ms,
           observed_at_utc_ms=CASE WHEN available=0 OR modified_at_utc_ms IS NOT excluded.modified_at_utc_ms
              OR byte_size IS NOT excluded.byte_size OR name<>excluded.name OR metadata<>excluded.metadata
              OR relative_path IS NOT excluded.relative_path
              THEN excluded.observed_at_utc_ms ELSE observed_at_utc_ms END,
           revision=CASE WHEN available=0 OR modified_at_utc_ms IS NOT excluded.modified_at_utc_ms
              OR byte_size IS NOT excluded.byte_size OR name<>excluded.name OR metadata<>excluded.metadata
              OR relative_path IS NOT excluded.relative_path
              THEN revision+1 ELSE revision END,
           generation=excluded.generation,available=1,metadata=excluded.metadata,name_folded=excluded.name_folded",
        params![Uuid::new_v4().to_string(),job.id,entry.key,entry.name,text,entry.relative,entry.path_key,
            entry.native_key,entry.extension,entry.bytes,entry.created,entry.modified,now,job.generation,entry.metadata.to_string(),fold(&entry.name)])?;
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

/// Subpastas deixadas de fora numa leitura, com até alguns exemplos por motivo.
#[derive(Default)]
struct Ignored(BTreeMap<Skip, (i64, Vec<String>)>);

impl Ignored {
    fn add(&mut self, reason: Skip, relative: &Path) {
        let (total, examples) = self.0.entry(reason).or_default();
        *total += 1;
        if reason != Skip::Protected && examples.len() < SKIP_EXAMPLES {
            examples.extend(relative.to_str().map(str::to_owned));
        }
    }

    fn save(self, connection: &Connection, source: &str) -> MemoryResult<()> {
        connection.execute(
            "DELETE FROM memory_index_skipped WHERE source_id=?1",
            [source],
        )?;
        for (reason, (total, examples)) in self.0 {
            connection.execute(
                "INSERT INTO memory_index_skipped (source_id,reason,total,examples) VALUES (?1,?2,?3,?4)",
                params![source, reason.as_str(), total, serde_json::json!(examples).to_string()],
            )?;
        }
        Ok(())
    }
}

fn commit_scan(
    service: &MemoryService,
    job: &IndexSource,
    partial: bool,
    ignored: Ignored,
) -> MemoryResult<()> {
    service.with_connection(|connection| {
        let tx=connection.transaction()?;
        if !permit(&tx,job,&["running"])? {return Ok(())}
        let now=db::utc_now_ms()?;
        if !partial {
            tx.execute("UPDATE memory_index_entities SET available=0,observed_at_utc_ms=?3,revision=revision+1
                WHERE source_id=?1 AND generation<>?2 AND available=1",params![job.id,job.generation,now])?;
        } else {
            tx.execute("DELETE FROM memory_index_entities WHERE id IN (SELECT id FROM memory_index_entities
                WHERE source_id=?1 AND available=1 ORDER BY (generation=?2) DESC,observed_at_utc_ms DESC,id LIMIT -1 OFFSET ?3)",
                params![job.id,job.generation,MAX_ENTRIES as i64])?;
        }
        prune_missing(&tx, &job.id, now)?;
        ignored.save(&tx, &job.id)?;
        let status=if partial {"partial"} else {"ready"};
        tx.execute("UPDATE memory_index_sources SET state=?2,updated_at_utc_ms=?3,
            scanned=(SELECT count(*) FROM memory_index_entities WHERE source_id=?1 AND available=1)
            WHERE id=?1",params![job.id,status,now])?;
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
    if relative.as_os_str().is_empty()
        && (!fs::symlink_metadata(root).is_ok_and(|meta| meta.is_dir() && !meta.is_symlink())
            || !root
                .canonicalize()
                .is_ok_and(|path| filesystem::path_key(&path) == filesystem::path_key(root)))
    {
        return Err(MemoryError::FolderUnavailable);
    }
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

/// Quantos arquivos ainda cabem nesta pasta, somando as outras.
fn room(connection: &Connection, source: &str) -> MemoryResult<usize> {
    let others: i64 = connection.query_row(
        "SELECT count(*) FROM memory_index_entities WHERE available=1 AND source_id<>?1",
        [source],
        |row| row.get(0),
    )?;
    Ok(MAX_TOTAL
        .saturating_sub(others.max(0) as usize)
        .min(MAX_ENTRIES))
}

fn scan_files(service: &MemoryService, job: &IndexSource) -> MemoryResult<()> {
    let root = Path::new(job.root.as_deref().ok_or(MemoryError::InvalidFolder)?);
    let policy = service.with_connection(|connection| {
        Ok(collection_store::policy(connection, service.home.clone())?.files)
    })?;
    policy.validate_root(root)?;
    let started = Instant::now();
    let room = service.with_connection(|connection| room(connection, &job.id))?;
    let mut stack = vec![(PathBuf::new(), reader(root, Path::new(""))?)];
    let mut pending = Vec::with_capacity(BATCH);
    let mut partial = false;
    let mut counted = 0;
    let mut visited = 0;
    let mut ignored = Ignored::default();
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
        if visited > MAX_ENTRIES * 3 || counted >= room {
            partial = true;
            ignored.add(Skip::Limit, &parent);
            break;
        }
        if visited % BATCH == 0 {
            if !write_batch(service, job, std::mem::take(&mut pending))? {
                return Ok(());
            }
            std::thread::yield_now();
        }
        let relative = parent.join(item.file_name());
        let kind = item.file_type().ok();
        let folder = kind.is_some_and(|kind| kind.is_dir());
        if policy.excluded_path(&root.join(&relative)) {
            if folder {
                ignored.add(Skip::Excluded, &relative);
            }
            continue;
        }
        if kind.is_some_and(|kind| kind.is_symlink()) {
            ignored.add(Skip::Linked, &relative);
            continue;
        }
        let metadata = match filesystem::index_metadata(root, &relative) {
            Ok(Some(data)) => data,
            Ok(None) => continue,
            Err(MemoryError::InvalidFolder) => {
                if folder {
                    ignored.add(Skip::of(&item.file_name().to_string_lossy()), &relative);
                }
                continue;
            }
            Err(_) => {
                partial = true;
                if folder {
                    ignored.add(Skip::Permission, &relative);
                }
                continue;
            }
        };
        if metadata.is_dir() {
            if relative.components().count() >= 32 {
                partial = true;
                ignored.add(Skip::Depth, &relative);
                continue;
            }
            match reader(root, &relative) {
                Ok(cursor) => stack.push((relative, cursor)),
                Err(_) => {
                    partial = true;
                    ignored.add(Skip::Permission, &relative);
                }
            }
        } else if metadata.is_file() {
            if let Some(entry) = indexed_file(root, &relative, &metadata) {
                counted += 1;
                pending.push(entry);
            }
        }
    }
    if write_batch(service, job, pending)? {
        metrics::record(Timing::FolderScan, started);
        commit_scan(service, job, partial, ignored)?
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
    commit_scan(service, job, false, Ignored::default())
}

/// Resultado de uma atualização: se algo mudou e quais arquivos entraram agora no índice.
#[derive(Default)]
struct Changes {
    changed: bool,
    added: Vec<PathBuf>,
}

/// O aviso interessa ao índice? Compilar um projeto ou instalar dependências gera milhares de avisos
/// em pastas que o índice nem lê.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn concerns(roots: &BTreeSet<PathBuf>, path: &Path) -> bool {
    roots
        .iter()
        .filter_map(|root| filesystem::relative_under(path, root))
        .any(|relative| relative.as_os_str().is_empty() || filesystem::indexable(&relative))
}

/// Algo chegou neste lugar, ou só mudou ali? Uma pasta que mudou não precisa ser lida: o que mudou
/// dentro dela tem o próprio aviso.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn arrived(kind: &notify::EventKind) -> bool {
    use notify::{event::ModifyKind, EventKind};
    match kind {
        EventKind::Access(_) => false,
        EventKind::Modify(ModifyKind::Name(_)) => true,
        EventKind::Modify(_) => false,
        _ => true,
    }
}

/// Os arquivos de uma pasta que chegou inteira, ou nada quando ela é grande demais.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn inside(root: &Path, relative: &Path, policy: &filesystem::Policy) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![relative.to_owned()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        for item in reader(root, &folder).ok()? {
            seen += 1;
            if seen > ARRIVED || folder.components().count() >= 32 {
                return None;
            }
            let item = item.ok()?;
            let relative = folder.join(item.file_name());
            if policy.excluded_path(&root.join(&relative)) {
                continue;
            }
            match filesystem::index_metadata(root, &relative) {
                Ok(Some(meta)) if meta.is_dir() => folders.push(relative),
                Ok(Some(meta)) if meta.is_file() => files.push(relative),
                _ => {}
            }
        }
    }
    Some(files)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn incremental(
    service: &MemoryService,
    job: &IndexSource,
    paths: &[PathBuf],
    reconcile: bool,
) -> MemoryResult<Changes> {
    let nothing = Changes::default;
    let Some(root) = job.root.as_deref().map(Path::new) else {
        return Ok(nothing());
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
        return Ok(nothing());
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
                    entries.push((entry, path.clone()))
                }
            }
            Ok(Some(meta)) if meta.is_dir() => match inside(root, &relative, &policy) {
                Some(files) => {
                    for file in files {
                        if let Ok(Some(meta)) = filesystem::index_metadata(root, &file) {
                            if let Some(entry) = indexed_file(root, &file, &meta) {
                                entries.push((entry, root.join(&file)));
                            }
                        }
                    }
                }
                None => full = true,
            },
            Ok(None) => missing.push(filesystem::path_key(&relative)),
            _ => {}
        }
    }
    service.with_connection(|connection| {
        let tx=connection.transaction()?;
        if !permit(&tx,job,&["ready","partial"])? {return Ok(nothing())}
        let mut added=Vec::new();
        let now=db::utc_now_ms()?;
        let changed=full || !entries.is_empty() || !missing.is_empty();
        for path in missing {
            tx.execute("UPDATE memory_index_entities SET available=0,observed_at_utc_ms=?3,revision=revision+1 WHERE source_id=?1 AND available=1
                AND (entry_key=?2 OR memory_under(entry_key,?2))",params![job.id,path,now])?;
        }
        let mut count: i64 = tx.query_row("SELECT count(*) FROM memory_index_entities WHERE source_id=?1 AND available=1",
            [&job.id], |row| row.get(0))?;
        let room = room(&tx, &job.id)? as i64;
        for (entry, path) in entries {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM memory_index_entities WHERE source_id=?1 AND available=1 AND (entry_key=?2 OR native_key=?3))",
                params![job.id,entry.key,entry.native_key], |row| row.get(0),
            )?;
            if !exists && count >= room { continue; }
            // Um download concluído costuma ser um arquivo renomeado: vale o nome ser novo.
            let named: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM memory_index_entities WHERE source_id=?1 AND available=1 AND entry_key=?2)",
                params![job.id,entry.key], |row| row.get(0),
            )?;
            store(&tx,job,entry,now)?;
            count += i64::from(!exists);
            if !named { added.push(path); }
        }
        if changed { prune_missing(&tx, &job.id, now)?; }
        if full {
            tx.execute("UPDATE memory_index_sources SET state='queued',generation=generation+1,reconcile_after_utc_ms=NULL WHERE id=?1",[&job.id])?;
        } else if changed {
            tx.execute("UPDATE memory_index_sources SET updated_at_utc_ms=?2,
                scanned=(SELECT count(*) FROM memory_index_entities WHERE source_id=?1 AND available=1)
                WHERE id=?1",params![job.id,now])?;
        }
        tx.commit()?;
        Ok(Changes { changed, added })
    })
}

fn recover_jobs(connection: &Connection, now: i64) -> MemoryResult<()> {
    connection.execute(
        "UPDATE memory_index_sources SET state='queued',generation=generation+1 WHERE state='running'", [],
    )?;
    // Nested changes may leave the timestamp of the root unchanged. Reconcile once
    // after restarting, at a lower priority than explicitly queued work.
    connection.execute(
        "UPDATE memory_index_sources SET reconcile_after_utc_ms=?1
         WHERE kind='files' AND state IN ('ready','partial','unavailable')",
        [now.saturating_add(OFFLINE_RECONCILE_DELAY_MS)],
    )?;
    Ok(())
}

fn mark_unavailable(service: &MemoryService, job: &IndexSource) -> MemoryResult<bool> {
    service.with_connection(|connection| {
        let now = db::utc_now_ms()?;
        Ok(connection.execute(
            "UPDATE memory_index_sources SET state='unavailable', reconcile_after_utc_ms=?3
             WHERE id=?1 AND generation=?2 AND state IN ('running','ready','partial')",
            params![
                job.id,
                job.generation,
                now.saturating_add(UNAVAILABLE_RETRY_MS)
            ],
        )? > 0)
    })
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn run(app: AppHandle, service: MemoryService) {
    use crate::core::events::{Event as AppEvent, Events};
    use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, RwLock,
    };
    let events = app.state::<Events>().inner().clone();
    let (tx, rx) = mpsc::sync_channel::<notify::Result<Event>>(256);
    let overflow = Arc::new(AtomicBool::new(false));
    let notify_overflow = overflow.clone();
    let watching = Arc::new(RwLock::new(BTreeSet::<PathBuf>::new()));
    let interests = watching.clone();
    let mut watcher = RecommendedWatcher::new(
        move |event: notify::Result<Event>| {
            if let (Ok(event), Ok(roots)) = (&event, interests.read()) {
                if !event.need_rescan() && !event.paths.iter().any(|path| concerns(&roots, path)) {
                    return;
                }
            }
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
    let mut next_full = Instant::now();
    let mut recovered = false;
    let mut suspended = false;
    let mut root_check = Instant::now() + Duration::from_secs(30);
    while !service.control.stopped() {
        let ready=service.with_connection(|connection| {
            if !recovered {
                recover_jobs(connection, db::utc_now_ms()?)?;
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
            if Instant::now() >= root_check {
                root_check = Instant::now() + Duration::from_secs(30);
                let policy = service.with_connection(|connection| {
                    Ok(collection_store::policy(connection, service.home.clone())?.files)
                });
                if let Ok(policy) = policy {
                    let mut invalid = false;
                    for source in sources
                        .iter()
                        .filter(|job| matches!(job.state.as_str(), "ready" | "partial"))
                    {
                        if source
                            .root
                            .as_deref()
                            .is_some_and(|root| policy.validate_root(Path::new(root)).is_err())
                        {
                            invalid |= mark_unavailable(&service, source).unwrap_or(false);
                        }
                    }
                    if invalid {
                        let _ = app.emit("memory:index-changed", true);
                    }
                }
            }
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
                    if let Ok(mut watching) = watching.write() {
                        watching.remove(&removed);
                    }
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
                    if authorized {
                        if let Ok(mut watching) = watching.write() {
                            watching.insert(root.clone());
                        }
                    }
                    if authorized && watcher.watch(&root, RecursiveMode::Recursive).is_ok() {
                        watched.insert(root);
                    }
                }
            }
            for message in rx.try_iter().take(256) {
                if let Ok(event) = message {
                    if event.need_rescan() {
                        overflow.store(true, Ordering::Release);
                    } else if !event.kind.is_access() {
                        let arrived = arrived(&event.kind);
                        for path in event.paths {
                            if !concerns(&watched, &path) || !arrived && path.is_dir() {
                                continue;
                            }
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
                // Enquanto espera, os avisos seguintes continuam atualizando arquivo por arquivo.
                let reconcile =
                    Instant::now() >= next_full && overflow.swap(false, Ordering::AcqRel);
                if reconcile {
                    next_full = Instant::now() + RECONCILE_EVERY;
                }
                let changes = std::mem::take(&mut paths).into_iter().collect::<Vec<_>>();
                let mut updated = false;
                let mut unavailable = false;
                for job in sources.iter().filter(|job| job.kind == IndexKind::Files) {
                    if !changes.is_empty() || reconcile {
                        match incremental(&service, job, &changes, reconcile) {
                            Ok(changes) => {
                                updated |= changes.changed;
                                for path in changes.added {
                                    events.publish(AppEvent::FileIndexed {
                                        source: job.id.clone(),
                                        path,
                                    });
                                }
                            }
                            Err(error) if error.about_folder() => {
                                unavailable |= mark_unavailable(&service, job).unwrap_or(false);
                            }
                            Err(_) => {}
                        }
                    }
                }
                if updated || unavailable {
                    let _ = app.emit("memory:index-changed", unavailable);
                }
            }
            if let Ok(Some(job)) = claim(&service) {
                let unavailable = scan(&app, &service, &job).is_err()
                    && mark_unavailable(&service, &job).unwrap_or(false);
                let _ = app.emit("memory:index-changed", unavailable);
                continue;
            }
        }
        let epoch = service.control.epoch();
        service.control.wait(epoch, Some(Duration::from_secs(2)));
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn run(_: AppHandle, _: MemoryService) {}

#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) fn connect_test_index(
    root: &Path,
    home: PathBuf,
    storage: PathBuf,
) -> MemoryResult<MemoryService> {
    let service = MemoryService::new().with_home(Some(home));
    service.initialize(Ok(storage))?;
    service.enable(true, crate::memory::models::CONSENT_VERSION)?;
    service.authorize_index(IndexKind::Files, Some(root), true, super::CONSENT)?;
    let job = claim(&service)?.ok_or(MemoryError::IndexSourceUnavailable)?;
    scan_files(&service, &job)?;
    Ok(service)
}

#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) fn connect_test_file_change(service: &MemoryService, path: &Path) -> MemoryResult<bool> {
    let job = service
        .index_sources()?
        .into_iter()
        .find(|source| source.kind == IndexKind::Files)
        .ok_or(MemoryError::IndexSourceUnavailable)?;
    Ok(incremental(service, &job, &[path.to_owned()], false)?.changed)
}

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
        let docs = docs.canonicalize().unwrap();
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
        assert_eq!(detail.relations[1].evidence, "localInstallation");
        assert_eq!(detail.relations[2].evidence, "authorizedDirectory");
        service.revoke_project(&project.id, false).unwrap();
        assert_eq!(service.index_detail(id).unwrap().relations.len(), 2);
        let renamed = docs.join("Favorecidos.pdf");
        fs::rename(&path, &renamed).unwrap();
        let ready = service.index_sources().unwrap().remove(0);
        let changes = incremental(&service, &ready, &[path, renamed.clone()], false).unwrap();
        assert!(changes.changed);
        assert_eq!(changes.added, [renamed.clone()]);
        let fresh = docs.join("Novo.pdf");
        fs::write(&fresh, b"novo").unwrap();
        let add = || incremental(&service, &ready, std::slice::from_ref(&fresh), false).unwrap();
        assert_eq!(add().added, [fresh.clone()]);
        assert!(add().added.is_empty());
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
    fn folders_left_out_are_explained_and_a_rescan_without_changes_exports_nothing() {
        use crate::connect::shared::{Category, Grant, Scope};
        use std::collections::BTreeSet;
        let (_temp, docs, service) = setup();
        for name in [
            "node_modules/a",
            ".git",
            "Credentials",
            "Particular",
            "Fotos",
        ] {
            fs::create_dir_all(docs.join(name)).unwrap();
        }
        fs::write(docs.join("Fotos/praia.jpg"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(docs.join("Fotos"), docs.join("atalho")).unwrap();
        service
            .add_exclusion(crate::memory::models::Exclusion {
                kind: crate::memory::models::ExclusionKind::Folder,
                value: docs.join("Particular").to_str().unwrap().into(),
            })
            .unwrap();
        service
            .authorize_index(IndexKind::Files, Some(&docs), true, CONSENT)
            .unwrap();
        scan_files(&service, &claim(&service).unwrap().unwrap()).unwrap();
        let folders = serde_json::to_value(service.folders().unwrap()).unwrap();
        let skipped = folders[0]["skipped"].as_array().unwrap();
        let reasons = skipped
            .iter()
            .map(|item| item["reason"].as_str().unwrap())
            .collect::<BTreeSet<_>>();
        let mut expected = BTreeSet::from(["excluded", "generated", "hidden", "protected"]);
        if cfg!(unix) {
            expected.insert("linked");
        }
        assert_eq!(reasons, expected);
        for item in skipped {
            let hidden = item["reason"] == "protected";
            assert_eq!(item["examples"].as_array().unwrap().is_empty(), hidden);
        }

        let choice = service.sharing_choices().unwrap().folders.remove(0);
        let grant = Grant {
            categories: BTreeSet::from([Category::Files]),
            folders: BTreeSet::from([Scope { ..choice.scope }]),
            ..Grant::default()
        };
        let before = service.export_revision(&grant).unwrap();
        let source = service.index_sources().unwrap().remove(0);
        service
            .index_action(&source.id, IndexAction::Refresh)
            .unwrap();
        scan_files(&service, &claim(&service).unwrap().unwrap()).unwrap();
        service.set_retention(Some(30)).unwrap();
        service
            .with_connection(|db| {
                db.execute("INSERT INTO activity_events (id,device_id,category,type,source,occurred_at_utc_ms)
                    SELECT ?1,local_device_id,'app','x','x',1 FROM memory_settings", [Uuid::new_v4().to_string()])?;
                Ok(())
            })
            .unwrap();
        assert_eq!(service.export_revision(&grant).unwrap(), before);
        fs::write(docs.join("Fotos/serra.jpg"), b"y").unwrap();
        let ready = service.index_sources().unwrap().remove(0);
        incremental(&service, &ready, &[docs.join("Fotos/serra.jpg")], false).unwrap();
        let after = service.export_revision(&grant).unwrap();
        assert_ne!(after, before);
        service.set_paused(true).unwrap();
        assert_eq!(service.export_revision(&grant).unwrap(), after);
        service.disable().unwrap();
        assert_ne!(service.export_revision(&grant).unwrap(), after);
    }

    #[test]
    fn noisy_folders_do_not_reach_the_index() {
        use notify::{
            event::{CreateKind, DataChange, ModifyKind, RenameMode},
            EventKind,
        };
        let (_temp, docs, _service) = setup();
        let roots = BTreeSet::from([docs.clone()]);
        for path in [
            "app/node_modules/a/index.js",
            "app/.git/index",
            "app/target/x.o",
        ] {
            assert!(!concerns(&roots, &docs.join(path)), "{path}");
        }
        assert!(!concerns(&roots, Path::new("/outro/lugar.txt")));
        assert!(concerns(&roots, &docs.join("app/src/main.rs")));
        assert!(concerns(&roots, &docs));
        assert!(arrived(&EventKind::Create(CreateKind::Any)));
        assert!(arrived(&EventKind::Modify(ModifyKind::Name(
            RenameMode::To
        ))));
        assert!(!arrived(&EventKind::Modify(ModifyKind::Any)));
        assert!(!arrived(&EventKind::Modify(ModifyKind::Data(
            DataChange::Any
        ))));
    }

    #[test]
    fn a_folder_that_arrives_whole_is_read_without_rescanning_the_root() {
        let (_temp, docs, service) = setup();
        fs::write(docs.join("antigo.txt"), b"a").unwrap();
        service
            .authorize_index(IndexKind::Files, Some(&docs), true, CONSENT)
            .unwrap();
        let job = claim(&service).unwrap().unwrap();
        scan_files(&service, &job).unwrap();
        let ready = || service.index_sources().unwrap().remove(0);
        let folder = docs.join("Viagem");
        fs::create_dir_all(folder.join("fotos/node_modules")).unwrap();
        fs::write(folder.join("roteiro.pdf"), b"a").unwrap();
        fs::write(folder.join("fotos/praia.jpg"), b"a").unwrap();
        fs::write(folder.join("fotos/node_modules/x.js"), b"a").unwrap();
        let changes = incremental(&service, &ready(), &[folder.clone()], false).unwrap();
        assert_eq!(changes.added.len(), 2);
        assert_eq!((ready().state.as_str(), ready().scanned), ("ready", 3));

        // Grande demais para ler no meio do caminho: a raiz volta para a fila.
        let many = docs.join("Muitos");
        fs::create_dir(&many).unwrap();
        for number in 0..=ARRIVED {
            fs::write(many.join(format!("{number}.txt")), b"a").unwrap();
        }
        incremental(&service, &ready(), &[many], false).unwrap();
        assert_eq!(ready().state, "queued");
    }

    #[test]
    fn indexed_files_page_through_a_synthetic_collection() {
        index_paging_fixture(2000);
    }

    #[test]
    fn index_search_remains_paginated_at_ten_thousand_files() {
        index_paging_fixture(10_000);
    }

    /// A maior coleção prometida, em duas pastas. Demora: rode com
    /// `cargo test --release --lib cem_mil -- --ignored --nocapture`.
    #[test]
    #[ignore = "cria 100 mil arquivos"]
    fn cem_mil_arquivos_dentro_das_metas() {
        let (temp, docs, service) = setup();
        for (folder, count) in [("A", 50_000), ("B", 50_000)] {
            let root = docs.join(folder);
            for group in 0..count / 500 {
                let inner = root.join(format!("grupo-{group}"));
                fs::create_dir_all(&inner).unwrap();
                for number in 0..500 {
                    let name = format!("{folder}-{group}-relatorio-{number}.pdf");
                    fs::write(inner.join(name), b"a").unwrap();
                }
            }
            service
                .authorize_index(IndexKind::Files, Some(&root), true, CONSENT)
                .unwrap();
        }
        let timed = |label: &str, work: &mut dyn FnMut()| {
            let start = Instant::now();
            work();
            println!("{label}: {:?}", start.elapsed());
            start.elapsed()
        };
        timed("primeira leitura", &mut || {
            while let Some(job) = claim(&service).unwrap() {
                scan_files(&service, &job).unwrap();
            }
        });
        assert_eq!(
            service
                .index_sources()
                .unwrap()
                .iter()
                .map(|s| s.scanned)
                .sum::<i64>(),
            100_000
        );
        let search = |term: &str| {
            let query = IndexQuery {
                term: term.into(),
                ..Default::default()
            };
            service.index_search(query).unwrap().entities.len()
        };
        let mut worst = Duration::ZERO;
        for term in ["", "relatorio", "b-99-relatorio-499", "nada disso existe"] {
            worst = worst.max(timed(&format!("busca \"{term}\""), &mut || {
                search(term);
            }));
        }
        let source = service.index_sources().unwrap().remove(0);
        let changed = docs.join("A/grupo-1/A-1-relatorio-1.pdf");
        fs::write(&changed, b"novo").unwrap();
        let one = timed("um arquivo alterado", &mut || {
            incremental(&service, &source, &[changed.clone()], false).unwrap();
        });
        let size: u64 = fs::read_dir(temp.path().join("storage"))
            .unwrap()
            .map(|entry| entry.unwrap().metadata().unwrap().len())
            .sum();
        println!("banco: {} MiB", size >> 20);
        if !cfg!(debug_assertions) {
            assert!(worst < Duration::from_millis(500), "busca lenta: {worst:?}");
            assert!(
                one < Duration::from_millis(250),
                "atualização lenta: {one:?}"
            );
        }
    }

    fn index_paging_fixture(count: usize) {
        let (_temp, docs, service) = setup();
        for number in 0..count {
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
            "Personal Index, {count} arquivos sintéticos: scan {scan_duration:?}, pesquisa {:?}",
            start.elapsed()
        );
        assert_eq!(service.index_sources().unwrap()[0].scanned, count as i64);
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

    #[test]
    fn restart_reconciles_nested_edits_and_preserves_authorizations_and_entity_ids() {
        let (temp, docs, service) = setup();
        let first = docs.join("documento-antes.pdf");
        let later = docs.join("documento-depois.pdf");
        fs::write(&first, b"fixture").unwrap();
        let source = service
            .authorize_index(IndexKind::Files, Some(&docs), true, CONSENT)
            .unwrap();
        scan_files(&service, &claim(&service).unwrap().unwrap()).unwrap();
        let entity = service
            .index_search(IndexQuery::default())
            .unwrap()
            .entities
            .remove(0);
        let installation = service.identity().unwrap().id;
        drop(service);
        fs::create_dir(docs.join("Subpasta")).unwrap();
        fs::rename(&first, &later).unwrap();
        fs::write(docs.join("Subpasta/adicionado.xlsx"), b"fixture").unwrap();
        let reopened = MemoryService::new().with_home(Some(docs.parent().unwrap().to_owned()));
        reopened
            .initialize(Ok(temp.path().join("storage")))
            .unwrap();
        reopened
            .with_connection(|connection| {
                recover_jobs(connection, db::utc_now_ms()? - OFFLINE_RECONCILE_DELAY_MS)
            })
            .unwrap();
        assert_eq!(reopened.index_sources().unwrap()[0].id, source.id);
        scan_files(&reopened, &claim(&reopened).unwrap().unwrap()).unwrap();
        assert_eq!(reopened.identity().unwrap().id, installation);
        assert_eq!(
            reopened.index_detail(&entity.id).unwrap().entity.name,
            "documento-depois.pdf"
        );
        let page = reopened
            .index_search(IndexQuery {
                term: "planilha xlsx".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.entities.len(), 1);
        assert_eq!(page.entities[0].name, "adicionado.xlsx");
        assert!(reopened
            .index_search(IndexQuery {
                limit: Some(1_000),
                ..Default::default()
            })
            .is_err());
        assert!(reopened.index_detail("../fora").is_err());
    }
}
