//! Tudo o que é gravado na pasta de um workspace. Nada é substituído nem apagado: o arquivo que
//! sai do lugar vai para a área recuperável, com uma troca de nome no mesmo disco.

use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use ring::digest::{Context, SHA256};

use super::rules::{self, Skip, OWN};
use crate::{
    connect::Landing,
    memory::collectors::filesystem::{self, is_link},
    storage::disk,
};

const KEPT: &str = "guardados";
/// O começo de um arquivo, onde se procuram credenciais.
const START: usize = 1 << 20;

/// Como um arquivo está no disco. Serve só para saber se ele mudou desde a última leitura, e
/// nunca para dizer qual versão é mais nova.
pub(super) fn stamp(path: &Path, meta: &Metadata) -> String {
    let print = disk::facts(path, meta).print;
    #[cfg(unix)]
    let changed = {
        use std::os::unix::fs::MetadataExt;
        meta.ctime()
            .wrapping_mul(1_000_000_000)
            .wrapping_add(meta.ctime_nsec())
    };
    #[cfg(not(unix))]
    let changed = print.created;
    format!(
        "{}:{}:{changed}:{}",
        print.size, print.modified, print.inode
    )
}

pub(super) struct Reading {
    pub(super) hash: String,
    pub(super) stamp: String,
    pub(super) found: Option<Skip>,
}

pub(super) struct Ground {
    root: PathBuf,
    landing: Landing,
}

fn split(path: &str) -> (Vec<&str>, &str) {
    let mut parts: Vec<_> = path.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    (parts, name)
}

