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

    fn reach(&self, folders: &[&str]) -> io::Result<File> {
        let mut current = self.directory.try_clone()?;
        for name in folders {
            current = macos::open_at(&current, &text(name)?, libc::O_RDONLY | libc::O_DIRECTORY)?;
        }
        Ok(current)
    }

    /// Move um arquivo dentro desta pasta, sem seguir links e sem substituir nada. As pastas do
    /// destino são criadas.
    pub(crate) fn relocate(&self, from: (&[&str], &str), to: (&[&str], &str)) -> io::Result<()> {
        let source = self.reach(from.0)?;
        let target = self.descend(to.0)?;
        macos::publish(&source, &text(from.1)?, &target, &text(to.1)?)
    }

    /// Muda só as maiúsculas ou a forma dos acentos de um nome.
    pub(crate) fn recase(&self, folders: &[&str], from: &str, to: &str) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let folder = self.reach(folders)?;
        let (from, to) = (text(from)?, text(to)?);
        let identity = |name: &std::ffi::CString| -> io::Result<(i32, u64)> {
            let mut found = std::mem::MaybeUninit::<libc::stat>::uninit();
            let result = unsafe {
                libc::fstatat(
                    folder.as_raw_fd(),
                    name.as_ptr(),
                    found.as_mut_ptr(),
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if result != 0 {
                return Err(io::Error::last_os_error());
            }
            let found = unsafe { found.assume_init() };
            Ok((found.st_dev, found.st_ino))
        };
        match identity(&to) {
            // Num disco que diferencia maiúsculas, o outro nome pode ser outro arquivo.
            Ok(other) if other != identity(&from)? => {
                return Err(io::ErrorKind::AlreadyExists.into())
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let fd = folder.as_raw_fd();
        if unsafe { libc::renameat(fd, from.as_ptr(), fd, to.as_ptr()) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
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
        let source = scoped(&self.child(&[], partial)?, false)?;
        let (directory, _held) = self.descend(folders)?;
        for name in collision_names(name)? {
            let destination = directory.join(name);
            match move_exclusively(&source, &destination) {
                Ok(()) => return Ok(destination),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("too many files with the same name"))
    }

    /// Move um arquivo dentro desta pasta, sem seguir links e sem substituir nada. As pastas do
    /// destino são criadas.
    pub(crate) fn relocate(&self, from: (&[&str], &str), to: (&[&str], &str)) -> io::Result<()> {
        let source = scoped(&self.child(from.0, from.1)?, false)?;
        let (directory, _held) = self.descend(to.0)?;
        move_exclusively(
            &source,
            &self.child(&[], to.1).map(|_| directory.join(to.1))?,
        )
    }

    /// Muda só as maiúsculas ou a forma dos acentos de um nome.
    pub(crate) fn recase(&self, folders: &[&str], from: &str, to: &str) -> io::Result<()> {
        let path = self.child(folders, from)?;
        if super::redirected(&std::fs::symlink_metadata(&path)?) {
            return Err(invalid());
        }
        let parent = path.parent().ok_or_else(invalid)?.to_owned();
        let _held = super::destination::protect_ancestors(&parent)?;
        move_exclusively(&path, &self.child(folders, to)?)
    }
}

/// Sem `MOVEFILE_REPLACE_EXISTING`, um arquivo com o mesmo nome é mantido.
#[cfg(windows)]
fn move_exclusively(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<u16>>()
    };
    let (from, to) = (wide(from), wide(to));
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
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
    pub(crate) fn relocate(&self, _: (&[&str], &str), _: (&[&str], &str)) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn recase(&self, _: &[&str], _: &str, _: &str) -> io::Result<()> {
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

    #[test]
    fn moving_inside_the_folder_never_replaces_and_can_change_only_the_case() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let names = |folder: &Path| {
            let mut names: Vec<_> = fs::read_dir(folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        fs::write(root.join("Nota.txt"), b"um").unwrap();
        fs::write(root.join("outra.txt"), b"dois").unwrap();
        let landing = Landing::open(&root).unwrap();
        assert_eq!(
            landing
                .relocate((&[], "Nota.txt"), (&[], "outra.txt"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        landing.recase(&[], "Nota.txt", "nota.TXT").unwrap();
        assert_eq!(names(&root), ["nota.TXT", "outra.txt"]);
        assert!(landing.recase(&[], "nota.TXT", "outra.txt").is_err());
        landing
            .relocate((&[], "nota.TXT"), (&["a", "b"], "c.txt"))
            .unwrap();
        assert_eq!(fs::read(root.join("a/b/c.txt")).unwrap(), b"um");
        assert!(landing
            .relocate((&["a", "b"], "c.txt"), (&[".."], "c.txt"))
            .is_err());
        assert_eq!(names(&root), ["a", "outra.txt"]);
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
