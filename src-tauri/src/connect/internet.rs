//! Transporte pela internet: leva os bytes do Connect entre dois computadores já pareados, por
//! um caminho direto ou pelo servidor de passagem da própria pessoa.
//!
//! Este módulo não autentica ninguém para o Connect. O TLS com a chave do pareamento corre por
//! dentro dele, igual ao da rede local, e as permissões continuam no serviço. O identificador
//! daqui só escolhe quem pode bater à porta.

use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{Arc, Mutex, RwLock, Weak},
    time::{Duration, Instant},
};

use iroh::{
    dns::{DnsResolver, FallbackMode},
    endpoint::{
        presets, AfterHandshakeOutcome, Connection, EndpointHooks, IncomingAddr,
        QuicTransportConfig, RecvStream, SendStream, VarInt,
    },
    Endpoint, EndpointAddr, EndpointId, NetReportConfig, RelayConfig, RelayMap, RelayMode,
    RelayUrl, SecretKey, Watcher,
};
use tokio::{runtime::Runtime, sync::watch};

const ALPN: &[u8] = b"sync-connect-internet/1";
const DIAL: Duration = Duration::from_secs(10);
/// Conversas ao mesmo tempo com um computador. O serviço tem o próprio limite, menor.
const STREAMS: u32 = 12;
/// Sem uso, a ligação se desfaz e deixa de gastar rede e bateria.
const UNUSED: Duration = Duration::from_secs(45);
const MAX_URL: usize = 200;
/// Servidores que o iroh oferece a qualquer aplicativo. A documentação deles não os recomenda
/// para dados sensíveis, e o SYNC só usa um servidor da própria pessoa.
const SHARED: &[&str] = &["iroh.link", "iroh.network", "iroh.computer", "n0.computer"];

/// Chave pública deste transporte. É outra, separada da chave do pareamento, para que o servidor
/// de passagem nunca veja a identidade do Connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Id(EndpointId);

impl Id {
    pub(super) fn of(key: &[u8; 32]) -> Self {
        Self(SecretKey::from_bytes(key).public())
    }

    pub(super) fn parse(value: &str) -> Option<Self> {
        // Só a forma em hexadecimal, para que cada identificador tenha um texto só.
        (value.len() == 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        .then(|| value.parse().ok().map(Self))
        .flatten()
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ServerIssue {
    /// Não é `https://nome`, ou traz usuário, caminho ou parâmetros.
    Invalid,
    /// É um servidor público de terceiros.
    Shared,
}

/// Acompanha a recusa de um servidor público, para a tela explicar o motivo.
#[derive(Debug)]
pub(super) struct SharedServer;

impl std::fmt::Display for SharedServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("shared relay servers are not accepted")
    }
}
impl std::error::Error for SharedServer {}

pub(super) fn is_shared_server(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|cause| cause.is::<SharedServer>())
}

/// Endereço do servidor de passagem, na forma única em que é guardado e comparado.
pub(super) fn server_url(value: &str, loopback: bool) -> Result<String, ServerIssue> {
    let value = value.trim();
    if value.is_empty() || value.len() > MAX_URL {
        return Err(ServerIssue::Invalid);
    }
    let url: RelayUrl = value.parse().map_err(|_| ServerIssue::Invalid)?;
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    let local = matches!(host, "localhost" | "127.0.0.1");
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
        || url.port() == Some(0)
        || !(host.contains('.') || host.contains(':') || local)
        || (local && !loopback)
    {
        return Err(ServerIssue::Invalid);
    }
    let host = host.to_ascii_lowercase();
    if SHARED
        .iter()
        .any(|shared| host == *shared || host.ends_with(&format!(".{shared}")))
    {
        return Err(ServerIssue::Shared);
    }
    let port = url
        .port()
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    Ok(format!("https://{host}{port}"))
}

/// Por onde os dados estão indo agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Direct,
    Relay,
}

/// O que se sabe do servidor de passagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Server {
    Connecting,
    Ready,
    /// Respondeu, mas este computador não está na lista de acesso.
    Refused,
    Unreachable,
}

pub(super) struct Settings {
    pub(super) key: [u8; 32],
    /// Já conferido por `server_url`.
    pub(super) server: String,
    #[cfg(test)]
    pub(super) test: Option<tests::Lab>,
}

type Arrived = Arc<dyn Fn(Id, Tunnel) + Send + Sync>;
type Allowed = Arc<RwLock<HashSet<EndpointId>>>;

struct Link {
    connection: Connection,
    used: Instant,
}

struct Engine {
    runtime: Option<Runtime>,
    endpoint: Endpoint,
    server: RelayUrl,
    allowed: Allowed,
    links: Mutex<HashMap<EndpointId, Link>>,
    arrived: Arrived,
}

