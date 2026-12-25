//! Rota pela internet com pares já pareados: a escolha da pessoa, a troca de identificadores
//! fora da internet e a vida do transporte. O transporte não concede acesso a nada: a chave do
//! pareamento e cada permissão continuam conferidas aqui, como em qualquer outra rota.

use super::*;
use crate::connect::internet::{self, Id, Internet, Server, ServerIssue, Settings, Tunnel, Way};

/// Espera entre tentativas de ligar um transporte que falhou.
const RETRY: Duration = Duration::from_secs(300);

/// O que a pessoa escolheu neste computador.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) enabled: bool,
    pub(super) server: Option<String>,
}

/// O que o par recebeu sobre como falar com este computador pela internet.
pub(super) type Told = Option<(String, String)>;

/// Um transporte ligado e o último estado que a tela conhece.
pub(super) struct Running {
    server: String,
    net: Internet,
    shown: (Server, Vec<(Id, Way)>),
}

impl Running {
    pub(super) fn stop(&self) {
        self.net.stop();
    }

    #[cfg(test)]
    pub(super) fn net(&self) -> Internet {
        self.net.clone()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InternetView {
    enabled: bool,
    server: Option<String>,
    id: Option<String>,
    pub(super) state: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PeerInternetView {
    allowed: bool,
    pub(super) state: &'static str,
    /// O servidor que o par usa, quando ele aceitou falar com este computador.
    server: Option<String>,
}

fn problem(issue: ServerIssue) -> io::Error {
    match issue {
        ServerIssue::Invalid => io::ErrorKind::InvalidInput.into(),
        ServerIssue::Shared => io::Error::new(io::ErrorKind::Unsupported, internet::SharedServer),
    }
}

impl Connect {
    /// O identificador do par, quando os dois lados aceitaram e usam o mesmo servidor.
    pub(super) fn internet_peer(state: &State, peer: &Peer) -> Option<Id> {
        let ready = state.internet.enabled
            && peer.internet.allowed
            && state.internet.server.is_some()
            && state.internet.server == peer.internet.server;
        ready
            .then(|| peer.internet.id.as_deref().and_then(Id::parse))
            .flatten()
            .filter(|id| Some(*id) != state.internet_id)
    }

    /// Entrega ao transporte a lista de quem pode usá-lo agora. Quem saiu cai na hora.
    pub(super) fn apply_internet(state: &State) {
        let Some(live) = &state.running else { return };
        let Ok(running) = live.internet.lock() else {
            return;
        };
        if let Some(running) = &*running {
            // Sem conseguir ler os pares, ninguém entra.
            running.net.allow(
                store::peers(&state.db)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|peer| Self::internet_peer(state, peer))
                    .collect(),
            );
        }
    }

    fn internet_changed(state: &mut State, fingerprint: Option<&str>) {
        Self::apply_internet(state);
        if let Some(live) = &state.running {
            live.disconnect_where(fingerprint, |scope| scope.kind() == Kind::Internet);
            live.refresh.store(true, Ordering::Release);
        }
        for (key, reach) in &mut state.reach {
            if fingerprint.is_some_and(|fingerprint| fingerprint != key) {
                continue;
            }
            reach.next = Instant::now();
            if reach.route == Some(Kind::Internet) {
                reach.seen = None;
                reach.confirmed = None;
                reach.route = None;
            }
        }
    }

    fn choose_internet(&self, choice: Choice) -> io::Result<()> {
        let mut state = self.state()?;
        store::set_internet(&state.db, choice.enabled, choice.server.as_deref())
            .map_err(io::Error::other)?;
        state.internet = choice;
        state.internet_retry = None;
        Self::internet_changed(&mut state, None);
        drop(state);
        self.changed();
        Ok(())
    }

    /// Guarda o servidor de passagem e liga a rota. `accepted` diz que a pessoa leu o que o
    /// servidor recebe. Sem endereço, desliga e esquece.
    pub(in crate::connect) fn set_internet_server(
        &self,
        server: Option<&str>,
        accepted: bool,
    ) -> io::Result<()> {
        let Some(server) = server else {
            return self.choose_internet(Choice::default());
        };
        let loopback = self
            .state()?
            .running
            .as_ref()
            .is_some_and(|live| live.loopback);
        let server = internet::server_url(server, loopback).map_err(problem)?;
        if !accepted {
            return Err(denied());
        }
        self.choose_internet(Choice {
            enabled: true,
            server: Some(server),
        })
    }

    pub(in crate::connect) fn enable_internet(&self, enabled: bool) -> io::Result<()> {
        let server = self.state()?.internet.server.clone();
        if enabled && server.is_none() {
            return Err(denied());
        }
        self.choose_internet(Choice { enabled, server })
    }

    /// Adota o servidor que um par já usa, para digitar o endereço em um computador só.
    pub(in crate::connect) fn use_peer_server(
        &self,
        fingerprint: &str,
        accepted: bool,
    ) -> io::Result<()> {
        let server = store::find(&self.state()?.db, fingerprint)
            .map_err(io::Error::other)?
            .and_then(|peer| peer.internet.server)
            .ok_or_else(denied)?;
        self.set_internet_server(Some(&server), accepted)
    }

    pub(in crate::connect) fn allow_internet(
        &self,
        fingerprint: &str,
        allowed: bool,
    ) -> io::Result<()> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let mut state = self.state()?;
        store::allow_internet(&state.db, fingerprint, allowed).map_err(|_| denied())?;
        Self::internet_changed(&mut state, Some(fingerprint));
        drop(state);
        self.changed();
        Ok(())
    }

    /// A linha que deixa só estes computadores usarem o servidor.
    pub(in crate::connect) fn internet_access_list(&self) -> io::Result<String> {
        let state = self.state()?;
        let own = state.internet_id.ok_or(io::ErrorKind::NotFound)?;
        let mut ids = vec![own.to_string()];
        for peer in store::peers(&state.db).map_err(io::Error::other)? {
            if peer.internet.allowed {
                ids.extend(peer.internet.id.filter(|id| Id::parse(id).is_some()));
            }
        }
        Ok(format!("access.allowlist = [\"{}\"]", ids.join("\", \"")))
    }

    pub(super) fn internet_view(state: &State) -> InternetView {
        let running = state
            .running
            .as_ref()
            .and_then(|live| Some(live.internet.lock().ok()?.as_ref()?.shown.0));
        InternetView {
            enabled: state.internet.enabled,
            server: state.internet.server.clone(),
            id: state.internet_id.map(|id| id.to_string()),
            state: match running {
                _ if !state.internet.enabled => "off",
                _ if state.running.is_none() => "paused",
                _ if state.internet_retry.is_some() => "failed",
                Some(Server::Ready) => "ready",
                Some(Server::Refused) => "refused",
                Some(Server::Unreachable) => "unreachable",
                Some(Server::Connecting) | None => "connecting",
            },
        }
    }

    pub(super) fn peer_internet_view(state: &State, peer: &Peer) -> PeerInternetView {
        PeerInternetView {
            allowed: peer.internet.allowed,
            state: if Self::internet_peer(state, peer).is_some() {
                "ready"
            } else if peer.internet.id.is_none() {
                "waiting"
            } else if state.internet.server.is_some()
                && state.internet.server != peer.internet.server
            {
                "otherServer"
            } else {
                "off"
            },
            server: peer.internet.server.clone(),
        }
    }

    /// Nome da rota em uso. Pela internet, diz se os dados vão direto ou pelo servidor.
    pub(super) fn route_name(state: &State, peer: &Peer, kind: Kind) -> &'static str {
        match kind {
            Kind::Local => "local",
            Kind::Private => "private",
            Kind::Internet => {
                let way = state.running.as_ref().and_then(|live| {
                    let id = Self::internet_peer(state, peer)?;
                    live.internet.lock().ok()?.as_ref()?.net.way(id)
                });
                match way {
                    Some(Way::Direct) => "direct",
                    Some(Way::Relay) => "relay",
                    None => "internet",
                }
            }
        }
    }

