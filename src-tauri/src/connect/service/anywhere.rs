//! Configuração guiada da rota privada: sugestão do endereço, troca com um par na mesma rede
//! local e teste. Nada é trocado sem um gesto em cada computador, e o pareamento não muda.

use super::*;

/// Porta sugerida; as seguintes são tentadas quando ela está ocupada.
const PORT: u16 = 44763;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RouteOfferView {
    pub(super) id: String,
    peer_name: String,
    expires_at_utc_ms: i64,
}

pub(super) struct RouteOffer {
    pub(super) view: RouteOfferView,
    pub(super) fingerprint: String,
    deadline: Instant,
    answer: Option<mpsc::SyncSender<Option<SocketAddrV4>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RouteTest {
    /// O par respondeu pela rota privada, com a identidade confirmada.
    Ready,
    NotConfigured,
    NoAnswer,
    /// Outro computador respondeu nesse endereço.
    WrongComputer,
    /// O par respondeu pela internet, direto ou pelo servidor de passagem.
    ReadyDirect,
    ReadyRelay,
    /// O par respondeu, mas ainda não aceita esta rota.
    NotAuthorized,
}

fn free_port(ip: Ipv4Addr) -> Option<u16> {
    (PORT..PORT + 20).find(|port| TcpListener::bind(SocketAddrV4::new(ip, *port)).is_ok())
}

/// Endereços de rede privada: os ativos que não pertencem à rede local.
fn private_addresses(active: &[(Ipv4Addr, u8)], lan: &[(Ipv4Addr, u8)]) -> Vec<Ipv4Addr> {
    let mut found: Vec<_> = active
        .iter()
        .map(|(ip, _)| *ip)
        .filter(|ip| route::private_ip(*ip, false) && !lan.iter().any(|(local, _)| local == ip))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

impl Connect {
    pub(in crate::connect) fn route_suggestions(&self) -> io::Result<Vec<String>> {
        let current = self.state()?.private_listener;
        let active = network::active_ipv4().ok_or_else(error)?;
        let lan = network::ipv4_interfaces().ok_or_else(error)?;
        Ok(private_addresses(&active, &lan)
            .into_iter()
            .filter_map(|ip| {
                current
                    .filter(|address| *address.ip() == ip)
                    .or_else(|| free_port(ip).map(|port| SocketAddrV4::new(ip, port)))
            })
            .map(|address| address.to_string())
            .collect())
    }

    /// Oferece o endereço deste computador e espera a resposta do outro. Só vale na rede local,
    /// onde o par já foi confirmado. Devolve `false` quando a oferta não foi aceita.
    pub(in crate::connect) fn offer_route(
        &self,
        fingerprint: &str,
        endpoint: &str,
    ) -> io::Result<bool> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let (live, peer, path) = {
            let state = self.state()?;
            Self::require(&state, fingerprint, Feature::Routes)?;
            Self::transfer_target(&state, fingerprint)?
        };
        if path.kind() != Kind::Local {
            return Err(io::ErrorKind::HostUnreachable.into());
        }
        let endpoint = route::private_endpoint(endpoint, live.loopback)?;
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = Self::dial(&live, &peer, path)?;
        let _watch = live.watch(&channel)?;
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
                operation: Operation::RouteOffer {
                    endpoint: endpoint.to_string(),
                },
            },
        ))?;
        let reply: Frame<Reply> = channel.receive(Some(transfer::WAIT + Duration::from_secs(5)))?;
        let Reply::RouteDecision { endpoint: answer } = reply.body else {
            return Err(denied());
        };
        if reply.id != id {
            return Err(denied());
        }
        let Some(answer) = answer else {
            return Ok(false);
        };
        let answer = route::private_endpoint(&answer, live.loopback)?;
        self.save_routes(&live, &peer, endpoint, answer)?;
        Ok(true)
    }

    fn save_routes(
        &self,
        live: &Live,
        peer: &Peer,
        own: SocketAddrV4,
        other: SocketAddrV4,
    ) -> io::Result<()> {
        {
            let state = self.state()?;
            if !Self::current(&state, live)
                || store::find(&state.db, &peer.fingerprint)
                    .map_err(io::Error::other)?
                    .is_none_or(|current| current.installation != peer.installation)
            {
                return Err(denied());
            }
        }
        self.set_private_listener(Some(own.to_string()))?;
        self.set_private_endpoint(&peer.fingerprint, Some(other.to_string()))
    }

    pub(super) fn receive_route_offer(
        &self,
        live: &Live,
        channel: &mut Channel,
        id: String,
        remote: &Hello,
        endpoint: &str,
    ) -> io::Result<()> {
        if channel.scope != Scope::Local || !channel.features {
            return Err(denied());
        }
        let endpoint = route::private_endpoint(endpoint, live.loopback)?;
        let (send, answer) = mpsc::sync_channel(1);
        let offer = Uuid::new_v4().to_string();
        let deadline = Instant::now() + transfer::WAIT;
        let peer = {
            let mut state = self.state()?;
            self.trusted(&state, live, channel, remote)?;
            if state
                .route_offers
                .values()
                .any(|offer| offer.fingerprint == channel.fingerprint)
            {
                return Err(denied());
            }
            state.route_offers.insert(
                offer.clone(),
                RouteOffer {
                    view: RouteOfferView {
                        id: offer.clone(),
                        peer_name: remote.name.clone(),
                        expires_at_utc_ms: now_ms() + transfer::WAIT.as_millis() as i64,
                    },
                    fingerprint: channel.fingerprint.clone(),
                    deadline,
                    answer: Some(send),
                },
            );
            store::find(&state.db, &channel.fingerprint)
                .map_err(io::Error::other)?
                .ok_or_else(denied)?
        };
        self.changed();
        self.0.events.publish(Event::Request(RequestKind::Route));
        let decision = loop {
            match answer.try_recv() {
                Ok(own) => break Ok(own),
                Err(mpsc::TryRecvError::Disconnected) => break Ok(None),
                Err(mpsc::TryRecvError::Empty) if deadline <= Instant::now() => break Ok(None),
                Err(mpsc::TryRecvError::Empty) => {
                    if let Err(problem) = channel.check_waiting_sender() {
                        break Err(problem);
                    }
                }
            }
        };
        if let Ok(mut state) = self.state() {
            state.route_offers.remove(&offer);
        }
        self.changed();
        let own = decision?;
        if let Some(own) = own {
            {
                let state = self.state()?;
                self.trusted(&state, live, channel, remote)?;
            }
            self.save_routes(live, &peer, own, endpoint)?;
        }
        channel.send(&Frame::new(
            id,
            Reply::RouteDecision {
                endpoint: own.map(|own| own.to_string()),
            },
        ))
    }

    /// Responde a uma oferta. Aceitar exige escolher o endereço deste computador.
    pub(in crate::connect) fn answer_route(
        &self,
        id: &str,
        endpoint: Option<String>,
    ) -> io::Result<bool> {
        if !protocol::valid_id(id) {
            return Err(denied());
        }
        let mut state = self.state()?;
        let loopback = state.running.as_ref().is_some_and(|live| live.loopback);
        let own = endpoint
            .map(|value| route::private_endpoint(&value, loopback))
            .transpose()?;
        let Some(offer) = state
            .route_offers
            .get_mut(id)
            .filter(|offer| offer.deadline > Instant::now())
        else {
            return Ok(false);
        };
        Ok(offer
            .answer
            .take()
            .is_some_and(|answer| answer.try_send(own).is_ok()))
    }

    /// Fala com o par só pela rota pedida, mesmo que outra esteja em uso.
    pub(in crate::connect) fn test_route(
        &self,
        fingerprint: &str,
        internet: bool,
    ) -> io::Result<RouteTest> {
        if !protocol::valid_fingerprint(fingerprint) {
            return Err(denied());
        }
        let (live, peer, id) = {
            let state = self.state()?;
            let live = state.running.clone().ok_or_else(denied)?;
            let peer = store::find(&state.db, fingerprint)
                .map_err(io::Error::other)?
                .ok_or_else(denied)?;
            let id = Self::internet_peer(&state, &peer);
            (live, peer, id)
        };
        let address = peer
            .private_endpoint
            .as_deref()
            .and_then(|value| route::private_endpoint(value, live.loopback).ok());
        let Some(path) = (if internet {
            id.map(Candidate::Internet)
        } else {
            address.map(Candidate::Private)
        }) else {
            return Ok(RouteTest::NotConfigured);
        };
        let _permit = live.claim().ok_or_else(error)?;
        let mut channel = match Self::dial(&live, &peer, path) {
            Ok(channel) => channel,
            Err(problem) if problem.kind() == io::ErrorKind::PermissionDenied => {
                return Ok(RouteTest::WrongComputer)
            }
            Err(_) => return Ok(RouteTest::NoAnswer),
        };
        let _watch = live.watch(&channel)?;
        if !Self::outbound_allowed(&*self.state()?, &peer, channel.scope)? {
            return Err(denied());
        }
        let id = Uuid::new_v4().to_string();
        let answer = channel
            .send(&Frame::new(
                id.clone(),
                Request {
                    from: live.hello.clone(),
                    operation: Operation::Presence,
                },
            ))
            .and_then(|()| channel.receive::<Frame<Reply>>(None));
        Ok(match answer {
            Ok(reply) if reply.matches(&id) => match reply.body {
                Reply::Presence { from } if from.installation == peer.installation => {
                    match Self::route_name(&*self.state()?, &peer, path.kind()) {
                        "direct" => RouteTest::ReadyDirect,
                        "relay" => RouteTest::ReadyRelay,
                        _ => RouteTest::Ready,
                    }
                }
                Reply::RouteUnavailable | Reply::Rejected => RouteTest::NotAuthorized,
                _ => RouteTest::WrongComputer,
            },
            _ => RouteTest::NoAnswer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_networks_outside_the_lan_are_suggested() {
        let home = (Ipv4Addr::new(192, 168, 1, 10), 24);
        let vpn = (Ipv4Addr::new(100, 91, 20, 10), 32);
        let public = (Ipv4Addr::new(8, 8, 8, 8), 24);
        let loopback = (Ipv4Addr::LOCALHOST, 8);
        assert_eq!(
            private_addresses(&[home, vpn, public, loopback, vpn], &[home]),
            [vpn.0]
        );
        assert!(private_addresses(&[home], &[home]).is_empty());
    }
}
