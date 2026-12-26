//! O Connect dentro do serviço do sistema, e o lado do SYNC da pessoa que fala com ele. No
//! serviço, ele só responde presença e acesso remoto com senha. Nunca procura pares, nunca troca
//! dados e nunca diz a um par que foi revogado: essa decisão é do SYNC da pessoa.

use super::*;
use crate::{
    connect::transport,
    remote::{
        guard::{Duct, Enrolled, Enrollment, Guard, Here, Route, Standings, Still},
        password,
        wire::Permission,
    },
};

const ANNOUNCE: Duration = Duration::from_secs(5);

fn wrong() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn valid_route(route: &Route, loopback: bool) -> bool {
    use crate::connect::internet::{server_url, Id};
    (route.address.is_empty() || route.address.parse::<SocketAddrV4>().is_ok())
        && route
            .private_endpoint
            .as_deref()
            .is_none_or(|value| route::private_endpoint(value, loopback).is_ok())
        && route.internet.as_ref().is_none_or(|(id, server)| {
            Id::parse(id).is_some() && server_url(server, loopback).as_ref() == Ok(server)
        })
}

fn valid_here(here: &Here, loopback: bool) -> bool {
    protocol::valid_name(&here.name)
        && here.server.as_ref().is_none_or(|server| {
            crate::connect::internet::server_url(server, loopback).as_ref() == Ok(server)
        })
        && here
            .private_listener
            .as_deref()
            .is_none_or(|value| route::private_endpoint(value, loopback).is_ok())
}

/// O SYNC da pessoa.
impl Connect {
    pub(crate) fn guard_with(&self, guard: Arc<dyn Guard>) {
        let _ = self.0.guard.set(guard);
    }

    fn here(state: &State) -> io::Result<Here> {
        Ok(Here {
            name: store::preferences(&state.db).map_err(io::Error::other)?.1,
            server: state
                .internet
                .server
                .clone()
                .filter(|_| state.internet.enabled),
            private_listener: state.private_listener.map(|address| address.to_string()),
        })
    }

    fn still(state: &State, peer: &Peer) -> io::Result<Option<Still>> {
        let standing = store::remote_standing(&state.db, &peer.fingerprint, now_ms())
            .map_err(io::Error::other)?
            .unwrap_or_default();
        Ok(standing.unattended.map(|since| Still {
            fingerprint: peer.fingerprint.clone(),
            since,
            permission: standing.permission,
            route: Route {
                address: peer.address.clone(),
                private_endpoint: peer.private_endpoint.clone(),
                internet: peer
                    .internet
                    .id
                    .clone()
                    .zip(peer.internet.server.clone())
                    .filter(|_| peer.internet.allowed),
            },
        }))
    }

    /// Quem ainda pode entrar com senha. Um erro ao ler não vira uma lista vazia. Com o Connect
    /// desligado, ninguém pode.
    pub(crate) fn guard_standings(&self) -> io::Result<Standings> {
        let state = self.state()?;
        let (enabled, _) = store::preferences(&state.db).map_err(io::Error::other)?;
        let mut peers = Vec::new();
        for peer in store::peers(&state.db).map_err(io::Error::other)? {
            peers.extend(Self::still(&state, &peer)?.filter(|_| enabled));
        }
        Ok(Standings {
            here: Self::here(&state)?,
            peers,
        })
    }

    /// Tudo o que o serviço precisa para receber este par quando ninguém entrou no Windows.
    pub(crate) fn guard_enrollment(&self, fingerprint: &str) -> io::Result<Enrollment> {
        let installation = self.installation().ok_or_else(denied)?;
        let key = keys::load(&self.0.directory, &installation, false)?;
        let internet = self.state()?.internet.enabled;
        let internet = internet
            .then(|| keys::internet(&self.0.directory, &installation))
            .transpose()?;
        self.enrollment(
            fingerprint,
            key,
            internet.map(|key| zeroize::Zeroizing::new(key.to_vec())),
        )
    }

    pub(super) fn enrollment(
        &self,
        fingerprint: &str,
        key: zeroize::Zeroizing<Vec<u8>>,
        internet_key: Option<zeroize::Zeroizing<Vec<u8>>>,
    ) -> io::Result<Enrollment> {
        // O pedido abre a porta mais protegida do computador. Ele só sai de quem está aqui.
        self.local_hands_only()?;
        let state = self.state()?;
        let peer = store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        let still = Self::still(&state, &peer)?.ok_or_else(denied)?;
        let entry = store::remote_entry(&state.db, fingerprint).map_err(io::Error::other)?;
        Ok(Enrollment {
            installation: store::installation(&state.db)
                .map_err(io::Error::other)?
                .ok_or_else(denied)?,
            key,
            internet_key,
            here: Self::here(&state)?,
            peer_installation: peer.installation,
            peer_name: peer.name,
            peer: still,
            until: entry.until,
            sealed: entry.sealed.ok_or_else(denied)?,
        })
    }

