//! O que o sistema diz sobre discos e arquivos: espaço, tamanho ocupado, cópias que dividem os
//! mesmos blocos e arquivos que existem só na nuvem. Nada aqui baixa ou altera um arquivo.

use std::{
    fs::{File, Metadata, OpenOptions},
    io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Space {
    /// O disco em que o sistema está.
    pub(crate) system: bool,
    pub(crate) total: u64,
    pub(crate) free: u64,
}

/// Como um arquivo era na análise. Qualquer diferença impede a limpeza.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Print {
    pub(crate) size: u64,
    /// Nanossegundos.
    pub(crate) modified: i64,
    pub(crate) created: i64,
    pub(crate) device: u64,
    pub(crate) inode: u64,
}

pub(crate) struct Facts {
    pub(crate) print: Print,
    /// Espaço ocupado neste disco.
    pub(crate) used: u64,
    /// Existe só na nuvem. Abrir ou listar poderia baixar.
    pub(crate) cloud: bool,
    /// Mais de um nome para o mesmo arquivo. No Windows, só depois de abrir.
    pub(crate) links: u64,
    /// Protegido pelo sistema ou travado pela pessoa.
    pub(crate) locked: bool,
}

fn stamp(time: io::Result<SystemTime>) -> i64 {
    time.ok()
        .map_or(0, |time| match time.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_nanos().min(i64::MAX as u128) as i64,
            Err(before) => -(before.duration().as_nanos().min(i64::MAX as u128) as i64),
        })
}

pub(crate) fn facts(path: &Path, metadata: &Metadata) -> Facts {
    let mut facts = Facts {
        print: Print {
            size: metadata.len(),
            modified: stamp(metadata.modified()),
            created: stamp(metadata.created()),
            device: 0,
            inode: 0,
        },
        used: metadata.len(),
        cloud: false,
        links: 1,
        locked: false,
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        facts.print.device = metadata.dev();
        facts.print.inode = metadata.ino();
        facts.used = metadata.blocks() * 512;
        facts.links = metadata.nlink();
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const DATALESS: u32 = 0x4000_0000;
        const LOCKED: u32 = libc::UF_IMMUTABLE | libc::SF_IMMUTABLE | 0x0008_0000;
        facts.cloud = metadata.st_flags() & DATALESS != 0;
        facts.locked = metadata.st_flags() & LOCKED != 0;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let attributes = metadata.file_attributes();
        // OFFLINE, RECALL_ON_OPEN e RECALL_ON_DATA_ACCESS.
        facts.cloud = attributes & (0x1000 | 0x4_0000 | 0x40_0000) != 0;
        facts.locked = attributes & 0x4 != 0;
        // Esparso ou comprimido ocupa menos do que o tamanho.
        if attributes & (0x200 | 0x800) != 0 && metadata.is_file() {
            facts.used = compressed(path).unwrap_or(metadata.len());
        }
    }
    facts
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(windows)]
fn compressed(path: &Path) -> Option<u64> {
    use windows_sys::Win32::{
        Foundation::GetLastError, Storage::FileSystem::GetCompressedFileSizeW,
    };
    let name = wide(path);
    let mut high = 0;
    let low = unsafe { GetCompressedFileSizeW(name.as_ptr(), &mut high) };
    if low == u32::MAX && unsafe { GetLastError() } != 0 {
        return None;
    }
    Some(u64::from(high) << 32 | u64::from(low))
}

/// Espaço que uma pasta, ou um arquivo só, ocupa no disco. Links não são seguidos, e um arquivo
/// com vários nomes conta uma vez.
pub(crate) fn folder_size(path: &Path) -> io::Result<u64> {
    let mut seen = std::collections::HashSet::new();
    let mut bytes = 0;
    let mut waiting = vec![(path.to_owned(), path.metadata()?)];
    while let Some((path, metadata)) = waiting.pop() {
        if metadata.is_dir() {
            // Uma pasta interna sem permissão não invalida o resto.
            for entry in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                if let Ok(metadata) = entry.path().symlink_metadata() {
                    waiting.push((entry.path(), metadata));
                }
            }
        } else if metadata.is_file() {
            let facts = facts(&path, &metadata);
            let print = (facts.print.device, facts.print.inode);
            if facts.links <= 1 || print.1 == 0 || seen.insert(print) {
                bytes += facts.used;
            }
        }
    }
    Ok(bytes)
}

/// Abre só para ler, sem seguir um link posto no lugar do arquivo.
pub(crate) fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // OPEN_REPARSE_POINT e OPEN_NO_RECALL.
        options.custom_flags(0x0020_0000 | 0x0010_0000);
    }
    options.open(path)
}

