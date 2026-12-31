//! O Connect pela internet, com um servidor de passagem de verdade no endereço local.

use super::*;
use crate::connect::internet::{is_shared_server, tests::Relay, Id};

const A: u8 = 41;
const B: u8 = 42;

fn lend(connect: &Connect, key: u8, relay: &Relay) {
    assert!(connect.0.lab.set(([key; 32], relay.lab.clone())).is_ok());
}

/// Finge que o endereço local do par deixou de valer, ou voltou.
fn lan(agent: &Connect, key: &str, address: &str) {
    let state = agent.state().unwrap();
    let mut peer = store::find(&state.db, key).unwrap().unwrap();
    peer.address = address.to_owned();
    store::seen(&state.db, &peer).unwrap();
    drop(state);
    probe_soon(agent, key);
}

fn stored(agent: &Connect, key: &str) -> Peer {
    store::find(&agent.state().unwrap().db, key)
        .unwrap()
        .unwrap()
}

fn peer_state(agent: &Connect, key: &str) -> &'static str {
    let peer = stored(agent, key);
    Connect::peer_internet_view(&agent.state().unwrap(), &peer).state
}

fn uses(agent: &Connect, key: &str, kind: Kind) {
    wait_for(|| {
        agent
            .state()
            .unwrap()
            .reach
            .get(key)
            .and_then(|reach| reach.confirmed)
            .filter(|(path, _)| path.kind() == kind)
            .map(|_| ())
    });
}

/// Nenhuma rota responde, mesmo depois de tentar de novo.
fn lost(agent: &Connect, key: &str) {
    wait_for(|| {
        let state = agent.state().unwrap();
        state
            .reach
            .get(key)
            .is_some_and(|reach| reach.seen.is_none() && reach.failures > 0)
            .then_some(())
    });
}

struct Pair {
    a: Connect,
    b: Connect,
    a_key: String,
    b_key: String,
    a_lan: String,
    b_lan: String,
    relay: Relay,
    _folders: [tempfile::TempDir; 2],
}

impl Pair {
    /// Dois computadores já pareados pela rede local, sem nada da internet ligado.
    fn new(relay_only: bool) -> Self {
        let relay = Relay::start(relay_only);
        let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let a = isolated_peer(folders[0].path(), "PC");
        let b = isolated_peer(folders[1].path(), "Mac");
        lend(&a, A, &relay);
        lend(&b, B, &relay);
        pair(&a, &b);
        Self {
            a_key: key_of(&a),
            b_key: key_of(&b),
            a_lan: a.status().unwrap().address.unwrap(),
            b_lan: b.status().unwrap().address.unwrap(),
            a,
            b,
            relay,
            _folders: folders,
        }
    }

    fn agree(&self) {
        for (agent, key) in [(&self.a, &self.b_key), (&self.b, &self.a_key)] {
            agent
                .set_internet_server(Some(&self.relay.url), true)
                .unwrap();
            agent.allow_internet(key, true).unwrap();
        }
        for (agent, key) in [(&self.a, &self.b_key), (&self.b, &self.a_key)] {
            wait_for(|| (peer_state(agent, key) == "ready").then_some(()));
            wait_for(|| {
                let state = agent.state().unwrap();
                (Connect::internet_view(&state).state == "ready").then_some(())
            });
        }
    }

    fn leave_home(&self) {
        wait_for(|| {
            [&self.a, &self.b]
                .iter()
                .all(|agent| agent.state().unwrap().inflight.is_empty())
                .then_some(())
        });
        lan(&self.a, &self.b_key, "");
        lan(&self.b, &self.a_key, "");
    }
}

