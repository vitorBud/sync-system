//! Pasta escolhida para uma entrega. Tudo é criado dentro dela, sem seguir links, e nenhum
//! arquivo existente é substituído. O arquivo parcial sobrevive a uma queda para ser retomado.

use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};

use super::{collision_names, invalid, scoped};

#[cfg(target_os = "macos")]
pub(crate) struct Landing {
    path: PathBuf,
    directory: File,
}

#[cfg(target_os = "macos")]
impl Landing {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        if scoped(path, true)? != path {
            return Err(invalid());
        }
        Ok(Self {
            path: path.to_owned(),
            directory: macos::open_directory(path)?,
        })
    }

    /// Abre ou cria o arquivo parcial, para leitura e escrita.
    pub(crate) fn partial(&self, name: &str) -> io::Result<File> {
        use std::os::unix::fs::MetadataExt;
        let file = macos::open_at(
            &self.directory,
            &text(name)?,
            libc::O_RDWR | libc::O_CREAT | libc::O_NONBLOCK,
        )?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(invalid());
        }
        Ok(file)
    }

    pub(crate) fn discard(&self, name: &str) {
        use std::os::fd::AsRawFd;
        if let Ok(name) = text(name) {
            let _ = unsafe { libc::unlinkat(self.directory.as_raw_fd(), name.as_ptr(), 0) };
        }
    }

    /// Cria uma pasta nova para o primeiro nível, com outro nome se já houver uma igual.
    pub(crate) fn new_folder(&self, name: &str) -> io::Result<String> {
        for name in collision_names(name)? {
            match make(&self.directory, &text(&name)?) {
                Ok(()) => return Ok(name),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("too many folders with the same name"))
    }

    fn descend(&self, folders: &[&str]) -> io::Result<File> {
        let mut current = self.directory.try_clone()?;
        for name in folders {
            let name = text(name)?;
            match make(&current, &name) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => {}
            }
            current = macos::open_at(&current, &name, libc::O_RDONLY | libc::O_DIRECTORY)?;
        }
        Ok(current)
    }

    pub(crate) fn folder(&self, folders: &[&str]) -> io::Result<()> {
        self.descend(folders).map(|_| ())
    }

    pub(crate) fn publish(
        &self,
        partial: &str,
        file: &File,
        folders: &[&str],
        name: &str,
    ) -> io::Result<PathBuf> {
        let partial = text(partial)?;
        let current = macos::open_at(&self.directory, &partial, libc::O_RDONLY | libc::O_NONBLOCK)?;
        if !macos::same_file(file, &current)?
            || !macos::same_file(&self.directory, &macos::open_directory(&self.path)?)?
        {
            return Err(invalid());
        }
        let target = self.descend(folders)?;
        for name in collision_names(name)? {
            match macos::publish(&self.directory, &partial, &target, &text(&name)?) {
                Ok(()) => {
                    return Ok(folders
                        .iter()
                        .fold(self.path.clone(), |path, part| path.join(part))
                        .join(name))
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("too many files with the same name"))
    }
}

#[cfg(target_os = "macos")]
use super::destination::macos;

#[cfg(target_os = "macos")]
fn text(name: &str) -> io::Result<std::ffi::CString> {
    if name.contains('/') || matches!(name, "" | "." | "..") {
        return Err(invalid());
    }
    std::ffi::CString::new(name).map_err(|_| invalid())
}

#[cfg(target_os = "macos")]
fn make(directory: &File, name: &std::ffi::CString) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    if unsafe { libc::mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o755) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
pub(crate) struct Landing {
    path: PathBuf,
    _directories: Vec<File>,
}

#[cfg(windows)]
impl Landing {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            _directories: super::destination::protect_ancestors(path)?,
        })
    }

    pub(crate) fn partial(&self, name: &str) -> io::Result<File> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
        };
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            // DELETE permite dar o nome final com o arquivo ainda aberto.
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.child(&[], name)?)?;
        let meta = file.metadata()?;
        if super::redirected(&meta) || !meta.is_file() {
            return Err(invalid());
        }
        Ok(file)
    }

    pub(crate) fn discard(&self, name: &str) {
        if let Ok(path) = self.child(&[], name) {
            let _ = std::fs::remove_file(path);
        }
    }

    pub(crate) fn new_folder(&self, name: &str) -> io::Result<String> {
        for name in collision_names(name)? {
            match std::fs::create_dir(self.child(&[], &name)?) {
                Ok(()) => return Ok(name),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("too many folders with the same name"))
    }

    fn child(&self, folders: &[&str], name: &str) -> io::Result<PathBuf> {
        let mut path = self.path.clone();
        for part in folders.iter().chain([&name]) {
            if part.contains(['/', '\\', ':']) || matches!(*part, "" | "." | "..") {
                return Err(invalid());
            }
            path.push(part);
        }
        Ok(path)
    }

    /// Cria o que faltar e segura cada pasta aberta, para nenhuma virar um link no caminho.
    fn descend(&self, folders: &[&str]) -> io::Result<(PathBuf, Vec<File>)> {
        let mut path = self.path.clone();
        for (index, name) in folders.iter().enumerate() {
            path = self.child(&folders[..index], name)?;
            match std::fs::create_dir(&path) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => {}
            }
            let meta = std::fs::symlink_metadata(&path)?;
            if super::redirected(&meta) || !meta.is_dir() {
                return Err(invalid());
            }
        }
        let held = super::destination::protect_ancestors(&path)?;
        Ok((path, held))
    }

    pub(crate) fn folder(&self, folders: &[&str]) -> io::Result<()> {
        self.descend(folders).map(|_| ())
    }

    pub(crate) fn publish(
        &self,
        partial: &str,
        _file: &File,
        folders: &[&str],
        name: &str,
    ) -> io::Result<PathBuf> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
        let wide = |path: &Path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<u16>>()
        };
        let source = wide(&scoped(&self.child(&[], partial)?, false)?);
        let (directory, _held) = self.descend(folders)?;
        for name in collision_names(name)? {
            let destination = directory.join(name);
            // Sem MOVEFILE_REPLACE_EXISTING, um arquivo com o mesmo nome é mantido.
            if unsafe {
                MoveFileExW(
                    source.as_ptr(),
                    wide(&destination).as_ptr(),
                    MOVEFILE_WRITE_THROUGH,
                )
            } != 0
            {
                return Ok(destination);
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
        Err(io::Error::other("too many files with the same name"))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) struct Landing;

#[cfg(not(any(windows, target_os = "macos")))]
impl Landing {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let _ = (scoped(path, true)?, collision_names("a")?, invalid());
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn partial(&self, _: &str) -> io::Result<File> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn discard(&self, _: &str) {}
    pub(crate) fn new_folder(&self, _: &str) -> io::Result<String> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn folder(&self, _: &[&str]) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn publish(&self, _: &str, _: &File, _: &[&str], _: &str) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn a_landing_never_leaves_the_chosen_folder_nor_replaces_a_file() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let landing = Landing::open(&root).unwrap();
        assert_eq!(landing.new_folder("Fotos").unwrap(), "Fotos");
        assert_eq!(landing.new_folder("Fotos").unwrap(), "Fotos (1)");

        for expected in ["a.txt", "a (1).txt"] {
            let mut file = landing.partial(".sync-partial-x").unwrap();
            file.write_all(b"conteudo").unwrap();
            let saved = landing
                .publish(".sync-partial-x", &file, &["Fotos", "2026"], "a.txt")
                .unwrap();
            assert_eq!(saved, root.join("Fotos").join("2026").join(expected));
            assert_eq!(fs::read(saved).unwrap(), b"conteudo");
        }
        assert!(!root.join(".sync-partial-x").exists());
        assert!(landing.folder(&["Fotos", ".."]).is_err());
        assert!(landing.partial("../fora").is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn links_inside_the_destination_are_refused() {
        use std::os::unix::fs::symlink;
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let (chosen, outside) = (root.join("escolhida"), root.join("fora"));
        fs::create_dir(&chosen).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("alvo"), b"intacto").unwrap();
        let landing = Landing::open(&chosen).unwrap();
        symlink(&outside, chosen.join("atalho")).unwrap();
        symlink(outside.join("alvo"), chosen.join(".sync-partial-x")).unwrap();
        assert!(landing.partial(".sync-partial-x").is_err());
        fs::remove_file(chosen.join(".sync-partial-x")).unwrap();
        fs::hard_link(outside.join("alvo"), chosen.join(".sync-partial-x")).unwrap();
        assert!(landing.partial(".sync-partial-x").is_err());
        fs::remove_file(chosen.join(".sync-partial-x")).unwrap();

        let file = landing.partial(".sync-partial-x").unwrap();
        assert!(landing
            .publish(".sync-partial-x", &file, &["atalho"], "b.txt")
            .is_err());
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        assert_eq!(fs::read(outside.join("alvo")).unwrap(), b"intacto");
    }
}