    pub(super) fn dial_internet(live: &Live, peer: &Peer, id: Id) -> io::Result<Channel> {
        let net = lock(&live.internet)?
            .as_ref()
            .map(|running| running.net.clone())
            .ok_or(io::ErrorKind::NotConnected)?;
        // Uma recusa daqui fala da rota. Quem confirma ou nega a identidade é o TLS, logo abaixo.
        let tunnel = net
            .dial(id)
            .map_err(|_| io::Error::from(io::ErrorKind::NotConnected))?;
        live.tls.dial_over(tunnel, &peer.fingerprint)
    }

    fn internet_settings(&self, server: &str) -> io::Result<Settings> {
        #[cfg(test)]
        {
            let (key, lab) = self.0.lab.get().ok_or_else(error)?;
            Ok(Settings {
                key: *key,
                server: server.to_owned(),
                test: Some(lab.clone()),
            })
        }
        #[cfg(not(test))]
        {
            let installation = self.installation().ok_or_else(error)?;
            Ok(Settings {
                key: keys::internet(&self.0.directory, &installation)?,
                server: server.to_owned(),
            })
        }
    }

    /// Liga, troca ou desliga o transporte conforme a escolha atual. Só a thread do serviço chama.
    pub(super) fn refresh_internet(&self, live: &Arc<Live>) {
        let wanted = match self.state() {
            Ok(state) if Self::current(&state, live) => {
                if state.internet_retry.is_some_and(|due| Instant::now() < due) {
                    return;
                }
                state
                    .internet
                    .server
                    .clone()
                    .filter(|_| state.internet.enabled)
            }
            _ => None,
        };
        {
            let Ok(mut running) = live.internet.lock() else {
                return;
            };
            match &mut *running {
                Some(current) if Some(&current.server) == wanted.as_ref() => {
                    current.net.trim();
                    let now = (current.net.server(), current.net.ways());
                    let changed = std::mem::replace(&mut current.shown, now.clone()) != now;
                    drop(running);
                    if changed {
                        self.changed();
                    }
                    return;
                }
                other => {
                    if let Some(old) = other.take() {
                        old.stop();
                    }
                }
            }
        }
        let Some(server) = wanted else { return };
        let (agent, target) = (self.clone(), Arc::downgrade(live));
        let started = self.internet_settings(&server).and_then(|settings| {
            let id = Id::of(&settings.key);
            // Começa sem ninguém. A lista entra logo abaixo, com o estado na mão.
            let net = Internet::start(
                settings,
                HashSet::new(),
                Arc::new(move |_, tunnel| {
                    if let Some(live) = target.upgrade() {
                        agent.welcome(&live, tunnel);
                    }
                }),
            )?;
            Ok((id, net))
        });
        let Ok(mut state) = self.state() else { return };
        let still = Self::current(&state, live)
            && state.internet.enabled
            && state.internet.server.as_ref() == Some(&server);
        let failed = started.is_err();
        if let Ok((id, net)) = started {
            if !still {
                net.stop();
                return;
            }
            if let Ok(mut running) = live.internet.lock() {
                *running = Some(Running {
                    server,
                    net,
                    shown: (Server::Connecting, Vec::new()),
                });
            }
            state.internet_id = Some(id);
            Self::apply_internet(&state);
            // Os pares já conectados pela rede local recebem o endereço sem esperar.
            for reach in state.reach.values_mut() {
                reach.next = Instant::now();
            }
        }
        state.internet_retry = (failed && still).then(|| Instant::now() + RETRY);
        drop(state);
        self.changed();
    }

