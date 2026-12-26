use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::{self, Metadata},
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use super::volume;
use crate::memory::models::{CollectorKind, MemoryError, MemoryResult, WatchedFolder};

const MAX_PENDING: usize = 256;
const DEBOUNCE_MS: i64 = 700;
const DOWNLOAD_WAIT_MS: i64 = 1_500;
const DOWNLOAD_TIMEOUT_MS: i64 = 120_000;
const DOWNLOAD_DUPLICATE_MS: i64 = 15_000;

pub(crate) fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.trim_start_matches(r"\\?\")
            .replace('\\', "/")
            .to_lowercase()
    } else if cfg!(target_os = "macos") {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

pub(crate) fn under(path: &str, root: &str) -> bool {
    path == root
        || path
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn temporary(name: &str) -> bool {
    [
        ".crdownload",
        ".part",
        ".download",
        ".partial",
        ".tmp",
        ".temp",
        ".swp",
        ".swx",
    ]
    .iter()
    .any(|extension| name.ends_with(extension))
        || name.ends_with('~')
        || name.starts_with("~$")
}

fn private_component(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || temporary(&lower)
        || matches!(
            lower.as_str(),
            "node_modules"
                | "target"
                | "dist"
                | "build"
                | "venv"
                | "__pycache__"
                | "cache"
                | "caches"
                | "library"
                | "appdata"
                | "credentials"
                | "secrets"
                | "keychains"
                | "desktop.ini"
                | "thumbs.db"
                | "memory.sqlite3"
        )
        || lower.starts_with("credentials.")
        || lower.starts_with("secrets.")
        || lower.starts_with("id_rsa")
        || lower.starts_with("id_ed25519")
        || [
            ".key",
            ".pem",
            ".p12",
            ".pfx",
            ".ppk",
            ".kdbx",
            ".env",
            ".p8",
            ".jks",
            ".keystore",
            ".log",
        ]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn text_ok(text: &str, limit: usize) -> bool {
    !text.is_empty()
        && text.len() <= limit
        && !text.chars().any(|c| c.is_control() || c == '\u{202e}')
}

pub(crate) fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

pub(crate) fn disk_matches(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev()
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        true
    }
}

fn folder_error(error: std::io::Error) -> MemoryError {
    if error.kind() == ErrorKind::PermissionDenied {
        MemoryError::FolderPermissionRequired
    } else {
        MemoryError::FolderUnavailable
    }
}

// Inspect only metadata from the authorized root to the leaf, never file contents.
// A missing final leaf is meaningful only when all of its parent components still pass.
pub(crate) fn inspect(root: &Path, relative: &Path) -> MemoryResult<Option<Metadata>> {
    let root_metadata = fs::symlink_metadata(root).map_err(folder_error)?;
    if !root_metadata.is_dir() || is_link(&root_metadata) {
        return Err(MemoryError::InvalidFolder);
    }
    let mut path = root.to_path_buf();
    let mut parts = relative.components().peekable();
    while let Some(Component::Normal(part)) = parts.next() {
        path.push(part);
        let leaf = parts.peek().is_none();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if leaf && error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(folder_error(error)),
        };
        if is_link(&metadata)
            || !disk_matches(&root_metadata, &metadata)
            || (!leaf && !metadata.is_dir())
        {
            return Err(MemoryError::InvalidFolder);
        }
        if leaf {
            return Ok(Some(metadata));
        }
    }
    Err(MemoryError::InvalidFolder)
}

pub(crate) fn validate_folder(selected: &Path, home: &Path) -> MemoryResult<PathBuf> {
    if !selected.is_absolute()
        || selected
            .components()
            .any(|part| part == Component::ParentDir)
    {
        return Err(MemoryError::InvalidFolder);
    }
    let canonical_home = home.canonicalize().map_err(folder_error)?;
    #[cfg(windows)]
    {
        use std::path::Prefix;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let drive = match canonical_home.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
                _ => return Err(MemoryError::InvalidFolder),
            },
            _ => return Err(MemoryError::InvalidFolder),
        };
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        // DRIVE_FIXED. A mapped or removable drive is outside the local-folder scope.
        if unsafe { GetDriveTypeW(root.as_ptr()) } != 3 {
            return Err(MemoryError::InvalidFolder);
        }
    }
    let relative = relative_under(selected, home)
        .or_else(|| relative_under(selected, &canonical_home))
        .ok_or(MemoryError::InvalidFolder)?;
    if !relative_ok(&relative, false) {
        return Err(MemoryError::InvalidFolder);
    }
    let metadata = inspect(&canonical_home, &relative)?.ok_or(MemoryError::FolderUnavailable)?;
    if !metadata.is_dir() || !text_ok(selected.to_str().unwrap_or_default(), 3_500) {
        return Err(MemoryError::InvalidFolder);
    }
    Ok(canonical_home.join(relative))
}

