use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{
    core::diagnostics::Database,
    core::events::{Event, Events, Power, Received, RequestKind, Topic},
    integrations::{
        awake::{Awake, Responsive},
        network, power,
    },
    memory::service::MemoryService,
};
use rusqlite::Connection;
use serde::Serialize;
use uuid::Uuid;

use super::shared::{self, Choices, Cursor, Grant, Page, Search, SearchPage};
use super::transfer::{self, Book, TransferView};
use super::{
    bridge,
    features::{self, Feature, Known, Names},
    keys,
    protocol::{self, Announcement, Frame, Hello, Operation, Reply, Request},
    route::{self, Candidate, Kind, Scope},
    store::{self, Peer},
    transport::{Channel, Closer, Tls},
};

mod anywhere;
mod assistant;
mod capabilities;
mod clipboard;
mod deliveries;
mod games;
mod guard;
mod internet;
mod pairing;
mod relay;
mod remote;
mod routes;
mod session;
mod storage;
mod sync;
mod transfers;
mod workspace;

pub(in crate::connect) use anywhere::RouteTest;
use anywhere::{RouteOffer, RouteOfferView};
pub(crate) use clipboard::ClipboardPeer;
pub(crate) use deliveries::Queued;
pub(crate) use games::GamesPeer;
pub(crate) use remote::RemotePeer;
use routes::{discovery_socket, local_address};
pub(crate) use storage::StoragePeer;

const PAIR_WAIT: Duration = Duration::from_secs(75);
const PAIR_SETTLING: Duration = Duration::from_secs(8);
const DISCOVERY_AGE: Duration = Duration::from_secs(18);
const ONLINE_AGE: Duration = Duration::from_secs(34);
const HEARTBEAT: Duration = Duration::from_secs(13);
const MAX_PENDING: usize = 3;
const MAX_NEARBY: usize = 64;
const PAGES_PER_PROBE: usize = 8;
type Signal = Arc<dyn Fn() + Send + Sync>;

fn error() -> io::Error {
    io::Error::other("Connect is unavailable")
}
fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "Connect permission denied")
}

