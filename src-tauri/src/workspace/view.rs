//! O que a tela mostra. Os nomes de outros computadores seguem com a origem, para a tela decidir
//! o que proteger.

use std::{collections::BTreeMap, path::Path};

use serde::Serialize;

use super::{
    git::{relation, Relation},
    held, rules,
    rules::Skip,
    scan, store,
    store::{Choice, Shelved},
    sync::State,
    wire::{Halt, Offer},
    Peer, Problem, Progress, Workspace,
};
use crate::memory::project_git;

const LIST: u32 = 200;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Overview {
    spaces: Vec<SpaceView>,
    peers: Vec<PeerView>,
    /// O que os outros computadores mostram, com ou sem uma pasta daqui.
    offers: Vec<OfferView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PeerView {
    fingerprint: String,
    name: String,
    responding: bool,
    supported: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OfferView {
    peer: String,
    peer_name: String,
    /// Falso quando isto é a última cópia de um computador que não responde agora.
    responding: bool,
    received_at_utc_ms: i64,
    /// Já existe uma pasta daqui para ele.
    joined: bool,
    #[serde(flatten)]
    offer: Offer,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SpaceView {
    id: String,
    name: String,
    path: String,
    files: u32,
    bytes: u64,
    read_at_utc_ms: Option<i64>,
    branch: Option<String>,
    editor: bool,
    note: Option<String>,
    paused: bool,
    largest: u64,
    /// Arquivos que sumiram daqui e esperam uma decisão.
    missing: u32,
    halt: Option<Halt>,
    skipped: BTreeMap<Skip, u32>,
    links: Vec<LinkView>,
    conflicts: u32,
    kept: u32,
    kept_bytes: u64,
    shelf: Vec<ShelfView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkView {
    peer: String,
    name: String,
    responding: bool,
    supported: Option<bool>,
    /// Falso depois de um pareamento novo, até a pessoa dividir de novo.
    allowed: bool,
    sends: bool,
    receives: bool,
    started: bool,
    state: Option<State>,
    at_utc_ms: Option<i64>,
    progress: Option<Progress>,
}

/// Sem o caminho de um aplicativo.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShelfView {
    id: String,
    kind: String,
    label: String,
    url: Option<String>,
}

impl From<Shelved> for ShelfView {
    fn from(item: Shelved) -> Self {
        Self {
            url: (item.kind == "link").then_some(item.value),
            id: item.id,
            kind: item.kind,
            label: item.label,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Details {
    folders: Vec<FolderView>,
    skipped: Vec<SkippedView>,
    allowed: Vec<String>,
    conflicts: Vec<ConflictView>,
    kept: Vec<KeptView>,
    history: Vec<EventView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FolderView {
    path: String,
    included: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkippedView {
    path: String,
    reason: Skip,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConflictView {
    id: String,
    path: String,
    peer: String,
    at_utc_ms: i64,
    /// `None` quando o arquivo foi excluído naquele lado.
    here_bytes: Option<u64>,
    there_bytes: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeptView {
    id: String,
    path: String,
    size: u64,
    reason: String,
    peer: Option<String>,
    at_utc_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EventView {
    at_utc_ms: i64,
    peer: Option<String>,
    kind: String,
    path: Option<String>,
}

/// O Git deste computador ao lado do que os outros informaram.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GitView {
    branch: Option<String>,
    pending: Option<u32>,
    unsent: Option<u32>,
    behind: Option<u32>,
    commits: Vec<CommitView>,
    others: Vec<OtherGit>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommitView {
    hash: String,
    subject: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OtherGit {
    peer: String,
    name: String,
    received_at_utc_ms: i64,
    branch: Option<String>,
    same_branch: bool,
    relation: Relation,
    pending: Option<u32>,
    unsent: Option<u32>,
}

fn shown(path: &Path) -> String {
    project_git::display_path(path).to_owned()
}

impl Workspace {
    fn paired(&self) -> Vec<Peer> {
        self.0
            .net
            .get()
            .and_then(|net| net.peers())
            .unwrap_or_default()
    }

    pub(crate) fn overview(&self) -> Result<Overview, Problem> {
        let peers = self.paired();
        let find = |id: &str| peers.iter().find(|peer| peer.fingerprint == id);
        let mut spaces = Vec::new();
        let all = store::spaces(&*self.db()?)?;
        for space in &all {
            let id = &space.root.id;
            let halt = held(&self.0.halts).get(id).copied();
            let db = self.db()?;
            let links = store::links(&db, id)?
                .into_iter()
                .filter_map(|link| {
                    let peer = find(&link.peer)?;
                    Some(LinkView {
                        name: peer.name.clone(),
                        responding: peer.responding,
                        supported: peer.supported,
                        allowed: peer.allowed,
                        progress: self.progress(id, &link.peer),
                        state: link
                            .state
                            .as_deref()
                            .and_then(|state| serde_json::from_str(state).ok()),
                        peer: link.peer,
                        sends: link.sends,
                        receives: link.receives,
                        started: link.started,
                        at_utc_ms: link.at,
                    })
                })
                .collect();
            let (files, bytes) = store::totals(&db, id)?;
            let (kept, kept_bytes) = store::kept_totals(&db, id)?;
            spaces.push(SpaceView {
                id: id.clone(),
                name: space.name.clone(),
                path: shown(&space.root.path),
                files,
                bytes,
                read_at_utc_ms: space.read_at,
                branch: space.branch.clone(),
                editor: space.editor,
                note: space.note.clone(),
                paused: space.paused,
                largest: space.largest,
                missing: space.missing,
                halt,
                skipped: space.skipped.clone(),
                links,
                conflicts: store::conflicts(&db, id)?.len() as u32,
                kept,
                kept_bytes,
                shelf: store::shelf(&db, id)?.into_iter().map(Into::into).collect(),
            });
        }
        let offers = store::offers(&*self.db()?)?
            .into_iter()
            .filter_map(|(peer, offer, at)| {
                let peer = find(&peer)?;
                Some(OfferView {
                    peer: peer.fingerprint.clone(),
                    peer_name: peer.name.clone(),
                    responding: peer.responding,
                    received_at_utc_ms: at,
                    joined: all.iter().any(|space| space.root.id == offer.id),
                    offer,
                })
            })
            .collect();
        Ok(Overview {
            spaces,
            offers,
            peers: peers
                .into_iter()
                .map(|peer| PeerView {
                    fingerprint: peer.fingerprint,
                    name: peer.name,
                    responding: peer.responding,
                    supported: peer.supported,
                })
                .collect(),
        })
    }

    pub(crate) fn details(&self, id: &str) -> Result<Details, Problem> {
        let space = self.space(id)?;
        let db = self.db()?;
        let excluded = store::choices(&db, id, Choice::Excluded)?;
        let mut folders: Vec<FolderView> = scan::folders(&space.root.path)
            .into_iter()
            .map(|path| FolderView {
                included: !excluded.iter().any(|(key, _)| *key == rules::key(&path)),
                path,
            })
            .collect();
        // Uma pasta que só existe no outro computador continua podendo voltar.
        for (key, path) in excluded {
            if !folders.iter().any(|folder| rules::key(&folder.path) == key) {
                folders.push(FolderView {
                    path,
                    included: false,
                });
            }
        }
        folders.sort_by_cached_key(|folder| rules::key(&folder.path));
        let conflicts = store::conflicts(&db, id)?
            .into_iter()
            .map(|clash| {
                let here = store::file(&db, id, &clash.key)?;
                Ok(ConflictView {
                    here_bytes: here
                        .filter(|entry| entry.known.hash.is_some())
                        .map(|entry| entry.known.size),
                    there_bytes: clash.theirs.hash.is_some().then_some(clash.theirs.size),
                    id: clash.id,
                    path: clash.theirs.path,
                    peer: clash.peer,
                    at_utc_ms: clash.at,
                })
            })
            .collect::<store::Sql<_>>()?;
        Ok(Details {
            folders,
            skipped: store::skipped(&db, id)?
                .into_iter()
                .map(|(path, reason)| SkippedView { path, reason })
                .collect(),
            allowed: store::choices(&db, id, Choice::Allowed)?
                .into_iter()
                .map(|(_, path)| path)
                .collect(),
            conflicts,
            kept: store::kept(&db, id, LIST)?
                .into_iter()
                .map(|item| KeptView {
                    id: item.id,
                    path: item.path,
                    size: item.size,
                    reason: item.reason,
                    peer: item.peer,
                    at_utc_ms: item.at,
                })
                .collect(),
            history: store::history(&db, id, LIST)?
                .into_iter()
                .map(|event| EventView {
                    at_utc_ms: event.at,
                    peer: event.peer,
                    kind: event.kind,
                    path: event.path,
                })
                .collect(),
        })
    }

    /// `None` quando a pasta não é um repositório que o Git daqui possa ler.
    pub(crate) fn git(&self, id: &str) -> Result<Option<GitView>, Problem> {
        let space = self.space(id)?;
        self.ground(&space)?;
        let Some(glance) = project_git::glance(&space.root.path, &self.reach(&space)?) else {
            return Ok(None);
        };
        let here: Vec<String> = glance
            .commits
            .iter()
            .map(|(hash, _)| hash.clone())
            .collect();
        let peers = self.paired();
        let others = store::offers(&*self.db()?)?
            .into_iter()
            .filter(|(_, offer, _)| offer.id == id)
            .filter_map(|(peer, offer, at)| {
                let peer = peers.iter().find(|item| item.fingerprint == peer)?;
                let git = offer.context.git?;
                Some(OtherGit {
                    peer: peer.fingerprint.clone(),
                    name: peer.name.clone(),
                    received_at_utc_ms: at,
                    same_branch: git.branch == glance.branch,
                    relation: relation(&here, &git.commits),
                    branch: git.branch,
                    pending: git.pending,
                    unsent: git.unsent,
                })
            })
            .collect();
        Ok(Some(GitView {
            branch: glance.branch,
            pending: glance.pending,
            unsent: glance.unsent,
            behind: glance.behind,
            commits: glance
                .commits
                .into_iter()
                .take(10)
                .map(|(hash, subject)| CommitView {
                    hash: hash.chars().take(8).collect(),
                    subject,
                })
                .collect(),
            others,
        }))
    }
}
