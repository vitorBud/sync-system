//! A sincronização. Cada computador só grava na própria pasta: ele pergunta o que o outro tem,
//! compara e busca o que falta. O arquivo que estava no lugar vai para a área recuperável.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Seek, SeekFrom},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use ring::digest::{digest, SHA256};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    git,
    ground::{self, Ground},
    held,
    merge::{step, Known, Step, Version},
    now,
    rules::{acceptable, key, Skip},
    scan::{self, Failure, Rules},
    store::{self, Choice, Clash, Entry, Kept, Shared, Space, Swap},
    wire::{Answer, Ask, Halt, Look, FILES},
    Problem, Workspace,
};
use crate::storage::disk;

/// Uma gravação mais nova do que isto ainda pode mudar sem mudar a data.
const SETTLED_NS: i64 = 2_000_000_000;
/// Espaço que sempre sobra no disco.
const MARGIN: u64 = 512 << 20;
/// Quanto esperar a leitura da pasta no outro computador.
const READING: Duration = Duration::from_secs(90);

/// O que a troca com um computador faria, ou fez.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    pub(super) receive: u32,
    pub(super) receive_bytes: u64,
    pub(super) replace: u32,
    pub(super) delete: u32,
    pub(super) conflicts: u32,
    pub(super) same: u32,
    /// Só existem aqui.
    pub(super) only_here: u32,
    /// Vieram com um nome, tamanho ou tipo que este computador não aceita.
    pub(super) refused: u32,
}

/// Como está a troca com um computador.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum State {
    /// A primeira execução espera a pessoa conferir.
    Preview {
        plan: Plan,
    },
    /// O que o outro computador tinha já está aqui. `left` ficou para a próxima tentativa.
    Done {
        received: u32,
        left: u32,
    },
    /// Muitas exclusões de uma vez esperam uma decisão.
    Deletions {
        count: u32,
        total: u32,
        set: String,
    },
    Branches {
        here: String,
        there: String,
    },
    Halted {
        there: bool,
        reason: Halt,
    },
    Denied,
    NoSpace,
    TooMany,
    Interrupted,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Pick {
    Mine,
    Theirs,
    Both,
}

/// Quando tantas exclusões juntas parecem um engano.
fn massive(count: usize, total: usize) -> bool {
    count >= 200 || count >= 10 && count * 4 >= total || count >= 3 && count == total
}

fn partial_name(space: &str, key: &str, hash: &str) -> String {
    let seed = digest(&SHA256, format!("{space}\0{key}\0{hash}").as_bytes());
    let hex: String = seed.as_ref()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!(".sync-partial-{hex}")
}

/// A data de modificação já é antiga o bastante para uma mudança posterior aparecer nela?
fn settled(stamp: String, modified: i64) -> Option<String> {
    let now = now().saturating_mul(1_000_000);
    (modified < now.saturating_sub(SETTLED_NS)).then_some(stamp)
}

/// Compara sem a data de mudança do registro, que uma troca de nome altera.
fn same_file(a: &str, b: &str) -> bool {
    let parts = |stamp: &str| -> Vec<String> { stamp.split(':').map(str::to_owned).collect() };
    let (a, b) = (parts(a), parts(b));
    a.len() == 4 && b.len() == 4 && a[0] == b[0] && a[1] == b[1] && a[3] == b[3]
}

/// O que impediu a troca de um arquivo. Os outros seguem.
#[derive(Debug, PartialEq)]
enum Left {
    /// Mudou aqui depois da leitura.
    Changed,
    /// Aberto por outro programa, ou o sistema recusou.
    Refused,
    Problem(Problem),
}

impl From<rusqlite::Error> for Left {
    fn from(_: rusqlite::Error) -> Self {
        Self::Problem(Problem::Unavailable)
    }
}
impl From<Problem> for Left {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}
impl From<io::Error> for Left {
    fn from(_: io::Error) -> Self {
        Self::Refused
    }
}

struct Todo {
    key: String,
    local: Option<Entry>,
    remote: Known,
    step: Step,
}

fn summary(todo: &[Todo], local: &HashMap<String, Entry>, refused: u32, listed: &[String]) -> Plan {
    let mut plan = Plan {
        refused,
        ..Plan::default()
    };
    for item in todo {
        match item.step {
            Step::Take => {
                plan.receive += 1;
                plan.receive_bytes += item.remote.size;
                if item.local.as_ref().is_some_and(|e| e.known.hash.is_some()) {
                    plan.replace += 1;
                }
            }
            Step::Delete => plan.delete += 1,
            Step::Conflict => plan.conflicts += 1,
            _ => {}
        }
        if item
            .local
            .as_ref()
            .is_some_and(|e| e.known.hash.is_some() && e.known.hash == item.remote.hash)
        {
            plan.same += 1;
        }
    }
    let listed: std::collections::HashSet<_> = listed.iter().collect();
    plan.only_here = local
        .iter()
        .filter(|(key, entry)| entry.known.hash.is_some() && !listed.contains(key))
        .count() as u32;
    plan
}