    /// Junta ao registro daqui as sessões que o serviço atendeu.
    pub(crate) fn note_guard_sessions(&self, sessions: &[store::RemoteRecord]) -> io::Result<bool> {
        store::remote_import(&self.state()?.db, sessions).map_err(io::Error::other)
    }

    /// Entrega a conexão ao serviço. Depois da resposta, daqui só passam bytes cifrados entre
    /// ele e o par.
    pub(super) fn pass_to_guard(
        &self,
        live: &Live,
        mut channel: Channel,
        id: String,
        from: &Hello,
    ) -> io::Result<()> {
        if !channel.features {
            return Err(denied());
        }
        let allowed = {
            let state = self.state()?;
            self.trusted(&state, live, &channel, from)?;
            store::remote_standing(&state.db, &channel.fingerprint, now_ms())
                .map_err(io::Error::other)?
                .filter(|standing| standing.unattended.is_some())
        };
        let duct = self
            .0
            .guard
            .get()
            .zip(allowed)
            .and_then(|(guard, standing)| {
                guard
                    .tunnel(&channel.fingerprint, standing.permission)
                    .ok()
                    .flatten()
            });
        let ready = duct.is_some();
        channel.send(&Frame::new(id, Reply::RemoteGuard { ready }))?;
        match duct {
            Some(duct) => transport::join(channel.release(), duct),
            None => Ok(()),
        }
    }
}

/// O serviço do sistema.
impl Connect {
    pub(crate) fn open_guard(directory: PathBuf) -> io::Result<Self> {
        let connect = Self::open(directory, Arc::new(|| {}), None, Events::default())?;
        connect.state()?.guard = true;
        Ok(connect)
    }

    /// Guarda a chave deste computador no cofre da conta do serviço.
    pub(crate) fn keep_guard_keys(&self, enrollment: &Enrollment) -> io::Result<()> {
        keys::keep(
            &self.0.directory,
            &enrollment.installation,
            &enrollment.key,
            enrollment.internet_key.as_ref().map(|key| key.as_slice()),
        )
    }

    /// Passa a atender um par. Quem chama já conferiu que o pedido veio de um administrador.
    pub(crate) fn enroll(&self, enrollment: &Enrollment) -> io::Result<()> {
        let peer = &enrollment.peer;
        let mut state = self.state()?;
        let loopback = cfg!(test);
        if !state.guard
            || !protocol::valid_id(&enrollment.installation)
            || !protocol::valid_id(&enrollment.peer_installation)
            || !protocol::valid_name(&enrollment.peer_name)
            || !protocol::valid_fingerprint(&peer.fingerprint)
            || !peer.permission.view
            || !valid_here(&enrollment.here, loopback)
            || !valid_route(&peer.route, loopback)
            || !password::sealed(&enrollment.sealed)
        {
            return Err(wrong());
        }
        store::enroll(&mut state.db, enrollment).map_err(io::Error::other)?;
        Self::reread_routes(&mut state)?;
        drop(state);
        self.changed();
        Ok(())
    }

    fn reread_routes(state: &mut State) -> io::Result<()> {
        let (enabled, server) = store::internet(&state.db).map_err(io::Error::other)?;
        state.internet = internet::Choice { enabled, server };
        state.private_listener = store::private_listener(&state.db)
            .map_err(io::Error::other)?
            .and_then(|value| value.parse().ok());
        Self::apply_internet(state);
        Ok(())
    }

    /// Retira quem o SYNC da pessoa não confirma mais e atualiza as rotas. Nunca concede.
    pub(crate) fn keep_only(&self, standings: &Standings) -> io::Result<()> {
        let loopback = cfg!(test);
        if !valid_here(&standings.here, loopback) {
            return Err(wrong());
        }
        let mut state = self.state()?;
        let mut gone = Vec::new();
        for peer in store::peers(&state.db).map_err(io::Error::other)? {
            let key = &peer.fingerprint;
            let standing = store::remote_standing(&state.db, key, now_ms())
                .map_err(io::Error::other)?
                .unwrap_or_default();
            let still = standings.peers.iter().find(|still| {
                still.fingerprint == *key
                    && Some(still.since) == standing.unattended
                    && still.permission.view
            });
            let Some(still) = still else {
                store::revoke(&state.db, key).map_err(io::Error::other)?;
                gone.push(peer.fingerprint);
                continue;
            };
            let had = standing.permission;
            let left = Permission {
                view: had.view,
                control: had.control && still.permission.control,
                audio: had.audio && still.permission.audio,
            };
            if left != had {
                store::set_remote(&state.db, key, left).map_err(io::Error::other)?;
            }
            if valid_route(&still.route, loopback) {
                store::set_routes(&state.db, key, &still.route).map_err(io::Error::other)?;
            }
        }
        store::set_here(&state.db, &standings.here).map_err(io::Error::other)?;
        Self::reread_routes(&mut state)?;
        if let Some(live) = &state.running {
            for key in &gone {
                live.disconnect(Some(key));
            }
        }
        Ok(())
    }