/// Uma pasta escolhida agora, com o disco dela quando não é o do sistema.
pub(crate) struct Selected {
    pub(crate) path: PathBuf,
    pub(crate) volume: Option<String>,
}

/// Aceita pastas do usuário e, com autorização explícita, pastas de outro disco fixo.
/// A recusa diz o motivo.
pub(crate) fn select_folder(
    selected: &Path,
    home: &Path,
    other_disk: bool,
) -> MemoryResult<Selected> {
    if within_home(selected, home).is_some() {
        return match validate_folder(selected, home) {
            Ok(path) => Ok(Selected { path, volume: None }),
            Err(MemoryError::InvalidFolder) => Err(refusal(selected, home)),
            Err(error) => Err(error),
        };
    }
    let (path, volume) = external_folder(selected, home)?;
    if !other_disk {
        return Err(MemoryError::FolderOtherDisk);
    }
    Ok(Selected {
        path,
        volume: Some(volume),
    })
}

fn within_home(selected: &Path, home: &Path) -> Option<PathBuf> {
    relative_under(selected, home).or_else(|| relative_under(selected, &home.canonicalize().ok()?))
}

fn external_folder(selected: &Path, home: &Path) -> MemoryResult<(PathBuf, String)> {
    if !selected.is_absolute()
        || selected
            .components()
            .any(|part| part == Component::ParentDir)
        || !text_ok(selected.to_str().unwrap_or_default(), 3_500)
    {
        return Err(MemoryError::InvalidFolder);
    }
    let path = selected.canonicalize().map_err(folder_error)?;
    if path_key(&path) != path_key(selected) {
        return Err(MemoryError::FolderLinked);
    }
    let disk = volume::fixed(&path, home)?;
    let relative = relative_under(&path, &disk.root).ok_or(MemoryError::InvalidFolder)?;
    if relative.as_os_str().is_empty() {
        return Err(MemoryError::FolderRoot);
    }
    if !relative_ok(&relative, false) || system_folder(&relative) {
        return Err(MemoryError::FolderProtected);
    }
    match inspect(&disk.root, &relative) {
        Ok(Some(metadata)) if metadata.is_dir() => Ok((path, disk.id)),
        Ok(_) => Err(MemoryError::FolderUnavailable),
        Err(MemoryError::InvalidFolder) => Err(MemoryError::FolderLinked),
        Err(error) => Err(error),
    }
}

/// Outro disco pode ter um sistema instalado ou perfis de outras pessoas.
pub(crate) fn system_folder(relative: &Path) -> bool {
    let parts = relative
        .iter()
        .map(|part| part.to_string_lossy().to_lowercase())
        .collect::<Vec<_>>();
    match parts[0].as_str() {
        "windows"
        | "windows.old"
        | "program files"
        | "program files (x86)"
        | "programdata"
        | "perflogs"
        | "recovery"
        | "$recycle.bin"
        | "system volume information"
        | "system"
        | "applications"
        | "private" => true,
        "users" => parts.len() < 3,
        _ => false,
    }
}

/// Explica por que uma pasta dentro da pasta do usuário foi recusada.
fn refusal(selected: &Path, home: &Path) -> MemoryError {
    let Some(relative) = within_home(selected, home) else {
        return MemoryError::FolderOutsideHome;
    };
    if relative.as_os_str().is_empty() {
        return MemoryError::FolderRoot;
    }
    if !relative_ok(&relative, false) {
        return MemoryError::FolderProtected;
    }
    match inspect(home, &relative) {
        Err(MemoryError::InvalidFolder) => MemoryError::FolderLinked,
        _ => MemoryError::InvalidFolder,
    }
}

/// Por que uma subpasta de uma pasta autorizada fica fora do índice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Skip {
    Excluded,
    Hidden,
    Generated,
    /// Credenciais, chaves e perfis. O nome da pasta nunca é guardado.
    Protected,
    Linked,
    Permission,
    Depth,
    Limit,
}

