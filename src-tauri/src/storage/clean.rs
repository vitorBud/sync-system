//! A limpeza: prévia, confirmação, nova conferência de cada item e envio à Lixeira. Um item que
//! mudou depois da análise fica onde está.

use std::{collections::HashMap, fs, path::Path};

use serde::Serialize;

use super::{
    disk,
    found::{cleanable, Item, Mark},
    place::{self, Home, Root},
    scan,
    trash::Bin,
    twins::{self, Content, Digest},
    work::Cancelled,
};
use crate::memory::collectors::filesystem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Refused {
    /// Não está mais na lista ou no disco.
    Gone,
    /// Tamanho, data ou conteúdo diferente do que a análise viu.
    Changed,
    Protected,
    /// A pasta deixou de estar autorizada ou o disco não é o mesmo.
    FolderUnavailable,
    /// Não sobraria nenhuma cópia igual.
    LastCopy,
    /// O sistema não aceitou. Nada foi apagado.
    TrashRefused,
    /// A pessoa parou antes deste item.
    Stopped,
}

type Step<'a> = &'a mut dyn FnMut(u64) -> Result<(), Cancelled>;

impl From<Cancelled> for Refused {
    fn from(_: Cancelled) -> Self {
        Self::Stopped
    }
}

/// O item ainda é o que a análise viu, num lugar em que o SYNC pode mexer?
pub(super) fn verify(
    item: &Item,
    roots: &[Root],
    home: &Home,
    step: Step<'_>,
) -> Result<(), Refused> {
    let root = roots
        .iter()
        .find(|root| root.id == item.root)
        .filter(|root| root.check(&home.path).is_ok())
        .ok_or(Refused::FolderUnavailable)?;
    let relative = Path::new(&item.relative);
    if !cleanable(&item.reasons) {
        return Err(Refused::Protected);
    }
    // Percorre cada pasta do caminho, sem seguir links nem mudar de disco.
    let metadata = match filesystem::inspect(&root.path, relative) {
        Ok(Some(metadata)) => metadata,
        Ok(None) => return Err(Refused::Gone),
        Err(_) if fs::symlink_metadata(root.path.join(relative)).is_err() => {
            return Err(Refused::Gone)
        }
        Err(_) => return Err(Refused::Protected),
    };
    if !place::may_clean(root, relative, home, &item.reasons) {
        return Err(Refused::Protected);
    }
    let path = root.path.join(relative);
    let facts = disk::facts(&path, &metadata);
    if facts.locked || facts.cloud {
        return Err(Refused::Protected);
    }
    match item.mark {
        Mark::File(print) if metadata.is_file() && facts.print == print => Ok(()),
        Mark::Folder(bulk) if metadata.is_dir() && !bulk.odd => {
            if scan::bulk(&path, step, &mut |_| {})? == bulk {
                Ok(())
            } else {
                Err(Refused::Changed)
            }
        }
        _ => Err(Refused::Changed),
    }
}

fn digest(item: &Item, roots: &[Root], step: Step<'_>) -> Result<Option<Digest>, Refused> {
    let (Mark::File(print), Some(root)) =
        (item.mark, roots.iter().find(|root| root.id == item.root))
    else {
        return Ok(None);
    };
    match twins::whole(&root.path.join(&item.relative), &print, step)? {
        Content::Done(digest) => Ok(Some(digest)),
        Content::Unusable => Ok(None),
    }
}

/// Sobra outra cópia, fora desta limpeza, com o conteúdo igual agora?
fn copy_stays(
    item: &Item,
    copies: &[Item],
    chosen: &[i64],
    roots: &[Root],
    home: &Path,
    known: &mut HashMap<i64, Digest>,
    step: Step<'_>,
) -> Result<(), Refused> {
    if item.twin.is_none() {
        return Ok(());
    }
    let own = digest(item, roots, step)?.ok_or(Refused::Changed)?;
    for other in copies {
        if other.id == item.id || chosen.contains(&other.id) {
            continue;
        }
        let Some(root) = roots
            .iter()
            .find(|root| root.id == other.root && root.check(home).is_ok())
        else {
            continue;
        };
        let relative = Path::new(&other.relative);
        // Conferida de novo a cada item: ela pode sair do lugar no meio da limpeza.
        let Ok(Some(metadata)) = filesystem::inspect(&root.path, relative) else {
            continue;
        };
        let now = disk::facts(&root.path.join(relative), &metadata);
        if now.cloud || other.mark != Mark::File(now.print) {
            continue;
        }
        let same = match known.get(&other.id) {
            Some(digest) => *digest,
            None => match digest(other, roots, step)? {
                Some(digest) => {
                    known.insert(other.id, digest);
                    digest
                }
                None => continue,
            },
        };
        if same == own {
            return Ok(());
        }
    }
    Err(Refused::LastCopy)
}

pub(super) struct Cleaning<'a> {
    pub(super) roots: &'a [Root],
    pub(super) home: &'a Home,
    pub(super) bin: &'a dyn Bin,
    pub(super) chosen: &'a [i64],
    pub(super) known: HashMap<i64, Digest>,
}

impl Cleaning<'_> {
    /// Confere tudo de novo e só então manda para a Lixeira.
    pub(super) fn one(
        &mut self,
        item: &Item,
        copies: &[Item],
        step: Step<'_>,
    ) -> Result<(), Refused> {
        verify(item, self.roots, self.home, step)?;
        copy_stays(
            item,
            copies,
            self.chosen,
            self.roots,
            &self.home.path,
            &mut self.known,
            step,
        )?;
        // Ler um arquivo grande leva tempo: a última checagem é a mais próxima do envio.
        if item.twin.is_some() {
            verify(item, self.roots, self.home, step)?;
        }
        step(0)?;
        let path = self
            .roots
            .iter()
            .find(|root| root.id == item.root)
            .ok_or(Refused::FolderUnavailable)?
            .path
            .join(&item.relative);
        self.bin.send(&path).map_err(|_| Refused::TrashRefused)?;
        // Só o sumiço do lugar original confirma.
        if fs::symlink_metadata(&path).is_ok() {
            return Err(Refused::TrashRefused);
        }
        Ok(())
    }
}
