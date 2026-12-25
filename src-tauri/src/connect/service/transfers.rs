//! Envio, pedido e recebimento de arquivos.

use super::*;
use crate::connect::delivery::{store::Shared, Manifest};

impl Connect {
    pub(super) fn transfer_target(
        state: &State,
        fingerprint: &str,
    ) -> io::Result<(Arc<Live>, Peer, Candidate)> {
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
        let route = state
            .reach
            .get(fingerprint)
            .and_then(|reach| reach.confirmed)
            .filter(|(path, seen)| {
                seen.elapsed() < ONLINE_AGE && Self::scope_allowed(state, &peer, path.scope())
            })
            .map(|(path, _)| path)
            .ok_or_else(denied)?;
        Ok((live, peer, route))
    }

    pub(in crate::connect) fn send_files(
        &self,
        fingerprint: &str,
        paths: Vec<PathBuf>,
    ) -> io::Result<usize> {
        if !protocol::valid_fingerprint(fingerprint) || !(1..=4).contains(&paths.len()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let files = paths
            .into_iter()
            .map(|path| transfer::open_source(&path))
            .collect::<io::Result<Vec<_>>>()?;
        self.send_opened(fingerprint, files, None)
    }

    pub(super) fn send_opened(
        &self,
        fingerprint: &str,
        files: Vec<(File, String, u64)>,
        epoch: Option<i64>,
    ) -> io::Result<usize> {
        let (live, peer, address) = {
            let state = self.state()?;
            Self::require(&state, fingerprint, Feature::Files)?;
            Self::transfer_target(&state, fingerprint)?
        };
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
                        let mut channel = Self::dial(&active, &peer, address)?;
                        let _watch = active.watch(&channel)?;
                        {
                            let state = agent.state()?;
                            if !Self::current(&state, &active)
                                || !Self::outbound_allowed(&state, &peer, channel.scope)?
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

    /// Versão atual de um arquivo que o outro computador compartilha.
    pub(crate) fn received_revision(
        &self,
        fingerprint: &str,
        entity: &str,
    ) -> io::Result<Option<i64>> {
        shared::received_revision(&self.state()?.db, fingerprint, entity).map_err(io::Error::other)
    }

    pub(crate) fn request_file(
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
            Self::require(&state, fingerprint, Feature::Files)?;
            Self::transfer_target(&state, fingerprint)?
        };
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, address)?;
        let _watch = live.watch(&channel)?;
        {
            let state = self.state()?;
            if !Self::current(&state, &live)
                || !Self::outbound_allowed(&state, &peer, channel.scope)?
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

    pub(super) fn queue_file_request(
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
                    expires_at_utc_ms: now_ms() + transfer::WAIT.as_millis() as i64,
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
        self.0
            .events
            .publish(Event::Request(RequestKind::SharedFile));
        Ok(true)
    }

    pub(in crate::connect) fn respond_file_request(
        &self,
        id: &str,
        approve: bool,
    ) -> io::Result<bool> {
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
        if Self::require(&*self.state()?, &request.fingerprint, Feature::Deliveries).is_ok() {
            let Ok((_, manifest)) =
                memory.requested_shared_file(&grant, &request.entity, request.revision, |path| {
                    let (file, _, _) = transfer::open_local(path, u64::MAX)?;
                    Ok((file, Manifest::scan(&[path.to_owned()])?))
                })
            else {
                return Ok(false);
            };
            self.enqueue(
                &request.fingerprint,
                &manifest,
                None,
                Some(&Shared {
                    entity: request.entity.clone(),
                    revision: request.revision,
                    epoch: request.epoch,
                }),
            )?;
            return Ok(true);
        }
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

    pub(super) fn finish_transfer(&self, id: &str, result: io::Result<Option<PathBuf>>) {
        let finished = self.state().ok().and_then(|state| {
            self.0
                .transfers
                .finish(&state.db, id, result, now_ms())
                .ok()
                .flatten()
        });
        self.changed();
        if let Some((incoming, result)) = finished {
            self.0.events.publish(Event::Transfer { incoming, result });
        }
    }

    pub(in crate::connect) fn transfer_decide(
        &self,
        id: &str,
        path: Option<PathBuf>,
    ) -> io::Result<()> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        self.0.transfers.decide(id, path)
    }

    /// Espera a escolha de uma pasta enquanto a conexão continua de pé.
    pub(super) fn await_destination(
        channel: &mut Channel,
        answer: &mpsc::Receiver<Option<PathBuf>>,
    ) -> io::Result<PathBuf> {
        let deadline = Instant::now() + transfer::WAIT;
        loop {
            match answer.try_recv() {
                Ok(Some(path)) => return Ok(path),
                Ok(None) => return Err(denied()),
                Err(_) if deadline <= Instant::now() => return Err(io::ErrorKind::TimedOut.into()),
                Err(_) => channel.check_waiting_sender()?,
            }
        }
    }

    pub(in crate::connect) fn reveal_received(&self, id: &str) -> io::Result<PathBuf> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let path = transfer::received_path(&self.state()?.db, id)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        transfer::reveal_directory(&path)
    }

    pub(super) fn receive_transfer(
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
            self.0
                .events
                .publish(Event::Request(RequestKind::IncomingFile));
            let directory = Self::await_destination(channel, &answer)
                .and_then(|path| transfer::destination(&path, size));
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
            let mut temporary = transfer::Incoming::open(directory)?;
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
            transfer::stream_in(channel, temporary.file(), size, &cancelled, |bytes| {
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
                temporary.save(&name)?
            };
            let _ = channel.send(&Frame::new(id, Reply::TransferSaved));
            Ok(Some(saved))
        })();
        self.finish_transfer(&task, result);
        Ok(())
    }
}
