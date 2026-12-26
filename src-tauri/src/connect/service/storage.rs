//! Totais de armazenamento entre pares, só para ver. Não existe pedido de limpeza: ela é sempre
//! local, com a prévia e a confirmação de quem está no computador.

use super::*;
use crate::storage::report::Report;

/// Quem monta o relatório daqui.
pub(crate) type Source = Arc<dyn Fn() -> Option<Report> + Send + Sync>;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoragePeer {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
    /// Este par pode ver os totais daqui.
    pub(crate) allowed: bool,
    pub(crate) responding: bool,
    /// `None` enquanto o par não disse o que sabe fazer.
    pub(crate) supported: Option<bool>,
}

impl Connect {
    pub(crate) fn report_storage_with(&self, source: Source) {
        let _ = self.0.storage.set(source);
    }

    pub(crate) fn storage_peers(&self) -> io::Result<Vec<StoragePeer>> {
        let state = self.state()?;
        store::peers(&state.db)
            .map_err(io::Error::other)?
            .into_iter()
            .map(|peer| {
                Ok(StoragePeer {
                    allowed: store::storage_view(&state.db, &peer.fingerprint)
                        .map_err(io::Error::other)?,
                    responding: Self::transfer_target(&state, &peer.fingerprint).is_ok(),
                    supported: state
                        .features
                        .get(&peer.fingerprint)
                        .map(|known| known.supports(Feature::Storage)),
                    fingerprint: peer.fingerprint,
                    name: peer.name,
                })
            })
            .collect()
    }

    pub(crate) fn allow_storage(&self, fingerprint: &str, allowed: bool) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        store::set_storage_view(&self.state()?.db, fingerprint, allowed).map_err(|_| denied())?;
        self.changed();
        Ok(())
    }

    /// Pede os totais de um par. `None` quando ele não permite.
    pub(crate) fn storage_of(&self, fingerprint: &str) -> io::Result<Option<Report>> {
        match self.ask_peer(fingerprint, Feature::Storage, Operation::Storage)? {
            Reply::Storage { report } if report.as_ref().is_none_or(|r| r.plausible(now_ms())) => {
                Ok(report)
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    pub(super) fn answer_storage(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        from: &Hello,
    ) -> io::Result<()> {
        let report = self.permitted(live, channel, from, store::storage_view, || {
            self.0.storage.get().and_then(|source| source())
        })?;
        channel.send(&Frame::new(id, Reply::Storage { report }))
    }

    /// Uma pergunta e uma resposta, com um par que respondeu há pouco e conhece a função.
    pub(super) fn ask_peer(
        &self,
        fingerprint: &str,
        feature: Feature,
        operation: Operation,
    ) -> io::Result<Reply> {
        let (live, peer, path) = {
            let state = self.state()?;
            let target = Self::transfer_target(&state, fingerprint)
                .map_err(|_| io::Error::from(io::ErrorKind::NotConnected))?;
            Self::require(&state, fingerprint, feature)?;
            target
        };
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, path)?;
        let _watch = live.watch(&channel)?;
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
                operation,
            },
        ))?;
        let reply: Frame<Reply> = channel.receive(None)?;
        if !reply.matches(&id) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(reply.body)
    }

    /// Monta uma resposta só para quem pode vê-la. `None` quando o par não tem a permissão.
    pub(super) fn permitted<T>(
        &self,
        live: &Live,
        channel: &Channel,
        from: &Hello,
        allowed: fn(&Connection, &str) -> rusqlite::Result<bool>,
        build: impl FnOnce() -> Option<T>,
    ) -> io::Result<Option<T>> {
        if !channel.features {
            return Err(denied());
        }
        let allowed = || -> io::Result<bool> {
            let state = self.state()?;
            self.trusted(&state, live, channel, from)?;
            allowed(&state.db, &channel.fingerprint).map_err(io::Error::other)
        };
        if !allowed()? {
            return Ok(None);
        }
        // Uma falha daqui não pode parecer falta de permissão.
        let built = build().ok_or_else(error)?;
        // A pessoa pode ter retirado a permissão enquanto a resposta era montada.
        Ok(allowed()?.then_some(built))
    }
}