/// Disco, número e quantidade de nomes do arquivo aberto.
pub(super) fn identity(file: &File) -> io::Result<(u64, u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        Ok((metadata.dev(), metadata.ino(), metadata.nlink()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((
            info.dwVolumeSerialNumber.into(),
            u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
            info.nNumberOfLinks.into(),
        ))
    }
}

/// Quanto o disco ganha ao remover só este arquivo. No APFS, uma cópia pode dividir os blocos com
/// outra, e removê-la quase não libera espaço.
pub(super) fn frees(path: &Path, facts: &Facts) -> u64 {
    if facts.links > 1 {
        return 0;
    }
    #[cfg(target_os = "macos")]
    if let Some(own) = own_blocks(path) {
        return own.min(facts.used);
    }
    let _ = path;
    facts.used
}

#[cfg(target_os = "macos")]
fn own_blocks(path: &Path) -> Option<u64> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    const PRIVATE_SIZE: u32 = 0x8;
    const NO_FOLLOW: u32 = 0x1;
    const EXTENDED: u32 = 0x20;
    #[repr(C, packed(4))]
    struct Reply {
        length: u32,
        size: i64,
    }
    let name = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut wanted: libc::attrlist = unsafe { std::mem::zeroed() };
    wanted.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    wanted.forkattr = PRIVATE_SIZE;
    let mut reply = Reply { length: 0, size: 0 };
    let code = unsafe {
        libc::getattrlist(
            name.as_ptr(),
            (&raw mut wanted).cast(),
            (&raw mut reply).cast(),
            size_of::<Reply>(),
            NO_FOLLOW | EXTENDED,
        )
    };
    (code == 0 && reply.length as usize == size_of::<Reply>())
        .then(|| u64::try_from(reply.size).ok())
        .flatten()
}

/// O iCloud acompanha este arquivo: removê-lo aqui o remove dos outros aparelhos.
pub(super) fn synced(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        let Some(text) = path.to_str() else {
            return true;
        };
        let address = NSURL::fileURLWithPath(&NSString::from_str(text));
        NSFileManager::defaultManager().isUbiquitousItemAtURL(&address)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// O espaço do disco desta pasta.
pub(crate) fn space(path: &Path, system: bool) -> Option<Space> {
    #[cfg(unix)]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let name = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(name.as_ptr(), &mut disk) } != 0 {
            return None;
        }
        let block = disk.f_bsize as u64;
        Some(Space {
            system,
            total: disk.f_blocks * block,
            free: (disk.f_bavail * block).min(disk.f_blocks * block),
        })
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let name = wide(path);
        let (mut total, mut free) = (0, 0);
        (unsafe { GetDiskFreeSpaceExW(name.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) }
            != 0)
            .then_some(Space {
                system,
                total,
                free: free.min(total),
            })
    }
}

/// Deixa a thread atual dar a vez aos outros programas. No macOS, também proíbe o sistema de
/// baixar da nuvem por causa dela.
pub(crate) fn stay_in_background() {
    #[cfg(target_os = "macos")]
    unsafe {
        const MATERIALIZE_DATALESS_FILES: i32 = 3;
        const THIS_THREAD: i32 = 1;
        const OFF: i32 = 1;
        extern "C" {
            fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
        }
        setiopolicy_np(MATERIALIZE_DATALESS_FILES, THIS_THREAD, OFF);
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_reports_coherent_space() {
        let folder = tempfile::tempdir().unwrap();
        let space = space(folder.path(), true).unwrap();
        assert!(space.total > 0 && space.free <= space.total);
    }

    #[test]
    fn a_folder_is_measured_without_following_links_or_counting_twice() {
        let folder = tempfile::tempdir().unwrap();
        let (inside, outside) = (folder.path().join("jogo"), folder.path().join("fora"));
        std::fs::create_dir_all(inside.join("dados")).unwrap();
        for path in [inside.join("a"), inside.join("dados/b"), outside.clone()] {
            std::fs::write(path, vec![7u8; 1 << 20]).unwrap();
        }
        #[cfg(unix)]
        {
            std::fs::hard_link(inside.join("a"), inside.join("mesmo")).unwrap();
            std::os::unix::fs::symlink(&outside, inside.join("link")).unwrap();
        }
        let size = folder_size(&inside).unwrap();
        assert!((2 << 20..3 << 20).contains(&size), "{size}");
        assert!(folder_size(&folder.path().join("falta")).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_apfs_clone_frees_nothing_and_a_plain_copy_frees_its_size() {
        use std::ffi::CString;
        let folder = tempfile::tempdir().unwrap();
        let name = |name: &str| folder.path().join(name);
        std::fs::write(name("original"), vec![7u8; 4 << 20]).unwrap();
        let path = |path: &Path| CString::new(path.to_str().unwrap()).unwrap();
        let (from, to) = (path(&name("original")), path(&name("clone")));
        if unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } != 0 {
            return; // O disco de testes não é APFS.
        }
        std::fs::write(name("copy"), vec![7u8; 4 << 20]).unwrap();
        File::open(name("copy")).unwrap().sync_all().unwrap();
        let freed = |file: &str| {
            let path = name(file);
            frees(&path, &facts(&path, &path.symlink_metadata().unwrap()))
        };
        assert!(freed("clone") < 1 << 20);
        assert!(freed("copy") >= 4 << 20);
    }
}
