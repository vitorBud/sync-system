use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io,
    net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::memory::service::MemoryService;
use rusqlite::Connection;
use serde::Serialize;
use uuid::Uuid;

use super::shared::{self, Choices, Cursor, Grant, Page, Search, SearchPage};
use super::transfer::{self, Book, TransferView};
use super::{
    keys,
    protocol::{self, Announcement, Frame, Hello, Operation, Reply, Request},
    route,
    store::{self, Peer},
    transport::{Channel, Tls},
};

const PAIR_WAIT: Duration = Duration::from_secs(75);
const PAIR_SETTLING: Duration = Duration::from_secs(8);
const DISCOVERY_AGE: Duration = Duration::from_secs(18);
const ONLINE_AGE: Duration = Duration::from_secs(34);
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
    name: String,
    last_seen_at_utc_ms: Option<i64>,
    state: &'static str,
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
}

struct Reachability {
    next: Instant,
    seen: Option<Instant>,
    failures: u8,
    identity_changed: bool,
    trust_revoked: bool,
    syncing_until: Option<Instant>,
    pairing_until: Option<Instant>,
}
struct State {
    db: Connection,
    running: Option<Arc<Live>>,
    nearby: HashMap<String, Nearby>,
    pending: HashMap<String, Pending>,
    outgoing_pair: Option<SocketAddrV4>,
    inflight: HashSet<String>,
    reach: HashMap<String, Reachability>,
    attempts: HashMap<Ipv4Addr, (Instant, u8)>,
    issue: Option<&'static str>,
    published: HashMap<String, (i64, u64)>,
    replay: HashSet<String>,
    receive_errors: HashMap<String, &'static str>,
    export_errors: HashMap<String, &'static str>,
    shared_revision: u32,
    file_requests: HashMap<String, FileRequest>,
}
struct Inner {
    directory: PathBuf,
    state: Mutex<State>,
    changed: Signal,
    memory: Option<MemoryService>,
    transfers: Book,
}

#[derive(Clone)]
pub(crate) struct Connect(Arc<Inner>);