impl Drop for Engine {
    fn drop(&mut self) {
        // O último dono pode estar numa tarefa do próprio runtime, onde esperar não é permitido.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[derive(Clone)]
pub(super) struct Internet(Arc<Engine>);

/// Confere quem terminou o handshake. É a segunda conferência: quem não está na lista já foi
/// ignorado antes dele, em `listen`.
#[derive(Debug)]
struct Door(Allowed);

fn permitted(allowed: &Allowed, id: EndpointId) -> bool {
    allowed.read().is_ok_and(|list| list.contains(&id))
}

impl EndpointHooks for Door {
    async fn after_handshake<'a>(&'a self, connection: &'a Connection) -> AfterHandshakeOutcome {
        if permitted(&self.0, connection.remote_id()) {
            AfterHandshakeOutcome::Accept
        } else {
            AfterHandshakeOutcome::Reject {
                error_code: VarInt::from_u32(0),
                reason: Vec::new(),
            }
        }
    }
}

fn unavailable() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "internet route unavailable")
}

impl Internet {
    pub(super) fn start(
        settings: Settings,
        allowed: HashSet<Id>,
        arrived: Arrived,
    ) -> io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("sync-internet")
            .enable_all()
            .build()?;
        let server: RelayUrl = settings.server.parse().map_err(|_| unavailable())?;
        let allowed: Allowed = Arc::new(RwLock::new(allowed.into_iter().map(|id| id.0).collect()));
        let transport = QuicTransportConfig::builder()
            .max_concurrent_bidi_streams(VarInt::from_u32(STREAMS))
            .max_concurrent_uni_streams(VarInt::from_u32(0))
            .build();
        #[cfg(not(test))]
        let relay = RelayConfig::new(server.clone(), Some(Default::default()));
        #[cfg(test)]
        let relay = RelayConfig::new(
            server.clone(),
            settings
                .test
                .as_ref()
                .and_then(|lab| lab.quic)
                .map(iroh_relay::RelayQuicConfig::new),
        );
        let map = RelayMap::empty();
        map.insert(server.clone(), Arc::new(relay));
        // `Minimal` não traz servidor, busca de endereços nem publicação. Tudo o que sai daqui
        // vai para o servidor escolhido ou para um computador da lista.
        let builder = Endpoint::builder(presets::Minimal)
            .secret_key(SecretKey::from_bytes(&settings.key))
            .alpns(vec![ALPN.to_vec()])
            .relay_mode(RelayMode::Custom(map))
            .transport_config(transport)
            .hooks(Door(allowed.clone()))
            .net_report_config({
                let mut config = NetReportConfig::minimal();
                config.https_probes = true;
                config
            })
            // Se o DNS do sistema falhar, a consulta falha. Nada vai para um DNS público.
            .dns_resolver(
                DnsResolver::builder()
                    .with_system_defaults()
                    .with_fallback_mode(FallbackMode::Never)
                    .build(),
            );
        #[cfg(test)]
        let builder = match settings.test {
            Some(lab) => lab.apply(builder),
            None => builder,
        };
        let endpoint = runtime
            .block_on(builder.bind())
            .map_err(|_| unavailable())?;
        let engine = Arc::new(Engine {
            runtime: Some(runtime),
            endpoint: endpoint.clone(),
            server,
            allowed,
            links: Mutex::default(),
            arrived,
        });
        engine.spawn(listen(endpoint, Arc::downgrade(&engine)));
        Ok(Self(engine))
    }

    /// Troca a lista de quem pode usar esta rota e encerra na hora quem saiu dela.
    pub(super) fn allow(&self, ids: HashSet<Id>) {
        if let Ok(mut allowed) = self.0.allowed.write() {
            *allowed = ids.into_iter().map(|id| id.0).collect();
        }
        if let Ok(mut links) = self.0.links.lock() {
            links.retain(|id, link| {
                let keep = permitted(&self.0.allowed, *id);
                if !keep {
                    link.connection.close(VarInt::from_u32(0), b"");
                }
                keep
            });
        }
    }

    pub(super) fn dial(&self, id: Id) -> io::Result<Tunnel> {
        if !permitted(&self.0.allowed, id.0) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let engine = &self.0;
        let connection = match engine.link(id.0) {
            Some(connection) => connection,
            None => {
                let address = EndpointAddr::new(id.0).with_relay_url(engine.server.clone());
                let connection = engine
                    .block_on(DIAL, engine.endpoint.connect(address, ALPN))?
                    .map_err(|_| unavailable())?;
                engine.adopt(&connection)?;
                connection
            }
        };
        let (send, recv) = engine
            .block_on(DIAL, connection.open_bi())?
            .map_err(|_| unavailable())?;
        Ok(Tunnel::new(engine.clone(), connection, send, recv))
    }

    /// Caminho em uso com um computador. `None` quando não há ligação.
    pub(super) fn way(&self, id: Id) -> Option<Way> {
        let links = self.0.links.lock().ok()?;
        let connection = &links.get(&id.0)?.connection;
        if connection.close_reason().is_some() {
            return None;
        }
        let direct = connection
            .paths()
            .iter()
            .any(|path| path.is_selected() && path.is_ip());
        Some(if direct { Way::Direct } else { Way::Relay })
    }

    /// Caminho de cada ligação aberta, para a tela saber quando algum mudou.
    pub(super) fn ways(&self) -> Vec<(Id, Way)> {
        let ids: Vec<_> = self
            .0
            .links
            .lock()
            .map(|links| links.keys().copied().map(Id).collect())
            .unwrap_or_default();
        let mut ways: Vec<_> = ids
            .into_iter()
            .filter_map(|id| Some((id, self.way(id)?)))
            .collect();
        ways.sort_by_key(|(id, _)| id.0);
        ways
    }

    pub(super) fn server(&self) -> Server {
        let status = self.0.endpoint.home_relay_status().get();
        if status.iter().any(|relay| relay.is_connected()) {
            Server::Ready
        } else if status
            .iter()
            .any(|relay| relay.auth_denied_reason().is_some())
        {
            Server::Refused
        } else if status.iter().any(|relay| relay.last_error().is_some()) {
            Server::Unreachable
        } else {
            Server::Connecting
        }
    }

    pub(super) fn network_changed(&self) {
        let endpoint = self.0.endpoint.clone();
        self.0.spawn(async move { endpoint.network_change().await });
    }

    /// Desfaz as ligações sem uso.
    pub(super) fn trim(&self) {
        if let Ok(mut links) = self.0.links.lock() {
            links.retain(|_, link| {
                let keep = link.connection.close_reason().is_none() && link.used.elapsed() < UNUSED;
                if !keep {
                    link.connection.close(VarInt::from_u32(0), b"");
                }
                keep
            });
        }
    }

    /// Ninguém mais entra ou fala a partir daqui. A despedida pela rede segue em outra thread.
    pub(super) fn stop(&self) {
        self.allow(HashSet::new());
        let net = self.clone();
        let _ = std::thread::Builder::new()
            .name("sync-internet-stop".into())
            .spawn(move || {
                let _ = net
                    .0
                    .block_on(Duration::from_secs(2), net.0.endpoint.close());
            });
    }
}

