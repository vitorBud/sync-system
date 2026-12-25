use super::*;
use iroh::{endpoint::Builder, tls::CaTlsConfig};
use iroh_relay::server::{
    testing::self_signed_tls_certs_and_config, Access, AccessControl, CertConfig, ClientRequest,
    QuicConfig, RelayConfig as ServerRelay, RelayUrls, Server as RelayServer, ServerConfig,
    TlsConfig,
};
use rustls::pki_types::CertificateDer;
use std::{net::Ipv4Addr, sync::mpsc};

/// O que muda num teste: o certificado do servidor local e, se pedido, só o caminho por ele.
#[derive(Clone)]
pub(crate) struct Lab {
    pub(crate) quic: Option<u16>,
    roots: Vec<CertificateDer<'static>>,
    pub(crate) relay_only: bool,
}
impl Lab {
    pub(super) fn apply(self, builder: Builder) -> Builder {
        let builder = builder.ca_tls_config(CaTlsConfig::custom_roots(self.roots));
        if self.relay_only {
            builder.clear_ip_transports()
        } else {
            builder
        }
    }
}

#[derive(Debug)]
struct List(Arc<RwLock<Option<HashSet<EndpointId>>>>);
impl AccessControl for List {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        match &*self.0.read().unwrap() {
            Some(list) if !list.contains(&request.endpoint_id()) => Access::Deny { reason: None },
            _ => Access::Allow,
        }
    }
}

/// Um servidor de passagem de verdade, só no endereço local.
pub(crate) struct Relay {
    runtime: Option<Runtime>,
    server: Option<RelayServer>,
    pub(crate) url: String,
    pub(crate) lab: Lab,
    list: Arc<RwLock<Option<HashSet<EndpointId>>>>,
}
impl Relay {
    pub(crate) fn start(relay_only: bool) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (roots, tls) = self_signed_tls_certs_and_config();
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let config = TlsConfig::from_https_listener(
            listener,
            CertConfig::Manual {
                server_config: tls.clone(),
            },
        )
        .unwrap();
        let url = format!("https://127.0.0.1:{}", config.https_bind_addr.port());
        let list = Arc::new(RwLock::new(None));
        let mut relay = ServerRelay::new((Ipv4Addr::LOCALHOST, 0));
        relay.tls = Some(config);
        relay.access = Arc::new(List(list.clone()));
        relay.relay_urls = Some(RelayUrls::new([url.parse().unwrap()]).unwrap());
        let mut all = ServerConfig::default();
        all.relay = Some(relay);
        let mut quic = QuicConfig::new((Ipv4Addr::LOCALHOST, 0));
        quic.server_config = Some(tls);
        all.quic = Some(quic);
        let server = runtime.block_on(RelayServer::spawn(all)).unwrap();
        let quic = server.quic_addr().map(|a| a.port());
        Self {
            runtime: Some(runtime),
            server: Some(server),
            url,
            lab: Lab {
                quic,
                roots,
                relay_only,
            },
            list,
        }
    }
    fn only(&self, ids: &[Id]) {
        *self.list.write().unwrap() = Some(ids.iter().map(|id| id.0).collect());
    }
    pub(crate) fn stop(&mut self) {
        if let (Some(runtime), Some(server)) = (self.runtime.as_ref(), self.server.take()) {
            let _ = runtime.block_on(server.shutdown());
        }
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop();
        if let Some(r) = self.runtime.take() {
            r.shutdown_background();
        }
    }
}

fn id_of(key: u8) -> Id {
    Id::of(&[key; 32])
}

struct Side {
    net: Internet,
    arrivals: mpsc::Receiver<(Id, Tunnel)>,
}
fn side(relay: &Relay, key: u8, allowed: &[u8]) -> Side {
    let (send, arrivals) = mpsc::channel();
    let net = Internet::start(
        Settings {
            key: [key; 32],
            server: server_url(&relay.url, true).unwrap(),
            test: Some(relay.lab.clone()),
        },
        allowed.iter().map(|k| id_of(*k)).collect(),
        Arc::new(move |id, tunnel| {
            let _ = send.send((id, tunnel));
        }),
    )
    .unwrap();
    Side { net, arrivals }
}
fn ready(side: &Side) {
    until(|| side.net.server() == Server::Ready);
}
fn until(test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(start.elapsed() < Duration::from_secs(20), "demorou demais");
        std::thread::sleep(Duration::from_millis(20));
    }
}
const WAIT: Duration = Duration::from_secs(5);
fn talk(from: &Side, to: &Side, target: u8, text: &[u8]) {
    let mut out = from.net.dial(id_of(target)).unwrap();
    assert_eq!(out.write(text, WAIT).unwrap(), text.len());
    let (_, mut inn) = to.arrivals.recv_timeout(WAIT).unwrap();
    assert!(inn.ready(WAIT).unwrap());
    let mut data = vec![0; text.len()];
    assert_eq!(inn.read(&mut data, WAIT).unwrap(), text.len());
    assert_eq!(data, text);
    inn.write(b"ok", WAIT).unwrap();
    drop(inn);
    let mut back = [0; 8];
    assert_eq!(out.read(&mut back, WAIT).unwrap(), 2);
    assert_eq!(out.read(&mut back, WAIT).unwrap(), 0);
}

