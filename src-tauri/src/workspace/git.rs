//! O que o Git diz sobre a pasta de um workspace, e a comparação entre dois computadores.

use std::{fs, io::Read, path::Path};

use serde::Serialize;

use super::wire;
use crate::memory::project_git::Glance;

/// A branch e se o Git está no meio de algo, lidos direto dos arquivos dele.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Pulse {
    pub(super) branch: Option<String>,
    pub(super) busy: bool,
}

fn small(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(4096)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

pub(super) fn pulse(root: &Path) -> Pulse {
    let marker = root.join(".git");
    let Ok(meta) = fs::symlink_metadata(&marker) else {
        return Pulse::default();
    };
    let directory = if meta.is_dir() {
        marker
    } else {
        // Uma árvore de trabalho ligada guarda só o endereço do repositório.
        match small(&marker).and_then(|text| Some(text.strip_prefix("gitdir:")?.trim().to_owned()))
        {
            Some(place) => root.join(place),
            None => return Pulse::default(),
        }
    };
    let busy = [
        "index.lock",
        "HEAD.lock",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ]
    .iter()
    .any(|name| fs::symlink_metadata(directory.join(name)).is_ok());
    let head = small(&directory.join("HEAD")).unwrap_or_default();
    let head = head.trim();
    let branch = match head.strip_prefix("ref: refs/heads/") {
        Some(name) => name.to_owned(),
        None => format!("commit:{}", head.get(..12).unwrap_or(head)),
    };
    Pulse {
        branch: Some(branch).filter(|name| wire::valid_branch(name)),
        busy,
    }
}

impl From<&Glance> for wire::Git {
    fn from(glance: &Glance) -> Self {
        Self {
            branch: glance
                .branch
                .clone()
                .filter(|name| wire::valid_branch(name)),
            commits: glance
                .commits
                .iter()
                .take(wire::COMMITS)
                .map(|(hash, _)| hash.clone())
                .collect(),
            pending: glance.pending,
            unsent: glance.unsent,
            behind: glance.behind,
        }
    }
}

/// Os commits daqui em relação aos do outro computador.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Relation {
    Same,
    /// Só este computador tem estes commits.
    Ahead {
        count: u32,
    },
    /// Só o outro tem.
    Behind {
        count: u32,
    },
    Diverged {
        here: u32,
        there: u32,
    },
    /// Nada em comum nos commits mais recentes.
    Unknown,
}

pub(super) fn relation(here: &[String], there: &[String]) -> Relation {
    let place = |list: &[String], hash: Option<&String>| {
        hash.and_then(|hash| list.iter().position(|item| item == hash))
            .map(|at| at as u32)
    };
    match (place(here, there.first()), place(there, here.first())) {
        (Some(0), _) => Relation::Same,
        (Some(count), _) => Relation::Ahead { count },
        (_, Some(count)) => Relation::Behind { count },
        _ => here
            .iter()
            .enumerate()
            .find_map(|(at, hash)| {
                Some(Relation::Diverged {
                    here: at as u32,
                    there: place(there, Some(hash))?,
                })
            })
            .unwrap_or(Relation::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commits_are_compared_without_guessing() {
        let list = |text: &str| text.chars().map(String::from).collect::<Vec<_>>();
        let relation = |a, b| relation(&list(a), &list(b));
        assert_eq!(relation("cba", "cba"), Relation::Same);
        assert_eq!(relation("cba", "a"), Relation::Ahead { count: 2 });
        assert_eq!(relation("ba", "dcba"), Relation::Behind { count: 2 });
        assert_eq!(
            relation("xba", "zyba"),
            Relation::Diverged { here: 1, there: 2 }
        );
        assert_eq!(relation("x", "y"), Relation::Unknown);
        assert_eq!(relation("", "y"), Relation::Unknown);
    }

    #[test]
    fn an_operation_in_progress_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        assert_eq!(pulse(root), Pulse::default());
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/feat/nova\n").unwrap();
        assert_eq!(pulse(root).branch.as_deref(), Some("feat/nova"));
        assert!(!pulse(root).busy);
        fs::write(root.join(".git/index.lock"), "").unwrap();
        assert!(pulse(root).busy);
        fs::write(root.join(".git/HEAD"), format!("{}\n", "a".repeat(40))).unwrap();
        assert_eq!(pulse(root).branch.as_deref(), Some("commit:aaaaaaaaaaaa"));
    }
}
