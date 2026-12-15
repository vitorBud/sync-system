use std::path::{Component, Path, PathBuf};

use super::models::{Exclusion, ExclusionKind, MemoryError, MemoryResult};

pub(super) fn canonical_folder_exclusion(exclusion: &Exclusion) -> Option<Exclusion> {
    if exclusion.kind != ExclusionKind::Folder {
        return None;
    }
    let path = Path::new(&exclusion.value).canonicalize().ok()?;
    let value = path.to_str()?;
    #[cfg(windows)]
    let value = match value.strip_prefix(r"\\?\") {
        Some(disk_path) if disk_path.as_bytes().get(1) == Some(&b':') => disk_path,
        _ => value,
    };
    normalize_exclusion(Exclusion {
        kind: exclusion.kind,
        value: value.to_owned(),
    })
    .ok()
}

pub(super) fn validate_retention(days: Option<u16>) -> MemoryResult<()> {
    match days {
        None | Some(7 | 30 | 90 | 180 | 365) => Ok(()),
        Some(_) => Err(MemoryError::InvalidRetention),
    }
}

pub(super) fn normalize_exclusion(mut exclusion: Exclusion) -> MemoryResult<Exclusion> {
    let value = exclusion.value.trim();
    let max_bytes = match exclusion.kind {
        ExclusionKind::App => 255,
        ExclusionKind::Folder => 4096,
    };
    if value.is_empty() || value.len() > max_bytes || value.chars().any(char::is_control) {
        return Err(MemoryError::InvalidExclusion);
    }
    exclusion.value = match exclusion.kind {
        ExclusionKind::App => {
            if value.contains(['/', '\\', ':']) || matches!(value, "." | "..") {
                return Err(MemoryError::InvalidExclusion);
            }
            value.to_lowercase()
        }
        ExclusionKind::Folder => {
            let path = Path::new(value);
            if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
                return Err(MemoryError::InvalidExclusion);
            }
            let normalized: PathBuf = path.components().collect();
            let text = normalized.to_str().ok_or(MemoryError::InvalidExclusion)?;
            if cfg!(windows) {
                text.to_ascii_lowercase()
            } else {
                text.to_owned()
            }
        }
    };
    if exclusion.value.len() > max_bytes {
        return Err(MemoryError::InvalidExclusion);
    }
    Ok(exclusion)
}