fn pairing_issue(problem: &io::Error) -> &'static str {
    match problem.kind() {
        io::ErrorKind::ConnectionRefused if problem.raw_os_error().is_none() => {
            "O outro computador recusou o pareamento."
        }
        io::ErrorKind::WouldBlock if problem.raw_os_error().is_none() => "Aguarde um minuto antes de tentar novamente.",
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "O tempo de pareamento terminou. Solicite de novo e compare o código nos dois computadores.",
        io::ErrorKind::ConnectionRefused | io::ErrorKind::NotConnected | io::ErrorKind::HostUnreachable | io::ErrorKind::NetworkUnreachable => {
            "Não foi possível alcançar o outro computador. Confirme que o Connect está ativo e confira o endereço local."
        }
        _ => "A sessão de pareamento foi encerrada. Inicie a próxima tentativa em um só computador.",
    }
}
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn lock<T>(mutex: &Mutex<T>) -> io::Result<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| error())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Nearby {
    fingerprint: String,
    name: String,
    #[serde(skip)]
    address: SocketAddrV4,
    compatible: bool,
    #[serde(skip)]
    seen: Instant,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PeerView {
    device_id: String,
    fingerprint: String,
    /// Chave que o mesmo computador usava antes, para oferecer o cadastro que já existe.
    previous_fingerprint: Option<String>,
    name: String,
    last_seen_at_utc_ms: Option<i64>,
    state: &'static str,
    /// `local`, `private`, `direct`, `relay` ou `internet`.
    route: Option<&'static str>,
    private_endpoint: Option<String>,
    internet: internet::PeerInternetView,
    operations_ready: bool,
    /// Verdadeiro só quando o par respondeu e lhe falta alguma função desta versão.
    update_required: bool,
    syncing: bool,
    sync: SyncView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncView {
    #[serde(flatten)]
    counts: shared::SyncCounts,
    state: &'static str,
    receive_error: Option<&'static str>,
    export_error: Option<&'static str>,
    share_gap: Option<shared::Gap>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PairView {
    id: String,
    name: String,
    incoming: bool,
    expires_at_utc_ms: i64,
    confirmed: bool,
}
struct Pending {
    view: PairView,
    code: String,
    fingerprint: String,
    deadline: Instant,
    answer: Option<mpsc::SyncSender<bool>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileRequestView {
    id: String,
    title: String,
    peer_name: String,
    expires_at_utc_ms: i64,
}

struct FileRequest {
    view: FileRequestView,
    fingerprint: String,
    entity: String,
    revision: i64,
    epoch: i64,
    expires: Instant,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    enabled: bool,
    active: bool,
    local_name: String,
    address: Option<String>,
    private_listener: Option<String>,
    private_listener_ready: bool,
    private_listener_issue: Option<&'static str>,
    discovery_available: bool,
    nearby: Vec<Nearby>,
    peers: Vec<PeerView>,
    pairings: Vec<PairView>,
    pairing_connecting: bool,
    issue: Option<&'static str>,
    shared_revision: u32,
    transfers: Vec<TransferView>,
    transfer_history: Vec<TransferView>,
    file_requests: Vec<FileRequestView>,
    route_offers: Vec<RouteOfferView>,
    internet: internet::InternetView,
    identity: &'static str,
}

struct Reachability {
    next: Instant,
    seen: Option<Instant>,
    failures: u8,
    identity_changed: bool,
    trust_revoked: bool,
    syncing_until: Option<Instant>,
    pairing_until: Option<Instant>,
    route: Option<Kind>,
    confirmed: Option<(Candidate, Instant)>,
}
struct State {
    db: Connection,
    private_listener: Option<SocketAddrV4>,
    private_listener_bound: Option<SocketAddrV4>,
    private_listener_issue: Option<&'static str>,
    running: Option<Arc<Live>>,
    nearby: HashMap<String, Nearby>,
    pending: HashMap<String, Pending>,
    outgoing_pair: Option<SocketAddrV4>,
    inflight: HashMap<String, Arc<AtomicBool>>,
    reach: HashMap<String, Reachability>,
    attempts: HashMap<Ipv4Addr, (Instant, u8)>,
    issue: Option<&'static str>,
    published: HashMap<String, (i64, u64)>,
    replay: HashSet<String>,
    receive_errors: HashMap<String, &'static str>,
    export_errors: HashMap<String, &'static str>,
    shared_revision: u32,
    file_requests: HashMap<String, FileRequest>,
    route_offers: HashMap<String, RouteOffer>,
    features: HashMap<String, Known>,
    /// Última escolha sobre o Assistente que cada par confirmou ter recebido.
    assistant_told: HashMap<String, bool>,
    internet: internet::Choice,
    /// Identificador deste computador, conhecido depois que o transporte liga.
    internet_id: Option<crate::connect::internet::Id>,
    /// O transporte não ligou. A próxima tentativa espera, para não insistir com o cofre do sistema.
    internet_retry: Option<Instant>,
    internet_told: HashMap<String, internet::Told>,
    paces: HashMap<String, deliveries::Pace>,
    /// A chave deste computador não abre. Só uma pessoa decide criar outra.
    identity_lost: bool,
    /// Última presença avisada aos outros módulos.
    announced: HashMap<String, bool>,
    /// Este é o Connect do serviço do sistema, que só mostra a tela a quem tem a senha.
    guard: bool,
}
struct Inner {
    directory: PathBuf,
    state: Mutex<State>,
    changed: Signal,
    events: Events,
    memory: Option<MemoryService>,
    transfers: Book,
    awake: Awake,
    /// Quem recebe a área de transferência dos pares.
    clipboard: std::sync::OnceLock<Arc<dyn crate::clipboard::offer::Inbox>>,
    /// Pares com um item da área de transferência chegando agora.
    clipboard_arriving: Mutex<HashSet<String>>,
    /// Quem decide sobre a tela daqui.
    remote: std::sync::OnceLock<crate::remote::host::Host>,
    /// O serviço do sistema, quando este computador pode ter um.
    guard: std::sync::OnceLock<Arc<dyn crate::remote::guard::Guard>>,
    /// Como a sessão que está sendo vista daqui foi aberta.
    viewing: Mutex<Option<remote::Viewing>>,
    /// Quem monta os totais de armazenamento daqui.
    storage: std::sync::OnceLock<storage::Source>,
    /// Quem monta a lista de jogos daqui.
    games: std::sync::OnceLock<games::Source>,
    workspace: std::sync::OnceLock<crate::workspace::Workspace>,
    /// Chave e servidor de passagem usados num teste, sem o cofre do sistema.
    #[cfg(test)]
    lab: std::sync::OnceLock<([u8; 32], crate::connect::internet::tests::Lab)>,
}

#[derive(Clone)]
pub(crate) struct Connect(Arc<Inner>);

struct Live {
    tls: Tls,
    hello: Hello,
    address: SocketAddrV4,
    multicast: AtomicBool,
    loopback: bool,
    stop: AtomicBool,
    workers: AtomicUsize,
    sockets: Mutex<HashMap<String, (String, Scope, Closer)>>,
    internet: Mutex<Option<internet::Running>>,
    /// Uma escolha mudou e a thread do serviço ainda não a aplicou.
    refresh: AtomicBool,
    /// Atende pela rede. Só o serviço do sistema desliga isto sem parar.
    outdoors: AtomicBool,
    _responsive: Responsive,
}
struct SocketGuard(Arc<Live>, String);
impl Drop for SocketGuard {
    fn drop(&mut self) {
        if let Ok(mut sockets) = self.0.sockets.lock() {
            sockets.remove(&self.1);
        }
    }
}
struct WorkerGuard(Arc<Live>);
impl Drop for WorkerGuard {
    fn drop(&mut self) {
        self.0.workers.fetch_sub(1, Ordering::AcqRel);
    }
}
impl Live {
    fn claim(self: &Arc<Self>) -> Option<WorkerGuard> {
        if self.workers.fetch_add(1, Ordering::AcqRel) >= 12 {
            self.workers.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(WorkerGuard(self.clone()))
    }
    fn watch(self: &Arc<Self>, channel: &Channel) -> io::Result<SocketGuard> {
        let mut sockets = lock(&self.sockets)?;
        if self.stop.load(Ordering::Acquire) {
            return Err(denied());
        }
        let id = Uuid::new_v4().to_string();
        sockets.insert(
            id.clone(),
            (
                channel.fingerprint.clone(),
                channel.scope,
                channel.closer()?,
            ),
        );
        Ok(SocketGuard(self.clone(), id))
    }
    /// Desliga o transporte pela internet, se houver um.
    fn leave_internet(&self) {
        if let Ok(mut running) = self.internet.lock() {
            if let Some(running) = running.take() {
                running.stop();
            }
        }
    }
    fn disconnect(&self, fingerprint: Option<&str>) {
        self.disconnect_where(fingerprint, |_| true);
    }
    fn disconnect_where(&self, fingerprint: Option<&str>, matches: impl Fn(Scope) -> bool) {
        if let Ok(sockets) = self.sockets.lock() {
            for (peer, scope, socket) in sockets.values() {
                if fingerprint.is_none_or(|key| peer == key) && matches(*scope) {
                    socket.close();
                }
            }
        }
    }
}

impl Connect {
    pub(super) fn open(
        directory: PathBuf,
        changed: Signal,
        memory: Option<MemoryService>,
        events: Events,
    ) -> io::Result<Self> {
        let db = store::open(&directory)?;
        let private_listener = store::private_listener(&db)
            .map_err(io::Error::other)?
            .and_then(|value| value.parse().ok());
        let (enabled, server) = store::internet(&db).map_err(io::Error::other)?;
        Ok(Self(Arc::new(Inner {
            directory,
            changed,
            events,
            state: Mutex::new(State {
                db,
                private_listener,
                private_listener_bound: None,
                private_listener_issue: None,
                running: None,
                nearby: HashMap::new(),
                pending: HashMap::new(),
                outgoing_pair: None,
                inflight: HashMap::new(),
                reach: HashMap::new(),
                attempts: HashMap::new(),
                issue: None,
                published: HashMap::new(),
                replay: HashSet::new(),
                receive_errors: HashMap::new(),
                export_errors: HashMap::new(),
                shared_revision: 0,
                file_requests: HashMap::new(),
                route_offers: HashMap::new(),
                features: HashMap::new(),
                assistant_told: HashMap::new(),
                internet: internet::Choice { enabled, server },
                internet_id: None,
                internet_retry: None,
                internet_told: HashMap::new(),
                paces: HashMap::new(),
                identity_lost: false,
                announced: HashMap::new(),
                guard: false,
            }),
            memory,
            transfers: Book::default(),
            awake: Awake::default(),
            clipboard: std::sync::OnceLock::new(),
            clipboard_arriving: Mutex::default(),
            storage: std::sync::OnceLock::new(),
            games: std::sync::OnceLock::new(),
            workspace: std::sync::OnceLock::new(),
            remote: std::sync::OnceLock::new(),
            guard: std::sync::OnceLock::new(),
            viewing: Mutex::default(),
            #[cfg(test)]
            lab: std::sync::OnceLock::new(),
        })))
    }

    fn state(&self) -> io::Result<MutexGuard<'_, State>> {
        lock(&self.0.state)
    }

    pub(super) fn measure(&self, directory: &Path) -> io::Result<Database> {
        store::measure(&self.state()?.db, directory).map_err(io::Error::other)
    }

    pub(super) fn compact(&self) -> io::Result<()> {
        self.state()?
            .db
            .execute_batch("VACUUM")
            .map_err(io::Error::other)
    }

    pub(super) fn presence(&self) -> io::Result<(usize, usize)> {
        let peers = store::peers(&self.state()?.db).map_err(io::Error::other)?;
        let responding = peers
            .iter()
            .filter(|peer| self.responding(&peer.fingerprint))
            .count();
        Ok((peers.len(), responding))
    }

    fn changed(&self) {
        (self.0.changed)();
    }

    pub(super) fn stored_preferences(&self) -> io::Result<(bool, String)> {
        store::preferences(&self.state()?.db).map_err(io::Error::other)
    }

    pub(super) fn enable(&self, installation: &str, name: &str) -> io::Result<()> {
        self.enable_on(installation, name, false, false)
    }

    pub(super) fn restore(&self, installation: &str, name: &str) -> io::Result<()> {
        self.enable_on(installation, name, false, true)
    }

    fn enable_on(
        &self,
        installation: &str,
        name: &str,
        test: bool,
        restore: bool,
    ) -> io::Result<()> {
        self.enable_with(installation, name, test, restore, |installation, create| {
            Tls::new(&keys::load(&self.0.directory, installation, create)?)
        })
    }

    /// Identidade já usada, para ligar o Connect mesmo com a Memória indisponível.
    pub(super) fn installation(&self) -> Option<String> {
        store::installation(&self.state().ok()?.db).ok()?
    }

    pub(super) fn note_memory(&self, id: &str) -> io::Result<()> {
        store::note_memory(&self.state()?.db, id).map_err(io::Error::other)
    }

    pub(super) fn acknowledge_memory(&self) -> io::Result<()> {
        store::acknowledge_memory(&self.state()?.db).map_err(io::Error::other)?;
        self.changed();
        Ok(())
    }

    /// Cria outra chave depois que a anterior se perdeu. Os outros computadores não reconhecem
    /// a nova, então os pareamentos daqui também saem.
    pub(super) fn reset_identity(&self) -> io::Result<()> {
        let peers = {
            let state = self.state()?;
            if state.running.is_some() || !state.identity_lost {
                return Err(denied());
            }
            store::peers(&state.db).map_err(io::Error::other)?
        };
        for peer in peers {
            self.revoke(&peer.fingerprint)?;
        }
        keys::discard(&self.0.directory)?;
        self.state()?.identity_lost = false;
        self.changed();
        Ok(())
    }

    fn enable_with(
        &self,
        installation: &str,
        name: &str,
        test: bool,
        restore: bool,
        identity: impl FnOnce(&str, bool) -> io::Result<Tls>,
    ) -> io::Result<()> {
        if !protocol::valid_id(installation) || !protocol::valid_name(name) {
            return Err(denied());
        }
        let mut state = self.state()?;
        if restore
            && store::preferences(&state.db).map_err(io::Error::other)? != (true, name.to_owned())
        {
            return Ok(());
        }
        if let Some(existing) = &state.running {
            if existing.hello.name == name {
                return Ok(());
            }
            return Err(io::Error::other("disable Connect before changing its name"));
        }
        // O Connect guarda a própria identidade: recriar a Memória não desfaz os pareamentos.
        let saved = store::installation(&state.db).map_err(io::Error::other)?;
        let installation = saved.as_deref().unwrap_or(installation);
        let paired = !store::peers(&state.db)
            .map_err(io::Error::other)?
            .is_empty();
        let tls = match identity(installation, !paired) {
            Ok(tls) => tls,
            Err(problem) => {
                state.identity_lost = keys::is_lost(&problem);
                drop(state);
                self.changed();
                return Err(problem);
            }
        };
        state.identity_lost = false;
        if saved.is_none() {
            store::set_installation(&state.db, installation).map_err(io::Error::other)?;
        }
        let ip = if test {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let listener = Self::lan_listener(&state.db, ip)?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let udp = if test { None } else { discovery_socket().ok() };
        let advertised = if test {
            ip
        } else {
            local_address().unwrap_or(ip)
        };
        let live = Arc::new(Live {
            tls,
            hello: Hello {
                installation: installation.to_owned(),
                name: name.to_owned(),
                port,
            },
            address: SocketAddrV4::new(advertised, port),
            multicast: AtomicBool::new(udp.is_some()),
            loopback: test,
            stop: AtomicBool::new(false),
            workers: AtomicUsize::new(0),
            sockets: Mutex::new(HashMap::new()),
            internet: Mutex::default(),
            refresh: AtomicBool::new(true),
            outdoors: AtomicBool::new(true),
            _responsive: Responsive::start(),
        });
        store::set_enabled(&state.db, true, name).map_err(io::Error::other)?;
        state.running = Some(live.clone());
        state.issue = None;
        let agent = self.clone();
        if thread::Builder::new()
            .name("sync-connect".into())
            .spawn(move || agent.run(live, listener, udp))
            .is_err()
        {
            state.running = None;
            let _ = store::set_enabled(&state.db, false, name);
            return Err(error());
        }
        self.refresh_awake(&state);
        drop(state);
        self.changed();
        Ok(())
    }

    /// Volta à porta da última vez. Se outro programa a ocupou, usa uma livre só nesta sessão e
    /// tenta a de sempre no próximo início.
    fn lan_listener(db: &Connection, ip: Ipv4Addr) -> io::Result<TcpListener> {
        let saved = store::lan_port(db).map_err(io::Error::other)?;
        if let Some(port) = saved {
            // Ao desligar e ligar em seguida, a linha anterior leva um instante para soltar a porta.
            for _ in 0..6 {
                match TcpListener::bind(SocketAddrV4::new(ip, port)) {
                    Ok(listener) => return Ok(listener),
                    Err(problem) if problem.kind() == io::ErrorKind::AddrInUse => {
                        thread::sleep(Duration::from_millis(60));
                    }
                    Err(_) => break,
                }
            }
        }
        let listener = TcpListener::bind(SocketAddrV4::new(ip, 0))?;
        if saved.is_none() {
            store::set_lan_port(db, listener.local_addr()?.port()).map_err(io::Error::other)?;
        }
        Ok(listener)
    }

    pub(super) fn temporarily_unavailable(&self) {
        if let Ok(mut state) = self.state() {
            if state.identity_lost {
                return;
            }
            state.issue = Some("Não foi possível preparar a identidade ou abrir o serviço local.");
        }
        self.changed();
    }

    pub(crate) fn stop(&self, persist: bool) -> io::Result<()> {
        if let Some(host) = self.0.remote.get() {
            host.stop(crate::remote::wire::End::Closed);
        }
        let mut state = self.state()?;
        if persist {
            let (_, name) = store::preferences(&state.db).map_err(io::Error::other)?;
            store::set_enabled(&state.db, false, &name).map_err(io::Error::other)?;
        }
        if let Some(live) = state.running.take() {
            live.stop.store(true, Ordering::Release);
            live.disconnect(None);
            live.leave_internet();
        }
        self.0.transfers.cancel(None, None);
        self.refresh_awake(&state);
        state.nearby.clear();
        state.private_listener_bound = None;
        state.private_listener_issue = None;
        state.pending.clear();
        state.outgoing_pair = None;
        state.file_requests.clear();
        state.route_offers.clear();
        state.features.clear();
        state.internet_told.clear();
        state.internet_retry = None;
        state.paces.clear();
        // Desligar o Connect não diz nada sobre os outros computadores.
        state.announced.clear();
        state.reach.clear();
        state.inflight.clear();
        state.attempts.clear();
        state.published.clear();
        state.replay.clear();
        state.receive_errors.clear();
        state.export_errors.clear();
        state.issue = None;
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn is_paired(&self, fingerprint: &str) -> bool {
        protocol::valid_fingerprint(fingerprint)
            && self.state().is_ok_and(|state| {
                store::find(&state.db, fingerprint).is_ok_and(|peer| peer.is_some())
            })
    }

    /// O par respondeu há pouco com esta chave?
    pub(super) fn responding(&self, fingerprint: &str) -> bool {
        self.state().is_ok_and(|state| {
            state.reach.get(fingerprint).is_some_and(|reach| {
                reach.failures == 0 && reach.seen.is_some_and(|seen| seen.elapsed() < ONLINE_AGE)
            })
        })
    }

    pub(crate) fn status(&self) -> io::Result<Status> {
        let gaps = self.share_gaps()?;
        let state = self.state()?;
        let (enabled, local_name) = store::preferences(&state.db).map_err(io::Error::other)?;
        let runtime = state.running.as_deref();
        let paired = store::peers(&state.db).map_err(io::Error::other)?;
        let peers = paired
            .iter()
            .map(|peer| {
                let reach = state.reach.get(&peer.fingerprint);
                let status = if runtime.is_none() {
                    "offline"
                } else if reach.is_some_and(|reach| reach.identity_changed) {
                    "identityChanged"
                } else if reach.is_some_and(|reach| reach.trust_revoked) {
                    "trustRevoked"
                } else if reach.is_some_and(|reach| {
                    reach.failures == 0
                        && reach.seen.is_some_and(|since| since.elapsed() < ONLINE_AGE)
                }) {
                    "online"
                } else if state.inflight.contains_key(&peer.fingerprint) {
                    if peer.last_seen.is_some() {
                        "reconnecting"
                    } else {
                        "connecting"
                    }
                } else if reach.is_some_and(|item| item.failures > 0) {
                    "offline"
                } else {
                    "paired"
                };
                let counts = shared::sync_counts(&state.db, &peer.fingerprint)?;
                let receive_error = state.receive_errors.get(&peer.fingerprint).copied();
                let export_error = state.export_errors.get(&peer.fingerprint).copied();
                let sync_state = if runtime.is_none() {
                    "paused"
                } else if state.inflight.contains_key(&peer.fingerprint)
                    || reach.is_some_and(|item| item.syncing_until.is_some())
                {
                    "syncing"
                } else if state.replay.contains(&peer.fingerprint) {
                    "queued"
                } else if receive_error.is_some() || export_error.is_some() {
                    "error"
                } else if counts.last_success_at_utc_ms.is_some() {
                    "synced"
                } else {
                    "waiting"
                };
                Ok(PeerView {
                    device_id: peer.installation.clone(),
                    fingerprint: peer.fingerprint.clone(),
                    previous_fingerprint: peer.previous.clone(),
                    name: peer.name.clone(),
                    last_seen_at_utc_ms: peer.last_seen,
                    state: status,
                    route: reach
                        .and_then(|reach| reach.route)
                        .filter(|_| status == "online")
                        .map(|kind| Self::route_name(&state, peer, kind)),
                    private_endpoint: peer.private_endpoint.clone(),
                    internet: Self::peer_internet_view(&state, peer),
                    operations_ready: status == "online"
                        && reach
                            .and_then(|value| value.confirmed)
                            .is_some_and(|(path, seen)| {
                                seen.elapsed() < ONLINE_AGE
                                    && Self::scope_allowed(&state, peer, path.scope())
                            }),
                    update_required: state
                        .features
                        .get(&peer.fingerprint)
                        .is_some_and(Known::update_required),
                    syncing: status == "online"
                        && (reach.is_some_and(|reach| {
                            reach
                                .syncing_until
                                .is_some_and(|until| until > Instant::now())
                        }) || self.0.transfers.streaming(&peer.fingerprint)),
                    sync: SyncView {
                        counts,
                        state: sync_state,
                        receive_error,
                        export_error,
                        share_gap: gaps.get(&peer.fingerprint).copied(),
                    },
                })
            })
            .collect::<rusqlite::Result<_>>()
            .map_err(io::Error::other)?;
        let mut nearby: Vec<_> = state
            .nearby
            .values()
            .filter(|candidate| {
                candidate.seen.elapsed() < DISCOVERY_AGE
                    && !paired
                        .iter()
                        .any(|peer| peer.fingerprint == candidate.fingerprint)
            })
            .cloned()
            .collect();
        nearby.sort_by(|a, b| a.name.cmp(&b.name).then(a.fingerprint.cmp(&b.fingerprint)));
        Ok(Status {
            enabled,
            active: runtime.is_some(),
            local_name,
            address: runtime.and_then(|live| {
                let ip = if live.loopback {
                    Some(*live.address.ip())
                } else {
                    local_address()
                };
                ip.map(|ip| SocketAddrV4::new(ip, live.address.port()).to_string())
            }),
            private_listener: state.private_listener.map(|address| address.to_string()),
            private_listener_ready: runtime.is_some()
                && state.private_listener_bound.is_some()
                && state.private_listener_bound == state.private_listener,
            private_listener_issue: state.private_listener_issue,
            discovery_available: runtime.is_some_and(|live| live.multicast.load(Ordering::Acquire)),
            nearby,
            peers,
            pairings: state
                .pending
                .values()
                .filter(|pending| pending.deadline > Instant::now())
                .map(|item| item.view.clone())
                .collect(),
            pairing_connecting: state.outgoing_pair.is_some() && state.pending.is_empty(),
            // O prazo acabou e a conversa ainda está fechando: o motivo já aparece.
            issue: state.issue.or_else(|| {
                state
                    .pending
                    .values()
                    .any(|pending| pending.deadline <= Instant::now())
                    .then(|| pairing_issue(&io::ErrorKind::TimedOut.into()))
            }),
            shared_revision: state.shared_revision,
            transfers: self.waiting_deliveries(&state).map_err(io::Error::other)?,
            transfer_history: transfer::history(&state.db).map_err(io::Error::other)?,
            file_requests: state
                .file_requests
                .values()
                .filter(|request| request.expires > Instant::now())
                .map(|request| request.view.clone())
                .collect(),
            route_offers: state
                .route_offers
                .values()
                .map(|offer| offer.view.clone())
                .collect(),
            internet: Self::internet_view(&state),
            identity: if state.identity_lost {
                "lost"
            } else if store::memory_recreated(&state.db).map_err(io::Error::other)? {
                "kept"
            } else {
                "current"
            },
        })
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod delivery_tests;
#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) mod tests;
