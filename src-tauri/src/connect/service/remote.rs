//! Sessões de acesso remoto entre pares. O Connect cuida de identidade, rota, permissão e
//! registro. O módulo `remote` decide o que acontece na sessão.

use std::{borrow::BorrowMut, sync::Weak};

use super::*;
use crate::remote::{
    host::{Host, Journal},
    password::{self, Secret},
    viewer::Line,
    wire::{Answer, Ask, End, Guest, Link, Permission, Standing},
};

/// Cabe com folga num quadro do canal. O primeiro byte diz se a mensagem continua.
const PIECE: usize = 128 * 1024;
/// Um pouco mais do que o prazo de quem responde.
const ANSWER: Duration = Duration::from_secs(70);
const MAX_UNATTENDED: i64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemotePeer {
    pub(crate) fingerprint: String,
    pub(crate) permission: Permission,
    pub(crate) unattended: bool,
    pub(crate) unattended_until_utc_ms: Option<i64>,
    /// Senhas erradas desde a última certa, para quem está aqui saber.
    pub(crate) password_failures: u32,
    pub(crate) password_paused_until_utc_ms: Option<i64>,
    pub(crate) responding: bool,
    /// `None` enquanto o par não disse o que sabe fazer.
    pub(crate) supported: Option<bool>,
    pub(crate) accepts_password: Option<bool>,
}

/// A sessão que está sendo vista daqui.
pub(super) struct Viewing {
    session: String,
    /// Começou com senha: a volta depois de uma queda procura primeiro o serviço do sistema.
    password: bool,
    /// Passa pelo SYNC de lá e termina no serviço do sistema.
    guard: bool,
}

struct Wire<C> {
    connect: Connect,
    live: Arc<Live>,
    channel: C,
    /// Quem está do outro lado e, em quem recebe, a mensagem que abriu a conversa.
    remote: Hello,
    request: String,
    _held: Option<(SocketGuard, WorkerGuard)>,
}

