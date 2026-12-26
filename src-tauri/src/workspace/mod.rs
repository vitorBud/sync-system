//! Workspace: um projeto que continua em outro computador. Guarda a pasta de cada lado, mostra
//! onde a pessoa parou e sincroniza os arquivos que ela escolheu. Tudo começa desligado, e nada
//! que chega de outro computador é aberto ou executado.

pub(crate) mod commands;
mod git;
mod ground;
mod merge;
mod rules;
mod scan;
mod store;
mod sync;
// Precisam de um disco reconhecido como fixo, o que ainda não existe no Linux.
#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests;
pub(crate) mod view;
pub(crate) mod wire;

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Condvar, Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;
use serde::Serialize;
use tauri::{App, AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::{
    connect,
    core::diagnostics,
    memory::{
        collectors::{filesystem::path_key, volume},
        project_git::{self, remote},
    },
    storage::{
        disk,
        place::{self, Home, Refusal, Root},
    },
};
use rules::key;
use store::{Choice, Space};
use sync::State;
use wire::{Answer, Ask, Context, Halt, Look, Offer};

const SPACES: usize = wire::SPACES;
const LARGEST: u64 = 100 << 20;
/// Quanto um arquivo substituído ou excluído fica na área recuperável.
const KEEP_MS: i64 = 30 * 86_400_000;
/// Intervalo entre duas trocas com o mesmo computador.
const EVERY: Duration = Duration::from_secs(30);
const SLOWEST: Duration = Duration::from_secs(600);
/// Intervalo entre duas leituras do contexto dos outros computadores.
const GREET: Duration = Duration::from_secs(60);
const PURGE: Duration = Duration::from_secs(3_600);

type Changed = Box<dyn Fn() + Send + Sync>;

/// Um computador pareado.
#[derive(Clone, Debug)]
pub(crate) struct Peer {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
    pub(crate) responding: bool,
    /// `None` enquanto ele não disse o que sabe fazer.
    pub(crate) supported: Option<bool>,
    /// Este computador aceita perguntas dele sobre workspaces.
    pub(crate) allowed: bool,
}

/// Uma conversa com um computador, já identificado.
pub(crate) trait Line {
    fn ask(&mut self, ask: &Ask) -> io::Result<Answer>;
    /// Recebe um arquivo no parcial, continuando do que ele já tem. `false` quando ele mudou.
    fn fetch(
        &mut self,
        ask: Ask,
        size: u64,
        partial: &mut File,
        stop: &AtomicBool,
    ) -> io::Result<bool>;
}

/// O caminho até os outros computadores.
pub(crate) trait Net: Send + Sync {
    /// `None` quando não dá para saber quem está pareado.
    fn peers(&self) -> Option<Vec<Peer>>;
    fn permit(&self, peer: &str, allowed: bool) -> io::Result<()>;
    fn open(&self, peer: &str) -> io::Result<Box<dyn Line>>;
}

/// Um arquivo aberto para envio.
pub(crate) struct Source {
    pub(crate) file: File,
    pub(crate) size: u64,
    pub(crate) modified: Option<i64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Problem {
    Unavailable,
    Offline,
    Folder(Refusal),
    /// A pasta está dentro de outro workspace, ou o contrário.
    Overlap,
    TooManySpaces,
    TooManyFiles,
    NotFound,
    Invalid,
    GitBusy,
    Undecided,
    InUse,
    Disk,
    Stopped,
    Git(remote::Refusal),
    Audit,
    NoEditor,
}

impl From<rusqlite::Error> for Problem {
    fn from(_: rusqlite::Error) -> Self {
        Self::Unavailable
    }
}
impl From<io::Error> for Problem {
    fn from(_: io::Error) -> Self {
        Self::Offline
    }
}

impl Problem {
    /// O que houve e o que fazer.
    pub(crate) fn explain(self) -> &'static str {
        use remote::Refusal as Git;
        match self {
            Self::Unavailable => "O Workspace não respondeu. Feche e abra o SYNC para tentar de novo.",
            Self::Offline => "O outro computador não respondeu. Abra o SYNC nele e tente de novo.",
            Self::Folder(Refusal::Unavailable) => "Não foi possível abrir essa pasta. Confira se ela ainda existe e se o disco está conectado.",
            Self::Folder(Refusal::Protected) => "Essa pasta é do sistema, de um programa ou guarda segredos. Escolha uma pasta comum.",
            Self::Folder(Refusal::Linked) => "Essa pasta é um atalho para outro lugar. Escolha a pasta original.",
            Self::Folder(Refusal::NotFixed) => "O Workspace só usa discos fixos. Pendrives e pastas de rede ficam de fora.",
            Self::Folder(Refusal::OutsideHome) => "No disco do sistema, escolha uma pasta dentro da sua pasta pessoal.",
            Self::Folder(Refusal::AlreadyIncluded) | Self::Overlap => "Essa pasta já faz parte de um workspace, ou contém um. Escolha outra.",
            Self::TooManySpaces => "O limite é de 20 workspaces. Remova um para criar outro.",
            Self::TooManyFiles => "Essa pasta tem mais de 20 mil arquivos. Escolha uma pasta menor ou tire subpastas da sincronização.",
            Self::NotFound => "Esse item não existe mais. Atualize a tela.",
            Self::Invalid => "Esse valor não pode ser usado.",
            Self::GitBusy => "O Git está no meio de uma operação nesta pasta. Termine-a e tente de novo.",
            Self::Undecided => "Existe uma decisão pendente neste workspace. Confira a tela e tente de novo.",
            Self::InUse => "O arquivo mudou ou está aberto em outro programa. Nada foi trocado. Feche-o e tente de novo.",
            Self::Disk => "Não foi possível gravar na pasta. Confira o espaço e as permissões.",
            Self::Stopped => "A operação foi interrompida.",
            Self::Git(Git::Unavailable) => "O Git não respondeu nesta pasta.",
            Self::Git(Git::NoUpstream) => "Esta branch não tem um destino no servidor, ou o destino mudou. Publique-a pelo seu editor primeiro.",
            Self::Git(Git::Address) => "O endereço do servidor não é HTTPS nem SSH. Use o seu editor.",
            Self::Git(Git::Customized) => "Este projeto troca comandos do Git. Por segurança, use o seu editor.",
            Self::Git(Git::Hook) => "Este projeto faz uma verificação antes de enviar. Envie pelo seu editor.",
            Self::Git(Git::Failed) => "O Git não conseguiu falar com o servidor, ou o servidor recusou. Confira a internet e o login no seu editor.",
            Self::Audit => "O registro de ações não está disponível, então nada foi feito. Feche e abra o SYNC para tentar de novo.",
            Self::NoEditor => "O VS Code não foi encontrado neste computador.",
        }
    }
}

/// O andamento de uma troca.
struct Working {
    stop: Arc<AtomicBool>,
    total: u32,
    bytes: u64,
    done: AtomicU32,
    done_bytes: AtomicU64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    done: u32,
    total: u32,
    done_bytes: u64,
    bytes: u64,
}

#[derive(Default)]
struct Agenda {
    /// Pastas que alguém pediu para ler.
    wanted: HashSet<String>,
    /// Trocas pedidas agora, sem esperar o intervalo.
    hurried: HashSet<String>,
}

struct Pace {
    next: Instant,
    wait: Duration,
}

struct Inner {
    /// `None` quando o banco não abriu.
    db: Option<Mutex<Connection>>,
    directory: PathBuf,
    home: Option<Home>,
    /// Só um por vez altera pastas ou registra o que há nelas.
    turn: Mutex<()>,
    halts: Mutex<HashMap<String, Halt>>,
    working: Mutex<HashMap<(String, String), Arc<Working>>>,
    agenda: Mutex<Agenda>,
    called: Condvar,
    contexts: Mutex<HashMap<String, (Instant, Context)>>,
    net: OnceLock<Arc<dyn Net>>,
    stop: AtomicBool,
    /// Espera entre duas perguntas enquanto o outro lado lê a pasta.
    pace: Duration,
    changed: Changed,
}

#[derive(Clone)]
pub(crate) struct Workspace(Arc<Inner>);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|held| held.into_inner())
}