impl Engine {
    fn spawn(&self, work: impl std::future::Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(work);
        }
    }

    /// Espera, numa thread comum, por algo que corre no runtime.
    fn block_on<T>(
        &self,
        wait: Duration,
        work: impl std::future::Future<Output = T>,
    ) -> io::Result<T> {
        self.runtime
            .as_ref()
            .ok_or_else(unavailable)?
            .handle()
            .block_on(async { tokio::time::timeout(wait, work).await })
            .map_err(|_| io::ErrorKind::TimedOut.into())
    }

    fn link(&self, id: EndpointId) -> Option<Connection> {
        let mut links = self.links.lock().ok()?;
        let link = links.get_mut(&id)?;
        if link.connection.close_reason().is_some() {
            links.remove(&id);
            return None;
        }
        link.used = Instant::now();
        Some(link.connection.clone())
    }

    /// Guarda a ligação e passa a atender o que o outro lado abrir nela. Os dois lados usam a
    /// mesma, não importa quem a começou.
    fn adopt(self: &Arc<Self>, connection: &Connection) -> io::Result<()> {
        let id = connection.remote_id();
        {
            let mut links = self.links.lock().map_err(|_| unavailable())?;
            // Conferido com a lista na mão, para não correr com uma revogação.
            if !permitted(&self.allowed, id) {
                connection.close(VarInt::from_u32(0), b"");
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            links.insert(
                id,
                Link {
                    connection: connection.clone(),
                    used: Instant::now(),
                },
            );
        }
        self.spawn(serve(connection.clone(), Arc::downgrade(self)));
        Ok(())
    }

    fn touch(&self, id: EndpointId) {
        if let Some(link) = self
            .links
            .lock()
            .ok()
            .as_mut()
            .and_then(|links| links.get_mut(&id))
        {
            link.used = Instant::now();
        }
    }
}

async fn listen(endpoint: Endpoint, engine: Weak<Engine>) {
    while let Some(incoming) = endpoint.accept().await {
        let Some(engine) = engine.upgrade() else {
            return;
        };
        // O servidor já conferiu a chave de quem chega por ele. Os demais são ignorados sem
        // resposta: responder já entregaria os endereços deste computador. Quem está na lista
        // sempre tenta também pelo servidor, então nada se perde.
        let known = matches!(
            incoming.remote_addr(),
            IncomingAddr::Relay { url, endpoint_id }
                if url == engine.server && permitted(&engine.allowed, endpoint_id)
        );
        if !known {
            incoming.ignore();
            continue;
        }
        let engine = Arc::downgrade(&engine);
        tokio::spawn(async move {
            if let Ok(Ok(connection)) = tokio::time::timeout(DIAL, incoming).await {
                if let Some(engine) = engine.upgrade() {
                    let _ = engine.adopt(&connection);
                }
            }
        });
    }
}

