//! Permissão do dono dos dados para o Assistente de outro computador. Uma cópia recebida só vai a
//! um provedor de IA externo se o computador de origem permitir, e ele pode voltar atrás.

use super::*;
use crate::core::actions::queries::{Found, Owner, Topic as Subject};
use shared::Category;

/// Um computador pareado, visto por quem consulta.
pub(crate) struct PeerSummary {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
    pub(crate) responding: bool,
    pub(crate) last_seen_at_utc_ms: Option<i64>,
    pub(crate) copied_at_utc_ms: Option<i64>,
}

impl Connect {
    pub(crate) fn peer_summaries(&self) -> io::Result<Vec<PeerSummary>> {
        Ok(self
            .status()?
            .peers
            .into_iter()
            .map(|peer| PeerSummary {
                responding: peer.state == "online",
                copied_at_utc_ms: peer.sync.counts.last_success_at_utc_ms,
                last_seen_at_utc_ms: peer.last_seen_at_utc_ms,
                fingerprint: peer.fingerprint,
                name: peer.name,
            })
            .collect())
    }

    /// Cópias recebidas que combinam com o termo, das mais novas para as mais antigas.
    pub(crate) fn copies(
        &self,
        fingerprint: Option<&str>,
        category: Category,
        term: &str,
    ) -> io::Result<Vec<Found>> {
        let page = self.search(Search {
            term: term.to_owned(),
            fingerprint: fingerprint.map(str::to_owned),
            category: Some(category),
            offset: 0,
        })?;
        Ok(page
            .hits
            .into_iter()
            .map(|hit| Found {
                topic: match category {
                    Category::Files => Subject::Files,
                    Category::Projects => Subject::Projects,
                    Category::Applications => Subject::Applications,
                    Category::Games => Subject::Games,
                    _ => Subject::Activity,
                },
                id: hit.item.id,
                // A continuidade é sempre a de um projeto.
                project: (category == Category::Continuity).then(|| hit.item.title.clone()),
                title: hit.item.title,
                detail: hit.item.detail,
                place: None,
                owner: Some(Owner {
                    fingerprint: hit.fingerprint,
                    registered: None,
                    name: hit.name,
                }),
                observed_at_utc_ms: hit.item.observed_at_utc_ms,
                copied_at_utc_ms: Some(hit.synced_at_utc_ms),
                available: None,
                revision: Some(hit.item.revision),
            })
            .collect())
    }

    /// O que este computador permite ao par.
    pub(in crate::connect) fn assistant_allowed(&self, fingerprint: &str) -> io::Result<bool> {
        store::assistant_allowed(&self.state()?.db, fingerprint)
            .map_err(io::Error::other)?
            .ok_or_else(denied)
    }

    pub(in crate::connect) fn allow_assistant(
        &self,
        fingerprint: &str,
        allowed: bool,
    ) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        store::allow_assistant(&state.db, fingerprint, allowed).map_err(|_| denied())?;
        // Avisa o par na próxima consulta, sem esperar o intervalo normal.
        if let Some(reach) = state.reach.get_mut(fingerprint) {
            reach.next = Instant::now();
        }
        drop(state);
        self.changed();
        Ok(())
    }

    /// Computadores que permitem usar as cópias deles com um provedor externo.
    pub(crate) fn assistant_owners(&self) -> io::Result<HashSet<String>> {
        store::assistant_owners(&self.state()?.db).map_err(io::Error::other)
    }

    pub(super) fn receive_assistant_use(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        from: &Hello,
        allowed: bool,
    ) -> io::Result<()> {
        if !channel.features {
            return Err(denied());
        }
        {
            let state = self.state()?;
            self.trusted(&state, live, channel, from)?;
            store::note_assistant_grant(&state.db, &channel.fingerprint, allowed)
                .map_err(io::Error::other)?;
        }
        channel.send(&Frame::new(id, Reply::Decision { accepted: true }))?;
        self.changed();
        Ok(())
    }

    /// Informa ao par a escolha atual, quando ela mudou desde o último aviso confirmado.
    pub(super) fn tell_assistant_use(
        &self,
        live: &Arc<Live>,
        peer: &Peer,
        path: Candidate,
        cancelled: &Arc<AtomicBool>,
    ) {
        let pending = self.state().ok().and_then(|state| {
            let ready = Self::current(&state, live)
                && features::supports(state.features.get(&peer.fingerprint), Feature::AssistantUse);
            let allowed = store::assistant_allowed(&state.db, &peer.fingerprint).ok()??;
            (ready && state.assistant_told.get(&peer.fingerprint) != Some(&allowed))
                .then_some(allowed)
        });
        let Some(allowed) = pending.filter(|_| !cancelled.load(Ordering::Acquire)) else {
            return;
        };
        // Uma falha aqui não altera nada: a próxima consulta tenta de novo.
        let _ = (|| -> io::Result<()> {
            let mut channel = Self::dial(live, peer, path)?;
            let _watch = live.watch(&channel)?;
            channel.cancel_with(cancelled.clone());
            if !channel.features || !Self::outbound_allowed(&*self.state()?, peer, channel.scope)? {
                return Err(denied());
            }
            let id = Uuid::new_v4().to_string();
            channel.send(&Frame::new(
                id.clone(),
                Request {
                    from: live.hello.clone(),
                    operation: Operation::AssistantUse { allowed },
                },
            ))?;
            let reply: Frame<Reply> = channel.receive(None)?;
            if reply.matches(&id) && matches!(reply.body, Reply::Decision { accepted: true }) {
                self.state()?
                    .assistant_told
                    .insert(peer.fingerprint.clone(), allowed);
            }
            Ok(())
        })();
    }
}