struct Live {
    tls: Tls,
    hello: Hello,
    address: SocketAddrV4,
    multicast: bool,
    loopback: bool,
    stop: AtomicBool,
    workers: AtomicUsize,
    sockets: Mutex<HashMap<String, (String, TcpStream)>>,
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
        if self.workers.fetch_add(1, Ordering::AcqRel) >= 8 {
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
            (channel.fingerprint.clone(), channel.shutdown_handle()?),
        );
        Ok(SocketGuard(self.clone(), id))
    }
    fn disconnect(&self, fingerprint: Option<&str>) {
        if let Ok(sockets) = self.sockets.lock() {
            for (peer, socket) in sockets.values() {
                if fingerprint.is_none_or(|key| peer == key) {
                    let _ = socket.shutdown(Shutdown::Both);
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
    ) -> io::Result<Self> {
        let db = store::open(&directory)?;
        Ok(Self(Arc::new(Inner {
            directory,
            changed,
            state: Mutex::new(State {
                db,
                running: None,
                nearby: HashMap::new(),
                pending: HashMap::new(),
                outgoing_pair: None,
                inflight: HashSet::new(),
                reach: HashMap::new(),
                attempts: HashMap::new(),
                issue: None,
                published: HashMap::new(),
                replay: HashSet::new(),
                receive_errors: HashMap::new(),
                export_errors: HashMap::new(),
                shared_revision: 0,
                file_requests: HashMap::new(),
            }),
            memory,
            transfers: Book::default(),
        })))
    }

    fn state(&self) -> io::Result<MutexGuard<'_, State>> {
        lock(&self.0.state)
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
        self.enable_with(installation, name, test, restore, || {
            let material = keys::load_or_create(&self.0.directory, installation)?;
            Tls::new(&material)
        })
    }

    fn enable_with(
        &self,
        installation: &str,
        name: &str,
        test: bool,
        restore: bool,
        identity: impl FnOnce() -> io::Result<Tls>,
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
        let tls = identity()?;
        let ip = if test {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let listener = TcpListener::bind(SocketAddrV4::new(ip, 0))?;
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
            multicast: udp.is_some(),
            loopback: test,
            stop: AtomicBool::new(false),
            workers: AtomicUsize::new(0),
            sockets: Mutex::new(HashMap::new()),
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
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn temporarily_unavailable(&self) {
        if let Ok(mut state) = self.state() {
            state.issue = Some("Não foi possível preparar a identidade ou abrir o serviço local.");
        }
        self.changed();
    }

    pub(super) fn stop(&self, persist: bool) -> io::Result<()> {
        let mut state = self.state()?;
        if persist {
            let (_, name) = store::preferences(&state.db).map_err(io::Error::other)?;
            store::set_enabled(&state.db, false, &name).map_err(io::Error::other)?;
        }
        if let Some(live) = state.running.take() {
            live.stop.store(true, Ordering::Release);
            live.disconnect(None);
        }
        self.0.transfers.cancel(None, None);
        state.nearby.clear();
        state.pending.clear();
        state.outgoing_pair = None;
        state.file_requests.clear();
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

    pub(super) fn status(&self) -> io::Result<Status> {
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
                } else if state.inflight.contains(&peer.fingerprint) {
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
                } else if state.inflight.contains(&peer.fingerprint)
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
                    name: peer.name.clone(),
                    last_seen_at_utc_ms: peer.last_seen,
                    state: status,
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
            discovery_available: runtime.is_some_and(|live| live.multicast),
            nearby,
            peers,
            pairings: state
                .pending
                .values()
                .filter(|pending| pending.deadline > Instant::now())
                .map(|item| item.view.clone())
                .collect(),
            pairing_connecting: state.outgoing_pair.is_some() && state.pending.is_empty(),
            issue: state.issue,
            shared_revision: state.shared_revision,
            transfers: self.0.transfers.views(),
            transfer_history: transfer::history(&state.db).map_err(io::Error::other)?,
            file_requests: state
                .file_requests
                .values()
                .filter(|request| request.expires > Instant::now())
                .map(|request| request.view.clone())
                .collect(),
        })
    }

    pub(super) fn ask_pair(
        &self,
        fingerprint: Option<String>,
        address: Option<String>,
    ) -> io::Result<()> {
        let mut state = self.state()?;
        let live = state.running.clone().ok_or_else(denied)?;
        if state.outgoing_pair.is_some() || !state.pending.is_empty() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let (expected, address) = match (fingerprint, address) {
            (Some(key), None) => {
                let candidate = state
                    .nearby
                    .get(&key)
                    .filter(|value| value.compatible && value.seen.elapsed() < DISCOVERY_AGE)
                    .ok_or_else(denied)?;
                (Some(key), candidate.address)
            }
            (None, Some(address)) if address.len() <= 25 => {
                (None, address.parse::<SocketAddrV4>().map_err(|_| denied())?)
            }
            _ => return Err(denied()),
        };
        if address.port() == 0
            || !protocol::local(*address.ip(), live.loopback)
            || address == live.address
        {
            return Err(denied());
        }
        let permit = live.claim().ok_or_else(error)?;
        state.issue = None;
        state.outgoing_pair = Some(address);
        let agent = self.clone();
        let spawning = thread::Builder::new()
            .name("sync-connect-pair".into())
            .spawn(move || {
                let _permit = permit;
                let result = agent.outgoing_pair(&live, address, expected.as_deref());
                if let Ok(mut state) = agent.state() {
                    if Self::current(&state, &live) {
                        state.outgoing_pair = None;
                        if let Err(problem) = result {
                            if state.issue.is_none() && state.pending.is_empty() {
                                state.issue = Some(pairing_issue(&problem));
                            }
                        }
                    }
                }
                agent.changed();
            });
        if let Err(problem) = spawning {
            state.outgoing_pair = None;
            return Err(problem);
        }
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn pairing_code(&self, id: &str) -> io::Result<String> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let state = self.state()?;
        let pending = state
            .pending
            .get(id)
            .filter(|item| item.deadline > Instant::now() && item.answer.is_some())
            .ok_or(io::ErrorKind::TimedOut)?;
        Ok(pending.code.clone())
    }

    pub(super) fn decide(&self, id: &str, code: Option<&str>) -> io::Result<()> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let mut state = self.state()?;
        let accept = code.is_some();
        let pending = state
            .pending
            .get_mut(id)
            .filter(|item| item.deadline > Instant::now())
            .ok_or(io::ErrorKind::TimedOut)?;
        let correct = code.is_none_or(|code| code == pending.code);
        let answer = pending.answer.take().ok_or(io::ErrorKind::AlreadyExists)?;
        answer
            .try_send(accept && correct)
            .map_err(io::Error::other)?;
        pending.view.confirmed = true;
        drop(state);
        self.changed();
        if correct {
            Ok(())
        } else {
            Err(denied())
        }
    }

    pub(super) fn revoke(&self, fingerprint: &str) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        store::revoke(&state.db, fingerprint).map_err(io::Error::other)?;
        state
            .pending
            .retain(|_, pending| pending.fingerprint != fingerprint);
        state.reach.remove(fingerprint);
        state.inflight.remove(fingerprint);
        state.published.remove(fingerprint);
        state.replay.remove(fingerprint);
        state.receive_errors.remove(fingerprint);
        state.export_errors.remove(fingerprint);
        state
            .file_requests
            .retain(|_, request| request.fingerprint != fingerprint);
        state.shared_revision = state.shared_revision.wrapping_add(1);
        self.0.transfers.cancel(None, Some(fingerprint));
        if let Some(live) = &state.running {
            live.disconnect(Some(fingerprint));
        }
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn sharing(&self, fingerprint: &str) -> io::Result<(Grant, Choices)> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let choices = self
            .0
            .memory
            .as_ref()
            .ok_or_else(error)?
            .sharing_choices()
            .map_err(|_| error())?;
        let state = self.state()?;
        if store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .is_none()
        {
            return Err(denied());
        }
        let (grant, _) = shared::read_grant(&state.db, fingerprint).map_err(io::Error::other)?;
        Ok((grant, choices))
    }

    pub(super) fn save_sharing(&self, fingerprint: &str, grant: &Grant) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) || !grant.valid() {
            return Err(denied());
        }
        let choices = self
            .0
            .memory
            .as_ref()
            .ok_or_else(error)?
            .sharing_choices()
            .map_err(|_| error())?;
        if !choices.allows(grant) {
            return Err(denied());
        }
        let mut state = self.state()?;
        if store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .is_none()
        {
            return Err(denied());
        }
        shared::save_grant(&mut state.db, fingerprint, grant).map_err(io::Error::other)?;
        state.published.remove(fingerprint);
        state
            .file_requests
            .retain(|_, request| request.fingerprint != fingerprint);
        if let Some(live) = &state.running {
            live.disconnect(Some(fingerprint));
        }
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn search(&self, query: Search) -> io::Result<SearchPage> {
        shared::search(&self.state()?.db, query).map_err(io::Error::other)
    }

    pub(super) fn sync_now(&self, fingerprint: &str) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        if state.running.is_none()
            || store::find(&state.db, fingerprint)
                .map_err(io::Error::other)?
                .is_none()
        {
            return Err(denied());
        }
        state.published.remove(fingerprint);
        state.replay.insert(fingerprint.to_owned());
        if let Some(reach) = state.reach.get_mut(fingerprint) {
            reach.next = Instant::now();
        }
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn clear_received(&self, fingerprint: &str) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        shared::clear_received(&state.db, fingerprint).map_err(io::Error::other)?;
        state.shared_revision = state.shared_revision.wrapping_add(1);
        drop(state);
        self.changed();
        Ok(())
    }

    fn transfer_target(
        state: &State,
        fingerprint: &str,
    ) -> io::Result<(Arc<Live>, Peer, SocketAddrV4)> {
        let live = state.running.clone().ok_or_else(denied)?;
        let reachable = state.reach.get(fingerprint).is_some_and(|reach| {
            reach.failures == 0 && reach.seen.is_some_and(|seen| seen.elapsed() < ONLINE_AGE)
        });
        if !reachable {
            return Err(denied());
        }
        let peer = store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        let address =
            route::paired_address(None, &peer.address, live.loopback).ok_or_else(denied)?;
        Ok((live, peer, address))
    }

    pub(super) fn send_files(&self, fingerprint: &str, paths: Vec<PathBuf>) -> io::Result<usize> {
        if !protocol::valid_fingerprint(fingerprint) || !(1..=4).contains(&paths.len()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let files = paths
            .into_iter()
            .map(|path| transfer::open_source(&path))
            .collect::<io::Result<Vec<_>>>()?;
        self.send_opened(fingerprint, files, None)
    }

    fn send_opened(
        &self,
        fingerprint: &str,
        files: Vec<(File, String, u64)>,
        epoch: Option<i64>,
    ) -> io::Result<usize> {
        let (live, peer, address) = Self::transfer_target(&*self.state()?, fingerprint)?;
        let mut queued = 0;
        for (file, name, size) in files {
            let Some(permit) = live.claim() else {
                break;
            };
            let id = match self.0.transfers.start(
                fingerprint,
                &peer.name,
                name.clone(),
                size,
                false,
                now_ms(),
            ) {
                Ok(id) => id,
                Err(error) if queued == 0 => return Err(error),
                Err(_) => break,
            };
            let (agent, active, peer, task) =
                (self.clone(), live.clone(), peer.clone(), id.clone());
            let worker = thread::Builder::new()
                .name("sync-connect-send".into())
                .spawn(move || {
                    let _permit = permit;
                    let send = || -> io::Result<Option<PathBuf>> {
                        let mut channel =
                            active.tls.dial(address.into(), Some(&peer.fingerprint))?;
                        let _watch = active.watch(&channel)?;
                        {
                            let state = agent.state()?;
                            if !Self::current(&state, &active)
                                || store::find(&state.db, &peer.fingerprint)
                                    .map_err(io::Error::other)?
                                    .is_none()
                                || epoch.is_some_and(|expected| {
                                    shared::read_grant(&state.db, &peer.fingerprint)
                                        .map(|(_, actual)| actual)
                                        .ok()
                                        != Some(expected)
                                })
                            {
                                return Err(denied());
                            }
                        }
                        let cancel = agent.0.transfers.attach(&task, &channel)?;
                        channel.cancel_with(cancel.clone());
                        channel.send(&Frame::new(
                            task.clone(),
                            Request {
                                from: active.hello.clone(),
                                operation: Operation::Transfer { name, size },
                            },
                        ))?;
                        let reply: Frame<Reply> =
                            channel.receive(Some(transfer::WAIT + Duration::from_secs(5)))?;
                        if !reply.matches(&task)
                            || !matches!(reply.body, Reply::TransferDecision { accepted: true })
                        {
                            return Err(denied());
                        }
                        agent.0.transfers.accept_progress(&task);
                        agent.changed();
                        transfer::stream_out(&mut channel, file, size, &cancel, |bytes| {
                            if agent.0.transfers.progress(&task, bytes) {
                                agent.changed();
                            }
                        })?;
                        let reply: Frame<Reply> = channel.receive(None)?;
                        if !reply.matches(&task) || !matches!(reply.body, Reply::TransferSaved) {
                            return Err(error());
                        }
                        Ok(None)
                    };
                    let result = send();
                    agent.finish_transfer(&task, result);
                });
            if let Err(error) = worker {
                self.finish_transfer(&id, Err(error));
                break;
            }
            queued += 1;
        }
        if queued == 0 {
            return Err(error());
        }
        self.changed();
        Ok(queued)
    }

    pub(super) fn request_file(
        &self,
        fingerprint: &str,
        entity: String,
        revision: i64,
    ) -> io::Result<bool> {
        if !protocol::valid_fingerprint(fingerprint) || !protocol::valid_id(&entity) || revision < 0
        {
            return Err(denied());
        }
        let (live, peer, address) = {
            let state = self.state()?;
            if !shared::received_file(&state.db, fingerprint, &entity, revision)
                .map_err(io::Error::other)?
            {
                return Ok(false);
            }
            Self::transfer_target(&state, fingerprint)?
        };
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = live.tls.dial(address.into(), Some(&peer.fingerprint))?;
        let _watch = live.watch(&channel)?;
        {
            let state = self.state()?;
            if !Self::current(&state, &live)
                || !shared::received_file(&state.db, fingerprint, &entity, revision)
                    .map_err(io::Error::other)?
            {
                return Ok(false);
            }
        }
        let id = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation: Operation::RequestFile { entity, revision },
            },
        ))?;
        let reply: Frame<Reply> = channel.receive(None)?;
        Ok(reply.matches(&id) && matches!(reply.body, Reply::FileRequested { queued: true }))
    }

    fn queue_file_request(
        &self,
        live: &Live,
        channel: &Channel,
        remote: &Hello,
        entity: String,
        revision: i64,
    ) -> io::Result<bool> {
        let mut state = self.state()?;
        self.trusted(&state, live, channel, remote)?;
        state
            .file_requests
            .retain(|_, request| request.expires > Instant::now());
        if !protocol::valid_id(&entity)
            || revision < 0
            || state.file_requests.len() >= 4
            || state
                .file_requests
                .values()
                .any(|request| request.fingerprint == channel.fingerprint)
        {
            return Ok(false);
        }
        let (grant, epoch) =
            shared::read_grant(&state.db, &channel.fingerprint).map_err(io::Error::other)?;
        if !grant.categories.contains(&shared::Category::Files) {
            return Ok(false);
        }
        let Some(memory) = &self.0.memory else {
            return Ok(false);
        };
        let (_, items) = memory.export_shared(&grant).map_err(|_| error())?;
        let Some(item) = items.into_iter().find(|item| {
            item.category == shared::Category::Files
                && item.id == entity
                && item.revision == revision
        }) else {
            return Ok(false);
        };
        let id = Uuid::new_v4().to_string();
        state.file_requests.insert(
            id.clone(),
            FileRequest {
                view: FileRequestView {
                    id,
                    title: item.title,
                    peer_name: remote.name.clone(),
                },
                fingerprint: channel.fingerprint.clone(),
                entity,
                revision,
                epoch,
                expires: Instant::now() + transfer::WAIT,
            },
        );
        drop(state);
        self.changed();
        Ok(true)
    }

    pub(super) fn respond_file_request(&self, id: &str, approve: bool) -> io::Result<bool> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let (request, grant) = {
            let mut state = self.state()?;
            let Some(request) = state.file_requests.remove(id) else {
                return Ok(false);
            };
            let (grant, epoch) =
                shared::read_grant(&state.db, &request.fingerprint).map_err(io::Error::other)?;
            if !approve {
                return Ok(true);
            }
            if request.epoch != epoch || request.expires <= Instant::now() {
                return Ok(false);
            }
            (request, grant)
        };
        let memory = self.0.memory.as_ref().ok_or_else(error)?;
        let Ok((file, (name, size))) =
            memory.requested_shared_file(&grant, &request.entity, request.revision, |path| {
                let (file, name, size) = transfer::open_source(path)?;
                Ok((file, (name, size)))
            })
        else {
            return Ok(false);
        };
        self.send_opened(
            &request.fingerprint,
            vec![(file, name, size)],
            Some(request.epoch),
        )?;
        Ok(true)
    }

    fn finish_transfer(&self, id: &str, result: io::Result<Option<PathBuf>>) {
        if let Ok(state) = self.state() {
            let _ = self.0.transfers.finish(&state.db, id, result, now_ms());
        }
        self.changed();
    }

    pub(super) fn transfer_decide(&self, id: &str, path: Option<PathBuf>) -> io::Result<()> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        self.0.transfers.decide(id, path)
    }

    pub(super) fn transfer_cancel(&self, id: &str) -> io::Result<()> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        self.0.transfers.cancel(Some(id), None);
        self.changed();
        Ok(())
    }

    pub(super) fn reveal_received(&self, id: &str) -> io::Result<PathBuf> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let path = transfer::received_path(&self.state()?.db, id)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        transfer::reveal_directory(&path)
    }

    fn receive_transfer(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        remote: &Hello,
        name: String,
        size: u64,
    ) -> io::Result<()> {
        let task = {
            let state = self.state()?;
            self.trusted(&state, live, channel, remote)?;
            self.0.transfers.start(
                &channel.fingerprint,
                &remote.name,
                name.clone(),
                size,
                true,
                now_ms(),
            )?
        };
        let result = (|| {
            let cancelled = self.0.transfers.attach(&task, channel)?;
            channel.cancel_with(cancelled.clone());
            let answer = self.0.transfers.receiver(&task)?;
            self.changed();
            let deadline = Instant::now() + transfer::WAIT;
            let directory = loop {
                match answer.try_recv() {
                    Ok(Some(path)) => break transfer::destination(&path, size),
                    Ok(None) => break Err(denied()),
                    Err(_) if deadline <= Instant::now() => {
                        break Err(io::ErrorKind::TimedOut.into())
                    }
                    Err(_) => channel.check_waiting_sender()?,
                }
            };
            let directory = match directory {
                Ok(path) => path,
                Err(error) => {
                    let _ = channel.send(&Frame::new(
                        id.clone(),
                        Reply::TransferDecision { accepted: false },
                    ));
                    return Err(error);
                }
            };
            let mut temporary = tempfile::Builder::new()
                .prefix(".sync-transfer-")
                .tempfile_in(&directory)?;
            {
                let state = self.state()?;
                self.trusted(&state, live, channel, remote)?;
            }
            channel.send(&Frame::new(
                id.clone(),
                Reply::TransferDecision { accepted: true },
            ))?;
            self.0.transfers.accept_progress(&task);
            self.changed();
            transfer::stream_in(channel, &mut temporary, size, &cancelled, |bytes| {
                if self.0.transfers.progress(&task, bytes) {
                    self.changed();
                }
            })?;
            let saved = {
                let state = self.state()?;
                self.trusted(&state, live, channel, remote)?;
                if cancelled.load(Ordering::Acquire) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                transfer::persist(temporary, &directory, &name)?
            };
            let _ = channel.send(&Frame::new(id, Reply::TransferSaved));
            Ok(Some(saved))
        })();
        self.finish_transfer(&task, result);
        Ok(())
    }

    fn share_page(
        &self,
        live: &Live,
        channel: &Channel,
        remote: &Hello,
        cursor: Cursor,
    ) -> io::Result<Option<Page>> {
        if !cursor.valid() {
            return Err(denied());
        }
        let fingerprint = channel.fingerprint.as_str();
        let (grant, epoch, published) = {
            let state = self.state()?;
            self.trusted(&state, live, channel, remote)?;
            let (grant, epoch) =
                shared::read_grant(&state.db, fingerprint).map_err(io::Error::other)?;
            (grant, epoch, state.published.get(fingerprint).copied())
        };
        let has_selection = !grant.categories.is_empty();
        let (revision, items) = if !has_selection {
            (0, (published != Some((epoch, 0))).then(Vec::new))
        } else {
            let Some((memory, revision)) = self.0.memory.as_ref().and_then(|memory| {
                memory
                    .export_revision()
                    .ok()
                    .map(|revision| (memory, revision))
            }) else {
                self.state()?
                    .export_errors
                    .insert(fingerprint.to_owned(), "O índice local está indisponível.");
                return Ok(None);
            };
            if published == Some((epoch, revision)) {
                (revision, None)
            } else {
                let Ok((revision, items)) = memory.export_shared(&grant) else {
                    self.state()?.export_errors.insert(
                        fingerprint.to_owned(),
                        "Falha ao preparar os metadados autorizados.",
                    );
                    return Ok(None);
                };
                (revision, Some(items))
            }
        };
        let mut state = self.state()?;
        self.trusted(&state, live, channel, remote)?;
        if shared::read_grant(&state.db, fingerprint).map_err(io::Error::other)? != (grant, epoch) {
            return Err(denied());
        }
        if has_selection
            && self
                .0
                .memory
                .as_ref()
                .and_then(|service| service.export_revision().ok())
                != Some(revision)
        {
            state.export_errors.insert(
                fingerprint.to_owned(),
                "O índice local mudou durante a leitura. A exportação será tentada novamente.",
            );
            return Ok(None);
        }
        let Ok(page) = shared::journal(&mut state.db, fingerprint, items, cursor) else {
            state.export_errors.insert(
                fingerprint.to_owned(),
                "A página não pôde ser preparada com o ponto de sincronização solicitado.",
            );
            return Ok(None);
        };
        state.export_errors.remove(fingerprint);
        state
            .published
            .insert(fingerprint.to_owned(), (page.cursor.epoch, revision));
        Ok(Some(page))
    }

    fn current(state: &State, live: &Live) -> bool {
        !live.stop.load(Ordering::Acquire)
            && state
                .running
                .as_deref()
                .is_some_and(|active| std::ptr::eq(active, live))
    }

    fn permit_pair(&self, live: &Live, address: Ipv4Addr) -> io::Result<()> {
        let mut state = self.state()?;
        if !Self::current(&state, live) || state.pending.len() >= MAX_PENDING {
            return Err(denied());
        }
        state
            .attempts
            .retain(|_, (since, _)| since.elapsed() < Duration::from_secs(60));
        if state.attempts.len() >= MAX_NEARBY && !state.attempts.contains_key(&address) {
            return Err(denied());
        }
        let entry = state.attempts.entry(address).or_insert((Instant::now(), 0));
        if entry.1 >= 4 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        entry.1 += 1;
        Ok(())
    }

    fn confirm_pair(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: &str,
        remote: Hello,
        ip: Ipv4Addr,
        incoming: bool,
    ) -> io::Result<()> {
        if !remote.valid()
            || remote.installation == live.hello.installation
            || channel.fingerprint == live.tls.fingerprint
        {
            return Err(denied());
        }
        let code = channel.code(id)?;
        // Incoming request IDs are controlled by the other installation. Keep
        // user-facing decision IDs local and unguessable.
        let decision_id = Uuid::new_v4().to_string();
        let (send, receive) = mpsc::sync_channel(1);
        let deadline = Instant::now() + PAIR_WAIT;
        let address = SocketAddrV4::new(ip, remote.port);
        {
            let mut state = self.state()?;
            if !Self::current(&state, live)
                || state.pending.len() >= MAX_PENDING
                || (incoming
                    && state.outgoing_pair == Some(address)
                    && live.tls.fingerprint < channel.fingerprint)
                || state
                    .pending
                    .values()
                    .any(|pending| pending.fingerprint == channel.fingerprint)
            {
                return Err(denied());
            }
            state.issue = None;
            state.pending.insert(
                decision_id.clone(),
                Pending {
                    fingerprint: channel.fingerprint.clone(),
                    deadline,
                    answer: Some(send),
                    code,
                    view: PairView {
                        id: decision_id.clone(),
                        name: remote.name.clone(),
                        incoming,
                        expires_at_utc_ms: now_ms() + PAIR_WAIT.as_millis() as i64,
                        confirmed: false,
                    },
                },
            );
        }
        self.changed();
        let result = (|| {
            if incoming {
                channel.send(&Frame::new(
                    id.to_owned(),
                    Reply::PairReady {
                        from: live.hello.clone(),
                    },
                ))?;
            }
            if !exchange_pair_decisions(channel, id, &receive, deadline)? {
                return Ok(());
            }
            let mut state = self.state()?;
            if !Self::current(&state, live) || !state.pending.contains_key(&decision_id) {
                return Err(denied());
            }
            for previous in store::peers(&state.db).map_err(io::Error::other)? {
                if previous.installation == remote.installation
                    && previous.fingerprint != channel.fingerprint
                {
                    live.disconnect(Some(&previous.fingerprint));
                    state.reach.remove(&previous.fingerprint);
                }
            }
            store::remember(
                &mut state.db,
                &Peer {
                    fingerprint: channel.fingerprint.clone(),
                    installation: remote.installation,
                    name: remote.name,
                    address: address.to_string(),
                    last_seen: Some(now_ms()),
                },
            )
            .map_err(io::Error::other)?;
            state.shared_revision = state.shared_revision.wrapping_add(1);
            state.reach.insert(
                channel.fingerprint.clone(),
                Reachability {
                    next: Instant::now() + Duration::from_secs(1),
                    seen: None,
                    failures: 0,
                    identity_changed: false,
                    trust_revoked: false,
                    syncing_until: None,
                    pairing_until: Some(Instant::now() + PAIR_SETTLING),
                },
            );
            state.issue = None;
            Ok(())
        })();
        if let Ok(mut state) = self.state() {
            if state.pending.remove(&decision_id).is_some() && Self::current(&state, live) {
                if let Err(problem) = &result {
                    state.issue = Some(pairing_issue(problem));
                }
            }
        }
        self.changed();
        result
    }

    fn outgoing_pair(
        &self,
        live: &Arc<Live>,
        address: SocketAddrV4,
        expected: Option<&str>,
    ) -> io::Result<()> {
        self.permit_pair(live, *address.ip())?;
        let mut channel = live.tls.dial(address.into(), expected)?;
        let _watch = live.watch(&channel)?;
        let id = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation: Operation::Pair,
            },
        ))?;
        let reply: Frame<Reply> = channel.receive(None)?;
        if !reply.matches(&id) {
            return Err(denied());
        }
        let Reply::PairReady { from } = reply.body else {
            return Err(denied());
        };
        self.confirm_pair(live, &mut channel, &id, from, *address.ip(), false)
    }

    fn trusted(
        &self,
        state: &State,
        live: &Live,
        channel: &Channel,
        remote: &Hello,
    ) -> io::Result<()> {
        if !Self::current(state, live)
            || !store::find(&state.db, &channel.fingerprint)
                .map_err(io::Error::other)?
                .is_some_and(|peer| peer.installation == remote.installation)
        {
            return Err(denied());
        }
        Ok(())
    }

    fn observed(
        state: &mut State,
        fingerprint: &str,
        remote: &Hello,
        ip: Ipv4Addr,
        outbound: bool,
    ) -> io::Result<()> {
        let last_seen = now_ms();
        let address = SocketAddrV4::new(ip, remote.port).to_string();
        let refresh = store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .is_some_and(|peer| {
                peer.last_seen
                    .is_none_or(|last| last_seen.saturating_sub(last) >= 12_000)
                    || peer.address != address
                    || peer.name != remote.name
            });
        if refresh {
            store::seen(
                &state.db,
                &Peer {
                    fingerprint: fingerprint.to_owned(),
                    installation: remote.installation.clone(),
                    name: remote.name.clone(),
                    address,
                    last_seen: Some(last_seen),
                },
            )
            .map_err(io::Error::other)?;
        }
        let next = if outbound {
            Instant::now() + Duration::from_secs(13)
        } else {
            state
                .reach
                .get(fingerprint)
                .map_or_else(Instant::now, |reach| reach.next)
        };
        let syncing_until = state
            .reach
            .get(fingerprint)
            .and_then(|reach| reach.syncing_until);
        state.reach.insert(
            fingerprint.to_owned(),
            Reachability {
                next,
                seen: Some(Instant::now()),
                failures: 0,
                identity_changed: false,
                trust_revoked: false,
                syncing_until,
                pairing_until: None,
            },
        );
        Ok(())
    }

    fn incoming(&self, live: &Arc<Live>, socket: TcpStream, ip: Ipv4Addr) -> io::Result<()> {
        let mut channel = live.tls.accept(socket)?;
        let _watch = live.watch(&channel)?;
        let request: Frame<Request> = channel.receive(None)?;
        if !request.valid() || !request.body.from.valid() {
            return Err(denied());
        }
        let Frame { id, body, .. } = request;
        match body.operation {
            Operation::Pair => {
                self.permit_pair(live, ip)?;
                self.confirm_pair(live, &mut channel, &id, body.from, ip, true)
            }
            Operation::Transfer { name, size } => {
                self.receive_transfer(live, &mut channel, id, &body.from, name, size)
            }
            Operation::RequestFile { entity, revision } => {
                let queued =
                    self.queue_file_request(live, &channel, &body.from, entity, revision)?;
                channel.send(&Frame::new(id, Reply::FileRequested { queued }))
            }
            operation @ (Operation::Presence | Operation::Pull { .. }) => {
                {
                    let mut state = self.state()?;
                    if self.trusted(&state, live, &channel, &body.from).is_err() {
                        drop(state);
                        channel.send(&Frame::new(id, Reply::Rejected))?;
                        return Err(denied());
                    }
                    Self::observed(&mut state, &channel.fingerprint, &body.from, ip, false)?;
                }
                let page = match operation {
                    Operation::Pull { cursor } => {
                        self.share_page(live, &channel, &body.from, cursor)?
                    }
                    _ => None,
                };
                let response = if let Some(page) = page {
                    Reply::Shared {
                        from: live.hello.clone(),
                        page,
                    }
                } else {
                    Reply::Presence {
                        from: live.hello.clone(),
                    }
                };
                channel.send(&Frame::new(id, response))?;
                self.changed();
                Ok(())
            }
        }
    }

    fn probe(&self, live: &Arc<Live>, peer: Peer, address: SocketAddrV4, mut replay: bool) {
        let mut wait_for_export = false;
        let result = (|| {
            for _ in 0..PAGES_PER_PROBE {
                let mut channel = live.tls.dial(address.into(), Some(&peer.fingerprint))?;
                let _watch = live.watch(&channel)?;
                let stored = {
                    let state = self.state()?;
                    if !Self::current(&state, live)
                        || store::find(&state.db, &peer.fingerprint)
                            .map_err(io::Error::other)?
                            .is_none()
                    {
                        return Err(denied());
                    }
                    shared::read_cursor(&state.db, &peer.fingerprint).map_err(io::Error::other)?
                };
                let cursor = if replay { Cursor::default() } else { stored };
                let id = Uuid::new_v4().to_string();
                channel.send(&Frame::new(
                    id.clone(),
                    Request {
                        from: live.hello.clone(),
                        operation: Operation::Pull { cursor },
                    },
                ))?;
                let reply: Frame<Reply> = channel.receive(None)?;
                if !reply.matches(&id) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let (from, page) = match reply.body {
                    Reply::Presence { from } => (from, None),
                    Reply::Shared { from, page } => (from, Some(page)),
                    Reply::Rejected => return Err(io::ErrorKind::ConnectionRefused.into()),
                    _ => return Err(io::ErrorKind::InvalidData.into()),
                };
                if !from.valid() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let mut state = self.state()?;
                self.trusted(&state, live, &channel, &from)?;
                Self::observed(&mut state, &peer.fingerprint, &from, *address.ip(), true)?;
                let Some(page) = page else {
                    wait_for_export = true;
                    state.receive_errors.insert(
                        peer.fingerprint.clone(),
                        "A origem respondeu, mas não enviou metadados. Confira o diagnóstico nela.",
                    );
                    if replay {
                        state.replay.insert(peer.fingerprint.clone());
                    }
                    if let Some(reach) = state.reach.get_mut(&peer.fingerprint) {
                        reach.next = Instant::now() + Duration::from_secs(3);
                        reach.syncing_until = None;
                    }
                    break;
                };
                let continue_pull = page.more || page.has_changes();
                let applied = shared::apply(
                    &mut state.db,
                    &peer.fingerprint,
                    stored,
                    cursor,
                    page,
                    now_ms(),
                )
                .map_err(|problem| {
                    if matches!(problem, rusqlite::Error::InvalidQuery) {
                        io::Error::from(io::ErrorKind::InvalidData)
                    } else {
                        io::Error::other(problem)
                    }
                })?;
                replay = false;
                state.receive_errors.remove(&peer.fingerprint);
                if applied {
                    state.shared_revision = state.shared_revision.wrapping_add(1);
                }
                if !continue_pull {
                    break;
                }
                if let Some(reach) = state.reach.get_mut(&peer.fingerprint) {
                    reach.next = Instant::now();
                    reach.syncing_until = Some(Instant::now() + Duration::from_millis(1200));
                }
            }
            Ok(())
        })();
        if let Ok(mut state) = self.state() {
            if Self::current(&state, live) {
                state.inflight.remove(&peer.fingerprint);
                if !wait_for_export && state.replay.contains(&peer.fingerprint) {
                    if let Some(reach) = state.reach.get_mut(&peer.fingerprint) {
                        reach.next = Instant::now();
                    }
                }
                if let Err(problem) = result {
                    let pairing_until = state
                        .reach
                        .get(&peer.fingerprint)
                        .and_then(|reach| reach.pairing_until);
                    let settling = pairing_until.is_some_and(|until| until > Instant::now());
                    let trust_revoked = problem.kind() == io::ErrorKind::ConnectionRefused
                        && problem.raw_os_error().is_none()
                        && !settling;
                    if store::find(&state.db, &peer.fingerprint)
                        .ok()
                        .flatten()
                        .is_some()
                    {
                        let description = if trust_revoked {
                            "O dispositivo de origem revogou o acesso."
                        } else {
                            match problem.kind() {
                                io::ErrorKind::PermissionDenied => {
                                    "Não foi possível confirmar a identidade do dispositivo."
                                }
                                io::ErrorKind::InvalidData => {
                                    "A página recebida ou seu ponto de sincronização é inválido."
                                }
                                io::ErrorKind::Other => {
                                    "Não foi possível consultar ou gravar o índice compartilhado."
                                }
                                _ => "Não foi possível concluir a conexão com o dispositivo.",
                            }
                        };
                        state
                            .receive_errors
                            .insert(peer.fingerprint.clone(), description);
                        if trust_revoked
                            && !state
                                .reach
                                .get(&peer.fingerprint)
                                .is_some_and(|reach| reach.trust_revoked)
                        {
                            let _ = shared::save_grant(
                                &mut state.db,
                                &peer.fingerprint,
                                &Grant::default(),
                            );
                            let _ = shared::clear_received(&state.db, &peer.fingerprint);
                            state.published.remove(&peer.fingerprint);
                            state
                                .file_requests
                                .retain(|_, request| request.fingerprint != peer.fingerprint);
                            self.0.transfers.cancel(None, Some(&peer.fingerprint));
                            live.disconnect(Some(&peer.fingerprint));
                            state.shared_revision = state.shared_revision.wrapping_add(1);
                        }
                        let failures = state
                            .reach
                            .get(&peer.fingerprint)
                            .map_or(1, |value| value.failures.saturating_add(1));
                        state.reach.insert(
                            peer.fingerprint,
                            Reachability {
                                next: Instant::now()
                                    + Duration::from_secs(if settling {
                                        1
                                    } else {
                                        (3u64 << failures.min(5)).min(60)
                                    }),
                                seen: None,
                                failures,
                                identity_changed: problem.kind() == io::ErrorKind::PermissionDenied,
                                trust_revoked,
                                syncing_until: None,
                                pairing_until,
                            },
                        );
                    }
                }
            }
        }
        self.changed();
    }

    fn run(&self, live: Arc<Live>, listener: TcpListener, udp: Option<UdpSocket>) {
        let mut announce_due = Instant::now();
        let mut probe_due = Instant::now();
        let announcement = serde_json::to_vec(&Announcement {
            protocol: protocol::MAGIC.into(),
            version: protocol::VERSION,
            name: live.hello.name.clone(),
            port: live.hello.port,
            fingerprint: live.tls.fingerprint.clone(),
        })
        .unwrap_or_default();
        while !live.stop.load(Ordering::Acquire) {
            if let Some(socket) = &udp {
                if Instant::now() >= announce_due {
                    let _ =
                        socket.send_to(&announcement, (protocol::GROUP, protocol::DISCOVERY_PORT));
                    announce_due = Instant::now() + Duration::from_secs(5);
                }
                self.discover(&live, socket);
            }
            for _ in 0..4 {
                let Ok((socket, SocketAddr::V4(address))) = listener.accept() else {
                    break;
                };
                if !protocol::local(*address.ip(), live.loopback) {
                    continue;
                }
                let Some(permit) = live.claim() else {
                    break;
                };
                let (agent, live) = (self.clone(), live.clone());
                let _ = thread::Builder::new()
                    .name("sync-connect-rpc".into())
                    .spawn(move || {
                        let _permit = permit;
                        let _ = agent.incoming(&live, socket, *address.ip());
                    });
            }
            if Instant::now() >= probe_due {
                probe_due = Instant::now() + Duration::from_secs(1);
                self.schedule(&live);
            }
            thread::park_timeout(Duration::from_millis(200));
        }
    }

    fn discover(&self, live: &Live, socket: &UdpSocket) {
        let mut buffer = [0; 1024];
        let mut changed = false;
        for _ in 0..12 {
            let Ok((size, SocketAddr::V4(source))) = socket.recv_from(&mut buffer) else {
                break;
            };
            if size == buffer.len() || !protocol::local(*source.ip(), live.loopback) {
                continue;
            }
            let Ok(packet) = serde_json::from_slice::<Announcement>(&buffer[..size]) else {
                continue;
            };
            if !packet.valid() || packet.fingerprint == live.tls.fingerprint {
                continue;
            }
            if let Ok(mut state) = self.state() {
                if !Self::current(&state, live) {
                    break;
                }
                if state.nearby.len() >= MAX_NEARBY
                    && !state.nearby.contains_key(&packet.fingerprint)
                {
                    continue;
                }
                let address = SocketAddrV4::new(*source.ip(), packet.port);
                let compatible = packet.version == protocol::VERSION;
                let previous = state.nearby.insert(
                    packet.fingerprint.clone(),
                    Nearby {
                        fingerprint: packet.fingerprint.clone(),
                        name: packet.name.clone(),
                        address,
                        compatible,
                        seen: Instant::now(),
                    },
                );
                if previous.is_none_or(|prev| {
                    prev.address != address
                        || prev.compatible != compatible
                        || prev.name != packet.name
                }) {
                    if let Some(reach) = state.reach.get_mut(&packet.fingerprint) {
                        reach.next = Instant::now();
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.changed();
        }
    }

    fn schedule(&self, live: &Arc<Live>) {
        let Ok(mut state) = self.state() else {
            return;
        };
        if !Self::current(&state, live) {
            return;
        }
        let before = state.nearby.len();
        state
            .nearby
            .retain(|_, candidate| candidate.seen.elapsed() < DISCOVERY_AGE);
        let before_requests = state.file_requests.len();
        state
            .file_requests
            .retain(|_, request| request.expires > Instant::now());
        let mut changed =
            before != state.nearby.len() || before_requests != state.file_requests.len();
        for reach in state.reach.values_mut() {
            if reach
                .syncing_until
                .is_some_and(|until| until <= Instant::now())
            {
                reach.syncing_until = None;
                changed = true;
            }
        }
        let peers = store::peers(&state.db).unwrap_or_default();
        for peer in peers
            .into_iter()
            .filter(|_| live.workers.load(Ordering::Acquire) < 4)
        {
            if state.inflight.contains(&peer.fingerprint)
                || state
                    .pending
                    .values()
                    .any(|pending| pending.fingerprint == peer.fingerprint)
                || state
                    .reach
                    .get(&peer.fingerprint)
                    .is_some_and(|reach| reach.next > Instant::now())
            {
                continue;
            }
            let address = state
                .nearby
                .get(&peer.fingerprint)
                .filter(|value| value.compatible)
                .map(|value| value.address);
            let Some(address) = route::paired_address(address, &peer.address, live.loopback) else {
                changed |= state
                    .receive_errors
                    .insert(
                        peer.fingerprint.clone(),
                        "O dispositivo está sem endereço válido na rede local.",
                    )
                    .is_none();
                state.replay.remove(&peer.fingerprint);
                continue;
            };
            let Some(permit) = live.claim() else {
                break;
            };
            let key = peer.fingerprint.clone();
            let replay = state.replay.remove(&key);
            state.inflight.insert(key.clone());
            changed = true;
            let (agent, active) = (self.clone(), live.clone());
            if thread::Builder::new()
                .name("sync-connect-presence".into())
                .spawn(move || {
                    let _permit = permit;
                    agent.probe(&active, peer, address, replay);
                })
                .is_err()
            {
                state.inflight.remove(&key);
                state
                    .receive_errors
                    .insert(key, "Não foi possível iniciar a sincronização.");
            }
        }
        drop(state);
        if changed {
            self.changed();
        }
    }
}

fn exchange_pair_decisions(
    channel: &mut Channel,
    id: &str,
    local: &mpsc::Receiver<bool>,
    deadline: Instant,
) -> io::Result<bool> {
    fn peer_decision(channel: &mut Channel, id: &str, wait: Duration) -> io::Result<()> {
        let reply: Frame<Reply> = channel.receive(Some(wait))?;
        if !reply.matches(id) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match reply.body {
            Reply::Decision { accepted: true } => Ok(()),
            Reply::Decision { accepted: false } => Err(io::ErrorKind::ConnectionRefused.into()),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    let mut remote_confirmed = false;
    loop {
        let wait = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(io::ErrorKind::TimedOut)?;
        match local.try_recv() {
            Ok(accepted) => {
                channel.send(&Frame::new(id.to_owned(), Reply::Decision { accepted }))?;
                if accepted && !remote_confirmed {
                    peer_decision(channel, id, wait)?;
                }
                return Ok(accepted);
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(io::ErrorKind::ConnectionAborted.into())
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if channel.message_ready(wait.min(Duration::from_millis(125)))? {
            if remote_confirmed {
                return Err(io::ErrorKind::InvalidData.into());
            }
            peer_decision(channel, id, wait.min(Duration::from_secs(5)))?;
            remote_confirmed = true;
        }
    }
}

fn discovery_socket() -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, protocol::DISCOVERY_PORT))?;
    socket.join_multicast_v4(&protocol::GROUP, &Ipv4Addr::UNSPECIFIED)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

fn local_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // UDP connect selects the route and source interface without sending a packet.
    socket
        .connect((protocol::GROUP, protocol::DISCOVERY_PORT))
        .ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(address) if protocol::local(*address.ip(), false) => Some(*address.ip()),
        _ => None,
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;

    #[cfg(windows)]
    fn peer(directory: &PathBuf, id: &str, name: &str) -> Connect {
        fixture_peer(directory, id, name, None)
    }

    #[cfg(windows)]
    fn fixture_peer(
        directory: &PathBuf,
        id: &str,
        name: &str,
        memory: Option<MemoryService>,
    ) -> Connect {
        let connect = Connect::open(directory.clone(), Arc::new(|| {}), memory).unwrap();
        connect.enable_on(id, name, true, false).unwrap();
        connect
    }

    fn isolated_peer(directory: &std::path::Path, name: &str) -> Connect {
        isolated_peer_with_index(directory, name, None)
    }

    fn isolated_peer_with_index(
        directory: &std::path::Path,
        name: &str,
        memory: Option<MemoryService>,
    ) -> Connect {
        let connect = Connect::open(directory.to_owned(), Arc::new(|| {}), memory).unwrap();
        let material =
            ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
                .unwrap();
        connect
            .enable_with(&Uuid::new_v4().to_string(), name, true, false, || {
                Tls::new(material.as_ref())
            })
            .unwrap();
        connect
    }

    #[track_caller]
    fn wait_for<T>(mut condition: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(value) = condition() {
                return value;
            }
            assert!(Instant::now() < end, "Connect condition timed out");
            thread::sleep(Duration::from_millis(25));
        }
    }

    #[test]
    fn both_platform_roles_find_initial_and_new_nested_files_through_the_shared_index() {
        use crate::memory::{connect_test_file_change, connect_test_index};
        let fixture = |name: &str, report: &str| {
            let storage = tempfile::tempdir().unwrap();
            let home = storage.path().join("profile");
            let scope = home.join("Desktop");
            let nested = scope.join("Sync fixture");
            std::fs::create_dir_all(&nested).unwrap();
            let nested = nested.canonicalize().unwrap();
            std::fs::write(nested.join(report), b"test metadata only").unwrap();
            for i in 0..58 {
                std::fs::write(nested.join(format!("filler-{i}.txt")), b"fixture").unwrap();
            }
            let memory = connect_test_index(&scope, home, storage.path().join("memory")).unwrap();
            let agent = isolated_peer_with_index(
                &storage.path().join("connect"),
                name,
                Some(memory.clone()),
            );
            let address = agent.status().unwrap().address.unwrap();
            let fingerprint = agent
                .state()
                .unwrap()
                .running
                .as_ref()
                .unwrap()
                .tls
                .fingerprint
                .clone();
            (storage, nested, memory, agent, address, fingerprint)
        };
        let (_windows, win_folder, win_memory, win, _, win_key) =
            fixture("Windows", "teste-windows.txt");
        let (mac_storage, mac_folder, mac_memory, mac, mac_address, mac_key) =
            fixture("macOS", "teste-mac.txt");
        win.ask_pair(None, Some(mac_address)).unwrap();
        let left = wait_for(|| win.status().unwrap().pairings.into_iter().next());
        let right = wait_for(|| mac.status().unwrap().pairings.into_iter().next());
        let code = win.pairing_code(&left.id).unwrap();
        win.decide(&left.id, Some(&code)).unwrap();
        mac.decide(&right.id, Some(&code)).unwrap();
        wait_for(|| {
            (win.status().unwrap().peers.len() == 1 && mac.status().unwrap().peers.len() == 1)
                .then_some(())
        });

        for (origin, target) in [(&win, &mac_key), (&mac, &win_key)] {
            let (_, choices) = origin.sharing(target).unwrap();
            let grant = Grant {
                categories: [shared::Category::Files].into_iter().collect(),
                folders: [choices.folders[0].scope.clone()].into_iter().collect(),
                ..Grant::default()
            };
            origin.save_sharing(target, &grant).unwrap();
            origin.sync_now(target).unwrap();
        }

        let query = |term: &str, key: Option<&str>| Search {
            term: term.into(),
            fingerprint: key.map(str::to_owned),
            category: Some(shared::Category::Files),
            offset: 0,
        };
        let contains = |destination: &Connect, term: &str, key: Option<&str>| {
            !serde_json::to_value(destination.search(query(term, key)).unwrap()).unwrap()["hits"]
                .as_array()
                .unwrap()
                .is_empty()
        };
        wait_for(|| {
            (contains(&mac, "teste-windows.txt", None)
                && contains(&win, "teste-mac.txt", Some(&mac_key)))
            .then_some(())
        });
        assert!(!contains(&mac, "teste-mac.txt", Some(&win_key)));
        wait_for(|| {
            let win = serde_json::to_value(win.status().unwrap()).unwrap();
            let mac = serde_json::to_value(mac.status().unwrap()).unwrap();
            (&win["peers"][0]["sync"]["sentRecords"] == 59
                && &mac["peers"][0]["sync"]["sentRecords"] == 59)
                .then_some(())
        });

        let win_new = win_folder.join("novo-windows.txt");
        let mac_new = mac_folder.join("novo-mac.txt");
        for (file, memory) in [(&win_new, &win_memory), (&mac_new, &mac_memory)] {
            std::fs::write(file, b"indexed after pairing").unwrap();
            assert!(connect_test_file_change(memory, file).unwrap());
        }
        for (destination, fingerprint) in [(&mac, &win_key), (&win, &mac_key)] {
            let mut state = destination.state().unwrap();
            state.reach.get_mut(fingerprint).unwrap().next = Instant::now();
        }
        wait_for(|| {
            (contains(&mac, "novo-windows.txt", Some(&win_key))
                && contains(&win, "novo-mac.txt", None))
            .then_some(())
        });
        let reopened = store::open(&mac_storage.path().join("connect")).unwrap();
        assert!(!serde_json::to_value(
            shared::search(&reopened, query("novo-windows.txt", Some(&win_key))).unwrap()
        )
        .unwrap()["hits"]
            .as_array()
            .unwrap()
            .is_empty());

        mac.clear_received(&win_key).unwrap();
        assert!(!contains(&mac, "novo-windows.txt", Some(&win_key)));
        mac.sync_now(&win_key).unwrap();
        wait_for(|| contains(&mac, "novo-windows.txt", Some(&win_key)).then_some(()));
    }

    #[cfg(windows)]
    #[test]
    fn loopback_pairing_requires_both_codes_and_authenticates_persisted_trust() {
        let a_dir = tempfile::tempdir().unwrap();
        let b_dir = tempfile::tempdir().unwrap();
        let a_id = Uuid::new_v4().to_string();
        let b_id = Uuid::new_v4().to_string();
        let home = a_dir.path().join("profile");
        let indexed = home.join("documents");
        std::fs::create_dir_all(&indexed).unwrap();
        let indexed_file = indexed.join("edital.txt");
        std::fs::write(&indexed_file, b"indexed content").unwrap();
        let memory =
            crate::memory::connect_test_index(&indexed, home, a_dir.path().join("memory")).unwrap();
        let a = fixture_peer(
            &a_dir.path().to_owned(),
            &a_id,
            "Fixture A",
            Some(memory.clone()),
        );
        let b = peer(&b_dir.path().to_owned(), &b_id, "Fixture B");
        let address = b.status().unwrap().address.unwrap();
        let a_key = a
            .state()
            .unwrap()
            .running
            .as_ref()
            .unwrap()
            .tls
            .fingerprint
            .clone();
        let b_key = b
            .state()
            .unwrap()
            .running
            .as_ref()
            .unwrap()
            .tls
            .fingerprint
            .clone();
        assert_ne!(a_key, b_key);
        let request_pairing = || {
            a.ask_pair(None, Some(address.clone())).unwrap();
            let left = wait_for(|| a.status().unwrap().pairings.into_iter().next());
            let right = wait_for(|| b.status().unwrap().pairings.into_iter().next());
            assert_eq!(
                a.pairing_code(&left.id).unwrap(),
                b.pairing_code(&right.id).unwrap()
            );
            assert!(
                serde_json::to_value(a.status().unwrap()).unwrap()["pairings"][0]
                    .get("code")
                    .is_none()
            );
            assert!(!left.incoming && right.incoming);
            (left, right)
        };
        let (left, _) = request_pairing();
        assert!(a.decide(&left.id, Some("invalid")).is_err());
        wait_for(|| {
            let left = a.status().unwrap();
            (left.pairings.is_empty()
                && !left.pairing_connecting
                && b.status().unwrap().pairings.is_empty())
            .then_some(())
        });
        assert!(a.status().unwrap().peers.is_empty() && b.status().unwrap().peers.is_empty());
        let (left, right) = request_pairing();
        a.decide(&left.id, Some(&a.pairing_code(&left.id).unwrap()))
            .unwrap();
        assert!(a.pairing_code(&left.id).is_err());
        assert!(a.status().unwrap().peers.is_empty());
        b.decide(&right.id, Some(&b.pairing_code(&right.id).unwrap()))
            .unwrap();
        wait_for(|| {
            let state = a.status().unwrap();
            (state
                .peers
                .first()
                .is_some_and(|peer| peer.state == "online")
                && b.status().unwrap().peers.len() == 1)
                .then_some(())
        });
        a.stop(false).unwrap();
        drop(a);
        let a = fixture_peer(
            &a_dir.path().to_owned(),
            &a_id,
            "Fixture A",
            Some(memory.clone()),
        );
        assert_eq!(
            a.state().unwrap().running.as_ref().unwrap().tls.fingerprint,
            a_key
        );
        wait_for(|| {
            a.status()
                .unwrap()
                .peers
                .first()
                .filter(|p| p.state == "online")
                .map(|p| p.name.clone())
        });
        let (_, choices) = a.sharing(&b_key).unwrap();
        let mut grant = Grant::default();
        grant.categories.insert(shared::Category::Files);
        grant.folders.insert(choices.folders[0].scope.clone());
        a.save_sharing(&b_key, &grant).unwrap();
        let item = memory.export_shared(&grant).unwrap().1.remove(0);
        let force_pull = || {
            if let Some(reach) = b.state().unwrap().reach.get_mut(&a_key) {
                reach.next = Instant::now();
            }
        };
        force_pull();
        wait_for(|| {
            shared::received_file(&b.state().unwrap().db, &a_key, &item.id, item.revision)
                .unwrap()
                .then_some(())
        });
        assert!(b
            .request_file(&a_key, item.id.clone(), item.revision)
            .unwrap());
        assert!(!b
            .request_file(&a_key, item.id.clone(), item.revision)
            .unwrap());
        let request = wait_for(|| a.status().unwrap().file_requests.into_iter().next());
        assert!(a.status().unwrap().transfers.is_empty());
        assert_eq!(request.title, "edital.txt");
        assert!(a.respond_file_request(&request.id, true).unwrap());
        let requested = wait_for(|| {
            b.status()
                .unwrap()
                .transfers
                .into_iter()
                .find(|job| job.name == "edital.txt")
        });
        assert_eq!(requested.state, "awaitingDestination");
        b.transfer_decide(&requested.id, None).unwrap();
        wait_for(|| {
            a.status()
                .unwrap()
                .transfer_history
                .into_iter()
                .find(|job| job.name == "edital.txt")
        });
        assert!(b
            .request_file(&a_key, item.id.clone(), item.revision)
            .unwrap());
        let stale = wait_for(|| a.status().unwrap().file_requests.into_iter().next());
        std::fs::write(&indexed_file, b"updated fixture file").unwrap();
        assert!(!a.respond_file_request(&stale.id, true).unwrap());
        a.save_sharing(&b_key, &Grant::default()).unwrap();
        force_pull();
        wait_for(|| {
            (!shared::received_file(&b.state().unwrap().db, &a_key, &item.id, item.revision)
                .unwrap())
            .then_some(())
        });
        let source = a_dir.path().join("sample.txt");
        let payload = vec![0x5a; 140_000];
        std::fs::write(&source, &payload).unwrap();
        let destination = b_dir.path().join("inbox");
        std::fs::create_dir(&destination).unwrap();
        let original = destination.join("sample.txt");
        std::fs::write(&original, b"keep me").unwrap();
        let offer = || {
            assert_eq!(a.send_files(&b_key, vec![source.clone()]).unwrap(), 1);
            wait_for(|| {
                b.status()
                    .unwrap()
                    .transfers
                    .into_iter()
                    .find(|transfer| transfer.state == "awaitingDestination")
            })
        };
        let received = offer();
        b.transfer_decide(&received.id, Some(destination.clone()))
            .unwrap();
        let result = wait_for(|| {
            b.status()
                .unwrap()
                .transfer_history
                .into_iter()
                .find(|item| item.id == received.id)
        });
        assert_eq!(result.state, "complete");
        assert_eq!(std::fs::read(&original).unwrap(), b"keep me");
        assert_eq!(
            std::fs::read(destination.join("sample (1).txt")).unwrap(),
            payload
        );
        assert_eq!(
            b.reveal_received(&received.id).unwrap(),
            std::fs::canonicalize(&destination).unwrap()
        );
        let declined = offer();
        b.transfer_decide(&declined.id, None).unwrap();
        wait_for(|| {
            b.status()
                .unwrap()
                .transfer_history
                .into_iter()
                .find(|item| item.id == declined.id && item.state == "declined")
        });
        assert_eq!(
            a.send_files(&b_key, vec![source.with_extension("missing")])
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        let active = offer();
        a.revoke(&b_key).unwrap();
        wait_for(|| {
            a.status()
                .unwrap()
                .transfer_history
                .into_iter()
                .find(|item| item.state == "cancelled")
        });
        if b.transfer_decide(&active.id, None).is_ok() {
            wait_for(|| {
                b.status()
                    .unwrap()
                    .transfer_history
                    .into_iter()
                    .find(|item| item.id == active.id)
            });
        }
        assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 2);
        assert!(a.status().unwrap().peers.is_empty());
        let b_live = b.state().unwrap().running.clone().unwrap();
        let mut channel = b_live
            .tls
            .dial(
                a.status().unwrap().address.unwrap().parse().unwrap(),
                Some(&a_key),
            )
            .unwrap();
        let id = Uuid::new_v4().to_string();
        channel
            .send(&Frame::new(
                id.clone(),
                Request {
                    from: b_live.hello.clone(),
                    operation: Operation::Presence,
                },
            ))
            .unwrap();
        let received: Frame<Reply> = channel.receive(None).unwrap();
        assert!(received.matches(&id) && matches!(received.body, Reply::Rejected));
        a.stop(true).unwrap();
        b.stop(true).unwrap();
    }

    #[test]
    fn malformed_or_remote_endpoints_do_not_authorize_a_peer() {
        let dir = tempfile::tempdir().unwrap();
        let app = isolated_peer(dir.path(), "Fixture");
        assert!(app.ask_pair(None, Some("1.1.1.1:443".into())).is_err());
        assert!(app.ask_pair(None, Some("127.0.0.1:0".into())).is_err());
        let live = app.state().unwrap().running.clone().unwrap();
        let address = app.status().unwrap().address.unwrap().parse().unwrap();
        assert!(live.tls.dial(address, Some(&"a".repeat(64))).is_err());
        let mut socket = live.tls.dial(address, Some(&live.tls.fingerprint)).unwrap();
        socket.send(&serde_json::json!({"id": "invalid", "version": 1, "body": {"operation": "unexpected"}})).unwrap();
        assert!(socket.receive::<Frame<Reply>>(None).is_err());
        assert!(app.status().unwrap().peers.is_empty());
        app.stop(true).unwrap();
    }

    #[test]
    fn discovery_validates_datagrams_without_granting_trust() {
        let dir = tempfile::tempdir().unwrap();
        let app = isolated_peer(dir.path(), "Fixture");
        let live = app.state().unwrap().running.clone().unwrap();
        let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let target = receiver.local_addr().unwrap();
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let key = "a".repeat(64);
        for (fingerprint, version, port) in [
            (&live.tls.fingerprint, 1, 1234),
            (&key, 999, 4321),
            (&key, 1, 0),
        ] {
            let packet = Announcement {
                protocol: protocol::MAGIC.into(),
                version,
                name: "Outro SYNC".into(),
                port,
                fingerprint: fingerprint.clone(),
            };
            sender
                .send_to(&serde_json::to_vec(&packet).unwrap(), target)
                .unwrap();
        }
        sender.send_to(b"invalid", target).unwrap();
        app.discover(&live, &receiver);
        let status = app.status().unwrap();
        assert_eq!(status.nearby.len(), 1);
        assert_eq!(
            status.nearby[0].address,
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 4321)
        );
        assert!(!status.nearby[0].compatible && status.peers.is_empty());
        assert!(app.ask_pair(Some(key), None).is_err());
        app.stop(true).unwrap();
    }

    #[test]
    fn pairing_recovers_after_a_refusal_and_waits_for_both_confirmations() {
        let a_dir = tempfile::tempdir().unwrap();
        let b_dir = tempfile::tempdir().unwrap();
        let a = isolated_peer(a_dir.path(), "PC");
        let b = isolated_peer(b_dir.path(), "Mac");
        let address = b.status().unwrap().address.unwrap();
        let request = || {
            a.ask_pair(None, Some(address.clone())).unwrap();
            assert_eq!(
                a.ask_pair(None, Some(address.clone())).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
            let a_request = wait_for(|| a.status().unwrap().pairings.into_iter().next());
            let b_request = wait_for(|| b.status().unwrap().pairings.into_iter().next());
            assert_eq!(
                a.pairing_code(&a_request.id).unwrap(),
                b.pairing_code(&b_request.id).unwrap()
            );
            (a_request, b_request)
        };
        let (_, incoming) = request();
        b.decide(&incoming.id, None).unwrap();
        wait_for(|| {
            let left = a.status().unwrap();
            (left.issue == Some("O outro computador recusou o pareamento.")
                && left.pairings.is_empty()
                && !left.pairing_connecting
                && b.status().unwrap().pairings.is_empty())
            .then_some(())
        });
        assert!(a.status().unwrap().peers.is_empty() && b.status().unwrap().peers.is_empty());

        let (outgoing, incoming) = request();
        b.decide(&incoming.id, Some(&b.pairing_code(&incoming.id).unwrap()))
            .unwrap();
        assert!(a.status().unwrap().peers.is_empty() && b.status().unwrap().peers.is_empty());
        a.decide(&outgoing.id, Some(&a.pairing_code(&outgoing.id).unwrap()))
            .unwrap();
        wait_for(|| {
            let left = a.status().unwrap();
            let right = b.status().unwrap();
            (left
                .peers
                .first()
                .is_some_and(|peer| peer.state == "online")
                && right
                    .peers
                    .first()
                    .is_some_and(|peer| peer.state == "online")
                && left.issue.is_none()
                && right.issue.is_none())
            .then_some(())
        });
        a.stop(true).unwrap();
        b.stop(true).unwrap();
    }

    #[test]
    fn temporary_rejection_during_pairing_preserves_the_grant() {
        let a_dir = tempfile::tempdir().unwrap();
        let b_dir = tempfile::tempdir().unwrap();
        let a = isolated_peer(a_dir.path(), "PC");
        let b = isolated_peer(b_dir.path(), "Mac");
        let local = a.state().unwrap().running.clone().unwrap();
        let remote = b.state().unwrap().running.clone().unwrap();
        let peer = Peer {
            fingerprint: remote.tls.fingerprint.clone(),
            installation: remote.hello.installation.clone(),
            name: remote.hello.name.clone(),
            address: remote.address.to_string(),
            last_seen: None,
        };
        let mut grant = Grant::default();
        grant.categories.insert(shared::Category::Applications);
        {
            let mut state = a.state().unwrap();
            store::remember(&mut state.db, &peer).unwrap();
            shared::save_grant(&mut state.db, &peer.fingerprint, &grant).unwrap();
            state.reach.insert(
                peer.fingerprint.clone(),
                Reachability {
                    next: Instant::now() + PAIR_SETTLING,
                    seen: None,
                    failures: 0,
                    identity_changed: false,
                    trust_revoked: false,
                    syncing_until: None,
                    pairing_until: Some(Instant::now() + PAIR_SETTLING),
                },
            );
        }
        a.probe(&local, peer.clone(), remote.address, false);
        {
            let mut state = a.state().unwrap();
            assert_eq!(
                shared::read_grant(&state.db, &peer.fingerprint).unwrap().0,
                grant
            );
            let reach = state.reach.get_mut(&peer.fingerprint).unwrap();
            assert!(!reach.trust_revoked);
            reach.pairing_until = Some(Instant::now() - Duration::from_millis(1));
            reach.next = Instant::now() + PAIR_SETTLING;
        }
        a.probe(&local, peer.clone(), remote.address, false);
        let state = a.state().unwrap();
        assert!(state.reach[&peer.fingerprint].trust_revoked);
        assert_eq!(
            shared::read_grant(&state.db, &peer.fingerprint).unwrap().0,
            Grant::default()
        );
        drop(state);
        a.stop(true).unwrap();
        b.stop(true).unwrap();
    }
}