impl Skip {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Excluded => "excluded",
            Self::Hidden => "hidden",
            Self::Generated => "generated",
            Self::Protected => "protected",
            Self::Linked => "linked",
            Self::Permission => "permission",
            Self::Depth => "depth",
            Self::Limit => "limit",
        }
    }

    /// Classifica uma subpasta recusada por `index_metadata`.
    pub(crate) fn of(name: &str) -> Self {
        let lower = name.to_lowercase();
        if sensitive_name(&lower)
            || matches!(lower.as_str(), "credentials" | "secrets" | "keychains")
            || lower.starts_with("credentials.")
            || lower.starts_with("secrets.")
        {
            Self::Protected
        } else if lower.starts_with('.') {
            Self::Hidden
        } else if private_component(&lower) {
            Self::Generated
        } else {
            Self::Linked
        }
    }
}

pub(crate) fn sensitive_name(name: &str) -> bool {
    matches!(
        name,
        "login data"
            | "cookies"
            | "history"
            | "profiles"
            | "browser profiles"
            | "authentication"
            | "auth"
            | "keyring"
            | "credential manager"
            | "user data"
            | "tokens"
            | "oauth"
            | "vault"
            | "1password"
            | "bitwarden"
    ) || name.starts_with("password")
        || name.starts_with("credential")
        || name.ends_with(".kdb")
}

fn relative_ok(path: &Path, allow_temporary_leaf: bool) -> bool {
    if !path.to_str().is_some_and(|text| text_ok(text, 3_500)) {
        return false;
    }
    let mut components = path.components().peekable();
    while let Some(part) = components.next() {
        let Component::Normal(name) = part else {
            return false;
        };
        let Some(name) = name.to_str() else {
            return false;
        };
        let can_be_temp =
            allow_temporary_leaf && components.peek().is_none() && temporary(&name.to_lowercase());
        if !text_ok(name, 255) || (private_component(name) && !can_be_temp) {
            return false;
        }
    }
    true
}

/// O índice aceita este caminho só pelo nome? Pastas geradas, ocultas e sensíveis ficam de fora.
pub(crate) fn indexable(relative: &Path) -> bool {
    relative_ok(relative, false)
        && !relative
            .components()
            .any(|part| sensitive_name(&part.as_os_str().to_string_lossy().to_ascii_lowercase()))
}

pub(crate) fn index_metadata(root: &Path, relative: &Path) -> MemoryResult<Option<Metadata>> {
    if !indexable(relative) {
        return Err(MemoryError::InvalidFolder);
    }
    let before = inspect(root, relative)?;
    let Some(metadata) = before else {
        return Ok(None);
    };
    let path = root.join(relative);
    let canonical = path.canonicalize().map_err(folder_error)?;
    // Check every component again after canonicalization. Never enter a redirected directory.
    if !under(&path_key(&canonical), &path_key(root)) || path_key(&canonical) != path_key(&path) {
        return Err(MemoryError::InvalidFolder);
    }
    let after = inspect(root, relative)?.ok_or(MemoryError::FolderUnavailable)?;
    if after.is_dir() != metadata.is_dir() || after.is_file() != metadata.is_file() {
        return Err(MemoryError::FolderUnavailable);
    }
    Ok(Some(after))
}

#[derive(Clone, Default)]
pub(crate) struct Policy {
    pub(crate) home: Option<PathBuf>,
    pub(crate) folders: Vec<WatchedFolder>,
    pub(crate) excluded: Vec<String>,
    pub(crate) allowed: [bool; 3],
    /// Pastas autorizadas em outros discos, com a identidade do disco.
    pub(crate) volumes: Vec<(String, String)>,
}

pub(crate) struct Location<'a> {
    pub(crate) folder: &'a WatchedFolder,
    pub(crate) absolute: PathBuf,
    pub(crate) relative: PathBuf,
    pub(crate) metadata: Option<Metadata>,
}

impl Policy {
    pub(crate) fn validate_root(&self, root: &Path) -> MemoryResult<()> {
        let home = self.home.as_deref().ok_or(MemoryError::FolderUnavailable)?;
        if self.excluded_path(root) {
            return Err(MemoryError::FolderExcluded);
        }
        if within_home(root, home).is_some() {
            return validate_folder(root, home).map(|_| ());
        }
        let key = path_key(root);
        let (_, authorized) = self
            .volumes
            .iter()
            .find(|(path, _)| *path == key)
            .ok_or(MemoryError::FolderOtherDisk)?;
        let (_, current) = external_folder(root, home)?;
        if current != *authorized {
            return Err(MemoryError::FolderUnavailable);
        }
        Ok(())
    }
    pub(crate) fn excluded_path(&self, path: &Path) -> bool {
        self.excluded
            .iter()
            .any(|item| under(&path_key(path), item.trim_end_matches('/')))
    }

