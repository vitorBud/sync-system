use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

use ring::digest::{Context, SHA256};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use uuid::Uuid;

use super::{protocol, transport::Channel};
use crate::core::events::TransferResult;

mod destination;
mod landing;
pub(super) use destination::Incoming;
pub(super) use landing::Landing;

pub(super) const LIMIT: u64 = 512 * 1024 * 1024;
pub(super) const WAIT: Duration = Duration::from_secs(75);
pub(super) const CHUNK: usize = 64 * 1024;
const MAX_COMPONENT: usize = 255;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransferView {
    pub(super) id: String,
    pub(super) peer_name: String,
    pub(super) name: String,
    pub(super) incoming: bool,
    pub(super) bytes: u64,
    pub(super) size: u64,
    pub(super) state: String,
    pub(super) bytes_per_second: u64,
    pub(super) at_utc_ms: i64,
    pub(super) saved: bool,
    pub(super) items: u32,
    pub(super) items_done: u32,
    pub(super) skipped: u32,
    /// Uma queda não perde o que já chegou.
    pub(super) resumable: bool,
    pub(super) can_retry: bool,
}

impl TransferView {
    pub(super) fn new(
        id: String,
        peer_name: String,
        name: String,
        size: u64,
        incoming: bool,
        now: i64,
    ) -> Self {
        Self {
            id,
            peer_name,
            name,
            incoming,
            bytes: 0,
            size,
            state: if incoming {
                "awaitingDestination"
            } else {
                "waitingForAcceptance"
            }
            .into(),
            bytes_per_second: 0,
            at_utc_ms: now,
            saved: false,
            items: 1,
            items_done: 0,
            skipped: 0,
            resumable: false,
            can_retry: false,
        }
    }
}

struct Job {
    view: TransferView,
    fingerprint: String,
    /// Cancelada por uma pessoa neste computador, e não por uma queda ou parada do serviço.
    by_user: bool,
    decision: Option<mpsc::SyncSender<Option<PathBuf>>>,
    cancelled: Arc<AtomicBool>,
    socket: Option<TcpStream>,
    /// Início e quanto já havia chegado antes, para a velocidade não contar a retomada.
    started: Option<(Instant, u64)>,
    notified: Instant,
}

#[derive(Default)]
pub(super) struct Book(Mutex<BTreeMap<String, Job>>);

impl Book {
    pub(super) fn streaming(&self, fingerprint: &str) -> bool {
        self.0.lock().is_ok_and(|jobs| {
            jobs.values()
                .any(|job| job.fingerprint == fingerprint && job.view.state == "streaming")
        })
    }

    pub(super) fn start(
        &self,
        fingerprint: &str,
        peer_name: &str,
        name: String,
        size: u64,
        incoming: bool,
        now: i64,
    ) -> io::Result<String> {
        if !valid_name(&name) || size > LIMIT {
            return Err(invalid());
        }
        let id = Uuid::new_v4().to_string();
        self.open(
            fingerprint,
            TransferView::new(id.clone(), peer_name.into(), name, size, incoming, now),
        )?;
        Ok(id)
    }

    pub(super) fn open(&self, fingerprint: &str, view: TransferView) -> io::Result<()> {
        let mut jobs = self.0.lock().map_err(|_| invalid())?;
        if jobs.len() >= 4
            || jobs.contains_key(&view.id)
            || view.state == "awaitingDestination"
                && jobs
                    .values()
                    .filter(|job| job.view.state == "awaitingDestination")
                    .count()
                    >= 2
        {
            return Err(io::Error::other("transfer limit"));
        }
        jobs.insert(
            view.id.clone(),
            Job {
                view,
                fingerprint: fingerprint.into(),
                by_user: false,
                decision: None,
                cancelled: Arc::new(AtomicBool::new(false)),
                socket: None,
                started: None,
                notified: Instant::now(),
            },
        );
        Ok(())
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.0.lock().is_ok_and(|jobs| jobs.contains_key(id))
    }

    /// Envios em andamento neste momento, para um par ou para todos.
    pub(super) fn sending(&self, fingerprint: Option<&str>) -> usize {
        self.0.lock().map_or(0, |jobs| {
            jobs.values()
                .filter(|job| {
                    !job.view.incoming && fingerprint.is_none_or(|key| key == job.fingerprint)
                })
                .count()
        })
    }

    pub(super) fn update(&self, id: &str, change: impl FnOnce(&mut TransferView)) {
        if let Ok(mut jobs) = self.0.lock() {
            if let Some(job) = jobs.get_mut(id) {
                change(&mut job.view);
            }
        }
    }