impl<C: BorrowMut<Channel> + Send> Link for Wire<C> {
    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        let mut pieces = data.chunks(PIECE).peekable();
        while let Some(piece) = pieces.next() {
            let mut frame = Vec::with_capacity(piece.len() + 1);
            frame.push(pieces.peek().is_some() as u8);
            frame.extend(piece);
            self.channel.borrow_mut().send_bytes(&frame)?;
        }
        Ok(())
    }

    fn receive(&mut self, wait: Duration, limit: usize) -> io::Result<Option<Vec<u8>>> {
        let channel = self.channel.borrow_mut();
        if !channel.message_ready(wait)? {
            return Ok(None);
        }
        let mut data = Vec::new();
        loop {
            let room = limit.saturating_sub(data.len());
            let frame = channel.receive_bytes(None, PIECE.min(room) + 1)?;
            data.extend_from_slice(&frame[1..]);
            match frame[0] {
                0 => return Ok(Some(data)),
                1 if frame.len() > 1 => {}
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
    }

    fn answer(&mut self, answer: Answer) -> io::Result<()> {
        let frame = Frame::new(self.request.clone(), Reply::Remote { answer });
        self.channel.borrow_mut().send(&frame)
    }

    fn waiting(&mut self) -> io::Result<()> {
        self.channel.borrow_mut().check_waiting_sender()
    }

    fn standing(&self) -> io::Result<Option<Standing>> {
        let state = self.connect.state()?;
        let channel = self.channel.borrow();
        if !Connect::current(&state, &self.live) {
            return Err(io::ErrorKind::NotConnected.into());
        }
        match self
            .connect
            .trusted(&state, &self.live, channel, &self.remote)
        {
            Ok(()) => store::remote_standing(&state.db, &channel.fingerprint, now_ms())
                .map_err(io::Error::other),
            Err(problem) if problem.kind() == io::ErrorKind::PermissionDenied => Ok(None),
            Err(problem) => Err(problem),
        }
    }

    fn password(&mut self, secret: &Secret) -> io::Result<Result<i64, Answer>> {
        let Some(since) = self.standing()?.and_then(|standing| standing.unattended) else {
            return Ok(Err(Answer::PasswordOff));
        };
        let peer = self.channel.borrow().fingerprint.clone();
        let (sealed, failures, pause) = {
            let state = self.connect.state()?;
            let entry = store::remote_entry(&state.db, &peer).map_err(io::Error::other)?;
            let now = now_ms();
            let left = password::waiting(entry.blocked_until, now);
            if left.is_some() {
                return Ok(Err(password::refusal(entry.failures, left)));
            }
            let Some(sealed) = entry.sealed else {
                return Ok(Err(Answer::PasswordOff));
            };
            // Conta antes de conferir: derrubar a conexão ou o SYNC não dá uma tentativa grátis.
            let failures = entry.failures.saturating_add(1);
            let pause = password::pause_after(failures, now);
            store::password_tried(&state.db, &peer, failures, pause).map_err(io::Error::other)?;
            (sealed, failures, pause)
        };
        // A conta é demorada de propósito e não segura o resto do Connect.
        if secret.opens(&sealed)? {
            let state = self.connect.state()?;
            return Ok(store::password_right(&state.db, &peer, since)
                .map_err(io::Error::other)?
                .then_some(since)
                .ok_or(Answer::PasswordOff));
        }
        let left = password::waiting(pause, now_ms());
        Ok(Err(password::refusal(failures, left)))
    }
}

struct Records(Weak<Inner>);
impl Journal for Records {
    fn started(
        &self,
        session: &str,
        guest: &Guest,
        used: Permission,
        unattended: bool,
    ) -> io::Result<()> {
        let connect = Connect(self.0.upgrade().ok_or_else(error)?);
        let state = connect.state()?;
        store::remote_started(&state.db, session, guest, used, unattended, now_ms())
            .map_err(io::Error::other)
    }

    fn ended(&self, session: &str, end: End) {
        if let Some(inner) = self.0.upgrade() {
            if let Ok(state) = Connect(inner).state() {
                let _ = store::remote_ended(&state.db, session, end, now_ms());
            }
        }
    }
}

impl Connect {
    pub(crate) fn remote_journal(&self) -> Box<dyn Journal> {
        Box::new(Records(Arc::downgrade(&self.0)))
    }

    pub(crate) fn serve_remote_with(&self, host: Host) {
        let _ = self.0.remote.set(host);
    }

    pub(crate) fn remote_peers(&self) -> io::Result<Vec<RemotePeer>> {
        let state = self.state()?;
        let now = now_ms();
        store::peers(&state.db)
            .map_err(io::Error::other)?
            .into_iter()
            .map(|peer| {
                let standing = store::remote_standing(&state.db, &peer.fingerprint, now)
                    .map_err(io::Error::other)?
                    .unwrap_or_default();
                let entry = standing
                    .unattended
                    .map(|_| store::remote_entry(&state.db, &peer.fingerprint))
                    .transpose()
                    .map_err(io::Error::other)?;
                let entry = entry.as_ref();
                let supports = |feature| {
                    state
                        .features
                        .get(&peer.fingerprint)
                        .map(|known| known.supports(feature))
                };
                Ok(RemotePeer {
                    permission: standing.permission,
                    unattended: standing.unattended.is_some(),
                    unattended_until_utc_ms: entry.and_then(|entry| entry.until),
                    password_failures: entry.map_or(0, |entry| entry.failures),
                    password_paused_until_utc_ms: entry
                        .and_then(|entry| password::waiting(entry.blocked_until, now))
                        .map(|left| now + left),
                    responding: Self::transfer_target(&state, &peer.fingerprint).is_ok(),
                    supported: supports(Feature::Remote),
                    accepts_password: supports(Feature::RemotePassword),
                    fingerprint: peer.fingerprint,
                })
            })
            .collect()
    }

    pub(crate) fn remote_sessions(&self) -> io::Result<Vec<store::RemoteRecord>> {
        store::remote_sessions(&self.state()?.db).map_err(io::Error::other)
    }

    /// Um clique com alguém controlando este computador pode não ser de quem está aqui.
    pub(super) fn local_hands_only(&self) -> io::Result<()> {
        if self.0.remote.get().is_some_and(Host::controlled) {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        Ok(())
    }

    pub(crate) fn allow_remote(&self, fingerprint: &str, permission: Permission) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let state = self.state()?;
        let before = store::remote_standing(&state.db, fingerprint, now_ms())
            .map_err(io::Error::other)?
            .ok_or_else(denied)?
            .permission;
        // Retirar vale sempre. Só dar mais exige alguém daqui.
        if (permission.view && !before.view)
            || (permission.control && !before.control)
            || (permission.audio && !before.audio)
        {
            self.local_hands_only()?;
        }
        store::set_remote(&state.db, fingerprint, permission).map_err(|_| denied())?;
        drop(state);
        self.changed();
        Ok(())
    }

    /// Permite entrar com esta senha, sem ninguém aceitar, por um prazo ou até ser retirado.
    /// `None` desliga. Trocar a senha encerra a sessão que entrou com a anterior.
    pub(crate) fn set_unattended(
        &self,
        fingerprint: &str,
        choice: Option<(Option<i64>, &Secret)>,
    ) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let now = now_ms();
        if choice.is_some() {
            self.local_hands_only()?;
        }
        if let Some((Some(until), _)) = choice {
            if until <= now || until > now + MAX_UNATTENDED {
                return Err(io::ErrorKind::InvalidInput.into());
            }
        }
        let sealed = choice.map(|(_, secret)| secret.seal()).transpose()?;
        let choice = choice
            .zip(sealed.as_deref())
            .map(|((until, _), sealed)| (now_ms(), until, sealed));
        // A conta da senha demora. Alguém pode ter entrado nesse meio-tempo.
        if choice.is_some() {
            self.local_hands_only()?;
        }
        store::set_unattended(&self.state()?.db, fingerprint, choice).map_err(|_| denied())?;
        self.changed();
        Ok(())
    }

    pub(super) fn receive_remote(
        &self,
        live: &Arc<Live>,
        channel: &mut Channel,
        request: String,
        from: &Hello,
        ask: Result<Ask, String>,
    ) -> io::Result<()> {
        if !channel.features {
            return Err(denied());
        }
        let name = {
            let state = self.state()?;
            self.trusted(&state, live, channel, from)?;
            store::find(&state.db, &channel.fingerprint)
                .map_err(io::Error::other)?
                .ok_or_else(denied)?
                .name
        };
        let guest = Guest {
            fingerprint: channel.fingerprint.clone(),
            name,
        };
        let mut wire = Wire {
            connect: self.clone(),
            live: live.clone(),
            channel,
            remote: from.clone(),
            request,
            _held: None,
        };
        let Some(host) = self.0.remote.get().cloned() else {
            return wire.answer(Answer::Unsupported);
        };
        match ask {
            Ok(ask) => host.control(guest, ask, &mut wire),
            Err(session) => host.watch(&guest, &session, &mut wire),
        }
    }

    fn dial_remote(
        &self,
        fingerprint: &str,
        operation: Operation,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Wire<Channel>> {
        let (live, peer, path) = {
            let state = self.state()?;
            let target = Self::transfer_target(&state, fingerprint)
                .map_err(|_| io::Error::from(io::ErrorKind::NotConnected))?;
            Self::require(&state, fingerprint, Feature::Remote)?;
            target
        };
        let permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, path)?;
        let watch = live.watch(&channel)?;
        channel.cancel_with(cancelled.clone());
        if !channel.features || !Self::outbound_allowed(&*self.state()?, &peer, channel.scope)? {
            return Err(denied());
        }
        let request = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            request.clone(),
            Request {
                from: live.hello.clone(),
                operation,
            },
        ))?;
        Ok(Wire {
            connect: self.clone(),
            remote: Hello {
                installation: peer.installation,
                ..live.hello.clone()
            },
            live,
            channel,
            request,
            _held: Some((watch, permit)),
        })
    }

    /// O mesmo pedido, direto ao serviço do sistema de lá, por dentro da conexão com o SYNC de lá.
    /// `None` quando ele não tem o serviço, ou quando quem respondeu já é o serviço.
    fn dial_guard(
        &self,
        fingerprint: &str,
        operation: Operation,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Option<Wire<Channel>>> {
        if Self::require(&*self.state()?, fingerprint, Feature::RemoteGuard).is_err() {
            return Ok(None);
        }
        let mut wire = self.dial_remote(fingerprint, Operation::RemoteGuard, cancelled)?;
        let reply: Frame<Reply> = wire.channel.receive(None)?;
        match reply.body {
            Reply::RemoteGuard { ready } if reply.valid() && reply.id == wire.request => {
                if !ready {
                    return Ok(None);
                }
            }
            Reply::Rejected | Reply::RouteUnavailable => return Err(denied()),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
        let scope = wire.channel.scope;
        let mut channel = wire
            .live
            .tls
            .dial_through(wire.channel.release(), fingerprint)?;
        channel.scope = scope;
        channel.cancel_with(cancelled.clone());
        let request = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            request.clone(),
            Request {
                from: wire.live.hello.clone(),
                operation,
            },
        ))?;
        Ok(Some(Wire {
            connect: wire.connect,
            live: wire.live,
            channel,
            remote: wire.remote,
            request,
            _held: wire._held,
        }))
    }

    fn viewing<T>(&self, session: &str, read: impl FnOnce(&Viewing) -> T) -> Option<T> {
        self.0
            .viewing
            .lock()
            .ok()?
            .as_ref()
            .filter(|viewing| viewing.session == session)
            .map(read)
    }
}