/// Tira o andamento da tela quando a troca termina, seja como for.
struct Turn<'a> {
    workspace: &'a Workspace,
    key: (String, String),
    stop: Arc<AtomicBool>,
}
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        held(&self.workspace.0.working).remove(&self.key);
        (self.workspace.0.changed)();
    }
}

impl Workspace {
    fn open(directory: PathBuf, home: Option<Home>, pace: Duration, changed: Changed) -> Self {
        Self(Arc::new(Inner {
            db: store::open(&directory).ok().map(Mutex::new),
            directory,
            home,
            turn: Mutex::default(),
            halts: Mutex::default(),
            working: Mutex::default(),
            agenda: Mutex::default(),
            called: Condvar::new(),
            contexts: Mutex::default(),
            net: OnceLock::new(),
            stop: AtomicBool::new(false),
            pace,
            changed,
        }))
    }

    fn db(&self) -> Result<MutexGuard<'_, Connection>, Problem> {
        self.0.db.as_ref().map(held).ok_or(Problem::Unavailable)
    }

    fn home(&self) -> Result<&Home, Problem> {
        self.0.home.as_ref().ok_or(Problem::Unavailable)
    }

    pub(crate) fn connect_with(&self, net: Arc<dyn Net>) {
        let _ = self.0.net.set(net);
    }

    /// A pasta mais alta em que o Git daqui pode ler.
    fn reach(&self, space: &Space) -> Result<PathBuf, Problem> {
        let home = &self.home()?.path;
        if space.root.volume.is_none() {
            return Ok(home.clone());
        }
        volume::fixed(&space.root.path, home)
            .map(|disk| disk.root)
            .map_err(|_| Problem::Folder(Refusal::Unavailable))
    }

    // Workspaces.

    /// Inclui uma pasta. Com `id`, ela passa a ser o par da que outro computador mostrou.
    pub(crate) fn add(&self, path: &Path, joined: Option<(&str, &str)>) -> Result<String, Problem> {
        let home = self.home()?;
        let (path, volume) = place::select(path, &home.path).map_err(Problem::Folder)?;
        let top = path == home.path || path.parent().is_none();
        let id = path_key(&path);
        let near = |other: &Path| {
            let other = path_key(other);
            crate::memory::collectors::filesystem::under(&id, &other)
                || crate::memory::collectors::filesystem::under(&other, &id)
        };
        // A pasta pessoal inteira ou os dados do SYNC nunca são um projeto.
        if top || home.own.as_deref().is_some_and(near) || home.downloads.as_ref() == Some(&path) {
            return Err(Problem::Folder(Refusal::Protected));
        }
        let db = self.db()?;
        let known = store::spaces(&db)?;
        if known.len() >= SPACES {
            return Err(Problem::TooManySpaces);
        }
        if known.iter().any(|space| near(&space.root.path)) {
            return Err(Problem::Overlap);
        }
        let name = match joined {
            Some((_, name)) => name.to_owned(),
            None => path
                .file_name()
                .map(|name| rules::composed(&name.to_string_lossy()).trim().to_owned())
                .filter(|name| wire::valid_name(name))
                .unwrap_or_else(|| "Projeto".into()),
        };
        let root = Root {
            id: joined.map_or_else(|| Uuid::new_v4().to_string(), |(id, _)| id.to_owned()),
            path,
            volume,
        };
        if known.iter().any(|space| space.root.id == root.id) {
            return Err(Problem::Overlap);
        }
        store::add(&db, &name, &root, &id, LARGEST, now())?;
        drop(db);
        (self.0.changed)();
        self.want(&root.id);
        Ok(root.id)
    }

    /// Escolhe a pasta daqui para um workspace que outro computador mostrou.
    pub(crate) fn join(&self, peer: &str, id: &str, path: &Path) -> Result<(), Problem> {
        let offer = self.offered(peer, id)?;
        self.add(path, Some((id, &offer.name)))?;
        // Receber ainda depende da prévia. Enviar daqui é outra escolha.
        self.share(id, peer, false, offer.sends)
    }

    fn offered(&self, peer: &str, id: &str) -> Result<Offer, Problem> {
        store::offers(&*self.db()?)?
            .into_iter()
            .find(|(from, offer, _)| from == peer && offer.id == id)
            .map(|(_, offer, _)| offer)
            .ok_or(Problem::NotFound)
    }

    /// Tira o workspace daqui. Os arquivos ficam onde estão, inclusive os recuperáveis.
    pub(crate) fn remove(&self, id: &str) -> Result<(), Problem> {
        self.halt_work(|(space, _)| space == id);
        let _turn = held(&self.0.turn);
        let removed = store::remove(&*self.db()?, id)?;
        held(&self.0.halts).remove(id);
        held(&self.0.contexts).remove(id);
        let _ = store::SOURCE.purge(&self.0.directory);
        (self.0.changed)();
        removed.then_some(()).ok_or(Problem::NotFound)
    }

    fn change(
        &self,
        id: &str,
        change: impl FnOnce(&mut Space) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        {
            let db = self.db()?;
            let mut space = store::find(&db, id)?.ok_or(Problem::NotFound)?;
            change(&mut space)?;
            let note = space.note.as_deref();
            if !wire::valid_name(&space.name)
                || !(1..=wire::LARGEST).contains(&space.largest)
                || note.is_some_and(|note| !wire::valid_text(note, wire::NOTE))
            {
                return Err(Problem::Invalid);
            }
            store::save(&db, &space)?;
            if space.paused {
                self.halt_work(|(space, _)| space == id);
            }
        }
        held(&self.0.contexts).remove(id);
        (self.0.changed)();
        self.hurry(id);
        Ok(())
    }

    /// Divide um workspace com um computador. Sem os dois sentidos, ele só vê onde a pessoa parou.
    pub(crate) fn share(
        &self,
        id: &str,
        peer: &str,
        sends: bool,
        receives: bool,
    ) -> Result<(), Problem> {
        let net = self.0.net.get().ok_or(Problem::Offline)?;
        let paired = net.peers().ok_or(Problem::Offline)?;
        if !paired.iter().any(|item| item.fingerprint == peer) {
            return Err(Problem::NotFound);
        }
        self.space(id)?;
        self.halt_work(|key| key.0 == id && key.1 == peer);
        // A permissão do par é criada antes. Sozinha, sem um workspace dividido, não mostra nada.
        net.permit(peer, true).map_err(|_| Problem::Unavailable)?;
        {
            let db = self.db()?;
            store::set_link(&db, id, peer, sends, receives)?;
            store::note(&db, id, Some(peer), "shared", None, now())?;
        }
        (self.0.changed)();
        self.hurry(id);
        Ok(())
    }

    /// Para de dividir. O que já foi copiado continua no outro computador.
    pub(crate) fn unshare(&self, id: &str, peer: &str) -> Result<(), Problem> {
        self.halt_work(|key| key.0 == id && key.1 == peer);
        let db = self.db()?;
        let removed = store::unlink(&db, id, peer)?;
        if removed {
            store::note(&db, id, Some(peer), "unshared", None, now())?;
        }
        let rest = store::spaces(&db)?;
        let mut used = false;
        for space in rest {
            used |= store::link(&db, &space.root.id, peer)?.is_some();
        }
        drop(db);
        if !used {
            if let Some(net) = self.0.net.get() {
                let _ = net.permit(peer, false);
            }
        }
        (self.0.changed)();
        removed.then_some(()).ok_or(Problem::NotFound)
    }

    /// Confirma a prévia da primeira execução.
    pub(crate) fn begin(&self, id: &str, peer: &str) -> Result<(), Problem> {
        let db = self.db()?;
        let shown = store::link(&db, id, peer)?
            .and_then(|link| link.state)
            .and_then(|state| serde_json::from_str(&state).ok());
        if !matches!(shown, Some(State::Preview { .. })) || !store::start(&db, id, peer)? {
            return Err(Problem::Undecided);
        }
        store::note(&db, id, Some(peer), "started", None, now())?;
        drop(db);
        (self.0.changed)();
        self.hurry(id);
        Ok(())
    }

    /// Inclui ou tira uma subpasta da sincronização. Os arquivos ficam nos dois computadores.
    pub(crate) fn exclude(&self, id: &str, path: &str, on: bool) -> Result<(), Problem> {
        if !rules::acceptable(path) {
            return Err(Problem::Invalid);
        }
        let _turn = held(&self.0.turn);
        self.space(id)?;
        let key = key(path);
        {
            let mut db = self.db()?;
            let tx = db.transaction()?;
            store::choose(&tx, id, Choice::Excluded, (&key, path), on)?;
            if on {
                // Fora da lista, um arquivo daqui não pode parecer excluído.
                let inside: Vec<_> = store::files(&tx, id)?
                    .into_keys()
                    .filter(|file| crate::memory::collectors::filesystem::under(file, &key))
                    .collect();
                for file in inside {
                    store::drop_file(&tx, id, &file)?;
                }
            }
            tx.commit()?;
        }
        drop(_turn);
        (self.0.changed)();
        self.hurry(id);
        Ok(())
    }

    /// Libera um arquivo que parece ter uma credencial, ou volta a bloquear. Chaves e `.env` não
    /// podem ser liberados.
    pub(crate) fn allow(&self, id: &str, path: &str, on: bool) -> Result<(), Problem> {
        let db = self.db()?;
        let key = key(path);
        let known = if on {
            store::skipped(&db, id)?
                .iter()
                .any(|(known, reason)| known == path && *reason == rules::Skip::Suspect)
        } else {
            store::choices(&db, id, Choice::Allowed)?
                .iter()
                .any(|(known, _)| *known == key)
        };
        if !known {
            return Err(Problem::NotFound);
        }
        store::choose(&db, id, Choice::Allowed, (&key, path), on)?;
        let kind = if on { "allowed" } else { "blocked" };
        store::note(&db, id, None, kind, Some(path), now())?;
        drop(db);
        (self.0.changed)();
        self.hurry(id);
        Ok(())
    }

    pub(crate) fn forget_kept(&self, id: &str) -> Result<(), Problem> {
        let _turn = held(&self.0.turn);
        let item = store::find_kept(&*self.db()?, id)?.ok_or(Problem::NotFound)?;
        let ground = self.ground(&self.space(&item.space)?)?;
        ground
            .forget(&item.id, &item.path)
            .map_err(|_| Problem::Disk)?;
        store::drop_kept(&*self.db()?, id)?;
        (self.0.changed)();
        Ok(())
    }

    // Andamento.

    fn working(&self, space: &str, peer: &str, total: u32, bytes: u64) -> Turn<'_> {
        let key = (space.to_owned(), peer.to_owned());
        let stop = Arc::new(AtomicBool::new(false));
        let working = Working {
            stop: stop.clone(),
            total,
            bytes,
            done: AtomicU32::new(0),
            done_bytes: AtomicU64::new(0),
        };
        held(&self.0.working).insert(key.clone(), Arc::new(working));
        if total > 0 {
            (self.0.changed)();
        }
        Turn {
            workspace: self,
            key,
            stop,
        }
    }

    fn advance(&self, space: &str, peer: &str, bytes: u64) {
        let working = held(&self.0.working)
            .get(&(space.to_owned(), peer.to_owned()))
            .cloned();
        if let Some(working) = working {
            let done = working.done.fetch_add(1, Ordering::Relaxed) + 1;
            working.done_bytes.fetch_add(bytes, Ordering::Relaxed);
            // A tela não precisa de um aviso por arquivo.
            if done.is_multiple_of(25) {
                (self.0.changed)();
            }
        }
    }

    fn progress(&self, space: &str, peer: &str) -> Option<Progress> {
        let working = held(&self.0.working)
            .get(&(space.to_owned(), peer.to_owned()))
            .cloned()?;
        Some(Progress {
            done: working.done.load(Ordering::Relaxed),
            total: working.total,
            done_bytes: working.done_bytes.load(Ordering::Relaxed),
            bytes: working.bytes,
        })
    }

    fn halt_work(&self, which: impl Fn(&(String, String)) -> bool) {
        for (key, working) in held(&self.0.working).iter() {
            if which(key) {
                working.stop.store(true, Ordering::Release);
            }
        }
    }

    // O que este computador responde.

    /// `None` quando a pergunta não pode ser respondida por uma falha daqui, para ela não parecer
    /// falta de permissão.
    pub(crate) fn answer(&self, peer: &str, ask: &Ask) -> Option<Answer> {
        match ask {
            Ask::Offers => self
                .offers(peer)
                .ok()
                .map(|spaces| Answer::Offers { spaces }),
            Ask::Look { space } => self.answer_look(peer, space).ok(),
            Ask::List { space, after } => self.answer_list(peer, space, after.as_deref()).ok(),
            Ask::Alive => Some(Answer::Alive),
            Ask::File { .. } => None,
        }
    }

    /// O workspace, se este par pode receber os arquivos dele.
    fn sent_to(&self, peer: &str, id: &str) -> Result<Option<Space>, Problem> {
        let db = self.db()?;
        let sends = store::link(&db, id, peer)?.is_some_and(|link| link.sends);
        Ok(if sends { store::find(&db, id)? } else { None })
    }

    fn halt(&self, space: &Space) -> Option<Halt> {
        if space.paused {
            Some(Halt::Paused)
        } else if space.missing > 0 {
            Some(Halt::Decision)
        } else {
            held(&self.0.halts).get(&space.root.id).copied()
        }
    }

    fn answer_look(&self, peer: &str, id: &str) -> Result<Answer, Problem> {
        let Some(space) = self.sent_to(peer, id)? else {
            return Ok(Answer::Denied);
        };
        let halt = self.halt(&space);
        if halt != Some(Halt::Paused) {
            self.want(id);
        }
        Ok(Answer::Look {
            look: Look {
                reads: space.reads,
                branch: space.branch,
                halt,
            },
        })
    }

    fn answer_list(&self, peer: &str, id: &str, after: Option<&str>) -> Result<Answer, Problem> {
        match self.sent_to(peer, id)? {
            Some(space) if self.halt(&space).is_none() => {
                let (files, next) = store::page(&*self.db()?, id, after)?;
                Ok(Answer::List { files, next })
            }
            _ => Ok(Answer::Denied),
        }
    }

    /// Abre a versão exata que o par pediu. `Ok(None)` quando ela não está mais aqui.
    pub(crate) fn source(
        &self,
        peer: &str,
        (id, key, hash): (&str, &str, &str),
    ) -> Result<Option<Source>, Problem> {
        let Some(space) = self.sent_to(peer, id)?.filter(|space| !space.paused) else {
            return Ok(None);
        };
        let Some(entry) = store::file(&*self.db()?, id, key)? else {
            return Ok(None);
        };
        if entry.known.hash.as_deref() != Some(hash) {
            return Ok(None);
        }
        let ground = self.ground(&space)?;
        let path = &entry.known.path;
        let Ok((file, stamp)) = ground.read(path) else {
            return Ok(None);
        };
        if entry.stamp.as_ref() != Some(&stamp) {
            // A data ainda não garante o conteúdo, então ele é lido.
            match ground.hash(path, &self.0.stop) {
                Ok(reading) if reading.hash == hash && reading.stamp == stamp => {}
                _ => return Ok(None),
            }
        }
        let meta = file
            .metadata()
            .map_err(|_| Problem::Folder(Refusal::Unavailable))?;
        Ok(Some(Source {
            size: entry.known.size,
            modified: connect::modified(&meta),
            file,
        }))
    }

    fn offers(&self, peer: &str) -> Result<Vec<Offer>, Problem> {
        let spaces = {
            let db = self.db()?;
            let mut shared = Vec::new();
            for space in store::spaces(&db)? {
                if let Some(link) = store::link(&db, &space.root.id, peer)? {
                    shared.push((space, link));
                }
            }
            shared
        };
        Ok(spaces
            .into_iter()
            .map(|(space, link)| Offer {
                context: self.context(&space),
                id: space.root.id,
                name: space.name,
                sends: link.sends,
                receives: link.receives,
            })
            .filter(|offer| offer.valid(now()))
            .collect())
    }

    /// Onde a pessoa parou neste computador.
    fn context(&self, space: &Space) -> Context {
        let id = &space.root.id;
        if let Some((at, context)) = held(&self.0.contexts).get(id) {
            if at.elapsed() < GREET / 2 {
                return context.clone();
            }
        }
        let ready = space.root.check(
            &self
                .0
                .home
                .as_ref()
                .map_or_else(|| PathBuf::from("/"), |home| home.path.clone()),
        );
        let (mut git, mut recent, mut latest) = (None, Vec::new(), 0);
        if ready.is_ok() {
            git = self
                .reach(space)
                .ok()
                .and_then(|top| project_git::glance(&space.root.path, &top))
                .map(|glance| wire::Git::from(&glance));
            (recent, latest) = self.recent(space);
        }
        let links = self
            .db()
            .ok()
            .and_then(|db| store::page_links(&db, id).ok())
            .unwrap_or_default();
        let context = Context {
            at_utc_ms: latest.clamp(0, now()),
            git,
            recent,
            note: space.note.clone(),
            links: links.into_iter().take(wire::LINKS).collect(),
        };
        held(&self.0.contexts).insert(id.clone(), (Instant::now(), context.clone()));
        context
    }

    /// Os últimos arquivos alterados, só pelos nomes e datas, e a data do mais novo.
    fn recent(&self, space: &Space) -> (Vec<String>, i64) {
        let excluded = self
            .db()
            .ok()
            .and_then(|db| store::choices(&db, &space.root.id, Choice::Excluded).ok())
            .unwrap_or_default();
        let rules = scan::Rules {
            largest: u64::MAX,
            excluded: excluded.into_iter().map(|(key, _)| key).collect(),
            allowed: Default::default(),
        };
        let Ok(walk) = scan::walk(&space.root.path, &rules, &self.0.stop) else {
            return Default::default();
        };
        let mut files: Vec<_> = walk
            .files
            .into_values()
            .map(|found| (found.modified, found.path))
            .collect();
        files.sort_unstable_by(|a, b| b.cmp(a));
        files.truncate(wire::RECENT);
        let latest = files.first().map_or(0, |(at, _)| at / 1_000_000);
        (files.into_iter().map(|(_, path)| path).collect(), latest)
    }

    // Agenda.

    fn want(&self, id: &str) {
        held(&self.0.agenda).wanted.insert(id.to_owned());
        self.0.called.notify_all();
    }

    /// Troca agora com todos os computadores deste workspace.
    pub(crate) fn hurry(&self, id: &str) {
        held(&self.0.agenda).hurried.insert(id.to_owned());
        self.want(id);
    }

    fn start(&self) -> io::Result<()> {
        let agent = self.clone();
        // As leituras têm a própria thread: dois computadores que se esperam não podem travar.
        thread::Builder::new()
            .name("sync-workspace-read".into())
            .spawn(move || {
                disk::stay_in_background();
                agent.readings();
            })?;
        let agent = self.clone();
        thread::Builder::new()
            .name("sync-workspace".into())
            .spawn(move || {
                disk::stay_in_background();
                agent.rounds();
            })?;
        Ok(())
    }

    fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::Acquire)
    }

    fn readings(&self) {
        while !self.stopped() {
            let wanted = {
                let mut agenda = held(&self.0.agenda);
                if agenda.wanted.is_empty() {
                    agenda = self
                        .0
                        .called
                        .wait_timeout(agenda, Duration::from_secs(5))
                        .unwrap_or_else(|held| held.into_inner())
                        .0;
                }
                std::mem::take(&mut agenda.wanted)
            };
            for id in wanted {
                let _ = self.read(&id, None);
            }
        }
    }

    fn rounds(&self) {
        let mut paces = HashMap::<(String, String), Pace>::new();
        let mut greet = Instant::now();
        let mut purge = Instant::now() + Duration::from_secs(120);
        while !self.stopped() {
            thread::sleep(Duration::from_secs(2));
            let Some(peers) = self.0.net.get().and_then(|net| net.peers()) else {
                continue;
            };
            let hurried = std::mem::take(&mut held(&self.0.agenda).hurried);
            if greet <= Instant::now() || !hurried.is_empty() {
                greet = Instant::now() + GREET;
                let _ = self.greet(&peers);
            }
            let _ = self.turn_over(&peers, &hurried, &mut paces);
            if purge <= Instant::now() {
                purge = Instant::now() + PURGE;
                let _ = self.purge(now() - KEEP_MS);
            }
        }
    }

    /// Pergunta a cada computador o que ele mostra, e esquece os que não estão mais pareados.
    fn greet(&self, peers: &[Peer]) -> Result<(), Problem> {
        let known = store::known_peers(&*self.db()?)?;
        let mut changed = false;
        for gone in known {
            // Um pareamento desfeito também leva a permissão. Voltar a parear começa do zero.
            let peer = peers.iter().find(|peer| peer.fingerprint == gone);
            if peer.is_none() {
                changed |= store::forget_peer(&*self.db()?, &gone)? > 0;
            }
        }
        for peer in peers {
            if self.stopped() || !peer.responding || peer.supported != Some(true) {
                continue;
            }
            let answer = self
                .0
                .net
                .get()
                .ok_or(Problem::Offline)?
                .open(&peer.fingerprint)
                .and_then(|mut line| line.ask(&Ask::Offers));
            let offers = match answer {
                Ok(Answer::Offers { spaces }) => spaces,
                Ok(Answer::Denied) => Vec::new(),
                // Uma falha não apaga o que ele já mostrou.
                _ => continue,
            };
            if offers.len() > SPACES || !offers.iter().all(|offer| offer.valid(now())) {
                continue;
            }
            changed |= store::set_offers(&mut *self.db()?, &peer.fingerprint, &offers, now())?;
        }
        if changed {
            (self.0.changed)();
        }
        Ok(())
    }

    fn turn_over(
        &self,
        peers: &[Peer],
        hurried: &HashSet<String>,
        paces: &mut HashMap<(String, String), Pace>,
    ) -> Result<(), Problem> {
        let due: Vec<_> = {
            let db = self.db()?;
            let mut due = Vec::new();
            for space in store::spaces(&db)? {
                if space.paused {
                    continue;
                }
                for link in store::links(&db, &space.root.id)? {
                    let ready = peers.iter().any(|peer| {
                        peer.fingerprint == link.peer
                            && peer.responding
                            && peer.supported == Some(true)
                            // Um par que voltou depois de um pareamento novo recomeça sem permissão.
                            && peer.allowed
                    });
                    let key = (space.root.id.clone(), link.peer);
                    let late = paces.get(&key).is_none_or(|p| p.next <= Instant::now());
                    if link.receives && ready && (late || hurried.contains(&key.0)) {
                        due.push(key);
                    }
                }
            }
            due
        };
        for key in due {
            if self.stopped() {
                break;
            }
            let result = self.exchange(&key.0, &key.1);
            let wait = match result {
                Ok(()) => EVERY,
                Err(_) => paces
                    .get(&key)
                    .map_or(EVERY, |pace| (pace.wait * 2).min(SLOWEST)),
            };
            let next = Instant::now() + wait;
            paces.insert(key, Pace { next, wait });
        }
        Ok(())
    }

    /// Uma troca, com o resultado guardado para a tela.
    fn exchange(&self, id: &str, peer: &str) -> Result<(), Problem> {
        let state = self.round(id, peer)?;
        let db = self.db()?;
        let before = store::link(&db, id, peer)?.and_then(|link| link.state);
        store::set_state(&db, id, peer, &state, now())?;
        let fresh = before
            .and_then(|text| serde_json::from_str::<State>(&text).ok())
            .is_none_or(|before| before != state);
        drop(db);
        if fresh {
            (self.0.changed)();
        }
        Ok(())
    }

    /// Apaga de vez o que passou do prazo na área recuperável.
    fn purge(&self, before: i64) -> Result<(), Problem> {
        // Fora do `for`, para o banco não ficar preso durante o laço.
        let spaces = store::spaces(&*self.db()?)?;
        for space in spaces {
            let old = store::old_kept(&*self.db()?, &space.root.id, before)?;
            if old.is_empty() {
                continue;
            }
            let _turn = held(&self.0.turn);
            let Ok(ground) = self.ground(&space) else {
                continue;
            };
            for item in old {
                if ground.forget(&item.id, &item.path).is_ok() {
                    store::drop_kept(&*self.db()?, &item.id)?;
                }
            }
            (self.0.changed)();
        }
        Ok(())
    }

    // Git.

    pub(crate) fn route(&self, id: &str) -> Result<remote::Route, Problem> {
        let space = self.space(id)?;
        self.ground(&space)?;
        remote::route(&space.root.path, &self.reach(&space)?).map_err(Problem::Git)
    }

    pub(crate) fn exchange_git(
        &self,
        id: &str,
        confirmed: &remote::Route,
        push: bool,
    ) -> Result<(), Problem> {
        let space = self.space(id)?;
        self.ground(&space)?;
        if git::pulse(&space.root.path).busy {
            return Err(Problem::GitBusy);
        }
        let run = if push { remote::push } else { remote::fetch };
        run(&space.root.path, &self.reach(&space)?, confirmed).map_err(Problem::Git)?;
        held(&self.0.contexts).remove(id);
        let kind = if push { "gitPushed" } else { "gitFetched" };
        store::note(&*self.db()?, id, None, kind, None, now())?;
        (self.0.changed)();
        Ok(())
    }

    fn stop(&self) {
        self.0.stop.store(true, Ordering::Release);
        self.halt_work(|_| true);
        self.0.called.notify_all();
    }
}

