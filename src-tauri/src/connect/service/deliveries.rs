//! Fila, envio e recebimento de entregas, com retomada depois de uma queda.

use super::*;
use crate::connect::{
    delivery::{
        self,
        store::{self as deliveries, Delivery, Shared},
        Answer, Kept, Manifest, Part, Stop,
    },
    transfer::Landing,
};

const MAX_QUEUED: usize = 40;
const MAX_SENDING: usize = 2;
/// Espera antes de tentar de novo, dobrando até este limite.
const MAX_WAIT: u64 = 60;

/// Quando uma entrega pode tentar de novo.
pub(super) struct Pace {
    next: Instant,
    failures: u32,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Queued {
    pub(in crate::connect) items: usize,
    pub(in crate::connect) ignored: u32,
}

#[cfg(test)]
impl Pace {
    pub(super) fn after(wait: Duration) -> Self {
        Self {
            next: Instant::now() + wait,
            failures: 1,
        }
    }
}

/// Arquivos parciais apagados fora do bloqueio do estado.
pub(super) fn discard(leftovers: Vec<(PathBuf, String)>) {
    for (directory, partial) in leftovers {
        if let Ok(landing) = Landing::open(&directory) {
            landing.discard(&partial);
        }
    }
}

impl Connect {
    /// Põe na fila um arquivo que uma automação autorizada escolheu.
    pub(crate) fn send_file(&self, fingerprint: &str, path: PathBuf) -> io::Result<()> {
        self.send_paths(fingerprint, vec![path]).map(|_| ())
    }

    /// Envia o que a pessoa escolheu. Um par da 0.2.3 recebe pelo caminho antigo.
    pub(in crate::connect) fn send_paths(
        &self,
        fingerprint: &str,
        paths: Vec<PathBuf>,
    ) -> io::Result<Queued> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // Quem ainda não respondeu desde que o SYNC abriu não disse o que sabe fazer. O envio
        // espera na fila, que só anda depois da resposta dele.
        let queued = {
            let state = self.state()?;
            match state.features.get(fingerprint) {
                Some(known) => known.supports(Feature::Deliveries),
                None => Self::transfer_target(&state, fingerprint).is_err(),
            }
        };
        if !queued {
            let folder = paths.iter().any(|path| path.is_dir());
            if folder || paths.len() > 4 {
                return Err(io::ErrorKind::Unsupported.into());
            }
            return self
                .send_files(fingerprint, paths)
                .map(|items| Queued { items, ignored: 0 });
        }
        let manifest = Manifest::scan(&paths)?;
        let sources = serde_json::to_string(&paths).map_err(|_| delivery::invalid())?;
        let queued = Queued {
            items: manifest.items.len(),
            ignored: manifest.ignored,
        };
        self.enqueue(fingerprint, &manifest, Some(&sources), None)?;
        Ok(queued)
    }

