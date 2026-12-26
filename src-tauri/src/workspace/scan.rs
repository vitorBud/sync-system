//! Leitura da pasta de um workspace. Um item que não pôde ser lido nunca vira uma exclusão: só
//! conta como excluído o que falta em uma pasta que foi listada por inteiro.

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use super::{
    ground,
    rules::{self, by_name, composed, key, Skip},
    wire::FILES,
};
use crate::{
    connect::portable_path,
    memory::collectors::filesystem::{disk_matches, is_link, under},
    storage::disk,
};

pub(super) struct Found {
    pub(super) path: String,
    pub(super) stamp: String,
    pub(super) size: u64,
    /// Nanossegundos. Só para saber se a gravação é recente demais para confiar na data.
    pub(super) modified: i64,
}

#[derive(Default)]
pub(super) struct Walk {
    pub(super) files: BTreeMap<String, Found>,
    /// Arquivos que existem, mas ficam de fora.
    pub(super) seen: HashSet<String>,
    /// Pastas em que a leitura não entrou.
    closed: Vec<String>,
    pub(super) skipped: BTreeMap<String, Skip>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Failure {
    Stopped,
    Unavailable,
    TooMany,
}

pub(super) struct Rules {
    pub(super) largest: u64,
    pub(super) excluded: Vec<String>,
    pub(super) allowed: HashSet<String>,
}

impl Rules {
    pub(super) fn excludes(&self, key: &str) -> bool {
        self.excluded.iter().any(|folder| under(key, folder))
    }
}

impl Walk {
    pub(super) fn leave_out(&mut self, path: String, reason: Skip) {
        let key = key(&path);
        self.files.remove(&key);
        self.seen.insert(key);
        self.skipped.insert(path, reason);
    }

    /// A falta deste arquivo na lista prova que ele não existe mais?
    pub(super) fn proves_missing(&self, key: &str) -> bool {
        !self.files.contains_key(key)
            && !self.seen.contains(key)
            && !self.closed.iter().any(|folder| under(key, folder))
    }
}

pub(super) fn walk(root: &Path, rules: &Rules, stop: &AtomicBool) -> Result<Walk, Failure> {
    let top = fs::symlink_metadata(root).map_err(|_| Failure::Unavailable)?;
    if !top.is_dir() || is_link(&top) {
        return Err(Failure::Unavailable);
    }
    let mut walk = Walk::default();
    let mut pending: Vec<(String, PathBuf)> = vec![(String::new(), root.to_owned())];
    while let Some((folder, place)) = pending.pop() {
        if stop.load(Ordering::Acquire) {
            return Err(Failure::Stopped);
        }
        let Ok(entries) = fs::read_dir(&place) else {
            if folder.is_empty() {
                return Err(Failure::Unavailable);
            }
            walk.closed.push(key(&folder));
            walk.skipped.insert(folder, Skip::Unreadable);
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                // A lista veio incompleta, então nada daqui prova uma exclusão.
                if folder.is_empty() {
                    return Err(Failure::Unavailable);
                }
                walk.closed.push(key(&folder));
                walk.skipped.insert(folder.clone(), Skip::Unreadable);
                continue;
            };
            let real = entry.file_name();
            let name = real.to_string_lossy();
            let path = if folder.is_empty() {
                composed(&name).into_owned()
            } else {
                format!("{folder}/{}", composed(&name))
            };
            let id = key(&path);
            // Consulta direta: a listagem do Windows pode trazer data e tamanho atrasados.
            let place = entry.path();
            let meta = match fs::symlink_metadata(&place) {
                Ok(meta) => meta,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    walk.closed.push(id);
                    walk.skipped.insert(path, Skip::Unreadable);
                    continue;
                }
            };
            let reason = match by_name(&name) {
                Err(()) => {
                    walk.closed.push(id);
                    continue;
                }
                Ok(Some(reason)) => Some(reason),
                Ok(None) if is_link(&meta) => Some(Skip::Link),
                // No Windows, um nome com acentos separados não abre pela forma composta.
                Ok(None)
                    if real.to_str().is_none()
                        || !portable_path(&path)
                        || cfg!(windows) && composed(&name) != name =>
                {
                    Some(Skip::Name)
                }
                Ok(None) if !disk_matches(&top, &meta) => Some(Skip::OtherDisk),
                Ok(None) if disk::facts(&place, &meta).cloud => Some(Skip::Cloud),
                Ok(None) if meta.is_dir() && rules::generated(&place) => Some(Skip::Generated),
                Ok(None) => None,
            };
            if let Some(reason) = reason {
                walk.closed.push(id);
                walk.skipped.insert(path, reason);
                continue;
            }
            if rules.excludes(&id) {
                walk.closed.push(id);
                continue;
            }
            if meta.is_dir() {
                pending.push((path, place));
                continue;
            }
            if !meta.is_file() {
                walk.leave_out(path, Skip::Link);
                continue;
            }
            if meta.len() > rules.largest {
                walk.leave_out(path, Skip::TooLarge);
                continue;
            }
            if rules::suspect_name(&path) && !rules.allowed.contains(&id) {
                walk.leave_out(path, Skip::Suspect);
                continue;
            }
            if walk.seen.contains(&id) {
                walk.skipped.insert(path, Skip::Clash);
                continue;
            }
            if let Some(other) = walk.files.remove(&id) {
                walk.leave_out(other.path, Skip::Clash);
                walk.leave_out(path, Skip::Clash);
                continue;
            }
            if walk.files.len() >= FILES {
                return Err(Failure::TooMany);
            }
            let found = Found {
                path,
                stamp: ground::stamp(&place, &meta),
                size: meta.len(),
                modified: disk::facts(&place, &meta).print.modified,
            };
            walk.files.insert(id, found);
        }
    }
    Ok(walk)
}

/// As subpastas do primeiro nível que podem ser sincronizadas.
pub(super) fn folders(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            fs::symlink_metadata(entry.path()).is_ok_and(|meta| meta.is_dir() && !is_link(&meta))
                && !rules::generated(&entry.path())
        })
        .map(|entry| composed(&entry.file_name().to_string_lossy()).into_owned())
        .filter(|name| rules::acceptable(name))
        .take(300)
        .collect()
}