impl Line for Connect {
    fn ask(
        &self,
        fingerprint: &str,
        ask: &Ask,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<(Answer, Box<dyn Link>)> {
        if ask.password.is_some() {
            Connect::require(&*self.state()?, fingerprint, Feature::RemotePassword)?;
        }
        let password = ask.password.is_some()
            || ask.resume.as_deref().is_some_and(|session| {
                self.viewing(session, |viewing| viewing.password) == Some(true)
            });
        let operation = || Operation::Remote { ask: ask.clone() };
        let through = match password {
            true => self.dial_guard(fingerprint, operation(), cancelled)?,
            false => None,
        };
        let guard = through.is_some();
        let mut wire = match through {
            Some(wire) => wire,
            None => self.dial_remote(fingerprint, operation(), cancelled)?,
        };
        let reply: Frame<Reply> = wire.channel.receive(Some(ANSWER))?;
        match reply.body {
            Reply::Remote { answer } if reply.valid() && reply.id == wire.request => {
                if let (Answer::Started { session, .. }, Ok(mut viewing)) =
                    (&answer, self.0.viewing.lock())
                {
                    *viewing = Some(Viewing {
                        session: session.clone(),
                        password,
                        guard,
                    });
                }
                // Encerrar daqui ainda precisa avisar o outro lado por esta conexão.
                wire.channel.cancel_with(Arc::default());
                Ok((answer, Box::new(wire)))
            }
            Reply::Rejected | Reply::RouteUnavailable => Err(denied()),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    fn attach(
        &self,
        fingerprint: &str,
        session: &str,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Box<dyn Link>> {
        let operation = Operation::RemoteStream {
            session: session.to_owned(),
        };
        if self.viewing(session, |viewing| viewing.guard) == Some(true) {
            let wire = self.dial_guard(fingerprint, operation, cancelled)?;
            return Ok(Box::new(wire.ok_or(io::ErrorKind::NotConnected)?));
        }
        Ok(Box::new(self.dial_remote(
            fingerprint,
            operation,
            cancelled,
        )?))
    }
}