/// Identifica um conjunto exato de exclusões. Uma a mais pede uma nova confirmação.
fn set_of(todo: &[Todo]) -> String {
    let mut lines: Vec<_> = todo
        .iter()
        .filter(|item| item.step == Step::Delete)
        .map(|item| {
            let version = serde_json::to_string(&item.remote.version).unwrap_or_default();
            format!("{}\0{version}\n", item.key)
        })
        .collect();
    lines.sort_unstable();
    digest(&SHA256, lines.concat().as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Workspace {
    pub(super) fn space(&self, id: &str) -> Result<Space, Problem> {
        store::find(&*self.db()?, id)?.ok_or(Problem::NotFound)
    }

    /// A pasta do workspace, conferida agora.
    pub(super) fn ground(&self, space: &Space) -> Result<Ground, Problem> {
        space
            .root
            .check(&self.home()?.path)
            .map_err(Problem::Folder)?;
        Ground::open(&space.root.path).map_err(|_| Problem::Folder(super::Refusal::Unavailable))
    }

    // Leitura.

    /// Lê a pasta e registra o que mudou. `missing` diz o que fazer com um sumiço grande:
    /// `None` para e pergunta, `Some(true)` confirma as exclusões e `Some(false)` traz de volta.
    pub(super) fn read(&self, id: &str, missing: Option<bool>) -> Result<(), Problem> {
        let _turn = held(&self.0.turn);
        let result = self.read_now(id, missing);
        let halt = match &result {
            Err(Problem::GitBusy) => Some(Halt::GitBusy),
            Err(Problem::Folder(_) | Problem::TooManyFiles) => Some(Halt::Unavailable),
            _ => None,
        };
        let mut halts = held(&self.0.halts);
        let before = match halt {
            Some(halt) => halts.insert(id.to_owned(), halt),
            None => halts.remove(id),
        };
        drop(halts);
        if before != halt {
            (self.0.changed)();
        }
        result
    }

    fn read_now(&self, id: &str, missing: Option<bool>) -> Result<(), Problem> {
        let space = self.space(id)?;
        let ground = self.ground(&space)?;
        self.recover(&space, &ground)?;
        let pulse = git::pulse(&space.root.path);
        if pulse.busy {
            return Err(Problem::GitBusy);
        }
        let (rules, known) = {
            let db = self.db()?;
            let only_keys = |kind| -> Result<Vec<String>, Problem> {
                let all = store::choices(&db, id, kind)?;
                Ok(all.into_iter().map(|(key, _)| key).collect())
            };
            let rules = Rules {
                largest: space.largest,
                excluded: only_keys(Choice::Excluded)?,
                allowed: only_keys(Choice::Allowed)?.into_iter().collect(),
            };
            (rules, store::files(&db, id)?)
        };
        let mut walk =
            scan::walk(&space.root.path, &rules, &self.0.stop).map_err(
                |failure| match failure {
                    Failure::Stopped => Problem::Stopped,
                    Failure::Unavailable => Problem::Folder(super::Refusal::Unavailable),
                    Failure::TooMany => Problem::TooManyFiles,
                },
            )?;
        let mut changes = Vec::new();
        for (key, found) in std::mem::take(&mut walk.files) {
            let entry = known.get(&key);
            if entry.is_some_and(|entry| {
                entry.known.path == found.path
                    && entry.known.hash.is_some()
                    && entry.stamp.as_ref() == Some(&found.stamp)
            }) {
                walk.seen.insert(key);
                continue;
            }
            let reading = match ground.hash(&found.path, &self.0.stop) {
                Ok(reading) => reading,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                    return Err(Problem::Stopped)
                }
                // Mudou no meio da leitura ou está em uso. A próxima leitura resolve.
                Err(error) => {
                    walk.seen.insert(key);
                    if error.kind() != io::ErrorKind::InvalidData {
                        walk.skipped.insert(found.path, Skip::Unreadable);
                    }
                    continue;
                }
            };
            let same = entry.is_some_and(|e| e.known.hash.as_ref() == Some(&reading.hash));
            if let Some(reason) = reading.found.filter(|reason| {
                !same && (*reason != Skip::Suspect || !rules.allowed.contains(&key))
            }) {
                walk.leave_out(found.path, reason);
                continue;
            }
            walk.seen.insert(key.clone());
            let stamp = settled(reading.stamp, found.modified);
            let renamed = entry.is_some_and(|e| e.known.path != found.path);
            let version = match entry {
                Some(entry) if same && !renamed => Some(entry.known.version.clone()),
                _ => None,
            };
            changes.push((
                key,
                found.path,
                Some(reading.hash),
                found.size,
                version,
                stamp,
            ));
        }
        let gone: Vec<_> = known
            .iter()
            .filter(|(key, entry)| entry.known.hash.is_some() && walk.proves_missing(key))
            .collect();
        let live = known.values().filter(|e| e.known.hash.is_some()).count();
        // Trocar de branch explica arquivos que somem. O outro computador só recebe a mudança
        // quando estiver na mesma branch.
        let switched = space.read_at.is_some() && space.branch != pulse.branch;
        let hold = missing.is_none() && !switched && massive(gone.len(), live);
        // Uma operação do Git que começou durante a leitura deixa a lista pela metade.
        let after = git::pulse(&space.root.path);
        if after.busy || after.branch != pulse.branch {
            return Err(Problem::GitBusy);
        }

        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut touched = !changes.is_empty();
        for (key, path, hash, size, version, stamp) in changes {
            let version = match version {
                Some(version) => version,
                None => {
                    let base = known.get(&key).map(|entry| entry.known.version.clone());
                    base.unwrap_or_default()
                        .with(&space.replica, store::write_number(&tx, id)?)
                }
            };
            let file = Known {
                path,
                hash,
                size,
                version,
            };
            store::put(&tx, id, &key, &file, stamp.as_deref())?;
        }
        let mut waiting = 0;
        if hold {
            waiting = gone.len() as u32;
        } else {
            touched |= !gone.is_empty();
            for (key, entry) in gone {
                if missing == Some(false) {
                    // Sem registro aqui, a versão do outro computador volta.
                    store::drop_file(&tx, id, key)?;
                    continue;
                }
                let file = Known {
                    path: entry.known.path.clone(),
                    hash: None,
                    size: 0,
                    version: entry
                        .known
                        .version
                        .clone()
                        .with(&space.replica, store::write_number(&tx, id)?),
                };
                store::put(&tx, id, key, &file, None)?;
            }
        }
        store::read(
            &tx,
            id,
            pulse.branch.as_deref(),
            waiting,
            &walk.skipped,
            now(),
        )?;
        tx.commit()?;
        drop(db);
        if touched || waiting != space.missing || space.read_at.is_none() {
            (self.0.changed)();
        }
        Ok(())
    }

    // Trocas de arquivo.

    /// Termina ou desfaz o que uma queda deixou pela metade.
    fn recover(&self, space: &Space, ground: &Ground) -> Result<(), Problem> {
        let id = &space.root.id;
        let unfinished = store::unfinished(&*self.db()?, id)?;
        for swap in unfinished {
            let moved = swap
                .kept
                .as_ref()
                .is_some_and(|(id, path, _)| ground.has_kept(id, path));
            let waiting = swap
                .partial
                .as_deref()
                .is_some_and(|name| ground.has_partial(name));
            if swap.kept.is_some() && !moved {
                // O arquivo antigo não chegou a sair do lugar. A próxima troca começa do zero.
                store::end(&*self.db()?, id, &swap.key)?;
                continue;
            }
            let placed = match (&swap.partial, waiting) {
                (Some(name), true) => ground.place(name, &swap.file.path).is_ok(),
                // Sem o parcial, ou ele já virou o arquivo ou não havia nada para colocar.
                (Some(_), false) => ground.stamp(&swap.file.path).is_ok_and(|s| s.is_some()),
                (None, _) => true,
            };
            let mut db = self.db()?;
            let tx = db.transaction()?;
            if placed {
                // Sem carimbo, a próxima leitura confere o conteúdo de novo.
                self.finish(&tx, id, &swap, None)?;
            } else {
                if let Some((kept, path, size)) = &swap.kept {
                    // Algo novo ocupou o lugar. O antigo continua recuperável.
                    let item = kept_item(kept, id, path, *size, "replaced", swap.peer.as_deref());
                    store::add_kept(&tx, &item)?;
                }
                store::end(&tx, id, &swap.key)?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    fn finish(
        &self,
        db: &Connection,
        space: &str,
        swap: &Swap,
        stamp: Option<&str>,
    ) -> store::Sql<()> {
        let peer = swap.peer.as_deref();
        store::put(db, space, &swap.key, &swap.file, stamp)?;
        if let Some((id, path, size)) = &swap.kept {
            let reason = if swap.file.hash.is_some() {
                "replaced"
            } else {
                "deleted"
            };
            store::add_kept(db, &kept_item(id, space, path, *size, reason, peer))?;
        }
        store::end(db, space, &swap.key)?;
        let kind = match (&swap.file.hash, &swap.kept) {
            (None, _) => "deleted",
            (Some(_), Some(_)) => "updated",
            (Some(_), None) => "received",
        };
        store::note(db, space, peer, kind, Some(&swap.file.path), now())
    }

    /// Coloca uma versão no lugar da que está aqui. A atual sai antes para a área recuperável, e
    /// só se ainda for a que foi comparada.
    fn swap(
        &self,
        id: &str,
        ground: &Ground,
        key: &str,
        expected: Option<&Entry>,
        file: Known,
        partial: Option<String>,
        peer: Option<&str>,
    ) -> Result<(), Left> {
        let current = store::file(&*self.db()?, id, key)?;
        if current.as_ref().map(|entry| &entry.known) != expected.map(|entry| &entry.known) {
            return Err(Left::Changed);
        }
        let old = current.filter(|entry| entry.known.hash.is_some());
        let mut before = None;
        if let Some(old) = &old {
            let here = ground.stamp(&old.known.path)?.ok_or(Left::Changed)?;
            if old.stamp.as_ref() != Some(&here) {
                let reading = ground
                    .hash(&old.known.path, &self.0.stop)
                    .map_err(|_| Left::Changed)?;
                if Some(&reading.hash) != old.known.hash.as_ref() {
                    return Err(Left::Changed);
                }
            }
            before = Some(here);
        } else if ground.metadata(&file.path)?.is_some() {
            // Existe algo no lugar que ficou de fora da leitura.
            return Err(Left::Changed);
        }
        let swap = Swap {
            key: key.to_owned(),
            partial,
            kept: old.as_ref().map(|old| {
                let id = Uuid::new_v4().to_string();
                (id, old.known.path.clone(), old.known.size)
            }),
            peer: peer.map(str::to_owned),
            file,
        };
        store::begin(&*self.db()?, id, &swap)?;
        let undo = |left: Left| -> Result<(), Left> {
            store::end(&*self.db()?, id, key)?;
            Err(left)
        };
        if let Some((kept, path, _)) = &swap.kept {
            if ground.keep(path, kept).is_err() {
                return undo(Left::Refused);
            }
            // Outro programa pode ter gravado entre a conferência e a troca de nome.
            let place = ground.kept(kept, path);
            let now = fs::symlink_metadata(&place).map(|meta| ground::stamp(&place, &meta));
            if !matches!((&now, &before), (Ok(now), Some(before)) if same_file(now, before)) {
                ground.bring_back(kept, path, path)?;
                return undo(Left::Changed);
            }
        }
        if let Some(name) = &swap.partial {
            if ground.place(name, &swap.file.path).is_err() {
                if let Some((kept, path, _)) = &swap.kept {
                    ground.bring_back(kept, path, path)?;
                }
                return undo(Left::Refused);
            }
        } else {
            ground.tidy(&swap.file.path);
        }
        let mut db = self.db()?;
        let tx = db.transaction()?;
        self.finish(&tx, id, &swap, None)?;
        tx.commit()?;
        Ok(())
    }

    // Uma rodada com um computador.

    pub(super) fn round(&self, id: &str, peer: &str) -> Result<State, Problem> {
        let link = store::link(&*self.db()?, id, peer)?
            .filter(|link| link.receives)
            .ok_or(Problem::NotFound)?;
        let halted = |there, reason| Ok(State::Halted { there, reason });
        match self.read(id, None) {
            Err(Problem::GitBusy) => return halted(false, Halt::GitBusy),
            Err(Problem::Folder(_)) => return halted(false, Halt::Unavailable),
            Err(Problem::TooManyFiles) => return Ok(State::TooMany),
            other => other?,
        }
        let space = self.space(id)?;
        if space.missing > 0 {
            return halted(false, Halt::Decision);
        }
        let net = self.0.net.get().ok_or(Problem::Offline)?;
        let mut line = net.open(peer).map_err(|_| Problem::Offline)?;
        let look = match self.look(&mut *line, id)? {
            Ok(look) => look,
            Err(state) => return Ok(state),
        };
        if let Some(reason) = look.halt {
            return halted(true, reason);
        }
        if let (Some(here), Some(there)) = (&space.branch, &look.branch) {
            if here != there {
                return Ok(State::Branches {
                    here: here.clone(),
                    there: there.clone(),
                });
            }
        }
        let mut remote = Vec::new();
        let mut after = None;
        loop {
            match line.ask(&Ask::List {
                space: id.to_owned(),
                after: after.clone(),
            })? {
                Answer::List { files, next } => {
                    remote.extend(files);
                    // Exclusões antigas também ocupam a lista.
                    if remote.len() > FILES * 2 {
                        return Ok(State::TooMany);
                    }
                    if next.is_some() && next <= after {
                        return Err(Problem::Offline);
                    }
                    match next {
                        Some(next) => after = Some(next),
                        None => break,
                    }
                }
                Answer::Denied => return Ok(State::Denied),
                _ => return Err(Problem::Offline),
            }
        }
        let (mut todo, local, refused, listed) = self.compare(&space, remote)?;
        let plan = summary(&todo, &local, refused, &listed);
        if !link.started {
            return Ok(State::Preview { plan });
        }
        let live = local.values().filter(|e| e.known.hash.is_some()).count();
        if massive(plan.delete as usize, live) {
            let set = set_of(&todo);
            if link.accepted.as_deref() == Some(&*format!("keep:{set}")) {
                self.hold_on_to(&space, &mut todo)?;
            } else if link.accepted.as_deref() != Some(&*format!("delete:{set}")) {
                return Ok(State::Deletions {
                    count: plan.delete,
                    total: live as u32,
                    set,
                });
            }
        }
        let free = disk::space(&space.root.path, false).map_or(u64::MAX, |space| space.free);
        if plan.receive_bytes > 0 && plan.receive_bytes.saturating_add(MARGIN) > free {
            return Ok(State::NoSpace);
        }
        let state = self.apply(&space, peer, &mut *line, todo, &plan)?;
        store::accept(&*self.db()?, id, peer, None)?;
        Ok(state)
    }

    /// Espera o outro computador ler a própria pasta, para comparar com o que há lá agora.
    fn look(&self, line: &mut dyn super::Line, id: &str) -> Result<Result<Look, State>, Problem> {
        let end = Instant::now() + READING;
        let mut first = None;
        loop {
            let answer = line.ask(&Ask::Look {
                space: id.to_owned(),
            })?;
            let look = match answer {
                Answer::Look { look } if look.valid() => look,
                Answer::Denied => return Ok(Err(State::Denied)),
                _ => return Err(Problem::Offline),
            };
            let start = *first.get_or_insert(look.reads);
            // Um a mais pode ser uma leitura que começou antes deste pedido.
            if look.reads >= start + 2 || look.halt.is_some() && look.reads == start {
                return Ok(Ok(look));
            }
            if Instant::now() > end || self.0.stop.load(Ordering::Acquire) {
                return Err(Problem::Offline);
            }
            thread::sleep(self.0.pace);
        }
    }

    #[allow(clippy::type_complexity)]
    fn compare(
        &self,
        space: &Space,
        remote: Vec<Known>,
    ) -> Result<(Vec<Todo>, HashMap<String, Entry>, u32, Vec<String>), Problem> {
        let id = &space.root.id;
        let (mut local, excluded) = {
            let db = self.db()?;
            let excluded = store::choices(&db, id, Choice::Excluded)?;
            (store::files(&db, id)?, excluded)
        };
        let rules = Rules {
            largest: space.largest,
            excluded: excluded.into_iter().map(|(key, _)| key).collect(),
            allowed: Default::default(),
        };
        let (mut todo, mut refused, mut listed) = (Vec::new(), 0, Vec::new());
        let mut seen = std::collections::HashSet::new();
        for remote in remote {
            let key = key(&remote.path);
            if !remote.valid() || !seen.insert(key.clone()) {
                return Err(Problem::Offline);
            }
            if rules.excludes(&key) {
                continue;
            }
            listed.push(key.clone());
            if !acceptable(&remote.path) || remote.size > space.largest {
                refused += u32::from(remote.hash.is_some());
                continue;
            }
            let entry = local.get(&key).cloned();
            let step = step(
                entry.as_ref().map(|entry| &entry.known),
                &remote,
                &space.replica,
                space.written,
            );
            todo.push(Todo {
                key,
                local: entry,
                remote,
                step,
            });
        }
        local.retain(|key, _| !rules.excludes(key));
        let order = |step| match step {
            Step::Nothing => 0,
            Step::Join => 1,
            Step::Recase => 2,
            Step::Delete => 3,
            Step::Take => 4,
            Step::Conflict => 5,
        };
        todo.sort_by_key(|item| order(item.step));
        Ok((todo, local, refused, listed))
    }

    /// A pessoa quis ficar com os arquivos que o outro computador excluiu. Uma versão nova daqui
    /// os leva de volta para lá.
    fn hold_on_to(&self, space: &Space, todo: &mut [Todo]) -> Result<(), Problem> {
        let id = &space.root.id;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        for item in todo.iter_mut().filter(|item| item.step == Step::Delete) {
            let Some(entry) = &item.local else { continue };
            let mut file = entry.known.clone();
            file.version = file
                .version
                .join(&item.remote.version)
                .with(&space.replica, store::write_number(&tx, id)?);
            store::put(&tx, id, &item.key, &file, entry.stamp.as_deref())?;
            item.step = Step::Nothing;
        }
        tx.commit()?;
        Ok(())
    }

    fn apply(
        &self,
        space: &Space,
        peer: &str,
        line: &mut dyn super::Line,
        todo: Vec<Todo>,
        plan: &Plan,
    ) -> Result<State, Problem> {
        let id = &space.root.id;
        let work = |item: &Todo| matches!(item.step, Step::Take | Step::Conflict);
        let total = todo.iter().filter(|item| work(item)).count() as u32;
        let working = self.working(id, peer, total, plan.receive_bytes);
        let (mut received, mut left) = (0, 0);
        let mut open: Vec<Clash> = {
            let all = store::conflicts(&*self.db()?, id)?;
            all.into_iter().filter(|item| item.peer == peer).collect()
        };
        for item in todo {
            if working.stop.load(Ordering::Acquire) || self.0.stop.load(Ordering::Acquire) {
                return Ok(State::Interrupted);
            }
            let known = open
                .iter()
                .position(|clash| clash.key == item.key)
                .map(|at| open.swap_remove(at));
            if item.step == Step::Conflict
                && known
                    .as_ref()
                    .is_some_and(|known| known.theirs == item.remote)
            {
                // Esta versão já está guardada, à espera da escolha.
                continue;
            }
            // A pasta pode ter mudado de branch ou entrado numa operação do Git.
            let pulse = git::pulse(&space.root.path);
            if item.step != Step::Nothing && (pulse.busy || pulse.branch != space.branch) {
                return Ok(State::Halted {
                    there: false,
                    reason: Halt::GitBusy,
                });
            }
            let result = self.one(space, peer, line, &item, &working.stop);
            match result {
                Ok(()) => {
                    received += u32::from(work(&item));
                    if let Some(known) = known {
                        self.close_conflict(space, &known)?;
                    }
                    if work(&item) {
                        self.advance(id, peer, item.remote.size);
                    }
                }
                Err(Left::Problem(problem)) => return Err(problem),
                Err(_) => left += 1,
            }
        }
        // O outro computador não tem mais a versão que estava em conflito.
        for known in open {
            self.close_conflict(space, &known)?;
        }
        Ok(State::Done { received, left })
    }

    fn one(
        &self,
        space: &Space,
        peer: &str,
        line: &mut dyn super::Line,
        item: &Todo,
        stop: &AtomicBool,
    ) -> Result<(), Left> {
        let id = &space.root.id;
        let old = item.local.as_ref().map(|entry| &entry.known.version);
        let mut file = item.remote.clone();
        if let Some(old) = old {
            file.version = file.version.join(old);
        }
        match item.step {
            Step::Nothing => Ok(()),
            Step::Join => {
                let _turn = held(&self.0.turn);
                let db = self.db()?;
                let current = store::file(&db, id, &item.key)?;
                if current != item.local {
                    return Err(Left::Changed);
                }
                if let Some(entry) = &item.local {
                    file.path.clone_from(&entry.known.path);
                }
                let stamp = current.and_then(|entry| entry.stamp);
                store::put(&db, id, &item.key, &file, stamp.as_deref())?;
                Ok(())
            }
            Step::Recase => {
                let _turn = held(&self.0.turn);
                let ground = self.ground(space)?;
                let entry = item.local.as_ref().ok_or(Left::Changed)?;
                if store::file(&*self.db()?, id, &item.key)?.as_ref() != Some(entry) {
                    return Err(Left::Changed);
                }
                ground.recase(&entry.known.path, &file.path)?;
                let db = self.db()?;
                store::put(&db, id, &item.key, &file, None)?;
                store::note(&db, id, Some(peer), "renamed", Some(&file.path), now())?;
                Ok(())
            }
            Step::Delete => {
                let _turn = held(&self.0.turn);
                let ground = self.ground(space)?;
                self.swap(
                    id,
                    &ground,
                    &item.key,
                    item.local.as_ref(),
                    file,
                    None,
                    Some(peer),
                )
            }
            Step::Take => {
                let ground = self.ground(space)?;
                let name = self.fetch(space, &ground, line, item, stop)?;
                let _turn = held(&self.0.turn);
                let result = self.swap(
                    id,
                    &ground,
                    &item.key,
                    item.local.as_ref(),
                    file,
                    Some(name.clone()),
                    Some(peer),
                );
                if result.is_err() {
                    ground.discard(&name);
                }
                result
            }
            Step::Conflict => {
                let ground = self.ground(space)?;
                let clash = Clash {
                    id: Uuid::new_v4().to_string(),
                    space: id.clone(),
                    key: item.key.clone(),
                    peer: peer.to_owned(),
                    theirs: item.remote.clone(),
                    at: now(),
                };
                if item.remote.hash.is_some() {
                    let name = self.fetch(space, &ground, line, item, stop)?;
                    let _turn = held(&self.0.turn);
                    ground.keep_partial(&name, &clash.id, &item.remote.path)?;
                }
                let mut db = self.db()?;
                let tx = db.transaction()?;
                // Uma versão mais nova do outro lado toma o lugar da que esperava a escolha.
                if let Some(before) = store::conflicts(&tx, id)?
                    .into_iter()
                    .find(|known| known.key == clash.key && known.peer == peer)
                {
                    self.retire(&tx, &before)?;
                }
                store::add_conflict(&tx, &clash)?;
                let path = Some(&*clash.theirs.path);
                store::note(&tx, id, Some(peer), "conflict", path, now())?;
                tx.commit()?;
                Ok(())
            }
        }
    }

    /// Busca uma versão exata e confere o conteúdo no disco daqui.
    fn fetch(
        &self,
        space: &Space,
        ground: &Ground,
        line: &mut dyn super::Line,
        item: &Todo,
        stop: &AtomicBool,
    ) -> Result<String, Left> {
        let id = &space.root.id;
        let hash = item.remote.hash.clone().ok_or(Left::Changed)?;
        let name = partial_name(id, &item.key, &hash);
        let mut partial = ground.partial(&name)?;
        let ask = Ask::File {
            space: id.clone(),
            key: item.key.clone(),
            hash: hash.clone(),
            blocks: Vec::new(),
        };
        // Uma queda aqui mantém o parcial, e a próxima rodada continua dele.
        let whole = line
            .fetch(ask, item.remote.size, &mut partial, stop)
            .map_err(|_| Left::Problem(Problem::Offline))?;
        if !whole {
            drop(partial);
            ground.discard(&name);
            return Err(Left::Changed);
        }
        partial.seek(SeekFrom::Start(0))?;
        let (found, reason) = ground::digest(&mut partial, stop)?;
        // Uma chave privada não entra, mesmo que o outro computador a tenha deixado passar.
        if found != hash || reason == Some(Skip::Secret) {
            drop(partial);
            ground.discard(&name);
            return Err(Left::Changed);
        }
        self.permissions(ground, item, &partial);
        Ok(name)
    }

    /// Mantém as permissões do arquivo que sai. Um arquivo novo nunca chega executável.
    fn permissions(&self, ground: &Ground, item: &Todo, partial: &File) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let old = item
                .local
                .as_ref()
                .filter(|entry| entry.known.hash.is_some())
                .and_then(|entry| ground.metadata(&entry.known.path).ok().flatten());
            let mode = old.map_or(0o644, |meta| meta.mode() & 0o777);
            let _ = partial.set_permissions(fs::Permissions::from_mode(mode));
        }
        #[cfg(not(unix))]
        let _ = (ground, item, partial);
    }

    /// A versão que esperava uma escolha passa para a área recuperável.
    fn retire(&self, db: &Connection, clash: &Clash) -> store::Sql<()> {
        store::drop_conflict(db, &clash.id)?;
        if clash.theirs.hash.is_some() {
            let item = kept_item(
                &clash.id,
                &clash.space,
                &clash.theirs.path,
                clash.theirs.size,
                "refused",
                Some(&clash.peer),
            );
            store::add_kept(db, &item)?;
        }
        Ok(())
    }

    fn close_conflict(&self, space: &Space, clash: &Clash) -> Result<(), Problem> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        if store::conflict(&tx, &clash.id)?.is_some() {
            self.retire(&tx, clash)?;
            store::note(
                &tx,
                &space.root.id,
                Some(&clash.peer),
                "settled",
                Some(&clash.theirs.path),
                now(),
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // Decisões da pessoa.

    pub(crate) fn resolve(&self, conflict: &str, pick: Pick) -> Result<(), Problem> {
        let clash = store::conflict(&*self.db()?, conflict)?.ok_or(Problem::NotFound)?;
        // Registra o que está na pasta agora, para a escolha valer sobre a versão certa.
        self.read(&clash.space, None)?;
        let _turn = held(&self.0.turn);
        let space = self.space(&clash.space)?;
        if space.missing > 0 {
            return Err(Problem::Undecided);
        }
        let ground = self.ground(&space)?;
        let id = &space.root.id;
        let entry = store::file(&*self.db()?, id, &clash.key)?;
        let version = entry
            .as_ref()
            .map_or_else(Version::default, |entry| entry.known.version.clone())
            .join(&clash.theirs.version);
        let stored = |name: &str| -> Result<(), Problem> {
            // Uma cópia, para a original só sair da área depois que tudo estiver no lugar.
            let mut from = disk::open(&ground.kept(&clash.id, &clash.theirs.path))
                .map_err(|_| Problem::NotFound)?;
            let mut to = ground.partial(name).map_err(|_| Problem::Disk)?;
            to.set_len(0).map_err(|_| Problem::Disk)?;
            io::copy(&mut from, &mut to).map_err(|_| Problem::Disk)?;
            to.sync_all().map_err(|_| Problem::Disk)?;
            to.seek(SeekFrom::Start(0)).map_err(|_| Problem::Disk)?;
            let (hash, _) = ground::digest(&mut to, &self.0.stop).map_err(|_| Problem::Disk)?;
            if Some(hash) != clash.theirs.hash {
                return Err(Problem::Disk);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = to.set_permissions(fs::Permissions::from_mode(0o644));
            }
            Ok(())
        };
        let name = partial_name(id, &clash.key, &clash.id);
        if pick == Pick::Theirs {
            let partial = match clash.theirs.hash {
                Some(_) => {
                    stored(&name)?;
                    Some(name.clone())
                }
                None => None,
            };
            let file = Known {
                version,
                ..clash.theirs.clone()
            };
            let peer = Some(&*clash.peer);
            let done = if file.hash.is_none() && entry.is_none() {
                Ok(())
            } else {
                self.swap(id, &ground, &clash.key, entry.as_ref(), file, partial, peer)
            };
            if let Err(left) = done {
                ground.discard(&name);
                return Err(match left {
                    Left::Problem(problem) => problem,
                    _ => Problem::InUse,
                });
            }
        } else {
            if pick == Pick::Both && clash.theirs.hash.is_some() {
                stored(&name)?;
                let target = other_name(&ground, &clash.theirs.path).ok_or(Problem::Disk)?;
                if ground.place(&name, &target).is_err() {
                    ground.discard(&name);
                    return Err(Problem::Disk);
                }
            }
            let mut file = entry.as_ref().map_or_else(
                || Known {
                    hash: None,
                    size: 0,
                    ..clash.theirs.clone()
                },
                |entry| entry.known.clone(),
            );
            let mut db = self.db()?;
            let tx = db.transaction()?;
            file.version = version.with(&space.replica, store::write_number(&tx, id)?);
            let stamp = entry.as_ref().and_then(|entry| entry.stamp.as_deref());
            store::put(&tx, id, &clash.key, &file, stamp)?;
            tx.commit()?;
        }
        let mut db = self.db()?;
        let tx = db.transaction()?;
        if pick == Pick::Mine {
            self.retire(&tx, &clash)?;
        } else {
            store::drop_conflict(&tx, &clash.id)?;
        }
        let kind = match pick {
            Pick::Mine => "keptMine",
            Pick::Theirs => "keptTheirs",
            Pick::Both => "keptBoth",
        };
        store::note(&tx, id, None, kind, Some(&clash.theirs.path), now())?;
        tx.commit()?;
        drop(db);
        if pick != Pick::Mine {
            let _ = ground.forget(&clash.id, &clash.theirs.path);
        }
        (self.0.changed)();
        Ok(())
    }

    /// Devolve um arquivo da área recuperável. Se o lugar estiver ocupado, usa outro nome.
    pub(crate) fn restore(&self, kept: &str) -> Result<String, Problem> {
        let _turn = held(&self.0.turn);
        let item = store::find_kept(&*self.db()?, kept)?.ok_or(Problem::NotFound)?;
        let space = self.space(&item.space)?;
        let ground = self.ground(&space)?;
        if !ground.has_kept(&item.id, &item.path) {
            store::drop_kept(&*self.db()?, &item.id)?;
            return Err(Problem::NotFound);
        }
        let free = matches!(ground.metadata(&item.path), Ok(None));
        let path = if free {
            item.path.clone()
        } else {
            other_name(&ground, &item.path).ok_or(Problem::Disk)?
        };
        ground
            .bring_back(&item.id, &item.path, &path)
            .map_err(|_| Problem::Disk)?;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        store::drop_kept(&tx, &item.id)?;
        store::note(&tx, &item.space, None, "restored", Some(&path), now())?;
        tx.commit()?;
        drop(db);
        (self.0.changed)();
        Ok(path)
    }

    /// A decisão sobre arquivos que sumiram daqui.
    pub(crate) fn settle_missing(&self, id: &str, delete: bool) -> Result<(), Problem> {
        if self.space(id)?.missing == 0 {
            return Err(Problem::NotFound);
        }
        self.read(id, Some(delete))?;
        let kind = if delete {
            "missingDeleted"
        } else {
            "missingRestored"
        };
        store::note(&*self.db()?, id, None, kind, None, now())?;
        self.hurry(id);
        Ok(())
    }

    /// A decisão sobre muitas exclusões vindas de outro computador.
    pub(crate) fn settle_deletions(
        &self,
        id: &str,
        peer: &str,
        set: &str,
        delete: bool,
    ) -> Result<(), Problem> {
        let db = self.db()?;
        let link: Shared = store::link(&db, id, peer)?.ok_or(Problem::NotFound)?;
        let shown = link
            .state
            .as_deref()
            .and_then(|text| serde_json::from_str(text).ok());
        // Só vale para o conjunto que estava na tela.
        if !matches!(&shown, Some(State::Deletions { set: known, .. }) if known == set) {
            return Err(Problem::Undecided);
        }
        let choice = if delete { "delete" } else { "keep" };
        store::accept(&db, id, peer, Some(&format!("{choice}:{set}")))?;
        let kind = if delete {
            "deletionsAccepted"
        } else {
            "deletionsRefused"
        };
        store::note(&db, id, Some(peer), kind, None, now())?;
        drop(db);
        self.hurry(id);
        Ok(())
    }
}

fn kept_item(
    id: &str,
    space: &str,
    path: &str,
    size: u64,
    reason: &str,
    peer: Option<&str>,
) -> Kept {
    Kept {
        id: id.to_owned(),
        space: space.to_owned(),
        path: path.to_owned(),
        size,
        reason: reason.to_owned(),
        peer: peer.map(str::to_owned),
        at: now(),
    }
}

/// `nota.txt` vira `nota (outra versão).txt`, e depois `nota (outra versão 2).txt`.
fn other_name(ground: &Ground, path: &str) -> Option<String> {
    let (folder, name) = path.rsplit_once('/').map_or(("", path), |(a, b)| (a, b));
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() => (stem, format!(".{end}")),
        _ => (name, String::new()),
    };
    (1..100).find_map(|number| {
        let mark = if number == 1 {
            "outra versão".to_owned()
        } else {
            format!("outra versão {number}")
        };
        let name = format!("{stem} ({mark}){end}");
        let path = if folder.is_empty() {
            name
        } else {
            format!("{folder}/{name}")
        };
        (acceptable(&path) && matches!(ground.metadata(&path), Ok(None))).then_some(path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_deletions_at_once_look_like_a_mistake() {
        assert!(!massive(0, 0) && !massive(1, 1) && !massive(2, 2) && !massive(9, 100));
        assert!(massive(3, 3) && massive(10, 40) && massive(200, 20_000));
        assert!(!massive(10, 41) && !massive(199, 20_000));
    }

    #[test]
    fn a_rename_keeps_the_identity_and_a_write_does_not() {
        assert!(same_file("5:10:77:3", "5:10:99:3"));
        assert!(!same_file("5:11:77:3", "5:10:77:3"));
        assert!(!same_file("6:10:77:3", "5:10:77:3"));
        assert!(!same_file("5:10:77:4", "5:10:77:3"));
    }
}
