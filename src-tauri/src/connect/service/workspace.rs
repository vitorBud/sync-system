//! Conversa sobre workspaces. Uma conexão leva várias perguntas, e a permissão é conferida em
//! cada uma. Quem responde só lê: não existe mensagem que grave, abra ou execute algo aqui.

use super::*;
use crate::{
    connect::delivery::{self, Kept, Part, Stop},
    workspace::{
        self,
        wire::{Answer, Ask},
        Line, Workspace,
    },
};

/// Quanto quem responde espera pela próxima pergunta. Quem pergunta pode estar gravando.
const IDLE: Duration = Duration::from_secs(120);

impl Connect {
    pub(crate) fn serve_workspace_with(&self, host: Workspace) {
        let _ = self.0.workspace.set(host);
    }

    pub(crate) fn workspace_peers(&self) -> io::Result<Vec<workspace::Peer>> {
        let state = self.state()?;
        store::peers(&state.db)
            .map_err(io::Error::other)?
            .into_iter()
            .map(|peer| {
                Ok(workspace::Peer {
                    allowed: store::workspace(&state.db, &peer.fingerprint)
                        .map_err(io::Error::other)?,
                    responding: Self::transfer_target(&state, &peer.fingerprint).is_ok(),
                    supported: state
                        .features
                        .get(&peer.fingerprint)
                        .map(|known| known.supports(Feature::Workspace)),
                    fingerprint: peer.fingerprint,
                    name: peer.name,
                })
            })
            .collect()
    }

    pub(crate) fn allow_workspace(&self, fingerprint: &str, allowed: bool) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        store::set_workspace(&self.state()?.db, fingerprint, allowed).map_err(|_| denied())?;
        self.changed();
        Ok(())
    }

    /// Abre uma conversa com um par.
    pub(crate) fn workspace_line(&self, fingerprint: &str) -> io::Result<Box<dyn Line>> {
        let (live, peer, path) = {
            let state = self.state()?;
            let target = Self::transfer_target(&state, fingerprint)
                .map_err(|_| io::Error::from(io::ErrorKind::NotConnected))?;
            Self::require(&state, fingerprint, Feature::Workspace)?;
            target
        };
        let permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, path)?;
        let watch = live.watch(&channel)?;
        if !channel.features {
            return Err(io::ErrorKind::Unsupported.into());
        }
        {
            let state = self.state()?;
            if !Self::current(&state, &live)
                || !Self::outbound_allowed(&state, &peer, channel.scope)?
            {
                return Err(denied());
            }
        }
        let id = Uuid::new_v4().to_string();
        channel.send(&Frame::new(
            id.clone(),
            Request {
                from: live.hello.clone(),
                operation: Operation::Workspace,
            },
        ))?;
        let reply: Frame<Reply> = channel.receive(None)?;
        if !reply.matches(&id) || !matches!(reply.body, Reply::Workspace) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Box::new(Conversation {
            channel,
            id,
            _watch: watch,
            _permit: permit,
        }))
    }

    pub(super) fn answer_workspace(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        from: &Hello,
    ) -> io::Result<()> {
        if !channel.features {
            return Err(denied());
        }
        let host = self.0.workspace.get().ok_or_else(error)?;
        let allowed = |channel: &Channel| -> io::Result<bool> {
            let state = self.state()?;
            self.trusted(&state, live, channel, from)?;
            store::workspace(&state.db, &channel.fingerprint).map_err(io::Error::other)
        };
        allowed(channel)?;
        channel.send(&Frame::new(id.clone(), Reply::Workspace))?;
        loop {
            let ask: Frame<Ask> = channel.receive(Some(IDLE))?;
            if !ask.matches(&id) {
                return Err(denied());
            }
            let permitted = allowed(channel)?;
            let peer = channel.fingerprint.clone();
            if let Ask::File {
                space,
                key,
                hash,
                blocks,
            } = &ask.body
            {
                if !delivery::valid_blocks(blocks) {
                    return Err(denied());
                }
                let source = if permitted {
                    host.source(&peer, (space, key, hash))
                        .map_err(|_| error())?
                } else {
                    None
                };
                match source {
                    Some(mut source) => {
                        delivery::send_file(
                            channel,
                            &id,
                            ("arquivo", source.size, source.modified),
                            &mut source.file,
                            blocks,
                            &live.stop,
                            |_| {},
                        )?;
                    }
                    None => delivery::part(channel, &id, Part::Skipped)?,
                }
                continue;
            }
            let answer = if permitted {
                // Uma falha daqui encerra a conversa, para não parecer uma recusa.
                host.answer(&peer, &ask.body).ok_or_else(error)?
            } else {
                Answer::Denied
            };
            channel.send(&Frame::new(id.clone(), answer))?;
        }
    }
}

struct Conversation {
    channel: Channel,
    id: String,
    _watch: SocketGuard,
    _permit: WorkerGuard,
}

impl Conversation {
    fn hear<T: serde::de::DeserializeOwned>(&mut self) -> io::Result<T> {
        let frame: Frame<T> = self.channel.receive(Some(delivery::PATIENCE))?;
        if frame.matches(&self.id) {
            Ok(frame.body)
        } else {
            Err(delivery::invalid())
        }
    }
}

impl Line for Conversation {
    fn ask(&mut self, ask: &Ask) -> io::Result<Answer> {
        self.channel.send(&Frame::new(self.id.clone(), ask))?;
        self.hear()
    }

    fn fetch(
        &mut self,
        mut ask: Ask,
        size: u64,
        partial: &mut File,
        stop: &AtomicBool,
    ) -> io::Result<bool> {
        let id = self.id.clone();
        // Reler o que já chegou pode demorar. As perguntas vazias mantêm a conversa aberta.
        let kept = Kept::read(&mut self.channel, partial, size, |channel| {
            channel.send(&Frame::new(id.clone(), Ask::Alive))?;
            let answer: Frame<Answer> = channel.receive(Some(delivery::PATIENCE))?;
            if answer.matches(&id) && matches!(answer.body, Answer::Alive) {
                Ok(())
            } else {
                Err(delivery::invalid())
            }
        })?;
        if let Ask::File { blocks, .. } = &mut ask {
            blocks.clone_from(&kept.blocks);
        }
        self.channel.send(&Frame::new(self.id.clone(), &ask))?;
        let offset = loop {
            match self.hear()? {
                Part::Checking => {}
                Part::File {
                    size: found,
                    offset,
                    ..
                } if found == size => break offset,
                Part::Skipped => return Ok(false),
                _ => return Err(delivery::invalid()),
            }
        };
        match delivery::receive_file(
            &mut self.channel,
            partial,
            (size, offset),
            &kept,
            stop,
            |_| {},
        ) {
            Ok(whole) => Ok(whole),
            Err(Stop::Lost) => Err(io::ErrorKind::ConnectionReset.into()),
            Err(Stop::Ended("insufficientSpace")) => Err(io::ErrorKind::StorageFull.into()),
            Err(Stop::Ended(_)) => Ok(false),
        }
    }
}

/// Usado pelos testes, sem a janela do aplicativo no meio.
#[cfg(test)]
impl workspace::Net for Connect {
    fn peers(&self) -> Option<Vec<workspace::Peer>> {
        self.workspace_peers().ok()
    }
    fn permit(&self, peer: &str, allowed: bool) -> io::Result<()> {
        self.allow_workspace(peer, allowed)
    }
    fn open(&self, peer: &str) -> io::Result<Box<dyn Line>> {
        self.workspace_line(peer)
    }
}
