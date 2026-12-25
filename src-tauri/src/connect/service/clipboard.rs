//! Área de transferência entre pares. O Connect cuida de identidade, permissão, prazo e
//! integridade. O módulo `clipboard` decide o que pode sair e entrar.

use super::*;
use crate::clipboard::{
    content,
    offer::{Answer, Inbox, Offer, Permission, MAX_VALID_MS},
};

const CHUNK: usize = 64 * 1024;
/// O destino confere e escreve a imagem antes de responder.
const APPLY_WAIT: Duration = Duration::from_secs(15);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClipboardPeer {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
    #[serde(flatten)]
    pub(crate) permission: Permission,
    pub(crate) responding: bool,
    /// `None` enquanto o par não disse o que sabe fazer.
    pub(crate) supported: Option<bool>,
}

/// Um item por vez de cada par.
struct Arriving<'a>(&'a Connect, String);
impl Drop for Arriving<'_> {
    fn drop(&mut self) {
        if let Ok(mut arriving) = self.0 .0.clipboard_arriving.lock() {
            arriving.remove(&self.1);
        }
    }
}

fn valid(offer: &Offer) -> bool {
    protocol::valid_id(&offer.item)
        && protocol::valid_fingerprint(&offer.digest)
        && offer.size > 0
        && (1..=MAX_VALID_MS).contains(&offer.valid_ms)
}

impl Connect {
    pub(crate) fn receive_clipboard_with(&self, inbox: Arc<dyn Inbox>) {
        let _ = self.0.clipboard.set(inbox);
    }

    pub(crate) fn clipboard_peers(&self) -> io::Result<Vec<ClipboardPeer>> {
        let state = self.state()?;
        store::peers(&state.db)
            .map_err(io::Error::other)?
            .into_iter()
            .map(|peer| {
                let permission = store::clipboard(&state.db, &peer.fingerprint)
                    .map_err(io::Error::other)?
                    .unwrap_or_default();
                Ok(ClipboardPeer {
                    permission,
                    responding: Self::transfer_target(&state, &peer.fingerprint).is_ok(),
                    supported: state
                        .features
                        .get(&peer.fingerprint)
                        .map(|known| known.supports(Feature::Clipboard)),
                    fingerprint: peer.fingerprint,
                    name: peer.name,
                })
            })
            .collect()
    }

    pub(crate) fn allow_clipboard(
        &self,
        fingerprint: &str,
        permission: Permission,
    ) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        store::set_clipboard(&self.state()?.db, fingerprint, permission).map_err(|_| denied())?;
        self.changed();
        Ok(())
    }

    fn may_send_clipboard(state: &State, fingerprint: &str) -> io::Result<bool> {
        Ok(store::clipboard(&state.db, fingerprint)
            .map_err(io::Error::other)?
            .is_some_and(|permission| permission.send))
    }

    /// Oferece um item a um par e diz o que ele respondeu. Só `Answer::Applied` confirma que o
    /// conteúdo chegou à área de transferência de lá.
    pub(crate) fn send_clipboard(
        &self,
        fingerprint: &str,
        offer: &Offer,
        bytes: &[u8],
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Answer> {
        if !valid(offer) || bytes.len() != offer.size as usize {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (live, peer, path) = {
            let state = self.state()?;
            if !Self::may_send_clipboard(&state, fingerprint)? {
                return Err(denied());
            }
            // Sem resposta do par, dizer "atualize o SYNC" seria um palpite.
            let target = Self::transfer_target(&state, fingerprint)
                .map_err(|_| io::Error::from(io::ErrorKind::NotConnected))?;
            Self::require(&state, fingerprint, Feature::Clipboard)?;
            target
        };
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, path)?;
        let _watch = live.watch(&channel)?;
        channel.cancel_with(cancelled.clone());
        let allowed = |channel: &Channel| -> io::Result<()> {
            let state = self.state()?;
            if Self::current(&state, &live)
                && Self::outbound_allowed(&state, &peer, channel.scope)?
                && Self::may_send_clipboard(&state, fingerprint)?
            {
                Ok(())
            } else {
                Err(denied())
            }
        };
        if !channel.features {
            return Err(io::ErrorKind::Unsupported.into());
        }
        allowed(&channel)?;
        let id = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation: Operation::Clipboard {
                    offer: offer.clone(),
                },
            },
        ))?;
        let answer = |channel: &mut Channel, wait: Option<Duration>| {
            let reply: Frame<Reply> = channel.receive(wait)?;
            match reply.body {
                Reply::Clipboard { answer } if reply.valid() && reply.id == id => Ok(answer),
                _ => Err(io::Error::from(io::ErrorKind::InvalidData)),
            }
        };
        match answer(&mut channel, None)? {
            Answer::Ready => {}
            // Sem os bytes, o destino não tem como ter escrito.
            Answer::Applied => return Err(io::ErrorKind::InvalidData.into()),
            refused => return Ok(refused),
        }
        for chunk in bytes.chunks(CHUNK) {
            allowed(&channel)?;
            channel.send_bytes(chunk)?;
        }
        match answer(&mut channel, Some(APPLY_WAIT))? {
            Answer::Ready => Err(io::ErrorKind::InvalidData.into()),
            answer => Ok(answer),
        }
    }

    pub(super) fn receive_clipboard(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        from: &Hello,
        offer: &Offer,
    ) -> io::Result<()> {
        let started = Instant::now();
        if !channel.features || !valid(offer) {
            return Err(denied());
        }
        let fingerprint = channel.fingerprint.clone();
        let accepts = |channel: &Channel| -> io::Result<bool> {
            let state = self.state()?;
            self.trusted(&state, live, channel, from)?;
            Ok(store::clipboard(&state.db, &channel.fingerprint)
                .map_err(io::Error::other)?
                .is_some_and(|permission| permission.receive))
        };
        let inbox = self.0.clipboard.get().cloned();
        let _arriving;
        let answer = match inbox.as_ref() {
            _ if !accepts(channel)? => Answer::NotAllowed,
            None => Answer::Paused,
            _ if offer.size as usize > offer.content.limit() => Answer::TooLarge,
            Some(inbox) => {
                if lock(&self.0.clipboard_arriving)?.insert(fingerprint.clone()) {
                    _arriving = Arriving(self, fingerprint.clone());
                    inbox.offered(&fingerprint, offer)
                } else {
                    Answer::Busy
                }
            }
        };
        let reply = |channel: &mut Channel, answer| {
            channel.send(&Frame::new(id.clone(), Reply::Clipboard { answer }))
        };
        reply(channel, answer)?;
        let Some(inbox) = inbox.filter(|_| answer == Answer::Ready) else {
            return Ok(());
        };
        let deadline = started + Duration::from_millis(offer.valid_ms.into());
        let size = offer.size as usize;
        let mut bytes = Vec::new();
        while bytes.len() < size {
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let chunk = channel.receive_bytes(None, CHUNK.min(size - bytes.len()))?;
            bytes.extend_from_slice(&chunk);
        }
        let answer = if content::digest(offer.content, &bytes) != offer.digest {
            Answer::Refused
        } else {
            let allowed = || accepts(channel).unwrap_or(false);
            if !allowed() {
                Answer::NotAllowed
            } else if Instant::now() >= deadline {
                Answer::Expired
            } else {
                inbox.arrived(&fingerprint, offer, bytes, &allowed)
            }
        };
        reply(channel, answer)
    }
}