    pub(crate) fn locate(&self, path: &Path, temporary_leaf: bool) -> Option<Location<'_>> {
        let root = self
            .folders
            .iter()
            .filter_map(|folder| {
                let root = Path::new(&folder.path);
                relative_under(path, root).map(|relative| (folder, relative))
            })
            .max_by_key(|(folder, _)| folder.path.len())?;
        let (folder, relative) = root;
        if !self.allowed[folder.kind.index()]
            || !relative_ok(&relative, temporary_leaf)
            || self.excluded_path(path)
        {
            return None;
        }
        let root = Path::new(&folder.path);
        self.validate_root(root).ok()?;
        let metadata = inspect(root, &relative).ok()?;
        if metadata
            .as_ref()
            .is_some_and(|metadata| !metadata.is_file())
        {
            return None;
        }
        Some(Location {
            folder,
            absolute: root.join(&relative),
            relative,
            metadata,
        })
    }
}

pub(crate) fn relative_under(path: &Path, root: &Path) -> Option<PathBuf> {
    if let Ok(relative) = path.strip_prefix(root) {
        return Some(relative.to_owned());
    }
    #[cfg(windows)]
    {
        // The Windows watcher may omit the verbatim prefix. Keep the actual component spelling.
        return Path::new(path.to_str()?.trim_start_matches(r"\\?\"))
            .strip_prefix(Path::new(root.to_str()?.trim_start_matches(r"\\?\")))
            .ok()
            .map(Path::to_owned);
    }
    #[cfg(not(windows))]
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Change {
    Created,
    Modified,
    Changed,
    Renamed,
    Moved,
    Removed,
    NewInDownloads,
}

impl Change {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Created => "file_created",
            Self::Modified => "file_modified",
            Self::Changed => "file_changed",
            Self::Renamed => "file_renamed",
            Self::Moved => "file_moved",
            Self::Removed => "file_removed",
            Self::NewInDownloads => "new_in_downloads",
        }
    }
}

pub(crate) enum Notice {
    Create,
    Modify,
    Unknown,
    Remove { known_file: bool },
    Rename,
}

pub(crate) struct Entry {
    pub(crate) path: PathBuf,
    pub(crate) folder_id: String,
    pub(crate) change: Change,
    pub(crate) at: i64,
    stable_download: Option<Fingerprint>,
}

impl Entry {
    pub(crate) fn valid_at_write(&self, location: &Location<'_>) -> bool {
        self.change != Change::NewInDownloads
            || self.stable_download.is_some_and(|stable| {
                location.metadata.as_ref().and_then(fingerprint) == Some(stable)
            })
    }
}

type Fingerprint = (u64, SystemTime);
fn fingerprint(metadata: &Metadata) -> Option<Fingerprint> {
    Some((metadata.len(), metadata.modified().ok()?))
}

struct Pending {
    entry: Entry,
    due: i64,
    fingerprint: Option<Fingerprint>,
}

#[derive(Default)]
pub(crate) struct Batch {
    pending: VecDeque<Pending>,
    known: HashSet<PathBuf>,
    recent_downloads: HashMap<PathBuf, (Fingerprint, i64)>,
    pub(crate) saturated: bool,
}

impl Batch {
    pub(crate) fn notice(&mut self, policy: &Policy, notice: Notice, paths: &[PathBuf], now: i64) {
        if matches!(notice, Notice::Rename) {
            let [old, new] = paths else { return };
            let _ = self.known.remove(old);
            if let Some(location) = policy
                .locate(new, false)
                .filter(|item| item.metadata.is_some())
            {
                let source = policy.locate(old, true);
                let temporary_source = old
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| temporary(&name.to_lowercase()));
                let change = if location.folder.kind == CollectorKind::Downloads
                    && temporary_source
                    && source
                        .as_ref()
                        .is_some_and(|item| item.folder.id == location.folder.id)
                {
                    Change::NewInDownloads
                } else if temporary_source || source.is_none() {
                    Change::Changed
                } else if old.parent() == new.parent() {
                    Change::Renamed
                } else {
                    Change::Moved
                };
                self.push(location, change, now);
            }
            return;
        }

        for path in paths.iter().take(16) {
            let Some(location) = policy.locate(path, false) else {
                continue;
            };
            let change = match notice {
                Notice::Remove { known_file }
                    if location.metadata.is_none() && (known_file || self.known.contains(path)) =>
                {
                    Change::Removed
                }
                Notice::Create if location.metadata.is_some() => {
                    if location.folder.kind == CollectorKind::Downloads {
                        Change::NewInDownloads
                    } else {
                        Change::Created
                    }
                }
                Notice::Modify if location.metadata.is_some() => Change::Modified,
                Notice::Unknown if location.metadata.is_some() => Change::Changed,
                _ => continue,
            };
            self.push(location, change, now);
        }
    }

    fn push(&mut self, location: Location<'_>, change: Change, now: i64) {
        let path = location.absolute;
        let fingerprint = location.metadata.as_ref().and_then(fingerprint);
        if change == Change::NewInDownloads
            && self
                .recent_downloads
                .get(&path)
                .is_some_and(|(previous, recorded)| {
                    Some(*previous) == fingerprint
                        && (0..DOWNLOAD_DUPLICATE_MS).contains(&(now - recorded))
                })
        {
            return;
        }
        if change == Change::Removed {
            self.known.remove(&path);
            self.recent_downloads.remove(&path);
            // An incomplete download that vanished before becoming stable was never a completed item.
            self.pending.retain(|item| {
                item.entry.path != path || item.entry.change != Change::NewInDownloads
            });
        } else {
            if self.known.len() >= 2_048 {
                self.known.clear();
            }
            self.known.insert(path.clone());
        }
        if let Some(previous) = self
            .pending
            .iter_mut()
            .rev()
            .find(|item| item.entry.path == path)
        {
            let followup = matches!(change, Change::Changed | Change::Modified);
            if previous.entry.change == change
                || (followup && previous.entry.change != Change::Removed)
                || (previous.entry.change == Change::Created && change == Change::Renamed)
            {
                if previous.entry.change == Change::Changed && change == Change::Modified {
                    previous.entry.change = Change::Modified;
                }
                let is_download = previous.entry.change == Change::NewInDownloads;
                previous.due = now
                    + if is_download {
                        DOWNLOAD_WAIT_MS
                    } else {
                        DEBOUNCE_MS
                    };
                previous.fingerprint = fingerprint;
                return;
            }
        }
        if self.pending.len() >= MAX_PENDING {
            self.saturated = true;
            return;
        }
        self.pending.push_back(Pending {
            entry: Entry {
                folder_id: location.folder.id.clone(),
                path,
                change,
                at: now,
                stable_download: None,
            },
            due: now
                + if change == Change::NewInDownloads {
                    DOWNLOAD_WAIT_MS
                } else {
                    DEBOUNCE_MS
                },
            fingerprint,
        });
    }

    pub(crate) fn ready(&mut self, policy: &Policy, now: i64) -> Vec<Entry> {
        let mut ready = Vec::new();
        let count = self.pending.len();
        for _ in 0..count {
            let Some(mut item) = self.pending.pop_front() else {
                break;
            };
            if now < item.due {
                self.pending.push_back(item);
                continue;
            }
            if item.entry.change == Change::NewInDownloads {
                let Some(current) = policy
                    .locate(&item.entry.path, false)
                    .and_then(|location| location.metadata.as_ref().and_then(fingerprint))
                else {
                    continue;
                };
                if item.fingerprint != Some(current) {
                    if now - item.entry.at < DOWNLOAD_TIMEOUT_MS {
                        item.fingerprint = Some(current);
                        item.due = now + DOWNLOAD_WAIT_MS;
                        self.pending.push_back(item);
                    }
                    continue;
                }
                self.recent_downloads
                    .retain(|_, (_, recorded)| now - *recorded < DOWNLOAD_DUPLICATE_MS);
                if self.recent_downloads.len() >= MAX_PENDING {
                    self.recent_downloads.clear();
                }
                self.recent_downloads
                    .insert(item.entry.path.clone(), (current, now));
                item.entry.stable_download = Some(current);
            }
            ready.push(item.entry);
        }
        ready.sort_by_key(|item| item.at);
        ready
    }
}