/// Um workspace de teste, em uma pasta temporária, com as próprias threads.
#[cfg(test)]
pub(crate) fn fixture(home: &Path, net: Arc<dyn Net>) -> Workspace {
    let home = home.canonicalize().unwrap();
    let workspace = Workspace::open(
        home.join("dados-do-sync"),
        Some(Home {
            path: home,
            downloads: None,
            own: None,
        }),
        Duration::from_millis(20),
        Box::new(|| {}),
    );
    workspace.connect_with(net);
    let agent = workspace.clone();
    thread::spawn(move || agent.readings());
    workspace
}

#[cfg(test)]
impl Workspace {
    /// Uma troca agora, com o resultado como a tela o recebe.
    pub(crate) fn exchange_for_test(&self, id: &str, peer: &str) -> Result<String, Problem> {
        self.exchange(id, peer)?;
        let link = store::link(&*self.db()?, id, peer)?.ok_or(Problem::NotFound)?;
        Ok(link.state.unwrap_or_default())
    }

    pub(crate) fn read_for_test(&self, id: &str) {
        self.read(id, None).unwrap();
    }

    pub(crate) fn close_for_test(&self) {
        self.stop();
    }
}

/// O Connect pode ser trocado depois de uma restauração, então é procurado a cada uso.
struct Desk(AppHandle);
impl Net for Desk {
    fn peers(&self) -> Option<Vec<Peer>> {
        connect::service(&self.0)?.workspace_peers().ok()
    }
    fn permit(&self, peer: &str, allowed: bool) -> io::Result<()> {
        connect::service(&self.0)
            .ok_or(io::ErrorKind::NotConnected)?
            .allow_workspace(peer, allowed)
    }
    fn open(&self, peer: &str) -> io::Result<Box<dyn Line>> {
        connect::service(&self.0)
            .ok_or(io::ErrorKind::NotConnected)?
            .workspace_line(peer)
    }
}

