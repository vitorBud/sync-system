//! Permissões de compartilhamento, exportação de páginas e busca de mudanças nos pares.

use super::*;
use crate::core::metrics::{self, Timing};

impl Connect {
    // Read outside the state lock, since indexing can hold the Memory database.
    pub(super) fn share_gaps(&self) -> io::Result<HashMap<String, shared::Gap>> {
        let Some(memory) = &self.0.memory else {
            return Ok(HashMap::new());
        };
        let grants = {
            let state = self.state()?;
            store::peers(&state.db)
                .and_then(|peers| {
                    peers
                        .into_iter()
                        .map(|peer| {
                            let (grant, _) = shared::read_grant(&state.db, &peer.fingerprint)?;
                            Ok((peer.fingerprint, grant))
                        })
                        .collect::<rusqlite::Result<Vec<_>>>()
                })
                .map_err(io::Error::other)?
        };
        Ok(grants
            .into_iter()
            .filter_map(|(peer, grant)| Some((peer, memory.sharing_gap(&grant).ok()??)))
            .collect())
    }

    pub(in crate::connect) fn sharing(&self, fingerprint: &str) -> io::Result<(Grant, Choices)> {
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

    pub(in crate::connect) fn save_sharing(
        &self,
        fingerprint: &str,
        grant: &Grant,
    ) -> io::Result<()> {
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

    pub(in crate::connect) fn search(&self, query: Search) -> io::Result<SearchPage> {
        shared::search(&self.state()?.db, query).map_err(io::Error::other)
    }

    pub(in crate::connect) fn check_now(&self, fingerprint: &str) -> io::Result<()> {
        let mut state = self.state()?;
        if state.running.is_none()
            || store::find(&state.db, fingerprint)
                .map_err(io::Error::other)?
                .is_none()
        {
            return Err(denied());
        }
        if let Some(reach) = state.reach.get_mut(fingerprint) {
            reach.next = Instant::now();
        }
        Ok(())
    }

    pub(in crate::connect) fn sync_now(&self, fingerprint: &str) -> io::Result<()> {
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

    pub(in crate::connect) fn cancel_sync(&self, fingerprint: &str) -> io::Result<()> {
        let mut state = self.state()?;
        if let Some(cancelled) = state.inflight.get(fingerprint) {
            cancelled.store(true, Ordering::Release);
        }
        state.replay.remove(fingerprint);
        if let Some(reach) = state.reach.get_mut(fingerprint) {
            reach.next = Instant::now() + HEARTBEAT;
            reach.syncing_until = None;
        }
        drop(state);
        self.changed();
        Ok(())
    }

    pub(in crate::connect) fn clear_received(&self, fingerprint: &str) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        shared::clear_received(&state.db, fingerprint).map_err(io::Error::other)?;
        let _ = store::COPIES.purge(&self.0.directory);
        state.shared_revision = state.shared_revision.wrapping_add(1);
        drop(state);
        self.changed();
        Ok(())
    }

    pub(super) fn share_page(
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
                    .export_revision(&grant)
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
                let started = Instant::now();
                let Ok((revision, items)) = memory.export_shared(&grant) else {
                    self.state()?.export_errors.insert(
                        fingerprint.to_owned(),
                        "Falha ao preparar os metadados autorizados.",
                    );
                    return Ok(None);
                };
                metrics::record(Timing::Share, started);
                (revision, Some(items))
            }
        };
        let mut state = self.state()?;
        self.trusted(&state, live, channel, remote)?;
        if shared::read_grant(&state.db, fingerprint).map_err(io::Error::other)?
            != (grant.clone(), epoch)
        {
            return Err(denied());
        }
        if has_selection
            && self
                .0
                .memory
                .as_ref()
                .and_then(|service| service.export_revision(&grant).ok())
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

    pub(super) fn probe(
        &self,
        live: &Arc<Live>,
        peer: Peer,
        paths: &[Candidate],
        mut replay: bool,
        cancelled: Arc<AtomicBool>,
    ) {
        let mut wait_for_export = false;
        let mut selected = None;
        // Uma rota que conecta, mas que o par não aceita, dá lugar à próxima.
        let mut first = 0;
        let started = Instant::now();
        let mut received = false;
        let result = (|| {
            for _ in 0..PAGES_PER_PROBE {
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                let (path, mut channel) = if let Some(path) = selected {
                    (path, Self::dial(live, &peer, path)?)
                } else {
                    let mut connected = None;
                    let mut problem = io::Error::from(io::ErrorKind::NotConnected);
                    for (index, &path) in paths.iter().enumerate().skip(first) {
                        if cancelled.load(Ordering::Acquire) {
                            return Ok(());
                        }
                        match Self::dial(live, &peer, path) {
                            Ok(channel) => {
                                connected = Some((path, channel));
                                first = index;
                                break;
                            }
                            Err(error) if problem.kind() != io::ErrorKind::PermissionDenied => {
                                problem = error
                            }
                            Err(_) => {}
                        }
                    }
                    connected.ok_or(problem)?
                };
                selected = Some(path);
                let _watch = live.watch(&channel)?;
                channel.cancel_with(cancelled.clone());
                let stored = {
                    let state = self.state()?;
                    if !Self::current(&state, live)
                        || !Self::outbound_allowed(&state, &peer, channel.scope)?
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
                    Reply::RouteUnavailable if first + 1 < paths.len() => {
                        first += 1;
                        selected = None;
                        continue;
                    }
                    Reply::RouteUnavailable => return Err(io::ErrorKind::NetworkUnreachable.into()),
                    _ => return Err(io::ErrorKind::InvalidData.into()),
                };
                if !from.valid() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let mut state = self.state()?;
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                self.trusted(&state, live, &channel, &from)?;
                Self::observed(
                    &mut state,
                    &peer.fingerprint,
                    &from,
                    path.lan(),
                    channel.scope,
                    Some(path),
                )?;
                Self::note_protocol(&mut state, &channel);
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
                received |= applied;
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
        if received && result.is_ok() {
            metrics::record(Timing::Sync, started);
        }
        if let (Ok(()), Some(path)) = (&result, selected) {
            self.refresh_features(live, &peer, path, &cancelled);
            self.tell_assistant_use(live, &peer, path, &cancelled);
            self.tell_internet(live, &peer, path, &cancelled);
        }
        if let Ok(mut state) = self.state() {
            if Self::current(&state, live) {
                if cancelled.load(Ordering::Acquire) {
                    state.inflight.remove(&peer.fingerprint);
                    if let Some(reach) = state.reach.get_mut(&peer.fingerprint) {
                        reach.next = Instant::now() + HEARTBEAT;
                        reach.syncing_until = None;
                    } else {
                        state.reach.insert(
                            peer.fingerprint.clone(),
                            Reachability {
                                next: Instant::now() + HEARTBEAT,
                                seen: None,
                                failures: 0,
                                identity_changed: false,
                                trust_revoked: false,
                                syncing_until: None,
                                pairing_until: None,
                                route: None,
                                confirmed: None,
                            },
                        );
                    }
                    drop(state);
                    self.changed();
                    return;
                }
                state.inflight.remove(&peer.fingerprint);
                if !wait_for_export && state.replay.contains(&peer.fingerprint) {
                    if let Some(reach) = state.reach.get_mut(&peer.fingerprint) {
                        reach.next = Instant::now();
                    }
                }
                if let Err(problem) = &result {
                    // O par pode voltar em outra versão, ou depois de um novo pareamento.
                    state.features.remove(&peer.fingerprint);
                    state.assistant_told.remove(&peer.fingerprint);
                    state.internet_told.remove(&peer.fingerprint);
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
                        .is_some_and(|current| {
                            current.private_endpoint == peer.private_endpoint
                                && current.internet == peer.internet
                        })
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
                                io::ErrorKind::NetworkUnreachable
                                    if problem.raw_os_error().is_none() =>
                                {
                                    "O outro computador ainda precisa autorizar esta rota."
                                }
                                io::ErrorKind::HostUnreachable
                                    if problem.raw_os_error().is_none() =>
                                {
                                    "O dispositivo está em outra rede. Ligue a conexão pela internet ou configure a rota privada para usá-lo de fora."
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
                            deliveries::discard(
                                crate::connect::delivery::store::forget(
                                    &state.db,
                                    &peer.fingerprint,
                                )
                                .unwrap_or_default(),
                            );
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
                            peer.fingerprint.clone(),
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
                                route: None,
                                confirmed: None,
                            },
                        );
                    }
                }
                if replay
                    && !wait_for_export
                    && result.is_err()
                    && store::find(&state.db, &peer.fingerprint)
                        .ok()
                        .flatten()
                        .is_some()
                    && !state
                        .reach
                        .get(&peer.fingerprint)
                        .is_some_and(|reach| reach.trust_revoked)
                {
                    state.replay.insert(peer.fingerprint.clone());
                }
            }
        }
        self.changed();
    }
}
