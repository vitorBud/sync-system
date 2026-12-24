use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};

use super::{collision_names, invalid, scoped};

#[cfg(not(target_os = "macos"))]
pub(crate) struct Incoming {
    directory: PathBuf,
    file: tempfile::NamedTempFile,
    #[cfg(windows)]
    _directories: Vec<File>,
}

#[cfg(not(target_os = "macos"))]
impl Incoming {
    pub(crate) fn open(directory: PathBuf) -> io::Result<Self> {
        #[cfg(windows)]
        let directories = protect_ancestors(&directory)?;
        let file = tempfile::Builder::new()
            .prefix(".sync-transfer-")
            .tempfile_in(&directory)?;
        Ok(Self {
            directory,
            file,
            #[cfg(windows)]
            _directories: directories,
        })
    }

    pub(crate) fn file(&mut self) -> &mut File {
        self.file.as_file_mut()
    }

    pub(crate) fn save(self, name: &str) -> io::Result<PathBuf> {
        if scoped(&self.directory, true)? != self.directory
            || scoped(self.file.path(), false)? != self.file.path()
        {
            return Err(invalid());
        }
        let mut file = self.file;
        for name in collision_names(name)? {
            let destination = self.directory.join(name);
            match file.persist_noclobber(&destination) {
                Ok(_) => return Ok(destination),
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                    file = error.file
                }
                Err(error) => return Err(error.error),
            }
        }
        Err(io::Error::other("too many files with the same name"))
    }
}

#[cfg(windows)]
pub(super) fn protect_ancestors(directory: &Path) -> io::Result<Vec<File>> {
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let mut ancestors: Vec<_> = directory
        .ancestors()
        .filter(|path| path.is_absolute())
        .collect();
    ancestors.reverse();
    let mut handles = Vec::new();
    for path in ancestors {
        // Hold each directory open without FILE_SHARE_DELETE until publication.
        let handle = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let meta = handle.metadata()?;
        if super::redirected(&meta) || !meta.is_dir() {
            return Err(invalid());
        }
        handles.push(handle);
    }
    if scoped(directory, true)? != directory {
        return Err(invalid());
    }
    Ok(handles)
}

#[cfg(target_os = "macos")]
pub(crate) use macos::Incoming;

#[cfg(target_os = "macos")]
pub(super) mod macos {
    use super::*;
    use std::{
        ffi::CString,
        os::fd::{AsRawFd, FromRawFd},
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
        path::Component,
    };
    use uuid::Uuid;

    pub(crate) struct Incoming {
        path: PathBuf,
        directory: File,
        temporary: CString,
        file: File,
    }

    pub(in crate::connect::transfer) fn open_at(
        directory: &File,
        name: &CString,
        flags: libc::c_int,
    ) -> io::Result<File> {
        // The descriptor is owned by File and the name is NUL-terminated.
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                name.as_ptr(),
                flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600 as libc::c_int,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    pub(in crate::connect::transfer) fn open_directory(path: &Path) -> io::Result<File> {
        if !path.is_absolute() {
            return Err(invalid());
        }
        let mut directory = File::open("/")?;
        for component in path.components().skip(1) {
            let Component::Normal(part) = component else {
                return Err(invalid());
            };
            let name = CString::new(part.as_bytes()).map_err(|_| invalid())?;
            directory = open_at(&directory, &name, libc::O_RDONLY | libc::O_DIRECTORY)?;
        }
        Ok(directory)
    }

    pub(in crate::connect::transfer) fn same_file(first: &File, second: &File) -> io::Result<bool> {
        let (a, b) = (first.metadata()?, second.metadata()?);
        Ok(a.dev() == b.dev() && a.ino() == b.ino())
    }

    /// Dá o nome final ao arquivo sem nunca substituir outro. As duas pastas já estão abertas.
    pub(in crate::connect::transfer) fn publish(
        from: &File,
        temporary: &CString,
        to: &File,
        destination: &CString,
    ) -> io::Result<()> {
        let (source, target) = (from.as_raw_fd(), to.as_raw_fd());
        if unsafe {
            libc::renameatx_np(
                source,
                temporary.as_ptr(),
                target,
                destination.as_ptr(),
                libc::RENAME_EXCL,
            )
        } == 0
        {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if !matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
            return Err(error);
        }
        // Discos como os exFAT não têm a troca exclusiva: reserva o nome e troca o arquivo vazio.
        drop(open_at(
            to,
            destination,
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        )?);
        if unsafe { libc::renameat(source, temporary.as_ptr(), target, destination.as_ptr()) } == 0
        {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        let _ = unsafe { libc::unlinkat(target, destination.as_ptr(), 0) };
        Err(error)
    }

    impl Incoming {
        pub(crate) fn open(path: PathBuf) -> io::Result<Self> {
            if scoped(&path, true)? != path {
                return Err(invalid());
            }
            let directory = open_directory(&path)?;
            let temporary = CString::new(format!(".sync-transfer-{}", Uuid::new_v4()))
                .map_err(|_| invalid())?;
            let file = open_at(
                &directory,
                &temporary,
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            )?;
            Ok(Self {
                path,
                directory,
                temporary,
                file,
            })
        }

        pub(crate) fn file(&mut self) -> &mut File {
            &mut self.file
        }

        pub(crate) fn save(self, name: &str) -> io::Result<PathBuf> {
            let temporary = open_at(
                &self.directory,
                &self.temporary,
                libc::O_RDONLY | libc::O_NONBLOCK,
            )?;
            if !temporary.metadata()?.is_file()
                || !same_file(&self.file, &temporary)?
                || !same_file(&self.directory, &open_directory(&self.path)?)?
            {
                return Err(invalid());
            }
            for name in collision_names(name)? {
                let destination = CString::new(name.as_bytes()).map_err(|_| invalid())?;
                // Both entries are relative to the directory the user selected.
                match publish(
                    &self.directory,
                    &self.temporary,
                    &self.directory,
                    &destination,
                ) {
                    Ok(()) => return Ok(self.path.join(name)),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
            }
            Err(io::Error::other("too many files with the same name"))
        }
    }

    impl Drop for Incoming {
        fn drop(&mut self) {
            let fd = self.directory.as_raw_fd();
            let _ = unsafe { libc::unlinkat(fd, self.temporary.as_ptr(), 0) };
        }
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn replacing_the_selected_directory_cannot_redirect_the_incoming_file() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let directory = root.join("authorized");
        let moved = root.join("moved");
        fs::create_dir(&directory).unwrap();
        let mut incoming = Incoming::open(directory.clone()).unwrap();
        incoming
            .file()
            .write_all(b"only in the selected directory")
            .unwrap();
        #[cfg(windows)]
        {
            assert!(fs::rename(&directory, &moved).is_err());
            assert_eq!(
                incoming.save("teste.txt").unwrap(),
                directory.join("teste.txt")
            );
        }
        #[cfg(target_os = "macos")]
        {
            let outside = root.join("outside");
            fs::create_dir(&outside).unwrap();
            fs::rename(&directory, &moved).unwrap();
            std::os::unix::fs::symlink(&outside, &directory).unwrap();
            assert!(incoming.save("teste.txt").is_err());
            assert_eq!(fs::read_dir(moved).unwrap().count(), 0);
            assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
        }
    }
}