    /// Fecha a conexão sem cancelar: a entrega continua de onde parou.
    pub(super) fn disconnect(&self, id: &str) {
        if let Ok(jobs) = self.0.lock() {
            if let Some(socket) = jobs.get(id).and_then(|job| job.socket.as_ref()) {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }

    /// Retira o trabalho e diz se foi uma pessoa que o cancelou.
    pub(super) fn close(&self, id: &str) -> Option<(TransferView, bool)> {
        let job = self.0.lock().ok()?.remove(id)?;
        Some((job.view, job.by_user))
    }

    pub(super) fn attach(&self, id: &str, channel: &Channel) -> io::Result<Arc<AtomicBool>> {
        let mut jobs = self.0.lock().map_err(|_| invalid())?;
        let job = jobs.get_mut(id).ok_or_else(invalid)?;
        if job.cancelled.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        job.socket = Some(channel.shutdown_handle()?);
        Ok(job.cancelled.clone())
    }

    pub(super) fn receiver(&self, id: &str) -> io::Result<mpsc::Receiver<Option<PathBuf>>> {
        let mut jobs = self.0.lock().map_err(|_| invalid())?;
        let job = jobs.get_mut(id).ok_or_else(invalid)?;
        let (send, receive) = mpsc::sync_channel(1);
        job.decision = Some(send);
        Ok(receive)
    }

    pub(super) fn decide(&self, id: &str, path: Option<PathBuf>) -> io::Result<()> {
        let mut jobs = self.0.lock().map_err(|_| invalid())?;
        let job = jobs.get_mut(id).ok_or_else(invalid)?;
        let send = job.decision.take().ok_or_else(invalid)?;
        send.try_send(path).map_err(io::Error::other)
    }

    pub(super) fn accept_progress(&self, id: &str) {
        if let Ok(mut jobs) = self.0.lock() {
            if let Some(job) = jobs.get_mut(id) {
                job.view.state = "streaming".into();
                job.started = Some((Instant::now(), job.view.bytes));
            }
        }
    }

    pub(super) fn progress(&self, id: &str, bytes: u64) -> bool {
        let Ok(mut jobs) = self.0.lock() else {
            return false;
        };
        let Some(job) = jobs.get_mut(id) else {
            return false;
        };
        job.view.bytes = bytes;
        if let Some((started, before)) = job.started {
            job.view.bytes_per_second = (bytes.saturating_sub(before) as f64
                / started.elapsed().as_secs_f64().max(0.05))
                as u64;
        }
        if job.notified.elapsed() < Duration::from_millis(250) {
            return false;
        }
        job.notified = Instant::now();
        true
    }

    pub(super) fn cancel(&self, id: Option<&str>, peer: Option<&str>) {
        if let Ok(mut jobs) = self.0.lock() {
            for job in jobs.values_mut().filter(|job| {
                id.is_none_or(|id| job.view.id == id)
                    && peer.is_none_or(|peer| job.fingerprint == peer)
            }) {
                job.by_user |= id.is_some();
                job.cancelled.store(true, Ordering::Release);
                if let Some(decision) = job.decision.take() {
                    let _ = decision.try_send(None);
                }
                if let Some(socket) = &job.socket {
                    let _ = socket.shutdown(Shutdown::Both);
                }
            }
        }
    }

    pub(super) fn views(&self) -> Vec<TransferView> {
        self.0
            .lock()
            .map(|jobs| jobs.values().map(|job| job.view.clone()).collect())
            .unwrap_or_default()
    }

    pub(super) fn finish(
        &self,
        db: &Connection,
        id: &str,
        result: io::Result<Option<PathBuf>>,
        now: i64,
    ) -> rusqlite::Result<Option<(bool, TransferResult)>> {
        let Ok(mut jobs) = self.0.lock() else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        let Some(job) = jobs.remove(id) else {
            return Ok(None);
        };
        let status = match &result {
            Ok(_) => "complete",
            Err(_) if job.cancelled.load(Ordering::Acquire) => "cancelled",
            Err(error) => match error.kind() {
                io::ErrorKind::PermissionDenied => "declined",
                io::ErrorKind::StorageFull => "insufficientSpace",
                io::ErrorKind::InvalidData => "invalidFile",
                io::ErrorKind::TimedOut => "expired",
                _ => "interrupted",
            },
        };
        let saved = result
            .ok()
            .flatten()
            .and_then(|path| path.to_str().map(str::to_owned));
        record(
            db,
            &Finished {
                id,
                fingerprint: &job.fingerprint,
                view: &job.view,
                result: status,
                saved_path: saved.as_deref(),
                offer: None,
                sources: None,
            },
            now,
        )?;
        Ok(Some((job.view.incoming, outcome(status))))
    }
}

pub(super) fn outcome(status: &str) -> TransferResult {
    match status {
        "complete" | "partial" => TransferResult::Completed,
        "cancelled" => TransferResult::Cancelled,
        "declined" => TransferResult::Declined,
        _ => TransferResult::Failed,
    }
}

pub(super) struct Finished<'a> {
    pub(super) id: &'a str,
    pub(super) fingerprint: &'a str,
    pub(super) view: &'a TransferView,
    pub(super) result: &'a str,
    pub(super) saved_path: Option<&'a str>,
    pub(super) offer: Option<&'a str>,
    pub(super) sources: Option<&'a str>,
}

pub(super) fn record(db: &Connection, item: &Finished<'_>, now: i64) -> rusqlite::Result<()> {
    let view = item.view;
    db.execute(
        "INSERT INTO connect_transfers(id,fingerprint,peer_name,name,incoming,bytes,size,result,at_utc_ms,saved_path,items,skipped,offer,sources)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
        params![item.id, item.fingerprint, view.peer_name, view.name, view.incoming, view.bytes, view.size,
            item.result, now, item.saved_path, view.items, view.skipped, item.offer, item.sources],
    )?;
    db.execute(
        "DELETE FROM connect_transfers WHERE id IN
        (SELECT id FROM connect_transfers ORDER BY at_utc_ms DESC,id LIMIT -1 OFFSET 60)",
        [],
    )?;
    Ok(())
}

pub(super) fn history(db: &Connection) -> rusqlite::Result<Vec<TransferView>> {
    let mut stmt = db.prepare_cached(
        "SELECT t.id,t.peer_name,t.name,t.incoming,t.bytes,t.size,t.result,t.at_utc_ms,t.saved_path IS NOT NULL,
            t.items,t.skipped,t.incoming=0 AND t.sources IS NOT NULL AND t.result<>'complete'
                AND EXISTS(SELECT 1 FROM connect_peers p WHERE p.fingerprint=t.fingerprint)
        FROM connect_transfers t ORDER BY t.at_utc_ms DESC,t.id LIMIT 20",
    )?;
    let rows = stmt.query_map([], |r| {
        let (bytes, size): (u64, u64) = (r.get(4)?, r.get(5)?);
        let mut view =
            TransferView::new(r.get(0)?, r.get(1)?, r.get(2)?, size, r.get(3)?, r.get(7)?);
        view.bytes = bytes;
        view.state = r.get(6)?;
        view.saved = r.get(8)?;
        view.items = r.get(9)?;
        view.items_done = view.items;
        view.skipped = r.get(10)?;
        view.can_retry = r.get(11)?;
        Ok(view)
    })?;
    rows.collect()
}

pub(super) fn received_path(db: &Connection, id: &str) -> rusqlite::Result<Option<PathBuf>> {
    db.query_row("SELECT saved_path FROM connect_transfers WHERE id=?1 AND incoming=1 AND saved_path IS NOT NULL",
        [id], |row| row.get::<_,String>(0).map(PathBuf::from)).optional()
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid transfer")
}

pub(super) fn valid_name(name: &str) -> bool {
    protocol::valid_name(name) && valid_component(name)
}

/// Um nome de arquivo ou pasta que vale nos dois sistemas e não muda de lugar.
pub(super) fn valid_component(name: &str) -> bool {
    if name.is_empty()
        || name.len() > MAX_COMPONENT
        || !protocol::printable(name)
        || name != name.trim()
        || name.ends_with('.')
        || name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].into_iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|number| {
            number.chars().count() == 1
                && number
                    .chars()
                    .all(|c| matches!(c, '0'..='9' | '¹' | '²' | '³'))
        })
    })
}