#[test]
fn two_known_computers_talk_and_move_to_a_direct_path() {
    let relay = Relay::start(false);
    let (a, b) = (side(&relay, 1, &[2]), side(&relay, 2, &[1]));
    ready(&a);
    ready(&b);
    let start = Instant::now();
    talk(&a, &b, 2, b"ola");
    println!(
        "primeira conversa {:?} por {:?}",
        start.elapsed(),
        a.net.way(id_of(2))
    );
    until(|| a.net.way(id_of(2)) == Some(Way::Direct));
    println!("direta em {:?}", start.elapsed());
    talk(&a, &b, 2, b"direto");
    // O outro lado usa a mesma ligação, e nenhuma nova precisa atravessar pelo caminho direto.
    talk(&b, &a, 1, b"volta");
    // Depois de desfeita, uma ligação nova passa pelo servidor mesmo com o caminho direto conhecido.
    a.net
        .0
        .links
        .lock()
        .unwrap()
        .remove(&id_of(2).0)
        .unwrap()
        .connection
        .close(VarInt::from_u32(0), b"");
    until(|| b.net.way(id_of(1)).is_none());
    let start = Instant::now();
    talk(&a, &b, 2, b"de novo");
    println!("nova ligacao {:?}", start.elapsed());
}

#[test]
fn a_stranger_gets_no_answer_and_revoking_closes_at_once() {
    let relay = Relay::start(true);
    let (a, b, stranger) = (
        side(&relay, 1, &[2]),
        side(&relay, 2, &[1]),
        side(&relay, 9, &[2]),
    );
    ready(&a);
    ready(&b);
    ready(&stranger);
    assert!(stranger.net.dial(id_of(2)).is_err());
    assert!(b.arrivals.try_recv().is_err());
    assert_eq!(
        a.net.dial(id_of(9)).err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );

    let mut out = a.net.dial(id_of(2)).unwrap();
    out.write(b"x", WAIT).unwrap();
    let _inn = b.arrivals.recv_timeout(WAIT).unwrap();
    assert_eq!(a.net.way(id_of(2)), Some(Way::Relay));
    b.net.allow(HashSet::new());
    assert!(out.read(&mut [0; 1], WAIT).is_err());
    assert!(a.net.dial(id_of(2)).is_err());
}

#[test]
fn a_server_can_refuse_this_computer_and_a_dead_server_is_not_ready() {
    let mut relay = Relay::start(true);
    relay.only(&[id_of(2)]);
    let (a, b) = (side(&relay, 1, &[2]), side(&relay, 2, &[1]));
    ready(&b);
    until(|| a.net.server() == Server::Refused);
    // Depois de entrar na lista, ele volta sem ninguém mexer aqui.
    relay.only(&[id_of(1), id_of(2)]);
    ready(&a);
    relay.stop();
    until(|| b.net.server() != Server::Ready);
}

#[test]
fn a_closer_wakes_a_waiting_reader() {
    let relay = Relay::start(true);
    let (a, b) = (side(&relay, 1, &[2]), side(&relay, 2, &[1]));
    ready(&a);
    ready(&b);
    let mut out = a.net.dial(id_of(2)).unwrap();
    assert!(!out.ready(Duration::from_millis(50)).unwrap());
    let closer = out.closer();
    let waiting = std::thread::spawn(move || {
        out.read(&mut [0; 1], Duration::from_secs(20))
            .unwrap_err()
            .kind()
    });
    std::thread::sleep(Duration::from_millis(50));
    let start = Instant::now();
    closer.close();
    assert_eq!(waiting.join().unwrap(), io::ErrorKind::ConnectionAborted);
    assert!(start.elapsed() < Duration::from_secs(1));
    a.net.stop();
    assert!(a.net.dial(id_of(2)).is_err());
}

#[test]
fn only_a_private_server_address_is_accepted() {
    for (value, clean) in [
        ("https://relay.exemplo.com", "https://relay.exemplo.com"),
        (" https://Relay.Exemplo.com./ ", "https://relay.exemplo.com"),
        (
            "https://relay.exemplo.com:8443/",
            "https://relay.exemplo.com:8443",
        ),
        ("https://203.0.113.7", "https://203.0.113.7"),
    ] {
        assert_eq!(server_url(value, false).as_deref(), Ok(clean), "{value}");
    }
    for value in [
        "",
        "http://relay.exemplo.com",
        "https://ana:x@relay.exemplo.com",
        "https://relay.exemplo.com/a",
        "https://relay.exemplo.com/?token=1",
        "https://relay.exemplo.com/#a",
        "https://intranet",
        "https://127.0.0.1",
        "ftp://a.b",
        "relay.exemplo.com",
    ] {
        assert_eq!(
            server_url(value, false),
            Err(ServerIssue::Invalid),
            "{value}"
        );
    }
    for value in [
        "https://use1-1.relay.n0.iroh.link",
        "https://IROH.network",
        "https://x.iroh.link./",
    ] {
        assert_eq!(
            server_url(value, false),
            Err(ServerIssue::Shared),
            "{value}"
        );
    }
    assert!(Id::parse(&id_of(1).to_string()).is_some());
    assert!(Id::parse(&id_of(1).to_string().to_uppercase()).is_none());
}