    /// A rede mudou ou o computador acordou: o transporte refaz as medições dele.
    pub(super) fn internet_network_changed(live: &Live) {
        if let Some(running) = live
            .internet
            .lock()
            .ok()
            .as_ref()
            .and_then(|net| net.as_ref())
        {
            running.net.network_changed();
        }
    }

    /// Atende uma conversa que chegou pelo transporte, numa thread própria e com o mesmo limite
    /// das outras rotas.
    fn welcome(&self, live: &Arc<Live>, tunnel: Tunnel) {
        let Some(permit) = live.claim() else { return };
        let (agent, live) = (self.clone(), live.clone());
        let _ = thread::Builder::new()
            .name("sync-connect-rpc".into())
            .spawn(move || {
                let _permit = permit;
                let _ = live
                    .tls
                    .accept_over(tunnel)
                    .and_then(|channel| agent.incoming(&live, channel, None));
            });
    }

    pub(super) fn receive_internet(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        from: &Hello,
        address: Told,
    ) -> io::Result<()> {
        // O endereço vale a partir de uma conexão que não depende dele.
        if !channel.features || channel.scope.kind() == Kind::Internet {
            return Err(denied());
        }
        if let Some((key, server)) = &address {
            if Id::parse(key).is_none()
                || internet::server_url(server, live.loopback).as_ref() != Ok(server)
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        {
            let mut state = self.state()?;
            self.trusted(&state, live, channel, from)?;
            store::note_internet(
                &state.db,
                &channel.fingerprint,
                address
                    .as_ref()
                    .map(|(key, server)| (key.as_str(), server.as_str())),
            )
            .map_err(io::Error::other)?;
            Self::apply_internet(&state);
            if let Some(reach) = state.reach.get_mut(&channel.fingerprint) {
                if reach.failures > 0 {
                    reach.next = Instant::now();
                }
            }
        }
        channel.send(&Frame::new(id, Reply::Decision { accepted: true }))?;
        self.changed();
        Ok(())
    }

    /// Informa ao par como falar com este computador, ou que ele não aceita mais. Só fora da
    /// internet e quando mudou desde o último aviso confirmado.
    pub(super) fn tell_internet(
        &self,
        live: &Arc<Live>,
        peer: &Peer,
        path: Candidate,
        cancelled: &Arc<AtomicBool>,
    ) {
        if path.kind() == Kind::Internet {
            return;
        }
        let pending = self.state().ok().and_then(|state| {
            let ready = Self::current(&state, live)
                && features::supports(state.features.get(&peer.fingerprint), Feature::Internet);
            let current = store::find(&state.db, &peer.fingerprint).ok()??;
            let address: Told = if state.internet.enabled && current.internet.allowed {
                // Ligando ainda: o aviso espera o identificador.
                Some((
                    state.internet_id?.to_string(),
                    state.internet.server.clone()?,
                ))
            } else {
                None
            };
            (ready && state.internet_told.get(&peer.fingerprint) != Some(&address))
                .then_some(address)
        });
        let Some(address) = pending.filter(|_| !cancelled.load(Ordering::Acquire)) else {
            return;
        };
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
                    operation: Operation::Internet {
                        address: address.clone(),
                    },
                },
            ))?;
            let reply: Frame<Reply> = channel.receive(None)?;
            if reply.matches(&id) && matches!(reply.body, Reply::Decision { accepted: true }) {
                self.state()?
                    .internet_told
                    .insert(peer.fingerprint.clone(), address);
            }
            Ok(())
        })();
    }
}