pub(super) fn redirected(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

pub(super) fn scoped(path: &Path, directory: bool) -> io::Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let drive = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
                _ => return Err(invalid()),
            },
            _ => return Err(invalid()),
        };
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        if !matches!(
            unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) },
            2 | 3
        ) {
            return Err(invalid());
        }
    }
    for (depth, component) in path
        .ancestors()
        .filter(|item| item.is_absolute())
        .enumerate()
    {
        let meta = fs::symlink_metadata(component)?;
        if redirected(&meta)
            || (depth > 0 || directory) && !meta.is_dir()
            || depth == 0 && !directory && !meta.is_file()
        {
            return Err(invalid());
        }
    }
    path.canonicalize()
}

pub(super) fn open_source(path: &Path) -> io::Result<(File, String, u64)> {
    let (file, name, metadata) = open_local(path, LIMIT)?;
    if !valid_name(&name) {
        return Err(invalid());
    }
    Ok((file, name, metadata.len()))
}

/// Abre um arquivo comum deste computador, sem seguir links, e confirma o que foi aberto.
pub(super) fn open_local(path: &Path, limit: u64) -> io::Result<(File, String, Metadata)> {
    let path = scoped(path, false)?;
    let name = path
        .file_name()
        .and_then(|text| text.to_str())
        .filter(|text| valid_component(text))
        .ok_or_else(invalid)?
        .to_owned();
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Open the reparse point itself and block writes/deletes while sending.
        options.custom_flags(0x00200000).share_mode(1);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(&path)?;
    let metadata = file.metadata()?;
    if redirected(&metadata) || !metadata.is_file() || metadata.len() > limit {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
        let mut buffer = [0u16; 4096];
        let size = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle().cast(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                0,
            )
        } as usize;
        if size == 0 || size >= buffer.len() {
            return Err(invalid());
        }
        let opened = String::from_utf16(&buffer[..size]).map_err(io::Error::other)?;
        if !opened.eq_ignore_ascii_case(path.to_str().ok_or_else(invalid)?) {
            return Err(invalid());
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let final_meta = fs::symlink_metadata(scoped(&path, false)?)?;
        if metadata.ino() != final_meta.ino() || metadata.dev() != final_meta.dev() {
            return Err(invalid());
        }
    }
    Ok((file, name, metadata))
}