#[test]
fn a_paired_computer_is_reached_over_the_internet_and_returns_to_the_lan() {
    let pair = Pair::new(false);
    let (a, b) = (&pair.a, &pair.b);

    // Desligado de fábrica, e um lado sozinho não basta.
    assert_eq!(Connect::internet_view(&a.state().unwrap()).state, "off");
    b.set_internet_server(Some(&pair.relay.url), true).unwrap();
    b.allow_internet(&pair.a_key, true).unwrap();
    wait_for(|| {
        probe_soon(b, &pair.a_key);
        stored(a, &pair.b_key).internet.id.map(|_| ())
    });
    assert_eq!(peer_state(a, &pair.b_key), "off");
    assert!(stored(b, &pair.a_key).internet.id.is_none());
    assert_eq!(peer_state(b, &pair.a_key), "waiting");

    pair.agree();
    uses(a, &pair.b_key, Kind::Local);
    // O servidor recebe um identificador próprio, e não a identidade do pareamento.
    assert_eq!(
        stored(a, &pair.b_key).internet.id.as_deref(),
        Some(Id::of(&[B; 32]).to_string().as_str())
    );
    assert!(a
        .internet_access_list()
        .unwrap()
        .contains(&Id::of(&[B; 32]).to_string()));

    pair.leave_home();
    uses(a, &pair.b_key, Kind::Internet);
    uses(b, &pair.a_key, Kind::Internet);
    let route = || {
        let status = a.status().unwrap();
        status.peers[0].route
    };
    // O caminho direto só se firma com conversa entre os dois, e pode voltar ao servidor por um
    // instante com a máquina ocupada: vale o que o teste e a tela dizem juntos, dentro do prazo.
    // Quando a primeira tentativa falha, a próxima só vem uns 15 segundos depois (medido).
    wait_up_to(40, || {
        (matches!(a.test_route(&pair.b_key, true), Ok(RouteTest::ReadyDirect))
            && route() == Some("direct"))
        .then_some(())
    });
    // A internet não ensina um endereço local.
    assert_eq!(stored(a, &pair.b_key).address, "");

    // O caminho leva mais do que mensagens curtas.
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let source = root.join("foto.bin");
    let payload: Vec<u8> = (0..900_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(&source, &payload).unwrap();
    let received = root.join("recebidos");
    std::fs::create_dir(&received).unwrap();
    assert_eq!(a.send_files(&pair.b_key, vec![source]).unwrap(), 1);
    let job = wait_for(|| b.status().unwrap().transfers.into_iter().next());
    b.transfer_decide(&job.id, Some(received.clone())).unwrap();
    wait_for(|| {
        let history = b.status().unwrap().transfer_history;
        history.into_iter().find(|item| item.state == "complete")
    });
    assert_eq!(std::fs::read(received.join("foto.bin")).unwrap(), payload);

    lan(a, &pair.b_key, &pair.b_lan);
    lan(b, &pair.a_key, &pair.a_lan);
    uses(a, &pair.b_key, Kind::Local);
    assert_eq!(route(), Some("local"));
}

#[test]
fn a_route_that_is_down_or_not_accepted_gives_way_to_the_internet() {
    let pair = Pair::new(true);
    let (a, b) = (&pair.a, &pair.b);
    pair.agree();

    // O PC autoriza a rota privada, mas o Mac não: ela conecta e é recusada.
    let private = |connect: &Connect| {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap().to_string();
        drop(socket);
        connect.set_private_listener(Some(address.clone())).unwrap();
        wait_for(|| {
            connect
                .status()
                .unwrap()
                .private_listener_ready
                .then_some(())
        });
        address
    };
    let b_private = private(b);
    a.set_private_endpoint(&pair.b_key, Some(b_private))
        .unwrap();
    pair.leave_home();
    assert!(matches!(
        a.test_route(&pair.b_key, false).unwrap(),
        RouteTest::NotAuthorized
    ));
    uses(a, &pair.b_key, Kind::Internet);
    let status = a.status().unwrap();
    assert_eq!(status.peers[0].route, Some("relay"));

    // Com a rota privada aceita dos dois lados, ela vem antes. Quando cai, a internet assume.
    let a_private = private(a);
    b.set_private_endpoint(&pair.a_key, Some(a_private))
        .unwrap();
    wait_for(|| {
        probe_soon(a, &pair.b_key);
        let state = a.state().unwrap();
        let (path, _) = state.reach.get(&pair.b_key)?.confirmed?;
        (path.kind() == Kind::Private).then_some(())
    });
    b.set_private_listener(None).unwrap();
    // Uma rota caída leva até 2 s, e a internet, até 14 s com a confirmação da identidade.
    wait_up_to(30, || {
        probe_soon(a, &pair.b_key);
        let state = a.state().unwrap();
        let (path, _) = state.reach.get(&pair.b_key)?.confirmed?;
        (path.kind() == Kind::Internet).then_some(())
    });
}

#[test]
fn withdrawing_or_revoking_cuts_the_internet_at_once() {
    let pair = Pair::new(true);
    let (a, b) = (&pair.a, &pair.b);
    pair.agree();
    pair.leave_home();
    uses(a, &pair.b_key, Kind::Internet);
    uses(b, &pair.a_key, Kind::Internet);

    // Retirar só a internet mantém o pareamento.
    b.allow_internet(&pair.a_key, false).unwrap();
    probe_soon(a, &pair.b_key);
    lost(a, &pair.b_key);
    assert!(a.is_paired(&pair.b_key) && b.is_paired(&pair.a_key));
    {
        // Sem resposta não é revogação, e nada é apagado por causa disso.
        let state = a.state().unwrap();
        let reach = &state.reach[&pair.b_key];
        assert!(!reach.trust_revoked && !reach.identity_changed);
    }
    b.allow_internet(&pair.a_key, true).unwrap();
    wait_for(|| {
        probe_soon(a, &pair.b_key);
        let state = a.state().unwrap();
        state.reach.get(&pair.b_key)?.confirmed.map(|_| ())
    });

    // Uma conversa aberta cai junto com o pareamento.
    let (live, peer) = {
        let state = a.state().unwrap();
        (
            state.running.clone().unwrap(),
            store::find(&state.db, &pair.b_key).unwrap().unwrap(),
        )
    };
    let id = Id::of(&[B; 32]);
    let mut open = Connect::dial(&live, &peer, Candidate::Internet(id)).unwrap();
    b.revoke(&pair.a_key).unwrap();
    assert!(open.receive::<Frame<Reply>>(None).is_err());
    assert!(Connect::dial(&live, &peer, Candidate::Internet(id)).is_err());
    probe_soon(a, &pair.b_key);
    lost(a, &pair.b_key);

    // De volta à rede local, o outro lado fica sabendo.
    lan(a, &pair.b_key, &pair.b_lan);
    wait_for(|| {
        probe_soon(a, &pair.b_key);
        let state = a.state().unwrap();
        state.reach.get(&pair.b_key)?.trust_revoked.then_some(())
    });
}

#[test]
fn the_internet_never_replaces_the_pairing_key_or_starts_a_pairing() {
    let pair = Pair::new(true);
    let (a, b) = (&pair.a, &pair.b);
    pair.agree();
    pair.leave_home();
    uses(a, &pair.b_key, Kind::Internet);
    let live = a.state().unwrap().running.clone().unwrap();
    let net = || live.internet.lock().unwrap().as_ref().unwrap().net();
    let id = Id::of(&[B; 32]);
    let ask = |tls: &Tls, operation: Operation| {
        let mut channel = tls.dial_over(net().dial(id).unwrap(), &pair.b_key)?;
        let request = Frame::new(
            Uuid::new_v4().to_string(),
            Request {
                from: live.hello.clone(),
                operation,
            },
        );
        channel.send(&request)?;
        channel
            .receive::<Frame<Reply>>(None)
            .map(|reply| reply.body)
    };

    assert!(ask(&live.tls, Operation::Pair).is_err());
    // O identificador do transporte também não troca o próprio endereço por ali.
    assert!(ask(&live.tls, Operation::Internet { address: None }).is_err());
    assert!(stored(b, &pair.a_key).internet.id.is_some());

    // O transporte certo com outra chave do Connect não passa por ninguém.
    let impostor = Tls::new(&material()).unwrap();
    assert!(matches!(
        ask(&impostor, Operation::Presence),
        Ok(Reply::Rejected) | Err(_)
    ));
    // E quem atende precisa ter a chave do pareamento esperado.
    let other = Tls::new(&material()).unwrap().fingerprint.clone();
    assert!(live.tls.dial_over(net().dial(id).unwrap(), &other).is_err());
}

#[test]
fn a_server_needs_consent_and_must_be_the_same_on_both_sides() {
    let pair = Pair::new(true);
    let (a, b) = (&pair.a, &pair.b);
    let refused =
        |server: &str, accepted: bool| a.set_internet_server(Some(server), accepted).unwrap_err();
    assert_eq!(
        refused(&pair.relay.url, false).kind(),
        io::ErrorKind::PermissionDenied
    );
    assert!(is_shared_server(&refused(
        "https://use1-1.relay.n0.iroh.link",
        true
    )));
    for server in ["http://casa.example", "casa", "https://eu@casa.example", ""] {
        assert_eq!(refused(server, true).kind(), io::ErrorKind::InvalidInput);
    }
    assert!(a.enable_internet(true).is_err());
    assert!(!a.state().unwrap().internet.enabled);

    pair.agree();
    a.set_internet_server(Some("https://outro.example"), true)
        .unwrap();
    assert_eq!(peer_state(a, &pair.b_key), "otherServer");
    assert!(matches!(
        a.test_route(&pair.b_key, true).unwrap(),
        RouteTest::NotConfigured
    ));
    // O outro lado é avisado e também para de tentar.
    wait_for(|| {
        probe_soon(a, &pair.b_key);
        (peer_state(b, &pair.a_key) == "otherServer").then_some(())
    });

    assert!(a.use_peer_server(&pair.b_key, false).is_err());
    a.use_peer_server(&pair.b_key, true).unwrap();
    assert_eq!(peer_state(a, &pair.b_key), "ready");

    // Desligar para tudo e esquece o endereço. Os pares ficam.
    b.set_internet_server(None, true).unwrap();
    let view = serde_json::to_value(Connect::internet_view(&b.state().unwrap())).unwrap();
    assert_eq!(view["state"], "off");
    assert!(view["server"].is_null());
    wait_for(|| {
        let live = b.state().unwrap().running.clone().unwrap();
        let off = live.internet.lock().unwrap().is_none();
        off.then_some(())
    });
    assert!(b.is_paired(&pair.a_key));
}

#[test]
fn the_screen_is_seen_over_the_internet_and_ends_when_that_route_is_withdrawn() {
    use crate::remote::{fake::Lab, password::Secret, viewer::Viewer, wire};
    let pair = Pair::new(true);
    let (a, b) = (&pair.a, &pair.b);
    let lab = Lab::new();
    let host = lab.host(b.remote_journal());
    b.serve_remote_with(host.clone());
    pair.agree();
    let view = wire::Permission {
        view: true,
        ..Default::default()
    };
    b.allow_remote(&pair.a_key, view).unwrap();
    let secret = Secret::new("varanda-azul-42");
    b.set_unattended(&pair.a_key, Some((None, &secret)))
        .unwrap();
    pair.leave_home();
    uses(a, &pair.b_key, Kind::Internet);

    let frames = Arc::new(AtomicUsize::new(0));
    let seen = frames.clone();
    let viewer = Viewer::default();
    let ask = wire::Ask {
        control: false,
        audio: false,
        resume: None,
        password: Some(secret),
    };
    let answer = viewer
        .open(
            Arc::new(a.clone()),
            &pair.b_key,
            ask,
            Arc::new(move |packet| {
                seen.fetch_add((packet[0] == wire::VIDEO) as usize, Ordering::SeqCst);
                true
            }),
        )
        .unwrap();
    assert!(matches!(answer, wire::Answer::Started { .. }));
    wait_for(|| (frames.load(Ordering::SeqCst) > 20).then_some(()));

    b.allow_internet(&pair.a_key, false).unwrap();
    wait_for(|| (lab.quiet() && host.active().is_none()).then_some(()));
    viewer.close();
    wait_for(|| (!viewer.busy()).then_some(()));
}
