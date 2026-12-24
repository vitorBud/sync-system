//! Discos fixos além do disco do sistema. A identidade do disco acompanha a autorização da pasta:
//! outro disco montado no mesmo lugar não herda a permissão.

use std::path::{Path, PathBuf};

use crate::memory::models::{MemoryError, MemoryResult};

pub(crate) struct Volume {
    pub(crate) root: PathBuf,
    pub(crate) id: String,
}

#[cfg(target_os = "macos")]
pub(crate) fn fixed(path: &Path, _home: &Path) -> MemoryResult<Volume> {
    use std::{ffi::CStr, ffi::CString, os::unix::ffi::OsStrExt};

    const REMOVABLE: u32 = 0x200;
    let name = CString::new(path.as_os_str().as_bytes()).map_err(|_| MemoryError::InvalidFolder)?;
    let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(name.as_ptr(), &mut disk) } != 0 {
        return Err(MemoryError::FolderUnavailable);
    }
    let text = |value: &[libc::c_char]| {
        unsafe { CStr::from_ptr(value.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    };
    let root = text(&disk.f_mntonname);
    if disk.f_flags & libc::MNT_LOCAL as u32 == 0 || disk.f_flags & REMOVABLE != 0 {
        return Err(MemoryError::FolderNotFixed);
    }
    // `/` e `/System/Volumes/Data` são o disco do sistema, mesmo quando o caminho parece outro.
    if root == "/" || root.starts_with("/System/") || root.starts_with("/dev") {
        return Err(MemoryError::FolderOutsideHome);
    }
    let id = uuid_of(&root).unwrap_or_else(|| {
        // Alguns formatos não têm UUID. Formato e tamanho separam discos diferentes na prática.
        format!(
            "{}:{}",
            text(&disk.f_fstypename),
            disk.f_blocks.saturating_mul(u64::from(disk.f_bsize))
        )
    });
    Ok(Volume {
        root: root.into(),
        id,
    })
}

#[cfg(target_os = "macos")]
fn uuid_of(root: &str) -> Option<String> {
    #[repr(C, packed(4))]
    struct Reply {
        length: u32,
        uuid: [u8; 16],
    }
    let name = std::ffi::CString::new(root).ok()?;
    let mut wanted: libc::attrlist = unsafe { std::mem::zeroed() };
    wanted.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    wanted.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
    let mut reply = Reply {
        length: 0,
        uuid: [0; 16],
    };
    let result = unsafe {
        libc::getattrlist(
            name.as_ptr(),
            (&raw mut wanted).cast(),
            (&raw mut reply).cast(),
            size_of::<Reply>(),
            0,
        )
    };
    let uuid = reply.uuid;
    (result == 0 && reply.length as usize == size_of::<Reply>() && uuid != [0; 16])
        .then(|| uuid::Uuid::from_bytes(uuid).to_string())
}

#[cfg(windows)]
pub(crate) fn fixed(path: &Path, home: &Path) -> MemoryResult<Volume> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetVolumeNameForVolumeMountPointW,
    };
    const DRIVE_FIXED: u32 = 3;

    let letter = drive(path).ok_or(MemoryError::FolderNotFixed)?;
    if drive(home).is_some_and(|own| own.eq_ignore_ascii_case(&letter)) {
        return Err(MemoryError::FolderOutsideHome);
    }
    let root = [u16::from(letter), b':' as u16, b'\\' as u16, 0];
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return Err(MemoryError::FolderNotFixed);
    }
    let mut name = [0u16; 64];
    if unsafe {
        GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32)
    } == 0
    {
        return Err(MemoryError::FolderUnavailable);
    }
    let end = name.iter().position(|unit| *unit == 0).unwrap_or(0);
    Ok(Volume {
        root: format!(r"\\?\{}:\", char::from(letter)).into(),
        id: String::from_utf16(&name[..end]).map_err(|_| MemoryError::FolderUnavailable)?,
    })
}

#[cfg(windows)]
fn drive(path: &Path) -> Option<u8> {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn fixed(_: &Path, _: &Path) -> MemoryResult<Volume> {
    Err(MemoryError::FolderNotFixed)
}
