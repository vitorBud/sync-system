//! Pareamento por código, decisões nos dois lados e revogação.

use super::*;
use crate::connect::delivery;

impl Connect {
    pub(in crate::connect) fn ask_pair(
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

    pub(in crate::connect) fn pairing_code(&self, id: &str) -> io::Result<String> {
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

    pub(in crate::connect) fn decide(&self, id: &str, code: Option<&str>) -> io::Result<()> {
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

    pub(crate) fn revoke(&self, fingerprint: &str) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        let leftovers = delivery::store::forget(&state.db, fingerprint);
        store::revoke(&state.db, fingerprint).map_err(io::Error::other)?;
        // A revogação vale mesmo se uma cópia de segurança não puder ser apagada agora.
        let _ = store::COPIES.purge(&self.0.directory);
        state
            .pending
            .retain(|_, pending| pending.fingerprint != fingerprint);
        state.reach.remove(fingerprint);
        state.inflight.remove(fingerprint);
        state.published.remove(fingerprint);
        state.replay.remove(fingerprint);
        state.receive_errors.remove(fingerprint);
        state.export_errors.remove(fingerprint);
        state.features.remove(fingerprint);
        state.assistant_told.remove(fingerprint);
        state.internet_told.remove(fingerprint);
        state
            .route_offers
            .retain(|_, offer| offer.fingerprint != fingerprint);
        state.announced.remove(fingerprint);
        state
            .file_requests
            .retain(|_, request| request.fingerprint != fingerprint);
        state.shared_revision = state.shared_revision.wrapping_add(1);
        self.0.transfers.cancel(None, Some(fingerprint));
        if let Some(live) = &state.running {
            live.disconnect(Some(fingerprint));
        }
        Self::apply_internet(&state);
        drop(state);
        if let Some(inbox) = self.0.clipboard.get() {
            inbox.unpaired(fingerprint);
        }
        deliveries::discard(leftovers.unwrap_or_default());
        self.changed();
        Ok(())
    }

    pub(super) fn permit_pair(&self, live: &Live, address: Ipv4Addr) -> io::Result<()> {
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

    pub(super) fn confirm_pair(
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
        if incoming {
            self.0.events.publish(Event::Request(RequestKind::Pairing));
        }
        let mut leftovers = Vec::new();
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
                if previous.installation == remote.installation {
                    // Um aceite dado antes de parear de novo não continua valendo.
                    leftovers.extend(
                        delivery::store::forget(&state.db, &previous.fingerprint)
                            .map_err(io::Error::other)?,
                    );
                }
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
                    private_endpoint: None,
                    previous: None,
                    internet: store::Internet::default(),
                },
            )
            .map_err(io::Error::other)?;
            // O cadastro antigo pode ter saído, e com ele a permissão pela internet.
            Self::apply_internet(&state);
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
                    route: None,
                    confirmed: None,
                },
            );
            state.issue = None;
            Ok(())
        })();
        deliveries::discard(leftovers);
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

    pub(super) fn outgoing_pair(
        &self,
        live: &Arc<Live>,
        address: SocketAddrV4,
        expected: Option<&str>,
    ) -> io::Result<()> {
        self.permit_pair(live, *address.ip())?;
        Self::require_lan(live, *address.ip())?;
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
