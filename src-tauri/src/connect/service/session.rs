//! Vida do serviço: conexões recebidas, confiança do par e agenda de presença.

use super::*;
use crate::connect::delivery;

impl Connect {
    pub(super) fn current(state: &State, live: &Live) -> bool {
        !live.stop.load(Ordering::Acquire)
            && state
                .running
                .as_deref()
                .is_some_and(|active| std::ptr::eq(active, live))
    }

    pub(super) fn trusted(
        &self,
        state: &State,
        live: &Live,
        channel: &Channel,
        remote: &Hello,
    ) -> io::Result<()> {
        if !Self::current(state, live)
            || !store::find(&state.db, &channel.fingerprint)
                .map_err(io::Error::other)?
                .is_some_and(|peer| {
                    peer.installation == remote.installation
                        && Self::scope_allowed(state, &peer, channel.scope)
                })
        {
            return Err(denied());
        }
        Ok(())
    }

    pub(super) fn observed(
        state: &mut State,
        fingerprint: &str,
        remote: &Hello,
        ip: Option<Ipv4Addr>,
        scope: Scope,
        outbound: Option<Candidate>,
    ) -> io::Result<()> {
        let last_seen = now_ms();
        let mut peer = store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        let address = match ip {
            Some(ip) if scope == Scope::Local => SocketAddrV4::new(ip, remote.port).to_string(),
            _ => peer.address.clone(),
        };
        if peer
            .last_seen
            .is_none_or(|last| last_seen.saturating_sub(last) >= 12_000)
            || peer.address != address
            || peer.name != remote.name
        {
            peer.address = address;
            peer.name.clone_from(&remote.name);
            peer.last_seen = Some(last_seen);
            store::seen(&state.db, &peer).map_err(io::Error::other)?;
        }
        let next = if outbound.is_some() {
            Instant::now() + HEARTBEAT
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
        let confirmed = outbound.map(|path| (path, Instant::now())).or_else(|| {
            state
                .reach
                .get(fingerprint)
                .and_then(|reach| reach.confirmed)
                .filter(|(_, seen)| seen.elapsed() < ONLINE_AGE)
        });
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
                route: Some(confirmed.map_or(scope.kind(), |(path, _)| path.kind())),
                confirmed,
            },
        );
        Ok(())
    }

    pub(super) fn incoming(
        &self,
        live: &Arc<Live>,
        mut channel: Channel,
        ip: Option<Ipv4Addr>,
    ) -> io::Result<()> {
        let scope = channel.scope;
        let _watch = live.watch(&channel)?;
        let request: Frame<Request> = channel.receive(None)?;
        if !request.valid() || !request.body.from.valid() {
            return Err(denied());
        }
        let Frame { id, body, .. } = request;
        let guard = self.state()?.guard;
        if guard {
            // Quem o serviço não conhece fica sem resposta. Só o SYNC da pessoa sabe se um par foi
            // mesmo revogado.
            self.trusted(&*self.state()?, live, &channel, &body.from)?;
            if !matches!(
                body.operation,
                Operation::Presence
                    | Operation::Pull { .. }
                    | Operation::Features { .. }
                    | Operation::Remote { .. }
                    | Operation::RemoteStream { .. }
                    | Operation::RemoteGuard
            ) {
                return Err(denied());
            }
        }
        if scope != Scope::Local {
            let response = {
                let state = self.state()?;
                if !Self::current(&state, live) || matches!(body.operation, Operation::Pair) {
                    return Err(denied());
                }
                match store::find(&state.db, &channel.fingerprint).map_err(io::Error::other)? {
                    Some(peer) if peer.installation == body.from.installation => {
                        (!Self::scope_allowed(&state, &peer, scope))
                            .then_some(Reply::RouteUnavailable)
                    }
                    _ => Some(Reply::Rejected),
                }
            };
            if let Some(response) = response {
                return channel.send(&Frame::new(id, response));
            }
        }
        match body.operation {
            Operation::Pair => {
                // Só a rede local chega até aqui.
                let ip = ip.ok_or_else(denied)?;
                self.permit_pair(live, ip)?;
                self.confirm_pair(live, &mut channel, &id, body.from, ip, true)
            }
            Operation::Transfer { name, size } => {
                self.receive_transfer(live, &mut channel, id, &body.from, name, size)
            }
            Operation::Deliver {
                offer,
                title,
                items,
                size,
            } => {
                let offer =
                    deliveries::offered(&channel, &body.from, (offer, title), (items, size));
                self.receive_delivery(live, &mut channel, id, &body.from, offer)
            }
            Operation::DeliveryEnded { offer } => {
                self.delivery_ended(live, &channel, &body.from, &offer)?;
                delivery::answer(&mut channel, &id, delivery::Answer::Cancelled)
            }
            Operation::RequestFile { entity, revision } => {
                let queued =
                    self.queue_file_request(live, &channel, &body.from, entity, revision)?;
                channel.send(&Frame::new(id, Reply::FileRequested { queued }))
            }
            Operation::BridgeStatus { target } => {
                if !protocol::valid_id(&target) {
                    return Err(denied());
                }
                let availability = {
                    let state = self.state()?;
                    self.trusted(&state, live, &channel, &body.from)?;
                    bridge::availability(&state.db, &channel.fingerprint, &target)
                        .map_err(io::Error::other)?
                };
                let availability = if channel.features {
                    availability
                } else {
                    availability.for_legacy()
                };
                channel.send(&Frame::new(id, Reply::BridgeStatus { availability }))
            }
            Operation::BridgeWake {
                target,
                issued_at_utc_ms,
            } => {
                if !protocol::valid_id(&target) {
                    return Err(denied());
                }
                {
                    let state = self.state()?;
                    self.trusted(&state, live, &channel, &body.from)?;
                }
                channel.send(&Frame::new(id.clone(), Reply::BridgeReceived))?;
                let outcome = {
                    let mut state = self.state()?;
                    self.trusted(&state, live, &channel, &body.from)?;
                    bridge::wake(
                        &mut state.db,
                        &channel.fingerprint,
                        &target,
                        &id,
                        issued_at_utc_ms,
                        now_ms(),
                        power::bridge_path,
                        power::wake_from_bridge,
                    )
                    .map_err(io::Error::other)?
                };
                self.changed();
                let outcome = if channel.features {
                    outcome
                } else {
                    outcome.for_legacy()
                };
                channel.send(&Frame::new(id, Reply::BridgeWake { outcome }))
            }
            Operation::RouteOffer { endpoint } => {
                self.receive_route_offer(live, &mut channel, id, &body.from, &endpoint)
            }
            Operation::AssistantUse { allowed } => {
                self.receive_assistant_use(live, &mut channel, id, &body.from, allowed)
            }
            Operation::Clipboard { offer } => {
                self.receive_clipboard(live, &mut channel, id, &body.from, &offer)
            }
            Operation::Remote { ask } => {
                self.receive_remote(live, &mut channel, id, &body.from, Ok(ask))
            }
            Operation::RemoteStream { session } => {
                self.receive_remote(live, &mut channel, id, &body.from, Err(session))
            }
            // O próprio serviço já está respondendo: basta pedir a sessão nesta mesma rota.
            Operation::RemoteGuard if guard => {
                channel.send(&Frame::new(id, Reply::RemoteGuard { ready: false }))
            }
            Operation::RemoteGuard => self.pass_to_guard(live, channel, id, &body.from),
            Operation::Storage => self.answer_storage(live, &mut channel, id, &body.from),
            Operation::Games => self.answer_games(live, &mut channel, id, &body.from),
            Operation::Workspace => self.answer_workspace(live, &mut channel, id, &body.from),
            Operation::Internet { address } => {
                self.receive_internet(live, &mut channel, id, &body.from, address)
            }
            Operation::Features { names } => {
                if !channel.features || !names.valid() {
                    return Err(denied());
                }
                {
                    let mut state = self.state()?;
                    self.trusted(&state, live, &channel, &body.from)?;
                    state
                        .features
                        .insert(channel.fingerprint.clone(), Known::announced(names));
                }
                channel.send(&Frame::new(
                    id,
                    Reply::Features {
                        names: Names::local(),
                    },
                ))?;
                self.changed();
                Ok(())
            }
            operation @ (Operation::Presence | Operation::Pull { .. }) => {
                {
                    let mut state = self.state()?;
                    if let Err(problem) = self.trusted(&state, live, &channel, &body.from) {
                        // The peer erases its grants and copies after a rejection. Storage
                        // failures and a stopping service do not confirm a revocation.
                        let revoked = problem.kind() == io::ErrorKind::PermissionDenied
                            && Self::current(&state, live);
                        drop(state);
                        if revoked {
                            channel.send(&Frame::new(id, Reply::Rejected))?;
                        }
                        return Err(problem);
                    }
                    Self::observed(
                        &mut state,
                        &channel.fingerprint,
                        &body.from,
                        ip,
                        scope,
                        None,
                    )?;
                    Self::note_protocol(&mut state, &channel);
                }
                let page = match operation {
                    Operation::Pull { cursor } if !guard => {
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

    pub(super) fn announcement(live: &Live) -> Vec<u8> {
        serde_json::to_vec(&Announcement {
            protocol: protocol::MAGIC.into(),
            version: protocol::VERSION,
            name: live.hello.name.clone(),
            port: live.hello.port,
            fingerprint: live.tls.fingerprint.clone(),
        })
        .unwrap_or_default()
    }

    pub(super) fn run(&self, live: Arc<Live>, listener: TcpListener, mut udp: Option<UdpSocket>) {
        let mut announce_due = Instant::now();
        let mut probe_due = Instant::now();
        let mut network_due = Instant::now();
        let mut interfaces = network::active_ipv4();
        let mut previous_tick = now_ms();
        let system = self.0.events.subscribe(&[Topic::Network, Topic::Power]);
        let mut private = None;
        let announcement = Self::announcement(&live);
        while !live.stop.load(Ordering::Acquire) {
            let clock = now_ms();
            let mut resumed = clock.saturating_sub(previous_tick) > 7_000 || clock < previous_tick;
            loop {
                match system.next(Some(Duration::ZERO)) {
                    Received::Event(Event::Network | Event::Power(Power::Resumed))
                    | Received::Missed => resumed = true,
                    Received::Event(_) => {}
                    Received::TimedOut | Received::Closed => break,
                }
            }
            previous_tick = clock;
            if resumed || Instant::now() >= network_due {
                let mut current = network::active_ipv4();
                if let Some(links) = &mut current {
                    links.sort_unstable();
                }
                if let Some(links) = &mut interfaces {
                    links.sort_unstable();
                }
                if resumed || current != interfaces {
                    self.network_changed(&live);
                    Self::internet_network_changed(&live);
                    announce_due = Instant::now();
                    probe_due = Instant::now();
                    udp = None;
                }
                if udp.is_none() && !live.loopback {
                    udp = discovery_socket().ok();
                }
                if live.multicast.swap(udp.is_some(), Ordering::AcqRel) != udp.is_some() {
                    self.changed();
                }
                self.refresh_private_listener(&live, &mut private, current.as_deref());
                live.refresh.store(true, Ordering::Release);
                interfaces = current;
                network_due = Instant::now() + Duration::from_secs(3);
            }
            if live.refresh.swap(false, Ordering::AcqRel) {
                self.refresh_internet(&live);
            }
            if let Some(socket) = &udp {
                if Instant::now() >= announce_due {
                    let _ =
                        socket.send_to(&announcement, (protocol::GROUP, protocol::DISCOVERY_PORT));
                    announce_due = Instant::now() + Duration::from_secs(5);
                }
                self.discover(&live, socket);
            }
            self.accept_connections(&live, &listener, Scope::Local);
            if let Some((address, listener)) = &private {
                self.accept_connections(&live, listener, Scope::PrivateInbound(*address));
            }
            if Instant::now() >= probe_due {
                probe_due = Instant::now() + Duration::from_secs(1);
                self.schedule(&live);
                self.dispatch(&live);
            }
            thread::park_timeout(Duration::from_millis(200));
        }
        live.leave_internet();
    }

    pub(super) fn accept_connections(
        &self,
        live: &Arc<Live>,
        listener: &TcpListener,
        scope: Scope,
    ) {
        for _ in 0..4 {
            let Ok((socket, SocketAddr::V4(address))) = listener.accept() else {
                break;
            };
            let remote = *address.ip();
            let allowed = if scope == Scope::Local {
                protocol::local(remote, live.loopback)
                    && (live.loopback
                        || matches!(socket.local_addr(), Ok(SocketAddr::V4(local)) if network::same_link(*local.ip(), remote)))
            } else {
                route::private_ip(remote, live.loopback)
            };
            if !allowed {
                continue;
            }
            let Some(permit) = live.claim() else { break };
            let (agent, live) = (self.clone(), live.clone());
            let _ = thread::Builder::new()
                .name("sync-connect-rpc".into())
                .spawn(move || {
                    let _permit = permit;
                    let _ = live.tls.accept(socket).and_then(|mut channel| {
                        channel.scope = scope;
                        agent.incoming(&live, channel, Some(remote))
                    });
                });
        }
    }

    /// Mudanças de presença desde o último aviso. Uma rede que acabou de mudar ou uma única
    /// tentativa sem resposta não bastam para dizer que o par parou de responder.
    pub(super) fn presence_changes(state: &mut State, peers: &[Peer]) -> Vec<Event> {
        peers
            .iter()
            .filter_map(|peer| {
                let reach = state.reach.get(&peer.fingerprint)?;
                let reachable = if reach.identity_changed || reach.trust_revoked {
                    false
                } else if reach.failures == 0 {
                    reach
                        .seen
                        .is_some_and(|seen| seen.elapsed() < ONLINE_AGE)
                        .then_some(true)?
                } else {
                    (reach.failures >= 2).then_some(false)?
                };
                let before = state
                    .announced
                    .insert(peer.fingerprint.clone(), reachable)
                    .unwrap_or(false);
                (before != reachable).then(|| Event::Presence {
                    fingerprint: peer.fingerprint.clone(),
                    reachable,
                })
            })
            .collect()
    }

    pub(super) fn schedule(&self, live: &Arc<Live>) {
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
        for event in Self::presence_changes(&mut state, &peers) {
            self.0.events.publish(event);
        }
        for peer in peers
            .into_iter()
            .filter(|_| live.workers.load(Ordering::Acquire) < 8)
        {
            if state.inflight.contains_key(&peer.fingerprint)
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
            let paths = route::candidates(
                address,
                &peer.address,
                peer.private_endpoint.as_deref(),
                Self::internet_peer(&state, &peer),
                live.loopback,
            );
            if paths.is_empty() {
                changed |= state
                    .receive_errors
                    .insert(
                        peer.fingerprint.clone(),
                        "Nenhum endereço local foi encontrado e nenhuma rota de fora está configurada.",
                    )
                    .is_none();
                state.replay.remove(&peer.fingerprint);
                continue;
            }
            let Some(permit) = live.claim() else {
                break;
            };
            let key = peer.fingerprint.clone();
            let replay = state.replay.remove(&key);
            let cancelled = Arc::new(AtomicBool::new(false));
            state.inflight.insert(key.clone(), cancelled.clone());
            changed = true;
            let (agent, active) = (self.clone(), live.clone());
            if thread::Builder::new()
                .name("sync-connect-presence".into())
                .spawn(move || {
                    let _permit = permit;
                    agent.probe(&active, peer, &paths, replay, cancelled);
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