async fn serve(connection: Connection, engine: Weak<Engine>) {
    let id = connection.remote_id();
    while let Ok((send, recv)) = connection.accept_bi().await {
        let Some(engine) = engine.upgrade() else {
            return;
        };
        if !permitted(&engine.allowed, id) {
            connection.close(VarInt::from_u32(0), b"");
            return;
        }
        engine.touch(id);
        let arrived = engine.arrived.clone();
        arrived(Id(id), Tunnel::new(engine, connection.clone(), send, recv));
    }
}

/// Um fluxo de bytes nos dois sentidos, usado por uma thread comum como se fosse um TCP.
pub(super) struct Tunnel {
    engine: Arc<Engine>,
    connection: Connection,
    /// Só faltam depois que a leitura e a escrita se separam.
    send: Option<SendStream>,
    recv: Option<RecvStream>,
    /// Bytes já lidos por `ready` e ainda não entregues.
    ahead: Vec<u8>,
    closed: watch::Receiver<bool>,
    closer: Closer,
}

/// Encerra um túnel a partir de outra thread.
#[derive(Clone)]
pub(super) struct Closer(Arc<watch::Sender<bool>>);

impl Closer {
    pub(super) fn close(&self) {
        self.0.send_replace(true);
    }
}

fn broken<E>(_: E) -> io::Error {
    io::ErrorKind::ConnectionReset.into()
}

impl Tunnel {
    fn new(
        engine: Arc<Engine>,
        connection: Connection,
        send: SendStream,
        recv: RecvStream,
    ) -> Self {
        let (closer, closed) = watch::channel(false);
        Self {
            engine,
            connection,
            send: Some(send),
            recv: Some(recv),
            ahead: Vec::new(),
            closed,
            closer: Closer(Arc::new(closer)),
        }
    }

    pub(super) fn id(&self) -> Id {
        Id(self.connection.remote_id())
    }

    pub(super) fn closer(&self) -> Closer {
        self.closer.clone()
    }

    /// A metade que lê, para outra thread. Esta continua escrevendo.
    pub(super) fn take_reader(&mut self) -> Self {
        Self {
            engine: self.engine.clone(),
            connection: self.connection.clone(),
            send: None,
            recv: self.recv.take(),
            ahead: std::mem::take(&mut self.ahead),
            closed: self.closed.clone(),
            closer: self.closer.clone(),
        }
    }

    pub(super) fn read(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        if self.ahead.is_empty() {
            let recv = self.recv.as_mut().ok_or(io::ErrorKind::NotConnected)?;
            let closed = &mut self.closed;
            let read = self.engine.block_on(wait, async {
                tokio::select! {
                    biased;
                    _ = closed.wait_for(|closed| *closed) => Err(io::ErrorKind::ConnectionAborted.into()),
                    read = recv.read(data) => read.map_err(broken),
                }
            })??;
            self.engine.touch(self.connection.remote_id());
            return Ok(read.unwrap_or(0));
        }
        let size = data.len().min(self.ahead.len());
        data[..size].copy_from_slice(&self.ahead[..size]);
        self.ahead.drain(..size);
        Ok(size)
    }

    pub(super) fn write(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        let send = self.send.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let closed = &mut self.closed;
        let written = self.engine.block_on(wait, async {
            tokio::select! {
                biased;
                _ = closed.wait_for(|closed| *closed) => Err(io::ErrorKind::ConnectionAborted.into()),
                written = send.write(data) => written.map_err(broken),
            }
        })??;
        self.engine.touch(self.connection.remote_id());
        Ok(written)
    }

    /// Há bytes para ler? Um túnel encerrado pelo outro lado é um erro, como no TCP.
    pub(super) fn ready(&mut self, wait: Duration) -> io::Result<bool> {
        if !self.ahead.is_empty() {
            return Ok(true);
        }
        let mut data = [0; 512];
        match self.read(&mut data, wait) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(size) => {
                self.ahead.extend_from_slice(&data[..size]);
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::TimedOut => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// O outro lado não respondeu a uma conversa nova: a ligação pode ter morrido sem aviso.
    pub(super) fn abandon(&self) {
        self.connection.close(VarInt::from_u32(0), b"");
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let Some(send) = &mut self.send else { return };
        // O que já foi escrito ainda chega ao outro lado, exceto quando o túnel foi encerrado.
        if *self.closed.borrow() {
            let _ = send.reset(VarInt::from_u32(0));
        } else {
            let _ = send.finish();
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
