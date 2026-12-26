//! Rotas da LAN e privada: escolha, escuta, descoberta e troca de rede.

use super::*;

impl Connect {
    pub(in crate::connect) fn set_private_listener(
        &self,
        endpoint: Option<String>,
    ) -> io::Result<()> {
        let mut state = self.state()?;
        let address = endpoint
            .as_deref()
            .map(|value| {
                route::private_endpoint(
                    value,
                    state.running.as_ref().is_some_and(|live| live.loopback),
                )
            })
            .transpose()?;
        if state.private_listener == address {
            return Ok(());
        }
        let value = address.map(|address| address.to_string());
        store::set_private_listener(&state.db, value.as_deref()).map_err(io::Error::other)?;
        state.private_listener = address;
        state.private_listener_bound = None;
        state.private_listener_issue = None;
        if let Some(live) = &state.running {
            live.disconnect_where(None, |scope| matches!(scope, Scope::PrivateInbound(_)));
        }
        drop(state);
        self.changed();
        Ok(())
    }

    pub(in crate::connect) fn set_private_endpoint(
        &self,
        fingerprint: &str,
        endpoint: Option<String>,
    ) -> io::Result<()> {
        let mut state = self.state()?;
        let peer = store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        let address = endpoint
            .as_deref()
            .map(|value| {
                route::private_endpoint(
                    value,
                    state.running.as_ref().is_some_and(|live| live.loopback),
                )
            })
            .transpose()?
            .map(|address| address.to_string());
        if peer.private_endpoint == address {
            return Ok(());
        }
        store::set_private_endpoint(&state.db, fingerprint, address.as_deref())
            .map_err(io::Error::other)?;
        if let Some(live) = &state.running {
            live.disconnect_where(Some(fingerprint), |scope| scope.kind() == Kind::Private);
        }
        if let Some(reach) = state.reach.get_mut(fingerprint) {
            reach.next = Instant::now();
            if reach.route == Some(Kind::Private) {
                reach.seen = None;
                reach.confirmed = None;
                reach.route = None;
            }
        }
        state.receive_errors.remove(fingerprint);
        state
            .file_requests
            .retain(|_, request| request.fingerprint != fingerprint);
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn scope_allowed(state: &State, peer: &Peer, scope: Scope) -> bool {
        match scope {
            Scope::Local => true,
            Scope::Inside => state.guard,
            Scope::Internet(id) => Self::internet_peer(state, peer) == Some(id),
            Scope::PrivateOutbound(address) => {
                peer.private_endpoint
                    .as_deref()
                    .and_then(|value| value.parse().ok())
                    == Some(address)
            }
            Scope::PrivateInbound(address) => {
                peer.private_endpoint.is_some()
                    && state.private_listener == Some(address)
                    && state.private_listener_bound == Some(address)
            }
        }
    }

    pub(super) fn outbound_allowed(state: &State, peer: &Peer, scope: Scope) -> io::Result<bool> {
        Ok(store::find(&state.db, &peer.fingerprint)
            .map_err(io::Error::other)?
            .is_some_and(|current| {
                current.installation == peer.installation
                    && Self::scope_allowed(state, &current, scope)
            }))
    }

    /// O endereço local de um par só vale na mesma rede física. Fora dela, uma VPN poderia levar
    /// a conexão a outro lugar, e a rota privada é a única opção.
    pub(super) fn require_lan(live: &Live, address: Ipv4Addr) -> io::Result<()> {
        if (live.loopback && address.is_loopback()) || network::on_lan(address) {
            Ok(())
        } else {
            Err(io::ErrorKind::HostUnreachable.into())
        }
    }

    pub(super) fn dial(live: &Live, peer: &Peer, path: Candidate) -> io::Result<Channel> {
        let mut channel = match path {
            Candidate::Local(address) => {
                Self::require_lan(live, *address.ip())?;
                live.tls.dial(address.into(), Some(&peer.fingerprint))?
            }
            Candidate::Private(address) => {
                live.tls.dial(address.into(), Some(&peer.fingerprint))?
            }
            Candidate::Internet(id) => Self::dial_internet(live, peer, id)?,
        };
        channel.scope = path.scope();
        Ok(channel)
    }

    pub(super) fn refresh_private_listener(
        &self,
        live: &Live,
        socket: &mut Option<(SocketAddrV4, TcpListener)>,
        addresses: Option<&[(Ipv4Addr, u8)]>,
    ) {
        let Ok(mut state) = self.state() else { return };
        if !Self::current(&state, live) {
            return;
        }
        let usable = state.private_listener.filter(|address| {
            (live.loopback && address.ip().is_loopback())
                || addresses.is_none_or(|links| links.iter().any(|(ip, _)| ip == address.ip()))
        });
        if socket.as_ref().map(|(address, _)| *address) != usable {
            *socket = None;
        }
        let mut issue = None;
        if socket.is_none() {
            if let Some(address) = usable {
                let attempt = TcpListener::bind(address).and_then(|listener| {
                    listener.set_nonblocking(true)?;
                    Ok(listener)
                });
                match attempt {
                    Ok(listener) => *socket = Some((address, listener)),
                    Err(problem) if problem.kind() == io::ErrorKind::AddrInUse => {
                        issue = Some("A porta privada está em uso. Escolha outra porta nas duas instalações.");
                    }
                    Err(_) => {
                        issue = Some("Não foi possível receber conexões nesse endereço privado.")
                    }
                }
            } else if state.private_listener.is_some() {
                issue = Some(
                    "O IPv4 configurado não está ativo neste computador. Confira a rede privada.",
                );
            }
        }
        let bound = socket.as_ref().map(|(address, _)| *address);
        if state.private_listener_bound != bound || state.private_listener_issue != issue {
            state.private_listener_bound = bound;
            state.private_listener_issue = issue;
            drop(state);
            self.changed();
        }
    }

    pub(super) fn network_changed(&self, live: &Live) {
        let Ok(mut state) = self.state() else { return };
        if !Self::current(&state, live) {
            return;
        }
        state.nearby.clear();
        for reach in state.reach.values_mut() {
            reach.next = Instant::now();
            reach.seen = None;
            reach.route = None;
            reach.confirmed = None;
        }
        drop(state);
        self.changed();
    }

    pub(super) fn discover(&self, live: &Live, socket: &UdpSocket) {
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
}

pub(super) fn discovery_socket() -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, protocol::DISCOVERY_PORT))?;
    socket.join_multicast_v4(&protocol::GROUP, &Ipv4Addr::UNSPECIFIED)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

pub(super) fn local_address() -> Option<Ipv4Addr> {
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