    pub(crate) fn enrolled(&self) -> io::Result<Vec<Enrolled>> {
        let state = self.state()?;
        let now = now_ms();
        let mut enrolled = Vec::new();
        for peer in store::peers(&state.db).map_err(io::Error::other)? {
            let standing = store::remote_standing(&state.db, &peer.fingerprint, now)
                .map_err(io::Error::other)?
                .unwrap_or_default();
            let entry =
                store::remote_entry(&state.db, &peer.fingerprint).map_err(io::Error::other)?;
            enrolled.extend(standing.unattended.map(|since| Enrolled {
                fingerprint: peer.fingerprint,
                since,
                permission: standing.permission,
                failures: entry.failures,
                paused_until_utc_ms:
                    password::waiting(entry.blocked_until, now).map(|left| now + left),
            }));
        }
        Ok(enrolled)
    }

    pub(crate) fn start_guard(&self) -> io::Result<()> {
        self.start_guard_with(false, |installation| {
            Tls::new(&keys::load(&self.0.directory, installation, false)?)
        })
    }

    pub(super) fn start_guard_with(
        &self,
        test: bool,
        identity: impl FnOnce(&str) -> io::Result<Tls>,
    ) -> io::Result<()> {
        let mut state = self.state()?;
        if !state.guard || state.running.is_some() {
            return Err(denied());
        }
        let installation = store::installation(&state.db)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        let (_, name) = store::preferences(&state.db).map_err(io::Error::other)?;
        let tls = identity(&installation)?;
        let ip = if test {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        // Só escolhe a porta. Ela abre quando não há ninguém para atender neste computador.
        let port = Self::lan_listener(&state.db, ip)?.local_addr()?.port();
        let live = Arc::new(Live {
            tls,
            hello: Hello {
                installation,
                name,
                port,
            },
            address: SocketAddrV4::new(ip, port),
            multicast: AtomicBool::new(false),
            loopback: test,
            stop: AtomicBool::new(false),
            workers: AtomicUsize::new(0),
            sockets: Mutex::new(HashMap::new()),
            internet: Mutex::default(),
            refresh: AtomicBool::new(true),
            outdoors: AtomicBool::new(false),
            _responsive: Responsive::start(),
        });
        state.running = Some(live.clone());
        let agent = self.clone();
        thread::Builder::new()
            .name("sync-guard-network".into())
            .spawn(move || agent.run_guard(&live))
            .inspect_err(|_| state.running = None)?;
        Ok(())
    }

    /// Atende pela rede no lugar do SYNC da pessoa, ou devolve a rede a ele.
    pub(crate) fn go_outdoors(&self, wanted: bool) {
        if let Some(live) = self.state().ok().and_then(|state| state.running.clone()) {
            live.outdoors.store(wanted, Ordering::Release);
        }
    }

    fn run_guard(&self, live: &Arc<Live>) {
        let announcement = Self::announcement(live);
        let (mut listener, mut private, mut udp) = (None, None, None);
        let (mut announce_due, mut network_due) = (Instant::now(), Instant::now());
        while !live.stop.load(Ordering::Acquire) {
            if !live.outdoors.load(Ordering::Acquire) {
                if listener.take().is_some() {
                    private = None;
                    udp = None;
                    live.disconnect_where(None, |scope| scope != Scope::Inside);
                    live.leave_internet();
                }
                thread::park_timeout(Duration::from_millis(200));
                continue;
            }
            if listener.is_none() {
                listener = TcpListener::bind(live.address)
                    .and_then(|listener| {
                        listener.set_nonblocking(true)?;
                        Ok(listener)
                    })
                    .ok();
                (announce_due, network_due) = (Instant::now(), Instant::now());
            }
            if Instant::now() >= network_due {
                network_due = Instant::now() + Duration::from_secs(3);
                let links = network::active_ipv4();
                self.refresh_private_listener(live, &mut private, links.as_deref());
                self.refresh_internet(live);
                if udp.is_none() && !live.loopback {
                    udp = announcer().ok();
                }
            }
            if let (Some(socket), true) = (&udp, Instant::now() >= announce_due) {
                let target = (protocol::GROUP, protocol::DISCOVERY_PORT);
                if socket.send_to(&announcement, target).is_err() {
                    udp = None;
                }
                announce_due = Instant::now() + ANNOUNCE;
            }
            if let Some(listener) = &listener {
                self.accept_connections(live, listener, Scope::Local);
            }
            if let Some((address, listener)) = &private {
                self.accept_connections(live, listener, Scope::PrivateInbound(*address));
            }
            thread::park_timeout(Duration::from_millis(100));
        }
        live.leave_internet();
    }

    /// Atende um par cuja conexão o SYNC da pessoa repassou.
    pub(crate) fn serve_inside(&self, duct: Box<dyn Duct>) -> io::Result<()> {
        let live = self.state()?.running.clone().ok_or_else(denied)?;
        let _permit = live.claim().ok_or_else(error)?;
        let channel = live.tls.accept_through(duct)?;
        self.incoming(&live, channel, None)
    }
}

/// Só envia. Quem escuta os anúncios neste computador é o SYNC da pessoa.
fn announcer() -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}