fn stopped(stop: &AtomicBool) -> io::Result<()> {
    if stop.load(Ordering::Acquire) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

/// Resumo de um arquivo aberto e o que o começo dele mostra.
pub(super) fn digest(file: &mut File, stop: &AtomicBool) -> io::Result<(String, Option<Skip>)> {
    let mut whole = Context::new(&SHA256);
    let mut buffer = vec![0; START];
    let mut first = None;
    loop {
        stopped(stop)?;
        // Enche o bloco antes de olhar, para o começo não depender do tamanho de cada leitura.
        let mut size = 0;
        while size < buffer.len() {
            match file.read(&mut buffer[size..])? {
                0 => break,
                read => size += read,
            }
        }
        if first.is_none() {
            first = Some(rules::by_content(&buffer[..size]));
        }
        whole.update(&buffer[..size]);
        if size < buffer.len() {
            break;
        }
    }
    let hash = whole
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((hash, first.flatten()))
}

impl Ground {
    pub(super) fn open(root: &Path) -> io::Result<Self> {
        Ok(Self {
            root: root.to_owned(),
            landing: Landing::open(root)?,
        })
    }

    /// A pasta do SYNC, com um aviso para o Git não a mostrar como alteração.
    fn own(&self) -> io::Result<Landing> {
        self.landing.folder(&[OWN])?;
        let path = self.root.join(OWN);
        let ignore = path.join(".gitignore");
        if fs::symlink_metadata(&ignore).is_err() {
            if let Ok(mut file) = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&ignore)
            {
                let _ = file.write_all(b"*\n");
            }
            hide(&path);
        }
        Landing::open(&path)
    }

    /// O arquivo está onde deveria, é comum e não passou por nenhum link?
    pub(super) fn metadata(&self, path: &str) -> io::Result<Option<Metadata>> {
        let relative: PathBuf = path.split('/').collect();
        match filesystem::inspect(&self.root, &relative) {
            Ok(meta) => Ok(meta),
            // Uma pasta que falta no meio do caminho também quer dizer que o arquivo não existe.
            Err(_) => {
                let mut folder = self.root.clone();
                for part in path.split('/') {
                    folder.push(part);
                    match fs::symlink_metadata(&folder) {
                        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                        Ok(meta) if is_link(&meta) => break,
                        Ok(_) => {}
                        Err(error) => return Err(error),
                    }
                }
                Err(io::ErrorKind::InvalidInput.into())
            }
        }
    }

    /// Abre para ler, sem impedir que outro programa grave.
    pub(super) fn read(&self, path: &str) -> io::Result<(File, String)> {
        let meta = self
            .metadata(path)?
            .filter(Metadata::is_file)
            .ok_or(io::ErrorKind::NotFound)?;
        let place = self.root.join(path.split('/').collect::<PathBuf>());
        if disk::facts(&place, &meta).cloud {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let file = disk::open(&place)?;
        let stamp = stamp(&place, &file.metadata()?);
        // O que foi aberto é o que acabou de ser conferido.
        if self.stamp(path)? != Some(stamp.clone()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok((file, stamp))
    }

    pub(super) fn stamp(&self, path: &str) -> io::Result<Option<String>> {
        let place = self.root.join(path.split('/').collect::<PathBuf>());
        match self.metadata(path)? {
            Some(meta) if meta.is_file() => Ok(Some(stamp(&place, &meta))),
            Some(_) => Err(io::ErrorKind::InvalidInput.into()),
            None => Ok(None),
        }
    }

    /// Lê o arquivo inteiro. Falha se ele mudar durante a leitura.
    pub(super) fn hash(&self, path: &str, stop: &AtomicBool) -> io::Result<Reading> {
        let (mut file, stamp) = self.read(path)?;
        let (hash, found) = digest(&mut file, stop)?;
        if self.stamp(path)?.as_ref() != Some(&stamp) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Reading { hash, stamp, found })
    }

    /// Onde um arquivo que está chegando é montado.
    pub(super) fn partial(&self, name: &str) -> io::Result<File> {
        self.own()?.partial(name)
    }

    pub(super) fn has_partial(&self, name: &str) -> bool {
        fs::symlink_metadata(self.root.join(OWN).join(name)).is_ok_and(|meta| meta.is_file())
    }

    pub(super) fn discard(&self, name: &str) {
        if let Ok(own) = Landing::open(&self.root.join(OWN)) {
            own.discard(name);
        }
    }

    /// Dá o nome final ao que chegou. Falha se já existir algo no lugar.
    pub(super) fn place(&self, partial: &str, path: &str) -> io::Result<()> {
        let (folders, name) = split(path);
        self.landing.relocate((&[OWN], partial), (&folders, name))
    }

    /// Tira um arquivo do lugar e guarda na área recuperável.
    pub(super) fn keep(&self, path: &str, id: &str) -> io::Result<()> {
        self.own()?;
        let (folders, name) = split(path);
        self.landing
            .relocate((&folders, name), (&[OWN, KEPT, id], name))
    }

    pub(super) fn has_kept(&self, id: &str, path: &str) -> bool {
        fs::symlink_metadata(self.kept(id, path)).is_ok_and(|meta| meta.is_file())
    }

    /// O caminho de um arquivo guardado, com o nome que ele tinha.
    pub(super) fn kept(&self, id: &str, path: &str) -> PathBuf {
        self.root.join(OWN).join(KEPT).join(id).join(split(path).1)
    }

    /// Guarda o que chegou sem ter entrado na pasta.
    pub(super) fn keep_partial(&self, partial: &str, id: &str, path: &str) -> io::Result<()> {
        self.landing
            .relocate((&[OWN], partial), (&[OWN, KEPT, id], split(path).1))
    }

    /// Devolve um arquivo guardado. Falha se já existir algo no lugar.
    pub(super) fn bring_back(&self, id: &str, from: &str, to: &str) -> io::Result<()> {
        let (folders, name) = split(to);
        self.landing
            .relocate((&[OWN, KEPT, id], split(from).1), (&folders, name))?;
        let _ = fs::remove_dir(self.root.join(OWN).join(KEPT).join(id));
        Ok(())
    }

    /// Apaga de vez um arquivo guardado. Só depois do prazo ou de um pedido da pessoa.
    pub(super) fn forget(&self, id: &str, path: &str) -> io::Result<()> {
        let folder = self.root.join(OWN).join(KEPT).join(id);
        let relative: PathBuf = [OWN, KEPT, id, split(path).1].iter().collect();
        match filesystem::inspect(&self.root, &relative) {
            Ok(Some(meta)) if meta.is_file() => fs::remove_file(self.kept(id, path))?,
            Ok(None) => {}
            _ if fs::symlink_metadata(&folder).is_err() => {}
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
        let _ = fs::remove_dir(folder);
        Ok(())
    }

    /// Ajusta maiúsculas e acentos, em qualquer nível do caminho.
    pub(super) fn recase(&self, from: &str, to: &str) -> io::Result<()> {
        let (old, new): (Vec<_>, Vec<_>) = (from.split('/').collect(), to.split('/').collect());
        if old.len() != new.len() || rules::key(from) != rules::key(to) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        for level in (0..old.len()).filter(|level| old[*level] != new[*level]) {
            match self.landing.recase(&new[..level], old[level], new[level]) {
                // Outro arquivo da mesma pasta já trouxe o nome novo.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    self.metadata(&new[..=level].join("/"))?
                        .ok_or(io::ErrorKind::NotFound)?;
                }
                other => other?,
            }
        }
        Ok(())
    }

    /// Remove as pastas que ficaram vazias. O sistema recusa uma pasta com qualquer item.
    pub(super) fn tidy(&self, path: &str) {
        let (mut folders, _) = split(path);
        while !folders.is_empty() {
            let relative = folders.join("/");
            let plain = self
                .metadata(&relative)
                .is_ok_and(|meta| meta.is_some_and(|meta| meta.is_dir()));
            if !plain
                || fs::remove_dir(self.root.join(folders.iter().collect::<PathBuf>())).is_err()
            {
                return;
            }
            folders.pop();
        }
    }
}

/// No macOS o ponto no nome já esconde a pasta.
fn hide(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(name.as_ptr(), 0x2);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}
