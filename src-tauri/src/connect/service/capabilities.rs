//! Troca de capacidades com cada par e recusa clara quando falta uma função do outro lado.

use super::*;

impl Connect {
    /// Recusa antes de abrir a conexão, com um erro próprio: "Atualize o SYNC neste computador".
    pub(super) fn require(state: &State, fingerprint: &str, feature: Feature) -> io::Result<()> {
        if features::supports(state.features.get(fingerprint), feature) {
            Ok(())
        } else {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// Registra o que o handshake mostrou. Chamado só depois de confirmar a confiança no par.
    pub(super) fn note_protocol(state: &mut State, channel: &Channel) {
        if !channel.features {
            state
                .features
                .insert(channel.fingerprint.clone(), Known::Legacy);
        } else if matches!(
            state.features.get(&channel.fingerprint),
            Some(Known::Legacy)
        ) {
            // O par foi atualizado: a próxima consulta pergunta o que ele oferece.
            state.features.remove(&channel.fingerprint);
        }
    }

    /// Pergunta as capacidades numa conexão própria. Uma falha aqui não altera presença,
    /// permissões nem cópias: a próxima consulta tenta de novo.
    pub(super) fn refresh_features(
        &self,
        live: &Arc<Live>,
        peer: &Peer,
        path: Candidate,
        cancelled: &Arc<AtomicBool>,
    ) {
        let needed = self.state().is_ok_and(|state| {
            Self::current(&state, live)
                && match state.features.get(&peer.fingerprint) {
                    Some(Known::Legacy) => false,
                    Some(known) => known.stale(),
                    None => true,
                }
        });
        if !needed || cancelled.load(Ordering::Acquire) {
            return;
        }
        let _ = (|| -> io::Result<()> {
            let mut channel = Self::dial(live, peer, path)?;
            let _watch = live.watch(&channel)?;
            channel.cancel_with(cancelled.clone());
            if !channel.features {
                return Ok(());
            }
            if !Self::outbound_allowed(&*self.state()?, peer, channel.scope)? {
                return Err(denied());
            }
            let id = Uuid::new_v4().to_string();
            channel.send(&Frame::new(
                id.clone(),
                Request {
                    from: live.hello.clone(),
                    operation: Operation::Features {
                        names: Names::local(),
                    },
                },
            ))?;
            let reply: Frame<Reply> = channel.receive(None)?;
            if !reply.matches(&id) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let Reply::Features { names } = reply.body else {
                return Err(io::ErrorKind::InvalidData.into());
            };
            if !names.valid() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut state = self.state()?;
            if Self::current(&state, live) && Self::outbound_allowed(&state, peer, channel.scope)? {
                state
                    .features
                    .insert(peer.fingerprint.clone(), Known::announced(names));
            }
            Ok(())
        })();
    }
}