pub(crate) fn setup(app: &App) -> io::Result<()> {
    let handle = app.handle().clone();
    let paths = app.path();
    let data = paths.app_local_data_dir().map_err(io::Error::other)?;
    let real = |path: tauri::Result<PathBuf>| path.ok().and_then(|path| path.canonicalize().ok());
    let home = real(paths.home_dir()).map(|path| Home {
        path,
        downloads: real(paths.download_dir()),
        own: data.canonicalize().ok(),
    });
    let changed = handle.clone();
    let workspace = Workspace::open(
        data.join("workspace"),
        home,
        Duration::from_millis(500),
        Box::new(move || {
            let _ = changed.emit_to("main", "workspace:changed", ());
        }),
    );
    workspace.connect_with(Arc::new(Desk(handle)));
    app.manage(workspace);
    Ok(())
}

/// Começa a acompanhar as pastas. Só depois de o Connect existir.
pub(crate) fn start(app: &App) -> io::Result<()> {
    app.state::<Workspace>().start()
}

pub(crate) fn stop(app: &AppHandle) {
    app.state::<Workspace>().stop();
}

/// Quem responde ao Connect.
pub(crate) fn host(app: &AppHandle) -> Workspace {
    app.state::<Workspace>().inner().clone()
}

pub(crate) fn measure(app: &AppHandle) -> Option<diagnostics::Database> {
    let workspace = app.state::<Workspace>();
    let db = workspace.db().ok()?;
    diagnostics::measure(
        &db,
        store::SOURCE.name,
        store::SOURCE.bytes(&workspace.0.directory),
        &[
            ("spaces", "SELECT count(*) FROM spaces"),
            ("files", "SELECT count(*) FROM files"),
            ("kept", "SELECT count(*) FROM kept"),
            ("conflicts", "SELECT count(*) FROM conflicts"),
        ],
    )
    .ok()
}