pub(super) fn destination(path: &Path, size: u64) -> io::Result<PathBuf> {
    let path = scoped(path, true)?;
    if free(&path)? < size {
        return Err(io::ErrorKind::StorageFull.into());
    }
    Ok(path)
}

#[cfg(windows)]
fn free(path: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let mut available = 0;
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } != 0
    {
        Ok(available)
    } else {
        Err(io::Error::last_os_error())
    }
}
#[cfg(target_os = "macos")]
fn free(path: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::statvfs(path.as_ptr(), info.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let info = unsafe { info.assume_init() };
    Ok((info.f_bavail as u64).saturating_mul(info.f_frsize as u64))
}
#[cfg(not(any(windows, target_os = "macos")))]
fn free(_: &Path) -> io::Result<u64> {
    Err(io::ErrorKind::Unsupported.into())
}

pub(super) fn stream_out(
    channel: &mut Channel,
    mut file: File,
    size: u64,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> io::Result<()> {
    let mut hash = Context::new(&SHA256);
    let mut completed = 0;
    let mut buffer = vec![0; CHUNK];
    while completed < size {
        if cancelled.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let len = (size - completed).min(CHUNK as u64) as usize;
        file.read_exact(&mut buffer[..len])?;
        hash.update(&buffer[..len]);
        channel.send_bytes(&buffer[..len])?;
        completed += len as u64;
        progress(completed);
    }
    if file.read(&mut [0])? > 0 {
        return Err(invalid());
    }
    channel.send_bytes(hash.finish().as_ref())
}

pub(super) fn stream_in(
    channel: &mut Channel,
    file: &mut File,
    size: u64,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> io::Result<()> {
    let mut hash = Context::new(&SHA256);
    let mut completed = 0;
    while completed < size {
        if cancelled.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let remaining = (size - completed).min(CHUNK as u64) as usize;
        let data = channel.receive_bytes(None, remaining)?;
        completed += data.len() as u64;
        file.write_all(&data)?;
        hash.update(&data);
        progress(completed);
    }
    let claimed = channel.receive_bytes(None, 32)?;
    if hash.finish().as_ref() != claimed || cancelled.load(Ordering::Acquire) {
        return Err(invalid());
    }
    file.sync_all()
}

pub(super) fn collision_names(name: &str) -> io::Result<impl Iterator<Item = String> + '_> {
    if !valid_component(name) {
        return Err(invalid());
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .ok_or_else(invalid)?;
    let ext = Path::new(name).extension().and_then(|value| value.to_str());
    Ok((0..100).map(move |duplicate| {
        if duplicate == 0 {
            name.to_owned()
        } else if let Some(ext) = ext {
            format!("{stem} ({duplicate}).{ext}")
        } else {
            format!("{stem} ({duplicate})")
        }
    }))
}

pub(super) fn reveal_directory(path: &Path) -> io::Result<PathBuf> {
    let received = scoped(path, fs::symlink_metadata(path)?.is_dir())?;
    received.parent().map(Path::to_owned).ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_accepts_only_flat_safe_names() {
        for invalid_name in [
            "",
            "..",
            "../edital.pdf",
            "../",
            "pasta\\arquivo",
            "C:arquivo",
            "file:stream",
            "AUX.txt",
            "COM¹.bin",
            "trailing.",
            " trailing",
            "invis\u{202e}exe",
        ] {
            assert!(!valid_name(invalid_name), "{invalid_name:?}");
        }
        assert!(valid_name("Relatório 1.txt"));
        assert_eq!(
            open_source(Path::new("../file.txt")).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn destination_rejects_insufficient_free_space() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().canonicalize().unwrap();
        assert_eq!(
            destination(&path, u64::MAX).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
    }
}
