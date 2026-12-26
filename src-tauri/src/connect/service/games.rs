//! Lista de jogos entre pares, só para ver. Não existe pedido para abrir um jogo de longe: quem
//! joga em outro computador usa o acesso remoto, com as permissões dele.

use super::*;
use crate::games::wire::Library;

/// Quem monta a lista daqui.
pub(crate) type Source = Arc<dyn Fn() -> Option<Library> + Send + Sync>;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GamesPeer {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
    /// Este par pode ver os jogos daqui.
    pub(crate) allowed: bool,
    pub(crate) responding: bool,
    /// `None` enquanto o par não disse o que sabe fazer.
    pub(crate) supported: Option<bool>,
}

impl Connect {
    pub(crate) fn list_games_with(&self, source: Source) {
        let _ = self.0.games.set(source);
    }

    pub(crate) fn games_peers(&self) -> io::Result<Vec<GamesPeer>> {
        let state = self.state()?;
        store::peers(&state.db)
            .map_err(io::Error::other)?
            .into_iter()
            .map(|peer| {
                Ok(GamesPeer {
                    allowed: store::games_view(&state.db, &peer.fingerprint)
                        .map_err(io::Error::other)?,
                    responding: Self::transfer_target(&state, &peer.fingerprint).is_ok(),
                    supported: state
                        .features
                        .get(&peer.fingerprint)
                        .map(|known| known.supports(Feature::Games)),
                    fingerprint: peer.fingerprint,
                    name: peer.name,
                })
            })
            .collect()
    }

    pub(crate) fn allow_games(&self, fingerprint: &str, allowed: bool) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        store::set_games_view(&self.state()?.db, fingerprint, allowed).map_err(|_| denied())?;
        self.changed();
        Ok(())
    }

    /// Pede a lista de um par. `None` quando ele não permite.
    pub(crate) fn games_of(&self, fingerprint: &str) -> io::Result<Option<Library>> {
        match self.ask_peer(fingerprint, Feature::Games, Operation::Games)? {
            Reply::Games { library } if library.as_ref().is_none_or(Library::plausible) => {
                Ok(library)
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    pub(super) fn answer_games(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        from: &Hello,
    ) -> io::Result<()> {
        let library = self.permitted(live, channel, from, store::games_view, || {
            self.0.games.get().and_then(|source| source())
        })?;
        channel.send(&Frame::new(id, Reply::Games { library }))
    }

    /// O par respondeu com a chave dele depois de `since`? Uma resposta antiga não serve.
    pub(crate) fn answered_since(&self, fingerprint: &str, since: Instant) -> bool {
        self.state().is_ok_and(|state| {
            state.reach.get(fingerprint).is_some_and(|reach| {
                reach.failures == 0 && reach.seen.is_some_and(|seen| seen >= since)
            })
        })
    }

    pub(crate) fn look_for(&self, fingerprint: &str) {
        let _ = self.check_now(fingerprint);
    }

    /// Pares ligados agora cujo Bridge pode despertar `target`.
    pub(crate) fn wake_relays(&self, target: &str) -> Vec<String> {
        let peers = self
            .state()
            .ok()
            .and_then(|state| store::peers(&state.db).ok())
            .unwrap_or_default();
        peers
            .into_iter()
            .map(|peer| peer.fingerprint)
            .filter(|relay| relay != target && self.responding(relay))
            .filter(|relay| {
                self.check_bridge(relay, target)
                    .is_ok_and(|answer| answer == bridge::Availability::Ready)
            })
            .collect()
    }
}
