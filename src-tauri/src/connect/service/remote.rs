//! Sessões de acesso remoto entre pares. O Connect cuida de identidade, rota, permissão e
//! registro. O módulo `remote` decide o que acontece na sessão.

use std::{borrow::BorrowMut, sync::Weak};

use super::*;
use crate::remote::{
    host::{Host, Journal},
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
    pub(crate) responding: bool,
    /// `None` enquanto o par não disse o que sabe fazer.
    pub(crate) supported: Option<bool>,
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
                Ok(RemotePeer {
                    permission: standing.permission,
                    unattended: standing.unattended,
                    unattended_until_utc_ms: standing
                        .unattended
                        .then(|| {
                            store::remote_until(&state.db, &peer.fingerprint)
                                .ok()
                                .flatten()
                        })
                        .flatten(),
                    responding: Self::transfer_target(&state, &peer.fingerprint).is_ok(),
                    supported: state
                        .features
                        .get(&peer.fingerprint)
                        .map(|known| known.supports(Feature::Remote)),
                    fingerprint: peer.fingerprint,
                })
            })
            .collect()
    }

    pub(crate) fn remote_sessions(&self) -> io::Result<Vec<store::RemoteRecord>> {
        store::remote_sessions(&self.state()?.db).map_err(io::Error::other)
    }

    /// Um clique com alguém controlando este computador pode não ser de quem está aqui.
    fn local_hands_only(&self) -> io::Result<()> {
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

    /// Permite entrar sem ninguém aceitar, por um prazo ou até ser retirado. `None` desliga.
    pub(crate) fn set_unattended(
        &self,
        fingerprint: &str,
        until: Option<Option<i64>>,
    ) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let now = now_ms();
        if until.is_some() {
            self.local_hands_only()?;
        }
        if let Some(Some(until)) = until {
            if until <= now || until > now + MAX_UNATTENDED {
                return Err(io::ErrorKind::InvalidInput.into());
            }
        }
        store::set_unattended(
            &self.state()?.db,
            fingerprint,
            until.map(|until| (now, until)),
        )
        .map_err(|_| denied())?;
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
}

impl Line for Connect {
    fn ask(
        &self,
        fingerprint: &str,
        ask: &Ask,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<(Answer, Box<dyn Link>)> {
        let mut wire = self.dial_remote(
            fingerprint,
            Operation::Remote { ask: ask.clone() },
            cancelled,
        )?;
        let reply: Frame<Reply> = wire.channel.receive(Some(ANSWER))?;
        match reply.body {
            Reply::Remote { answer } if reply.valid() && reply.id == wire.request => {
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
        Ok(Box::new(self.dial_remote(
            fingerprint,
            operation,
            cancelled,
        )?))
    }
}