    pub(super) fn enqueue(
        &self,
        fingerprint: &str,
        manifest: &Manifest,
        sources: Option<&str>,
        shared: Option<&Shared>,
    ) -> io::Result<()> {
        let mut state = self.state()?;
        if state.running.is_none() {
            return Err(denied());
        }
        let peer = store::find(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .ok_or_else(denied)?;
        let waiting = deliveries::all(&state.db)
            .map_err(io::Error::other)?
            .iter()
            .filter(|item| !item.incoming && !item.closing)
            .count();
        if waiting >= MAX_QUEUED {
            return Err(io::ErrorKind::QuotaExceeded.into());
        }
        deliveries::queue(
            &mut state.db,
            &Uuid::new_v4().to_string(),
            (fingerprint, &peer.name),
            manifest,
            sources,
            shared,
            now_ms(),
        )
        .map_err(io::Error::other)?;
        drop(state);
        self.changed();
        Ok(())
    }

    /// Entregas que não estão conectadas agora, para a tela.
    pub(super) fn waiting_deliveries(&self, state: &State) -> rusqlite::Result<Vec<TransferView>> {
        let mut views = self.0.transfers.views();
        for item in deliveries::all(&state.db)? {
            if !item.closing && !views.iter().any(|view| view.id == item.id) {
                let mut view = item.view(if item.accepted { "paused" } else { "queued" });
                if let (Some((_, size)), Some((directory, partial))) = (&item.part, item.leftover())
                {
                    // O item incompleto também já chegou, e a retomada parte dele.
                    let kept = directory.join(partial).symlink_metadata();
                    view.bytes += kept.map_or(0, |meta| meta.len().min(*size));
                }
                views.push(view);
            }
        }
        views.sort_by_key(|view| view.at_utc_ms);
        Ok(views)
    }

    /// Inicia o que está na fila e avisa cancelamentos pendentes. Um envio por computador de
    /// cada vez, para a ordem da fila valer.
    pub(super) fn dispatch(&self, live: &Arc<Live>) {
        let Ok(mut state) = self.state() else { return };
        if !Self::current(&state, live) {
            return;
        }
        let now = now_ms();
        let mut leftovers = Vec::new();
        for item in deliveries::expired(&state.db, now).unwrap_or_default() {
            if self.0.transfers.contains(&item.id) {
                continue;
            }
            if item.closing {
                let _ = deliveries::drop_notice(&state.db, &item.id);
            } else if deliveries::finish(&mut state.db, &item, "expired", false, now).is_ok() {
                leftovers.extend(item.leftover());
            }
            state.paces.remove(&item.id);
        }
        let mut busy = HashSet::new();
        for item in deliveries::all(&state.db).unwrap_or_default() {
            if item.incoming
                || busy.contains(&item.fingerprint)
                || self.0.transfers.contains(&item.id)
                || self.0.transfers.sending(Some(&item.fingerprint)) > 0
                || self.0.transfers.sending(None) >= MAX_SENDING
                || state
                    .paces
                    .get(&item.id)
                    .is_some_and(|pace| pace.next > Instant::now())
                || !state
                    .features
                    .get(&item.fingerprint)
                    .is_some_and(|known| known.supports(Feature::Deliveries))
            {
                continue;
            }
            let Ok((_, peer, path)) = Self::transfer_target(&state, &item.fingerprint) else {
                continue;
            };
            let Some(permit) = live.claim() else { break };
            busy.insert(item.fingerprint.clone());
            if item.closing {
                // A resposta apaga o aviso. Sem ela, tenta de novo mais tarde.
                Self::slow_down(&mut state, &item.id, false);
            } else if self
                .0
                .transfers
                .open(&item.fingerprint, item.view("connecting"))
                .is_err()
            {
                continue;
            }
            let (agent, active, id) = (self.clone(), live.clone(), item.id.clone());
            let closing = item.closing;
            let started = thread::Builder::new()
                .name("sync-connect-deliver".into())
                .spawn(move || {
                    let _permit = permit;
                    if item.closing {
                        let _ = agent.report_cancelled(&active, &peer, path, &item);
                    } else {
                        let result = agent.deliver(&active, &peer, path, &item);
                        agent.settle_sent(&item.id, result);
                    }
                });
            if started.is_err() && !closing {
                self.0.transfers.close(&id);
                Self::slow_down(&mut state, &id, false);
            }
        }
        drop(state);
        if !leftovers.is_empty() {
            discard(leftovers);
            self.changed();
        }
    }

    fn slow_down(state: &mut State, id: &str, progressed: bool) {
        let failures = if progressed {
            1
        } else {
            state
                .paces
                .get(id)
                .map_or(1, |pace| pace.failures.saturating_add(1))
        };
        let wait = (2u64 << failures.min(5)).min(MAX_WAIT);
        state.paces.insert(
            id.to_owned(),
            Pace {
                next: Instant::now() + Duration::from_secs(wait),
                failures,
            },
        );
    }

    fn report_cancelled(
        &self,
        live: &Arc<Live>,
        peer: &Peer,
        path: Candidate,
        item: &Delivery,
    ) -> io::Result<()> {
        let mut channel = self.dial_allowed(live, peer, path)?;
        let _watch = live.watch(&channel)?;
        let id = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation: Operation::DeliveryEnded {
                    offer: item.offer.clone(),
                },
            },
        ))?;
        let reply: Frame<Reply> = channel.receive(None)?;
        if reply.matches(&id) && matches!(reply.body, Reply::Delivery { .. }) {
            let mut state = self.state()?;
            deliveries::drop_notice(&state.db, &item.id).map_err(io::Error::other)?;
            state.paces.remove(&item.id);
        }
        Ok(())
    }

    fn dial_allowed(&self, live: &Arc<Live>, peer: &Peer, path: Candidate) -> io::Result<Channel> {
        let channel = Self::dial(live, peer, path)?;
        let state = self.state()?;
        if Self::current(&state, live) && Self::outbound_allowed(&state, peer, channel.scope)? {
            Ok(channel)
        } else {
            Err(denied())
        }
    }

    /// A permissão que autorizou um pedido do Memory continua a mesma?
    fn still_shared(&self, item: &Delivery) -> io::Result<bool> {
        let Some(shared) = &item.shared else {
            return Ok(true);
        };
        let state = self.state()?;
        let (_, epoch) =
            shared::read_grant(&state.db, &item.fingerprint).map_err(io::Error::other)?;
        Ok(epoch == shared.epoch)
    }

    fn open_source(&self, item: &Delivery, entry: &delivery::Item, size: u64) -> io::Result<File> {
        let Some(shared) = &item.shared else {
            return delivery::open_item(&entry.source, size, entry.modified);
        };
        let (grant, epoch) =
            shared::read_grant(&self.state()?.db, &item.fingerprint).map_err(io::Error::other)?;
        if epoch != shared.epoch {
            return Err(denied());
        }
        let memory = self.0.memory.as_ref().ok_or_else(error)?;
        memory
            .requested_shared_file(&grant, &shared.entity, shared.revision, |path| {
                delivery::open_item(path, size, entry.modified).map(|file| (file, ()))
            })
            .map(|(file, ())| file)
            .map_err(|_| denied())
    }

    fn deliver(
        &self,
        live: &Arc<Live>,
        peer: &Peer,
        path: Candidate,
        item: &Delivery,
    ) -> Result<u32, Stop> {
        if !self.still_shared(item)? {
            return Err(Stop::Ended("cancelled"));
        }
        let mut channel = self.dial_allowed(live, peer, path)?;
        let _watch = live.watch(&channel)?;
        let cancelled = self.0.transfers.attach(&item.id, &channel)?;
        channel.cancel_with(cancelled.clone());
        channel.patience = delivery::PATIENCE;
        let id = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation: Operation::Deliver {
                    offer: item.offer.clone(),
                    title: item.title.clone(),
                    items: item.items,
                    size: item.size,
                },
            },
        ))?;
        self.0.transfers.update(&item.id, |view| {
            view.state = if item.accepted {
                "checking"
            } else {
                "waitingForAcceptance"
            }
            .into();
            if !item.accepted {
                view.at_utc_ms = now_ms();
            }
        });
        self.changed();
        let wait = transfer::WAIT + Duration::from_secs(5);
        let (next, blocks) = match Self::answered(&mut channel, &id, wait)? {
            Answer::Ready { next, blocks }
                if next <= item.items && delivery::valid_blocks(&blocks) =>
            {
                (next, blocks)
            }
            Answer::Complete { skipped } => return Ok(skipped),
            Answer::Busy => return Err(Stop::Lost),
            other => return Err(other.ended().map_or(Stop::Lost, Stop::Ended)),
        };
        let mut done = {
            let state = self.state()?;
            deliveries::accepted(&state.db, &item.id, now_ms()).map_err(io::Error::other)?;
            deliveries::size_before(&state.db, &item.id, next).map_err(io::Error::other)?
        };
        self.0.transfers.update(&item.id, |view| {
            view.items_done = next;
            view.bytes = done;
        });
        self.0.transfers.accept_progress(&item.id);
        self.changed();
        let mut position = next;
        let mut blocks = Some(blocks);
        while position < item.items {
            let entries = {
                let state = self.state()?;
                deliveries::items(&state.db, &item.id, position).map_err(io::Error::other)?
            };
            if entries.is_empty() {
                // A entrega foi retirada enquanto enviava.
                return Err(Stop::Ended("cancelled"));
            }
            for entry in entries {
                let blocks = blocks.take().unwrap_or_default();
                match entry.size {
                    None => delivery::part(
                        &mut channel,
                        &id,
                        Part::Folder {
                            path: entry.path.clone(),
                        },
                    )?,
                    Some(size) => match self.open_source(item, &entry, size) {
                        Ok(mut file) => {
                            delivery::send_file(
                                &mut channel,
                                &id,
                                (&entry.path, size, entry.modified),
                                &mut file,
                                &blocks,
                                &cancelled,
                                |bytes| {
                                    if self.0.transfers.progress(&item.id, done + bytes) {
                                        self.changed();
                                    }
                                },
                            )?;
                            done += size;
                        }
                        Err(_) => {
                            delivery::part(&mut channel, &id, Part::Skipped)?;
                            done += size;
                        }
                    },
                }
                position += 1;
                self.0
                    .transfers
                    .update(&item.id, |view| view.items_done = position);
            }
        }
        delivery::part(&mut channel, &id, Part::End)?;
        match Self::answered(&mut channel, &id, Duration::from_secs(120))? {
            Answer::Complete { skipped } => Ok(skipped),
            other => Err(other.ended().map_or(Stop::Lost, Stop::Ended)),
        }
    }

    /// Próxima resposta útil. Os sinais de "conferindo" só renovam o prazo.
    fn answered(channel: &mut Channel, id: &str, first: Duration) -> Result<Answer, Stop> {
        let mut wait = first;
        loop {
            let reply: Frame<Reply> = channel.receive(Some(wait))?;
            match reply {
                reply if !reply.matches(id) => return Err(delivery::invalid().into()),
                Frame {
                    body:
                        Reply::Delivery {
                            answer: Answer::Checking,
                        },
                    ..
                } => wait = delivery::PATIENCE,
                Frame {
                    body: Reply::Delivery { answer },
                    ..
                } => return Ok(answer),
                _ => return Err(delivery::invalid().into()),
            }
        }
    }

    fn settle_sent(&self, id: &str, result: Result<u32, Stop>) {
        let finished = (|| {
            let mut state = self.state().ok()?;
            let (view, by_user) = self.0.transfers.close(id)?;
            let mut item = deliveries::find(&state.db, id).ok()??;
            let status = match result {
                Ok(skipped) => {
                    let ignored = item.skipped;
                    item.skipped = ignored.saturating_add(skipped).min(item.items + ignored);
                    item.next = item.items;
                    match delivery::completed(item.items, skipped) {
                        "complete" if ignored > 0 => "partial",
                        other => other,
                    }
                }
                Err(_) if by_user => "cancelled",
                Err(Stop::Ended(status)) => status,
                Err(Stop::Lost) => {
                    let progressed = view.bytes > item.bytes;
                    if progressed {
                        // Só o que avançou renova o prazo da entrega.
                        item.bytes = view.bytes;
                        item.next = view.items_done;
                        let _ = deliveries::save(&state.db, &item, now_ms());
                    }
                    Self::slow_down(&mut state, id, progressed);
                    return None;
                }
            };
            let notify = by_user && item.accepted;
            state.paces.remove(id);
            deliveries::finish(&mut state.db, &item, status, notify, now_ms())
                .ok()?
                .then_some(status)
        })();
        self.changed();
        if let Some(status) = finished {
            self.0.events.publish(Event::Transfer {
                incoming: false,
                result: transfer::outcome(status),
            });
        }
    }

    pub(super) fn receive_delivery(
        &self,
        live: &Arc<Live>,
        channel: &mut Channel,
        id: String,
        remote: &Hello,
        offer: Delivery,
    ) -> io::Result<()> {
        if !channel.features
            || !delivery::valid_offer(&offer.offer, &offer.title, offer.items, offer.size)
        {
            return Err(denied());
        }
        channel.patience = delivery::PATIENCE;
        let known = self.known_delivery(live, channel, remote, &offer.offer)?;
        let mut item = match known {
            Known::Finished(answer) => return delivery::answer(channel, &id, answer),
            Known::Waiting(item) => {
                // Os números combinados no aceite não podem mudar numa retomada.
                if (item.items, item.size, &item.title) != (offer.items, offer.size, &offer.title) {
                    return Err(denied());
                }
                if self.0.transfers.contains(&item.id) {
                    // A conexão anterior caiu e este lado ainda não percebeu.
                    self.0.transfers.disconnect(&item.id);
                    let limit = Instant::now() + Duration::from_secs(3);
                    while self.0.transfers.contains(&item.id) && Instant::now() < limit {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
                let Known::Waiting(item) =
                    self.known_delivery(live, channel, remote, &offer.offer)?
                else {
                    return delivery::answer(channel, &id, Answer::Busy);
                };
                *item
            }
            Known::New => offer,
        };
        let state = if item.accepted {
            "checking"
        } else {
            "awaitingDestination"
        };
        if self
            .0
            .transfers
            .open(&item.fingerprint, item.view(state))
            .is_err()
        {
            return delivery::answer(channel, &id, Answer::Busy);
        }
        let result = self.land(live, channel, &id, remote, &mut item);
        let status = self.settle_received(&item, result);
        if let Some(status) = status {
            let _ = delivery::answer(channel, &id, Answer::from_result(status, item.skipped));
        }
        Ok(())
    }

    fn known_delivery(
        &self,
        live: &Live,
        channel: &Channel,
        remote: &Hello,
        offer: &str,
    ) -> io::Result<Known> {
        let state = self.state()?;
        self.trusted(&state, live, channel, remote)?;
        if let Some(item) = deliveries::received(&state.db, &channel.fingerprint, offer, now_ms())
            .map_err(io::Error::other)?
        {
            return Ok(Known::Waiting(Box::new(item)));
        }
        Ok(deliveries::past(&state.db, &channel.fingerprint, offer)
            .map_err(io::Error::other)?
            .map_or(Known::New, |(result, skipped)| {
                Known::Finished(Answer::from_result(&result, skipped))
            }))
    }

    fn land(
        &self,
        live: &Arc<Live>,
        channel: &mut Channel,
        id: &str,
        remote: &Hello,
        item: &mut Delivery,
    ) -> Result<(), Stop> {
        let cancelled = self.0.transfers.attach(&item.id, channel)?;
        channel.cancel_with(cancelled.clone());
        if !item.accepted {
            self.ask_destination(live, channel, remote, item)?;
        }
        let directory = item.directory.clone().ok_or_else(delivery::invalid)?;
        let partial = item.partial.clone().ok_or_else(delivery::invalid)?;
        let remaining = item.size.saturating_sub(item.bytes);
        let landing = Landing::open(&directory).map_err(|error| delivery::disk(&error))?;
        let mut file = landing
            .partial(&partial)
            .map_err(|error| delivery::disk(&error))?;
        let kept = match &item.part {
            Some((_, size)) => Kept::read(channel, &mut file, *size, |channel| {
                delivery::answer(channel, id, delivery::Answer::Checking)
            })?,
            None => Kept::nothing(),
        };
        let present = file.metadata()?.len();
        transfer::destination(&directory, remaining.saturating_sub(present))
            .map_err(|error| delivery::disk(&error))?;
        delivery::answer(
            channel,
            id,
            Answer::Ready {
                next: item.next,
                blocks: kept.blocks.clone(),
            },
        )?;
        self.0.transfers.accept_progress(&item.id);
        self.changed();
        let mut kept = Some(kept);
        loop {
            let frame: Frame<Part> = channel.receive(None)?;
            if !frame.matches(id) {
                return Err(delivery::invalid().into());
            }
            match frame.body {
                Part::Checking => continue,
                Part::End if item.next == item.items => return Ok(()),
                Part::End => return Err(delivery::invalid().into()),
                _ if item.next >= item.items => return Err(delivery::invalid().into()),
                Part::Skipped => item.skipped += 1,
                Part::Folder { path } => {
                    if !delivery::valid_path(&path) {
                        return Err(Stop::Ended("invalidFile"));
                    }
                    let (folders, name) = self.place(&landing, item, &path, true)?;
                    let folders = folders
                        .iter()
                        .map(String::as_str)
                        .chain(name.as_deref())
                        .collect::<Vec<_>>();
                    landing
                        .folder(&folders)
                        .map_err(|error| delivery::disk(&error))?;
                }
                Part::File { path, size, offset } => {
                    if !delivery::valid_path(&path)
                        || size > item.size.saturating_sub(item.bytes)
                        || offset > 0
                            && item
                                .part
                                .as_ref()
                                .map(|(path, size)| (path.as_str(), *size))
                                != Some((path.as_str(), size))
                    {
                        return Err(Stop::Ended("invalidFile"));
                    }
                    let kept = kept.take().unwrap_or_else(Kept::nothing);
                    if size >= delivery::block_size(size) {
                        // Só um arquivo com pelo menos um bloco tem o que retomar.
                        item.part = Some((path.clone(), size));
                        self.keep(item)?;
                    }
                    let before = item.bytes;
                    let whole = delivery::receive_file(
                        channel,
                        &mut file,
                        (size, offset),
                        &kept,
                        &cancelled,
                        |bytes| {
                            if self.0.transfers.progress(&item.id, before + bytes) {
                                self.changed();
                            }
                        },
                    )?;
                    if whole {
                        let (folders, name) = self.place(&landing, item, &path, false)?;
                        let folders = folders.iter().map(String::as_str).collect::<Vec<_>>();
                        let name = name.ok_or_else(delivery::invalid)?;
                        {
                            let state = self.state()?;
                            self.trusted(&state, live, channel, remote)?;
                        }
                        if cancelled.load(Ordering::Acquire) {
                            return Err(Stop::Lost);
                        }
                        let saved = landing
                            .publish(&partial, &file, &folders, &name)
                            .map_err(|error| delivery::disk(&error))?;
                        if folders.is_empty() && item.saved_path.is_none() {
                            item.saved_path = saved.to_str().map(str::to_owned);
                        }
                        file = landing
                            .partial(&partial)
                            .map_err(|error| delivery::disk(&error))?;
                    } else {
                        item.skipped += 1;
                    }
                    item.bytes += size;
                    item.part = None;
                }
            }
            item.next += 1;
            kept = None;
            self.keep(item)?;
            let (next, skipped) = (item.next, item.skipped);
            self.0.transfers.update(&item.id, |view| {
                view.items_done = next;
                view.skipped = skipped;
            });
        }
    }

    fn keep(&self, item: &Delivery) -> Result<(), Stop> {
        let state = self.state()?;
        if deliveries::save(&state.db, item, now_ms()).map_err(io::Error::other)? {
            Ok(())
        } else {
            // Revogada ou cancelada enquanto recebia.
            Err(Stop::Ended("cancelled"))
        }
    }

    /// Onde um caminho da origem fica aqui. A pasta de primeiro nível é sempre nova.
    fn place(
        &self,
        landing: &Landing,
        item: &mut Delivery,
        path: &str,
        folder: bool,
    ) -> Result<(Vec<String>, Option<String>), Stop> {
        let mut parts = path.split('/').map(str::to_owned).collect::<Vec<_>>();
        if parts.len() == 1 && !folder {
            return Ok((Vec::new(), parts.pop()));
        }
        let local = match item.roots.get(&parts[0]) {
            Some(local) => local.clone(),
            None => {
                let local = landing
                    .new_folder(&parts[0])
                    .map_err(|error| delivery::disk(&error))?;
                item.roots.insert(parts[0].clone(), local.clone());
                if item.saved_path.is_none() {
                    item.saved_path = item
                        .directory
                        .as_deref()
                        .map(|directory| directory.join(&local))
                        .and_then(|path| path.to_str().map(str::to_owned));
                }
                self.keep(item)?;
                local
            }
        };
        parts[0] = local;
        let name = parts.pop();
        Ok((parts, name))
    }

    fn ask_destination(
        &self,
        live: &Arc<Live>,
        channel: &mut Channel,
        remote: &Hello,
        item: &mut Delivery,
    ) -> Result<(), Stop> {
        let answer = self.0.transfers.receiver(&item.id)?;
        self.changed();
        self.0
            .events
            .publish(Event::Request(RequestKind::IncomingFile));
        let chosen = Self::await_destination(channel, &answer).map_err(|problem| match problem
            .kind()
        {
            io::ErrorKind::PermissionDenied => Stop::Ended("declined"),
            io::ErrorKind::TimedOut if problem.raw_os_error().is_none() => Stop::Ended("expired"),
            _ => Stop::Lost,
        })?;
        let directory =
            transfer::destination(&chosen, item.size).map_err(|error| delivery::disk(&error))?;
        item.partial = Some(delivery::partial_name(&item.id));
        item.directory = Some(directory);
        item.accepted = true;
        let state = self.state()?;
        self.trusted(&state, live, channel, remote)?;
        deliveries::accept(&state.db, item, now_ms()).map_err(io::Error::other)?;
        Ok(())
    }

    fn settle_received(&self, item: &Delivery, result: Result<(), Stop>) -> Option<&'static str> {
        let (finished, leftover) = (|| {
            let mut state = self.state().ok()?;
            let (view, by_user) = self.0.transfers.close(&item.id)?;
            let status = match result {
                Ok(()) => delivery::completed(item.items, item.skipped),
                Err(_) if by_user => "cancelled",
                Err(Stop::Ended(status)) => status,
                Err(Stop::Lost) if item.accepted => {
                    // Revogado no meio: a linha saiu e o parcial não tem mais dono.
                    let kept = if view.bytes > item.bytes {
                        deliveries::save(&state.db, item, now_ms()).ok()?
                    } else {
                        deliveries::find(&state.db, &item.id).ok()?.is_some()
                    };
                    return Some((None, if kept { None } else { item.leftover() }));
                }
                Err(Stop::Lost) => "interrupted",
            };
            let now = now_ms();
            let recorded = if item.accepted {
                deliveries::finish(&mut state.db, item, status, false, now).unwrap_or(false)
            } else {
                transfer::record(
                    &state.db,
                    &transfer::Finished {
                        id: &item.id,
                        fingerprint: &item.fingerprint,
                        view: &view,
                        result: status,
                        saved_path: None,
                        // Sem resposta de uma pessoa, a mesma oferta pode ser refeita.
                        offer: (status != "interrupted").then_some(item.offer.as_str()),
                        sources: None,
                    },
                    now,
                )
                .is_ok()
            };
            Some((recorded.then_some(status), item.leftover()))
        })()
        .unwrap_or((None, None));
        discard(leftover.into_iter().collect());
        self.changed();
        if let Some(status) = finished {
            self.0.events.publish(Event::Transfer {
                incoming: true,
                result: transfer::outcome(status),
            });
        }
        finished
    }

    /// Quem enviava desistiu: apaga o parcial e registra, sem mexer no que já foi salvo.
    pub(super) fn delivery_ended(
        &self,
        live: &Live,
        channel: &Channel,
        remote: &Hello,
        offer: &str,
    ) -> io::Result<()> {
        if !protocol::valid_id(offer) {
            return Err(denied());
        }
        let leftover = {
            let mut state = self.state()?;
            self.trusted(&state, live, channel, remote)?;
            let Some(item) = deliveries::received(&state.db, &channel.fingerprint, offer, now_ms())
                .map_err(io::Error::other)?
            else {
                return Ok(());
            };
            self.0.transfers.disconnect(&item.id);
            deliveries::finish(&mut state.db, &item, "cancelled", false, now_ms())
                .map_err(io::Error::other)?;
            item.leftover()
        };
        discard(leftover.into_iter().collect());
        self.changed();
        Ok(())
    }

    pub(in crate::connect) fn transfer_cancel(&self, id: &str) -> io::Result<()> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        if self.0.transfers.contains(id) {
            self.0.transfers.cancel(Some(id), None);
        } else {
            let mut state = self.state()?;
            if let Some(item) = deliveries::find(&state.db, id).map_err(io::Error::other)? {
                let notify = !item.incoming && item.accepted;
                deliveries::finish(&mut state.db, &item, "cancelled", notify, now_ms())
                    .map_err(io::Error::other)?;
                state.paces.remove(id);
                drop(state);
                discard(item.leftover().into_iter().collect());
            }
        }
        self.changed();
        Ok(())
    }

    /// Tenta agora uma entrega pausada, ou oferece de novo um envio que terminou sem sucesso.
    pub(in crate::connect) fn transfer_retry(&self, id: &str) -> io::Result<Queued> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let (fingerprint, paths) = {
            let mut state = self.state()?;
            if deliveries::find(&state.db, id)
                .map_err(io::Error::other)?
                .is_some_and(|item| !item.incoming && !item.closing)
            {
                state.paces.remove(id);
                return Ok(Queued {
                    items: 0,
                    ignored: 0,
                });
            }
            deliveries::sources(&state.db, id)
                .map_err(io::Error::other)?
                .ok_or_else(denied)?
        };
        self.send_paths(&fingerprint, paths)
    }
}

enum Known {
    New,
    Waiting(Box<Delivery>),
    Finished(Answer),
}

/// Oferta recebida, antes de qualquer aceite.
pub(super) fn offered(
    channel: &Channel,
    remote: &Hello,
    (offer, title): (String, String),
    (items, size): (u32, u64),
) -> Delivery {
    Delivery {
        id: Uuid::new_v4().to_string(),
        fingerprint: channel.fingerprint.clone(),
        offer,
        incoming: true,
        peer_name: remote.name.clone(),
        title,
        items,
        size,
        accepted: false,
        next: 0,
        bytes: 0,
        skipped: 0,
        closing: false,
        created_at: now_ms(),
        sources: None,
        shared: None,
        directory: None,
        partial: None,
        roots: Default::default(),
        part: None,
        saved_path: None,
    }
}
