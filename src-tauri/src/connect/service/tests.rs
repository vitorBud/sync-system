use super::*;

mod away;
mod games;
mod guard;
mod hostile;
mod remote;
mod storage;
mod workspace;

#[cfg(windows)]
fn peer(directory: &PathBuf, id: &str, name: &str) -> Connect {
    fixture_peer(directory, id, name, None)
}

#[cfg(windows)]
fn fixture_peer(
    directory: &PathBuf,
    id: &str,
    name: &str,
    memory: Option<MemoryService>,
) -> Connect {
    let connect = Connect::open(
        directory.clone(),
        Arc::new(|| {}),
        memory,
        Events::default(),
    )
    .unwrap();
    connect.enable_on(id, name, true, false).unwrap();
    connect
}

pub(crate) fn isolated_peer(directory: &std::path::Path, name: &str) -> Connect {
    isolated_peer_with_index(directory, name, None)
}

pub(crate) fn isolated_peer_with_index(
    directory: &std::path::Path,
    name: &str,
    memory: Option<MemoryService>,
) -> Connect {
    let material =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    peer_with_identity(directory, name, memory, &Uuid::new_v4().to_string(), || {
        Tls::new(material.as_ref())
    })
}

pub(super) fn peer_with_identity(
    directory: &std::path::Path,
    name: &str,
    memory: Option<MemoryService>,
    installation: &str,
    identity: impl FnOnce() -> io::Result<Tls>,
) -> Connect {
    let connect = Connect::open(
        directory.to_owned(),
        Arc::new(|| {}),
        memory,
        Events::default(),
    )
    .unwrap();
    connect
        .enable_with(installation, name, true, false, |_, _| identity())
        .unwrap();
    connect
}

pub(crate) fn key_of(connect: &Connect) -> String {
    let state = connect.state().unwrap();
    state.running.as_ref().unwrap().tls.fingerprint.clone()
}

pub(crate) fn pair(a: &Connect, b: &Connect) {
    a.ask_pair(None, b.status().unwrap().address).unwrap();
    let left = wait_for(|| a.status().unwrap().pairings.into_iter().next());
    let right = wait_for(|| b.status().unwrap().pairings.into_iter().next());
    let code = a.pairing_code(&left.id).unwrap();
    a.decide(&left.id, Some(&code)).unwrap();
    b.decide(&right.id, Some(&code)).unwrap();
    let (a_key, b_key) = (key_of(a), key_of(b));
    // O disco de uma máquina de testes pode demorar. O prazo do pareamento é maior do que este.
    let end = Instant::now() + Duration::from_secs(40);
    while !(a.is_paired(&b_key) && b.is_paired(&a_key)) {
        let issue = |agent: &Connect| agent.state().unwrap().issue;
        assert!(
            Instant::now() < end && issue(a).is_none() && issue(b).is_none(),
            "pareamento não concluiu: {:?} e {:?}",
            (a.is_paired(&b_key), issue(a)),
            (b.is_paired(&a_key), issue(b)),
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Autoriza `reader` a receber tudo o que `owner` tem e espera a primeira cópia chegar.
pub(crate) fn share_everything(owner: &Connect, reader: &Connect) {
    let (owner_key, reader_key) = (key_of(owner), key_of(reader));
    let (_, choices) = owner.sharing(&reader_key).unwrap();
    let scopes = |choices: Vec<shared::Choice>| choices.into_iter().map(|choice| choice.scope);
    let grant = Grant {
        categories: [
            shared::Category::Files,
            shared::Category::Projects,
            shared::Category::Continuity,
        ]
        .into(),
        folders: scopes(choices.folders).collect(),
        projects: scopes(choices.projects).collect(),
    };
    owner.save_sharing(&reader_key, &grant).unwrap();
    owner.sync_now(&reader_key).unwrap();
    wait_for(|| {
        let copies = reader.copies(Some(&owner_key), shared::Category::Files, "");
        (!copies.unwrap().is_empty()).then_some(())
    });
}

pub(crate) fn let_assistant_use(owner: &Connect, reader: &Connect, allowed: bool) {
    let (owner_key, reader_key) = (key_of(owner), key_of(reader));
    owner.allow_assistant(&reader_key, allowed).unwrap();
    wait_for(|| {
        probe_soon(owner, &reader_key);
        (reader.assistant_owners().unwrap().contains(&owner_key) == allowed).then_some(())
    });
}

pub(crate) fn close(peer: &Connect) {
    let _ = peer.stop(false);
}

pub(crate) fn turn_off(peer: &Connect, reader: &Connect) {
    let key = key_of(peer);
    peer.stop(false).unwrap();
    wait_for(|| {
        probe_soon(reader, &key);
        let peers = reader.peer_summaries().unwrap();
        peers
            .iter()
            .any(|peer| peer.fingerprint == key && !peer.responding)
            .then_some(())
    });
}

fn probe_soon(agent: &Connect, key: &str) {
    if let Some(reach) = agent.state().unwrap().reach.get_mut(key) {
        reach.next = Instant::now();
    }
}

#[track_caller]
pub(crate) fn wait_for<T>(condition: impl FnMut() -> Option<T>) -> T {
    wait_up_to(12, condition)
}

/// Para quando os prazos do próprio Connect, somados, passam da espera comum.
#[track_caller]
fn wait_up_to<T>(seconds: u64, mut condition: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(value) = condition() {
            return value;
        }
        assert!(Instant::now() < end, "Connect condition timed out");
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn paired_memory_and_files_use_the_private_listener_then_prefer_lan_again() {
    let home = tempfile::tempdir().unwrap();
    let traveller = tempfile::tempdir().unwrap();
    // The macOS temporary folder is behind a link, which transfers refuse on purpose.
    let home_root = home.path().canonicalize().unwrap();
    let traveller_root = traveller.path().canonicalize().unwrap();
    let profile = home_root.join("profile");
    let folder = profile.join("documents");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("relatorio-anywhere.txt");
    let payload = vec![0xac; 150_000];
    std::fs::write(&file, &payload).unwrap();
    let index =
        crate::memory::connect_test_index(&folder, profile, home.path().join("memory")).unwrap();
    let a = isolated_peer_with_index(&home.path().join("connect"), "PC Gamer", Some(index));
    let b = isolated_peer(traveller.path(), "MacBook");
    let signature = |connect: &Connect| {
        connect
            .state()
            .unwrap()
            .running
            .as_ref()
            .unwrap()
            .tls
            .fingerprint
            .clone()
    };
    let a_key = signature(&a);
    let b_key = signature(&b);
    let a_lan = a.status().unwrap().address.unwrap();
    let b_lan = b.status().unwrap().address.unwrap();
    b.ask_pair(None, Some(a_lan.clone())).unwrap();
    let left = wait_for(|| a.status().unwrap().pairings.into_iter().next());
    let right = wait_for(|| b.status().unwrap().pairings.into_iter().next());
    let code = a.pairing_code(&left.id).unwrap();
    assert_eq!(code, b.pairing_code(&right.id).unwrap());
    a.decide(&left.id, Some(&code)).unwrap();
    b.decide(&right.id, Some(&code)).unwrap();
    let private_address = |connect: &Connect| {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap().to_string();
        drop(socket);
        connect.set_private_listener(Some(address.clone())).unwrap();
        address
    };
    let a_private = private_address(&a);
    let b_private = private_address(&b);
    wait_for(|| {
        (a.status().unwrap().private_listener_ready && b.status().unwrap().private_listener_ready)
            .then_some(())
    });
    a.set_private_endpoint(&b_key, Some(b_private.clone()))
        .unwrap();
    b.set_private_endpoint(&a_key, Some(a_private.clone()))
        .unwrap();

    let lan_to = |agent: &Connect, key: &str, address: &str| {
        let mut state = agent.state().unwrap();
        let mut peer = store::find(&state.db, key).unwrap().unwrap();
        peer.address = address.to_owned();
        store::seen(&state.db, &peer).unwrap();
        if let Some(reach) = state.reach.get_mut(key) {
            reach.next = Instant::now();
        }
    };
    let confirmed = |agent: &Connect, key: &str, kind: Kind| {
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
    };
    confirmed(&a, &b_key, Kind::Local);
    confirmed(&b, &a_key, Kind::Local);
    wait_for(|| {
        (a.state().unwrap().inflight.is_empty() && b.state().unwrap().inflight.is_empty())
            .then_some(())
    });
    lan_to(&a, &b_key, "");
    lan_to(&b, &a_key, "");
    confirmed(&a, &b_key, Kind::Private);
    confirmed(&b, &a_key, Kind::Private);
    assert_eq!(
        store::find(&b.state().unwrap().db, &a_key)
            .unwrap()
            .unwrap()
            .address,
        ""
    );
    assert_eq!(b.status().unwrap().peers[0].name, "PC Gamer");

    let (_, choices) = a.sharing(&b_key).unwrap();
    let mut grant = Grant::default();
    grant.categories.insert(shared::Category::Files);
    grant.folders.insert(choices.folders[0].scope.clone());
    a.save_sharing(&b_key, &grant).unwrap();
    b.check_now(&a_key).unwrap();
    let has_record = || {
        let query = Search {
            term: "relatorio-anywhere.txt".into(),
            fingerprint: Some(a_key.clone()),
            category: None,
            offset: 0,
        };
        let result = serde_json::to_value(b.search(query).unwrap()).unwrap();
        !result["hits"].as_array().unwrap().is_empty()
    };
    wait_for(|| has_record().then_some(()));

    let source = tempfile::tempdir().unwrap();
    let unpaired = isolated_peer(source.path(), "Sem pareamento");
    let identity = unpaired.state().unwrap().running.clone().unwrap();
    let mut connection = identity
        .tls
        .dial(a_private.parse().unwrap(), Some(&a_key))
        .unwrap();
    let id = Uuid::new_v4().to_string();
    connection
        .send(&Frame::new(
            id.clone(),
            Request {
                from: identity.hello.clone(),
                operation: Operation::Presence,
            },
        ))
        .unwrap();
    let reply: Frame<Reply> = connection.receive(None).unwrap();
    assert!(reply.matches(&id) && matches!(reply.body, Reply::Rejected));
    b.ask_pair(None, Some(a_private)).unwrap();
    wait_for(|| (!b.status().unwrap().pairing_connecting).then_some(()));
    assert!(a.status().unwrap().pairings.is_empty());

    assert_eq!(a.send_files(&b_key, vec![file]).unwrap(), 1);
    let job = wait_for(|| b.status().unwrap().transfers.into_iter().next());
    let inbox = traveller_root.join("inbox");
    std::fs::create_dir(&inbox).unwrap();
    b.transfer_decide(&job.id, Some(inbox.clone())).unwrap();
    wait_for(|| {
        b.status()
            .unwrap()
            .transfer_history
            .into_iter()
            .find(|item| item.state == "complete")
    });
    assert_eq!(
        std::fs::read(inbox.join("relatorio-anywhere.txt")).unwrap(),
        payload
    );

    lan_to(&b, &a_key, &a_lan);
    lan_to(&a, &b_key, &b_lan);
    confirmed(&b, &a_key, Kind::Local);
    confirmed(&a, &b_key, Kind::Local);
    assert_eq!(b.status().unwrap().peers.len(), 1);
    assert!(has_record());

    a.stop(false).unwrap();
    b.check_now(&a_key).unwrap();
    wait_for(|| (b.status().unwrap().peers[0].state == "offline").then_some(()));
    assert!(has_record());
    b.revoke(&a_key).unwrap();
    assert!(!has_record());
    assert!(b.status().unwrap().peers.is_empty());
    unpaired.stop(true).unwrap();
    b.stop(true).unwrap();
}

#[test]
fn both_platform_roles_find_initial_and_new_nested_files_through_the_shared_index() {
    use crate::memory::{connect_test_file_change, connect_test_index};
    let fixture = |name: &str, report: &str| {
        let storage = tempfile::tempdir().unwrap();
        let home = storage.path().join("profile");
        let scope = home.join("Desktop");
        let nested = scope.join("Sync fixture");
        std::fs::create_dir_all(&nested).unwrap();
        let nested = nested.canonicalize().unwrap();
        std::fs::write(nested.join(report), b"test metadata only").unwrap();
        for i in 0..58 {
            std::fs::write(nested.join(format!("filler-{i}.txt")), b"fixture").unwrap();
        }
        let memory = connect_test_index(&scope, home, storage.path().join("memory")).unwrap();
        let agent =
            isolated_peer_with_index(&storage.path().join("connect"), name, Some(memory.clone()));
        let address = agent.status().unwrap().address.unwrap();
        let fingerprint = agent
            .state()
            .unwrap()
            .running
            .as_ref()
            .unwrap()
            .tls
            .fingerprint
            .clone();
        (storage, nested, memory, agent, address, fingerprint)
    };
    let (_windows, win_folder, win_memory, win, _, win_key) =
        fixture("Windows", "teste-windows.txt");
    let (mac_storage, mac_folder, mac_memory, mac, mac_address, mac_key) =
        fixture("macOS", "teste-mac.txt");
    win.ask_pair(None, Some(mac_address)).unwrap();
    let left = wait_for(|| win.status().unwrap().pairings.into_iter().next());
    let right = wait_for(|| mac.status().unwrap().pairings.into_iter().next());
    let code = win.pairing_code(&left.id).unwrap();
    win.decide(&left.id, Some(&code)).unwrap();
    mac.decide(&right.id, Some(&code)).unwrap();
    wait_for(|| {
        (win.status().unwrap().peers.len() == 1 && mac.status().unwrap().peers.len() == 1)
            .then_some(())
    });

    for (origin, target) in [(&win, &mac_key), (&mac, &win_key)] {
        let (_, choices) = origin.sharing(target).unwrap();
        let grant = Grant {
            categories: [shared::Category::Files].into_iter().collect(),
            folders: [choices.folders[0].scope.clone()].into_iter().collect(),
            ..Grant::default()
        };
        origin.save_sharing(target, &grant).unwrap();
        origin.sync_now(target).unwrap();
    }

    let query = |term: &str, key: Option<&str>| Search {
        term: term.into(),
        fingerprint: key.map(str::to_owned),
        category: Some(shared::Category::Files),
        offset: 0,
    };
    let contains = |destination: &Connect, term: &str, key: Option<&str>| {
        !serde_json::to_value(destination.search(query(term, key)).unwrap()).unwrap()["hits"]
            .as_array()
            .unwrap()
            .is_empty()
    };
    wait_for(|| {
        (contains(&mac, "teste-windows.txt", None)
            && contains(&win, "teste-mac.txt", Some(&mac_key)))
        .then_some(())
    });
    assert!(!contains(&mac, "teste-mac.txt", Some(&win_key)));
    wait_for(|| {
        let win = serde_json::to_value(win.status().unwrap()).unwrap();
        let mac = serde_json::to_value(mac.status().unwrap()).unwrap();
        (&win["peers"][0]["sync"]["sentRecords"] == 59
            && &mac["peers"][0]["sync"]["sentRecords"] == 59)
            .then_some(())
    });

    let win_new = win_folder.join("novo-windows.txt");
    let mac_new = mac_folder.join("novo-mac.txt");
    for (file, memory) in [(&win_new, &win_memory), (&mac_new, &mac_memory)] {
        std::fs::write(file, b"indexed after pairing").unwrap();
        assert!(connect_test_file_change(memory, file).unwrap());
    }
    // Um pedido feito durante uma consulta em andamento se perde quando ela termina.
    let pull = || {
        probe_soon(&mac, &win_key);
        probe_soon(&win, &mac_key);
    };
    wait_for(|| {
        pull();
        (contains(&mac, "novo-windows.txt", Some(&win_key)) && contains(&win, "novo-mac.txt", None))
            .then_some(())
    });
    let reopened = store::open(&mac_storage.path().join("connect")).unwrap();
    assert!(!serde_json::to_value(
        shared::search(&reopened, query("novo-windows.txt", Some(&win_key))).unwrap()
    )
    .unwrap()["hits"]
        .as_array()
        .unwrap()
        .is_empty());

    mac.clear_received(&win_key).unwrap();
    assert!(!contains(&mac, "novo-windows.txt", Some(&win_key)));
    mac.sync_now(&win_key).unwrap();
    wait_for(|| contains(&mac, "novo-windows.txt", Some(&win_key)).then_some(()));

    let renamed = win_folder.join("renomeado-windows.txt");
    std::fs::rename(&win_new, &renamed).unwrap();
    for file in [&win_new, &renamed] {
        connect_test_file_change(&win_memory, file).unwrap();
    }
    wait_for(|| {
        pull();
        (contains(&mac, "renomeado-windows.txt", Some(&win_key))
            && !contains(&mac, "novo-windows.txt", Some(&win_key)))
        .then_some(())
    });
    std::fs::remove_file(&renamed).unwrap();
    connect_test_file_change(&win_memory, &renamed).unwrap();
    wait_for(|| {
        pull();
        (!contains(&mac, "renomeado-windows.txt", Some(&win_key))).then_some(())
    });
    assert!(contains(&mac, "teste-windows.txt", Some(&win_key)));

    // A storage failure in the origin must not look like a revocation to the peer.
    let gap = |agent: &Connect| {
        serde_json::to_value(agent.status().unwrap()).unwrap()["peers"][0]["sync"]["shareGap"]
            .clone()
    };
    assert!(gap(&mac).is_null());
    let granted = mac.sharing(&win_key).unwrap().0;
    assert!(!granted.categories.is_empty());
    let rename = |from: &str, to: &str| {
        win.state()
            .unwrap()
            .db
            .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .unwrap();
    };
    rename("connect_peers", "connect_peers_offline");
    mac.state().unwrap().receive_errors.clear();
    pull();
    wait_for(|| {
        mac.state()
            .unwrap()
            .receive_errors
            .contains_key(&win_key)
            .then_some(())
    });
    assert!(!mac.state().unwrap().reach[&win_key].trust_revoked);
    assert_eq!(mac.sharing(&win_key).unwrap().0, granted);
    assert!(contains(&mac, "teste-windows.txt", Some(&win_key)));
    rename("connect_peers_offline", "connect_peers");
    pull();
    wait_for(|| (!mac.state().unwrap().receive_errors.contains_key(&win_key)).then_some(()));

    let without_folder = Grant {
        categories: granted.categories.clone(),
        ..Grant::default()
    };
    mac.save_sharing(&win_key, &without_folder).unwrap();
    assert_eq!(gap(&mac), "noFolder");
}

#[cfg(windows)]
#[test]
fn loopback_pairing_requires_both_codes_and_authenticates_persisted_trust() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let a_id = Uuid::new_v4().to_string();
    let b_id = Uuid::new_v4().to_string();
    let home = a_dir.path().join("profile");
    let indexed = home.join("documents");
    std::fs::create_dir_all(&indexed).unwrap();
    let indexed_file = indexed.join("edital.txt");
    std::fs::write(&indexed_file, b"indexed content").unwrap();
    let memory =
        crate::memory::connect_test_index(&indexed, home, a_dir.path().join("memory")).unwrap();
    let a = fixture_peer(
        &a_dir.path().to_owned(),
        &a_id,
        "Fixture A",
        Some(memory.clone()),
    );
    let b = peer(&b_dir.path().to_owned(), &b_id, "Fixture B");
    let address = b.status().unwrap().address.unwrap();
    let a_key = a
        .state()
        .unwrap()
        .running
        .as_ref()
        .unwrap()
        .tls
        .fingerprint
        .clone();
    let b_key = b
        .state()
        .unwrap()
        .running
        .as_ref()
        .unwrap()
        .tls
        .fingerprint
        .clone();
    assert_ne!(a_key, b_key);
    let request_pairing = || {
        a.ask_pair(None, Some(address.clone())).unwrap();
        let left = wait_for(|| a.status().unwrap().pairings.into_iter().next());
        let right = wait_for(|| b.status().unwrap().pairings.into_iter().next());
        assert_eq!(
            a.pairing_code(&left.id).unwrap(),
            b.pairing_code(&right.id).unwrap()
        );
        assert!(
            serde_json::to_value(a.status().unwrap()).unwrap()["pairings"][0]
                .get("code")
                .is_none()
        );
        assert!(!left.incoming && right.incoming);
        (left, right)
    };
    let (left, _) = request_pairing();
    assert!(a.decide(&left.id, Some("invalid")).is_err());
    wait_for(|| {
        let left = a.status().unwrap();
        (left.pairings.is_empty()
            && !left.pairing_connecting
            && b.status().unwrap().pairings.is_empty())
        .then_some(())
    });
    assert!(a.status().unwrap().peers.is_empty() && b.status().unwrap().peers.is_empty());
    let (left, right) = request_pairing();
    a.decide(&left.id, Some(&a.pairing_code(&left.id).unwrap()))
        .unwrap();
    assert!(a.pairing_code(&left.id).is_err());
    assert!(a.status().unwrap().peers.is_empty());
    b.decide(&right.id, Some(&b.pairing_code(&right.id).unwrap()))
        .unwrap();
    wait_for(|| {
        let state = a.status().unwrap();
        (state
            .peers
            .first()
            .is_some_and(|peer| peer.state == "online")
            && b.status().unwrap().peers.len() == 1)
            .then_some(())
    });
    a.stop(false).unwrap();
    drop(a);
    let a = fixture_peer(
        &a_dir.path().to_owned(),
        &a_id,
        "Fixture A",
        Some(memory.clone()),
    );
    assert_eq!(
        a.state().unwrap().running.as_ref().unwrap().tls.fingerprint,
        a_key
    );
    wait_for(|| {
        a.status()
            .unwrap()
            .peers
            .first()
            .filter(|p| p.state == "online")
            .map(|p| p.name.clone())
    });
    let (_, choices) = a.sharing(&b_key).unwrap();
    let mut grant = Grant::default();
    grant.categories.insert(shared::Category::Files);
    grant.folders.insert(choices.folders[0].scope.clone());
    a.save_sharing(&b_key, &grant).unwrap();
    let item = memory.export_shared(&grant).unwrap().1.remove(0);
    let force_pull = || {
        if let Some(reach) = b.state().unwrap().reach.get_mut(&a_key) {
            reach.next = Instant::now();
        }
    };
    force_pull();
    wait_for(|| {
        shared::received_file(&b.state().unwrap().db, &a_key, &item.id, item.revision)
            .unwrap()
            .then_some(())
    });
    assert!(b
        .request_file(&a_key, item.id.clone(), item.revision)
        .unwrap());
    assert!(!b
        .request_file(&a_key, item.id.clone(), item.revision)
        .unwrap());
    let request = wait_for(|| a.status().unwrap().file_requests.into_iter().next());
    assert!(a.status().unwrap().transfers.is_empty());
    assert_eq!(request.title, "edital.txt");
    assert!(a.respond_file_request(&request.id, true).unwrap());
    let requested = wait_for(|| {
        b.status()
            .unwrap()
            .transfers
            .into_iter()
            .find(|job| job.name == "edital.txt")
    });
    assert_eq!(requested.state, "awaitingDestination");
    b.transfer_decide(&requested.id, None).unwrap();
    wait_for(|| {
        a.status()
            .unwrap()
            .transfer_history
            .into_iter()
            .find(|job| job.name == "edital.txt")
    });
    assert!(b
        .request_file(&a_key, item.id.clone(), item.revision)
        .unwrap());
    let stale = wait_for(|| a.status().unwrap().file_requests.into_iter().next());
    std::fs::write(&indexed_file, b"updated fixture file").unwrap();
    assert!(!a.respond_file_request(&stale.id, true).unwrap());
    a.save_sharing(&b_key, &Grant::default()).unwrap();
    force_pull();
    wait_for(|| {
        (!shared::received_file(&b.state().unwrap().db, &a_key, &item.id, item.revision).unwrap())
            .then_some(())
    });
    let source = a_dir.path().join("sample.txt");
    let payload = vec![0x5a; 140_000];
    std::fs::write(&source, &payload).unwrap();
    let destination = b_dir.path().join("inbox");
    std::fs::create_dir(&destination).unwrap();
    let original = destination.join("sample.txt");
    std::fs::write(&original, b"keep me").unwrap();
    let offer = || {
        assert_eq!(a.send_files(&b_key, vec![source.clone()]).unwrap(), 1);
        wait_for(|| {
            b.status()
                .unwrap()
                .transfers
                .into_iter()
                .find(|transfer| transfer.state == "awaitingDestination")
        })
    };
    let received = offer();
    b.transfer_decide(&received.id, Some(destination.clone()))
        .unwrap();
    let result = wait_for(|| {
        b.status()
            .unwrap()
            .transfer_history
            .into_iter()
            .find(|item| item.id == received.id)
    });
    assert_eq!(result.state, "complete");
    assert_eq!(std::fs::read(&original).unwrap(), b"keep me");
    assert_eq!(
        std::fs::read(destination.join("sample (1).txt")).unwrap(),
        payload
    );
    assert_eq!(
        b.reveal_received(&received.id).unwrap(),
        std::fs::canonicalize(&destination).unwrap()
    );
    let declined = offer();
    b.transfer_decide(&declined.id, None).unwrap();
    wait_for(|| {
        b.status()
            .unwrap()
            .transfer_history
            .into_iter()
            .find(|item| item.id == declined.id && item.state == "declined")
    });
    assert_eq!(
        a.send_files(&b_key, vec![source.with_extension("missing")])
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotFound
    );
    let active = offer();
    a.revoke(&b_key).unwrap();
    wait_for(|| {
        a.status()
            .unwrap()
            .transfer_history
            .into_iter()
            .find(|item| item.state == "cancelled")
    });
    if b.transfer_decide(&active.id, None).is_ok() {
        wait_for(|| {
            b.status()
                .unwrap()
                .transfer_history
                .into_iter()
                .find(|item| item.id == active.id)
        });
    }
    assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 2);
    assert!(a.status().unwrap().peers.is_empty());
    let b_live = b.state().unwrap().running.clone().unwrap();
    let mut channel = b_live
        .tls
        .dial(
            a.status().unwrap().address.unwrap().parse().unwrap(),
            Some(&a_key),
        )
        .unwrap();
    let id = Uuid::new_v4().to_string();
    channel
        .send(&Frame::new(
            id.clone(),
            Request {
                from: b_live.hello.clone(),
                operation: Operation::Presence,
            },
        ))
        .unwrap();
    let received: Frame<Reply> = channel.receive(None).unwrap();
    assert!(received.matches(&id) && matches!(received.body, Reply::Rejected));
    a.stop(true).unwrap();
    b.stop(true).unwrap();
}

#[test]
fn malformed_or_remote_endpoints_do_not_authorize_a_peer() {
    let dir = tempfile::tempdir().unwrap();
    let app = isolated_peer(dir.path(), "Fixture");
    assert!(app.ask_pair(None, Some("1.1.1.1:443".into())).is_err());
    assert!(app.ask_pair(None, Some("127.0.0.1:0".into())).is_err());
    let live = app.state().unwrap().running.clone().unwrap();
    let address = app.status().unwrap().address.unwrap().parse().unwrap();
    assert!(live.tls.dial(address, Some(&"a".repeat(64))).is_err());
    let mut socket = live.tls.dial(address, Some(&live.tls.fingerprint)).unwrap();
    socket.send(&serde_json::json!({"id": "invalid", "version": 1, "body": {"operation": "unexpected"}})).unwrap();
    assert!(socket.receive::<Frame<Reply>>(None).is_err());
    assert!(app.status().unwrap().peers.is_empty());
    app.stop(true).unwrap();
}

#[test]
fn discovery_validates_datagrams_without_granting_trust() {
    let dir = tempfile::tempdir().unwrap();
    let app = isolated_peer(dir.path(), "Fixture");
    let live = app.state().unwrap().running.clone().unwrap();
    let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    receiver
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let target = receiver.local_addr().unwrap();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let key = "a".repeat(64);
    for (fingerprint, version, port) in [
        (&live.tls.fingerprint, 1, 1234),
        (&key, 999, 4321),
        (&key, 1, 0),
    ] {
        let packet = Announcement {
            protocol: protocol::MAGIC.into(),
            version,
            name: "Outro SYNC".into(),
            port,
            fingerprint: fingerprint.clone(),
        };
        sender
            .send_to(&serde_json::to_vec(&packet).unwrap(), target)
            .unwrap();
    }
    sender.send_to(b"invalid", target).unwrap();
    app.discover(&live, &receiver);
    let status = app.status().unwrap();
    assert_eq!(status.nearby.len(), 1);
    assert_eq!(
        status.nearby[0].address,
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, 4321)
    );
    assert!(!status.nearby[0].compatible && status.peers.is_empty());
    assert!(app.ask_pair(Some(key), None).is_err());
    app.stop(true).unwrap();
}

#[test]
fn pairing_recovers_after_a_refusal_and_waits_for_both_confirmations() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let a = isolated_peer(a_dir.path(), "PC");
    let b = isolated_peer(b_dir.path(), "Mac");
    let address = b.status().unwrap().address.unwrap();
    let request = || {
        a.ask_pair(None, Some(address.clone())).unwrap();
        assert_eq!(
            a.ask_pair(None, Some(address.clone())).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        let a_request = wait_for(|| a.status().unwrap().pairings.into_iter().next());
        let b_request = wait_for(|| b.status().unwrap().pairings.into_iter().next());
        assert_eq!(
            a.pairing_code(&a_request.id).unwrap(),
            b.pairing_code(&b_request.id).unwrap()
        );
        (a_request, b_request)
    };
    let (_, incoming) = request();
    b.decide(&incoming.id, None).unwrap();
    wait_for(|| {
        let left = a.status().unwrap();
        (left.issue == Some("O outro computador recusou o pareamento.")
            && left.pairings.is_empty()
            && !left.pairing_connecting
            && b.status().unwrap().pairings.is_empty())
        .then_some(())
    });
    assert!(a.status().unwrap().peers.is_empty() && b.status().unwrap().peers.is_empty());

    let (outgoing, incoming) = request();
    b.decide(&incoming.id, Some(&b.pairing_code(&incoming.id).unwrap()))
        .unwrap();
    assert!(a.status().unwrap().peers.is_empty() && b.status().unwrap().peers.is_empty());
    a.decide(&outgoing.id, Some(&a.pairing_code(&outgoing.id).unwrap()))
        .unwrap();
    wait_for(|| {
        let left = a.status().unwrap();
        let right = b.status().unwrap();
        (left
            .peers
            .first()
            .is_some_and(|peer| peer.state == "online")
            && right
                .peers
                .first()
                .is_some_and(|peer| peer.state == "online")
            && left.issue.is_none()
            && right.issue.is_none())
        .then_some(())
    });
    a.stop(true).unwrap();
    b.stop(true).unwrap();
}

#[test]
fn temporary_rejection_during_pairing_preserves_the_grant() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let a = isolated_peer(a_dir.path(), "PC");
    let b = isolated_peer(b_dir.path(), "Mac");
    let local = a.state().unwrap().running.clone().unwrap();
    let remote = b.state().unwrap().running.clone().unwrap();
    let peer = Peer {
        fingerprint: remote.tls.fingerprint.clone(),
        installation: remote.hello.installation.clone(),
        name: remote.hello.name.clone(),
        address: remote.address.to_string(),
        last_seen: None,
        private_endpoint: None,
        previous: None,
        internet: Default::default(),
    };
    let mut grant = Grant::default();
    grant.categories.insert(shared::Category::Applications);
    {
        let mut state = a.state().unwrap();
        store::remember(&mut state.db, &peer).unwrap();
        shared::save_grant(&mut state.db, &peer.fingerprint, &grant).unwrap();
        state.reach.insert(
            peer.fingerprint.clone(),
            Reachability {
                next: Instant::now() + PAIR_SETTLING,
                seen: None,
                failures: 0,
                identity_changed: false,
                trust_revoked: false,
                syncing_until: None,
                pairing_until: Some(Instant::now() + PAIR_SETTLING),
                route: None,
                confirmed: None,
            },
        );
    }
    let paths = [Candidate::Local(remote.address)];
    a.probe(
        &local,
        peer.clone(),
        &paths,
        false,
        Arc::new(AtomicBool::new(false)),
    );
    {
        let mut state = a.state().unwrap();
        assert_eq!(
            shared::read_grant(&state.db, &peer.fingerprint).unwrap().0,
            grant
        );
        let reach = state.reach.get_mut(&peer.fingerprint).unwrap();
        assert!(!reach.trust_revoked);
        reach.pairing_until = Some(Instant::now() - Duration::from_millis(1));
        reach.next = Instant::now() + PAIR_SETTLING;
    }
    a.probe(
        &local,
        peer.clone(),
        &paths,
        false,
        Arc::new(AtomicBool::new(false)),
    );
    let state = a.state().unwrap();
    assert!(state.reach[&peer.fingerprint].trust_revoked);
    assert_eq!(
        shared::read_grant(&state.db, &peer.fingerprint).unwrap().0,
        Grant::default()
    );
    drop(state);
    a.stop(true).unwrap();
    b.stop(true).unwrap();
}

#[test]
fn a_0_2_3_peer_keeps_pairing_permissions_and_copies_and_gains_features_after_updating() {
    let old_storage = tempfile::tempdir().unwrap();
    let new_storage = tempfile::tempdir().unwrap();
    let home = old_storage.path().join("profile");
    let folder = home.join("documents");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    std::fs::write(folder.join("relatorio-antigo.txt"), b"fixture").unwrap();
    let memory =
        crate::memory::connect_test_index(&folder, home, old_storage.path().join("memory"))
            .unwrap();
    let material =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let installation = Uuid::new_v4().to_string();
    let directory = old_storage.path().join("connect");
    let old = peer_with_identity(
        &directory,
        "Avell",
        Some(memory.clone()),
        &installation,
        || Tls::legacy(material.as_ref()),
    );
    let new = isolated_peer(new_storage.path(), "MacBook");
    let (old_key, new_key) = (key_of(&old), key_of(&new));
    pair(&new, &old);

    let (_, choices) = old.sharing(&new_key).unwrap();
    let grant = Grant {
        categories: [shared::Category::Files].into_iter().collect(),
        folders: [choices.folders[0].scope.clone()].into_iter().collect(),
        ..Grant::default()
    };
    old.save_sharing(&new_key, &grant).unwrap();
    let found = || {
        let page = new
            .search(Search {
                term: "relatorio-antigo.txt".into(),
                fingerprint: Some(old_key.clone()),
                category: None,
                offset: 0,
            })
            .unwrap();
        !serde_json::to_value(page).unwrap()["hits"]
            .as_array()
            .unwrap()
            .is_empty()
    };
    probe_soon(&new, &old_key);
    wait_for(|| found().then_some(()));

    // A versão antiga é reconhecida pelo handshake, sem receber uma operação que não conhece.
    let known = |agent: &Connect, key: &str| agent.state().unwrap().features.get(key).cloned();
    assert!(matches!(known(&new, &old_key), Some(Known::Legacy)));
    wait_for(|| matches!(known(&old, &new_key), Some(Known::Legacy)).then_some(()));
    let state = new.state().unwrap();
    assert!(!state.reach[&old_key].trust_revoked && !state.reach[&old_key].identity_changed);
    drop(state);

    // O mesmo computador atualizado, com a mesma identidade e o mesmo banco.
    old.stop(false).unwrap();
    drop(old);
    let updated = peer_with_identity(&directory, "Avell", Some(memory), &installation, || {
        Tls::new(material.as_ref())
    });
    assert_eq!(key_of(&updated), old_key);
    assert_eq!(updated.sharing(&new_key).unwrap().0, grant);
    assert!(found());
    wait_for(|| matches!(known(&new, &old_key), Some(Known::Announced { .. })).then_some(()));
    assert!(matches!(
        known(&updated, &new_key),
        Some(Known::Announced { .. })
    ));
    let status = serde_json::to_value(new.status().unwrap()).unwrap();
    assert_eq!(status["peers"][0]["updateRequired"], false);
    assert_eq!(new.status().unwrap().peers.len(), 1);

    // Um par sem a função é recusado antes da conexão, com um motivo próprio.
    let partial: Names = serde_json::from_str(r#"["sharedMemory"]"#).unwrap();
    new.state()
        .unwrap()
        .features
        .insert(old_key.clone(), Known::announced(partial));
    let file = new_storage.path().canonicalize().unwrap().join("nota.txt");
    std::fs::write(&file, b"nota").unwrap();
    assert_eq!(
        new.send_files(&old_key, vec![file]).unwrap_err().kind(),
        io::ErrorKind::Unsupported
    );
    let status = serde_json::to_value(new.status().unwrap()).unwrap();
    assert_eq!(status["peers"][0]["updateRequired"], true);
}

#[test]
fn an_unpaired_computer_cannot_exchange_features() {
    let home = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let a = isolated_peer(home.path(), "PC Gamer");
    let stranger = isolated_peer(other.path(), "Sem pareamento");
    let identity = stranger.state().unwrap().running.clone().unwrap();
    let address = a.status().unwrap().address.unwrap().parse().unwrap();
    let mut connection = identity.tls.dial(address, Some(&key_of(&a))).unwrap();
    assert!(connection.features);
    connection
        .send(&Frame::new(
            Uuid::new_v4().to_string(),
            Request {
                from: identity.hello.clone(),
                operation: Operation::Features {
                    names: Names::local(),
                },
            },
        ))
        .unwrap();
    assert!(connection.receive::<Frame<Reply>>(None).is_err());
    assert!(a.state().unwrap().features.is_empty());
}

/// Uma rede que cai e volta não acumula conexões nem muda o que foi autorizado.
#[test]
fn an_unstable_network_leaves_one_connection_and_the_same_permissions() {
    let directory = tempfile::tempdir().unwrap();
    let a = isolated_peer(&directory.path().join("a"), "PC Gamer");
    let b = isolated_peer(&directory.path().join("b"), "Avell");
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    let up = || {
        wait_for(|| {
            probe_soon(&b, &a_key);
            probe_soon(&a, &b_key);
            (b.responding(&a_key) && a.responding(&b_key)).then_some(())
        })
    };
    let view_only = crate::remote::wire::Permission {
        view: true,
        ..Default::default()
    };
    store::set_remote(&a.state().unwrap().db, &b_key, view_only).unwrap();
    let standing = || {
        let state = a.state().unwrap();
        let found = store::remote_standing(&state.db, &b_key, now_ms())
            .unwrap()
            .unwrap();
        let allowed = found.permission;
        (
            allowed.view,
            allowed.control,
            allowed.audio,
            found.unattended.is_some(),
        )
    };
    for _ in 0..15 {
        up();
        for side in [&a, &b] {
            let live = side.state().unwrap().running.clone().unwrap();
            live.disconnect(None);
        }
    }
    up();
    assert_eq!(standing(), (true, false, false, false));
    for side in [&a, &b] {
        let live = side.state().unwrap().running.clone().unwrap();
        wait_for(|| (live.sockets.lock().unwrap().len() <= 4).then_some(()));
        assert_eq!(store::peers(&side.state().unwrap().db).unwrap().len(), 1);
    }
    close(&a);
    close(&b);
}

#[test]
fn other_modules_learn_about_presence_requests_and_transfers() {
    use crate::core::events::{Received, Topic, TransferResult};
    let directory = tempfile::tempdir().unwrap();
    let (first, second) = (directory.path().join("a"), directory.path().join("b"));
    let a = isolated_peer(&first, "PC Gamer");
    let b = isolated_peer(&second, "Avell");
    let inbox =
        b.0.events
            .subscribe(&[Topic::Presence, Topic::Requests, Topic::Transfers]);
    let next = || match inbox.next(Some(Duration::from_secs(12))) {
        Received::Event(event) => event,
        _ => panic!("nenhum evento"),
    };
    pair(&a, &b);
    let key = key_of(&a);
    assert!(next() == Event::Request(RequestKind::Pairing));
    probe_soon(&b, &key);
    let presence = |reachable| Event::Presence {
        fingerprint: key.clone(),
        reachable,
    };
    assert!(next() == presence(true));

    // Uma mudança de rede ou uma tentativa sem resposta ainda não dizem nada.
    let peers = store::peers(&b.state().unwrap().db).unwrap();
    {
        let mut state = b.state().unwrap();
        let mut check = |change: &dyn Fn(&mut Reachability)| {
            change(state.reach.get_mut(&key).unwrap());
            Connect::presence_changes(&mut state, &peers)
        };
        assert!(check(&|reach| reach.seen = None).is_empty());
        assert!(check(&|reach| reach.failures = 1).is_empty());
        assert!(check(&|reach| reach.failures = 2) == [presence(false)]);
        assert!(check(&|reach| reach.failures = 3).is_empty());
        let back = check(&|reach| {
            reach.failures = 0;
            reach.seen = Some(Instant::now());
        });
        assert!(back == [presence(true)]);
    }

    let file = directory.path().join("nota.txt");
    std::fs::write(&file, b"conteudo").unwrap();
    // A pasta temporária do macOS passa por um link, que o envio recusa de propósito.
    let file = file.canonicalize().unwrap();
    let other = key_of(&b);
    probe_soon(&a, &other);
    wait_for(|| a.send_files(&other, vec![file.clone()]).ok());
    assert!(next() == Event::Request(RequestKind::IncomingFile));
    let task = b.0.transfers.views().remove(0).id;
    b.transfer_decide(&task, None).unwrap();
    assert!(
        next()
            == Event::Transfer {
                incoming: true,
                result: TransferResult::Declined
            }
    );
    a.stop(false).unwrap();
    b.stop(false).unwrap();
}

#[test]
fn the_local_port_stays_the_same_and_has_an_alternative() {
    let directory = tempfile::tempdir().unwrap();
    let installation = Uuid::new_v4().to_string();
    let material =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let start = || {
        peer_with_identity(directory.path(), "MacBook", None, &installation, || {
            Tls::new(material.as_ref())
        })
    };
    let port = |connect: &Connect| {
        let state = connect.state().unwrap();
        state.running.as_ref().unwrap().address.port()
    };
    let stop = |connect: Connect| {
        let live = connect.state().unwrap().running.clone().unwrap();
        connect.stop(false).unwrap();
        // A porta só fica livre quando a linha do serviço termina.
        wait_for(|| (Arc::strong_count(&live) == 1).then_some(()));
    };
    let first = start();
    let saved = port(&first);
    stop(first);
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, saved)).unwrap();
    let second = start();
    assert_ne!(port(&second), saved);
    stop(second);
    drop(occupied);
    let third = start();
    assert_eq!(port(&third), saved);
    stop(third);
}

#[test]
fn a_private_route_is_exchanged_only_after_both_sides_agree() {
    let directory = tempfile::tempdir().unwrap();
    let a = isolated_peer(&directory.path().join("a"), "MacBook");
    let b = isolated_peer(&directory.path().join("b"), "Avell");
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    probe_soon(&a, &b_key);
    probe_soon(&b, &a_key);
    wait_for(|| {
        let state = a.state().unwrap();
        (Connect::require(&state, &b_key, Feature::Routes).is_ok()
            && Connect::transfer_target(&state, &b_key).is_ok())
        .then_some(())
    });
    assert_eq!(
        a.test_route(&b_key, false).unwrap(),
        RouteTest::NotConfigured
    );
    let endpoint = || {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.local_addr().unwrap().to_string()
    };
    let (own, other) = (endpoint(), endpoint());
    let configured = |agent: &Connect, key: &str| {
        let state = agent.state().unwrap();
        let peer = store::find(&state.db, key).unwrap().unwrap();
        (
            state.private_listener.map(|address| address.to_string()),
            peer.private_endpoint,
        )
    };
    assert!(a.offer_route(&b_key, "8.8.8.8:44763").is_err());

    let offer = |answer: Option<String>| {
        thread::scope(|scope| {
            let asking = scope.spawn(|| a.offer_route(&b_key, &own));
            let view = wait_for(|| b.status().unwrap().route_offers.into_iter().next());
            assert!(b.answer_route(&view.id, answer).unwrap());
            asking.join().unwrap().unwrap()
        })
    };
    assert!(!offer(None));
    assert_eq!(configured(&a, &b_key), (None, None));
    assert_eq!(configured(&b, &a_key), (None, None));

    assert!(offer(Some(other.clone())));
    assert_eq!(
        configured(&a, &b_key),
        (Some(own.clone()), Some(other.clone()))
    );
    assert_eq!(configured(&b, &a_key), (Some(other), Some(own)));
    assert!(b.status().unwrap().route_offers.is_empty());
    wait_for(|| (a.test_route(&b_key, false).unwrap() == RouteTest::Ready).then_some(()));
    wait_for(|| (b.test_route(&a_key, false).unwrap() == RouteTest::Ready).then_some(()));

    // Remover a rota de um lado basta para que ele deixe de aceitá-la.
    b.set_private_endpoint(&a_key, None).unwrap();
    assert_eq!(
        a.test_route(&b_key, false).unwrap(),
        RouteTest::NotAuthorized
    );
    a.set_private_endpoint(&b_key, Some(endpoint())).unwrap();
    assert_eq!(a.test_route(&b_key, false).unwrap(), RouteTest::NoAnswer);
    a.stop(false).unwrap();
    b.stop(false).unwrap();
}

fn material() -> Vec<u8> {
    ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
        .unwrap()
        .as_ref()
        .to_vec()
}

#[test]
fn a_new_key_for_the_same_computer_points_to_the_old_one_without_its_permissions() {
    let directory = tempfile::tempdir().unwrap();
    let a = isolated_peer(&directory.path().join("a"), "MacBook");
    let installation = Uuid::new_v4().to_string();
    let open = |storage: &str| {
        let key = material();
        peer_with_identity(
            &directory.path().join(storage),
            "PC Gamer",
            None,
            &installation,
            || Tls::new(&key),
        )
    };
    let before = open("antes");
    pair(&a, &before);
    let old_key = key_of(&before);
    let grant = Grant {
        categories: [shared::Category::Device].into_iter().collect(),
        ..Grant::default()
    };
    shared::save_grant(&mut a.state().unwrap().db, &old_key, &grant).unwrap();
    before.stop(true).unwrap();

    let after = open("depois");
    let new_key = key_of(&after);
    a.ask_pair(None, after.status().unwrap().address).unwrap();
    let left = wait_for(|| a.status().unwrap().pairings.into_iter().next());
    let right = wait_for(|| after.status().unwrap().pairings.into_iter().next());
    let code = a.pairing_code(&left.id).unwrap();
    a.decide(&left.id, Some(&code)).unwrap();
    after.decide(&right.id, Some(&code)).unwrap();
    wait_for(|| a.is_paired(&new_key).then_some(()));
    let state = a.state().unwrap();
    let peers = store::peers(&state.db).unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].previous.as_deref(), Some(old_key.as_str()));
    assert_eq!(
        shared::read_grant(&state.db, &new_key).unwrap().0,
        Grant::default()
    );
}

#[test]
fn recreating_the_memory_keeps_the_connect_identity_and_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let key = material();
    let (first, second) = (Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
    let connect = peer_with_identity(directory.path(), "MacBook", None, &first, || Tls::new(&key));
    connect.note_memory(&first).unwrap();
    assert_eq!(connect.status().unwrap().identity, "current");
    connect.stop(false).unwrap();

    connect.note_memory(&second).unwrap();
    connect
        .enable_with(&second, "MacBook", true, false, |installation, _| {
            assert_eq!(installation, first);
            Tls::new(&key)
        })
        .unwrap();
    let live = connect.state().unwrap().running.clone().unwrap();
    assert_eq!(live.hello.installation, first);
    assert_eq!(connect.status().unwrap().identity, "kept");
    connect.acknowledge_memory().unwrap();
    assert_eq!(connect.status().unwrap().identity, "current");
    assert_eq!(connect.installation().unwrap(), first);
}

#[test]
fn a_lost_key_is_never_replaced_without_a_decision() {
    let directory = tempfile::tempdir().unwrap();
    let a = isolated_peer(&directory.path().join("a"), "MacBook");
    let b = isolated_peer(&directory.path().join("b"), "PC Gamer");
    pair(&a, &b);
    let other = key_of(&b);
    // Com o serviço funcionando não há o que recuperar.
    assert!(a.reset_identity().is_err());
    a.stop(false).unwrap();
    assert!(a.reset_identity().is_err());

    let id = a.installation().unwrap();
    let failure = a.enable_with(&id, "MacBook", true, false, |_, create| {
        assert!(!create);
        Err(io::Error::other(keys::Lost))
    });
    assert!(keys::is_lost(&failure.unwrap_err()));
    a.temporarily_unavailable();
    let status = a.status().unwrap();
    assert_eq!((status.identity, status.issue), ("lost", None));
    assert!(a.is_paired(&other));

    a.reset_identity().unwrap();
    assert!(!a.is_paired(&other));
    let key = material();
    a.enable_with(&id, "MacBook", true, false, |installation, create| {
        assert!(create && installation == id);
        Tls::new(&key)
    })
    .unwrap();
    assert_eq!(a.status().unwrap().identity, "current");
}

#[test]
fn the_owner_allows_and_withdraws_the_use_of_its_copies_with_an_external_assistant() {
    let (left, right) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let owner = isolated_peer(left.path(), "Dono");
    let reader = isolated_peer(right.path(), "Leitor");
    pair(&owner, &reader);
    let (owner_key, reader_key) = (key_of(&owner), key_of(&reader));
    assert!(!owner.assistant_allowed(&reader_key).unwrap());
    assert!(reader.assistant_owners().unwrap().is_empty());

    owner.allow_assistant(&reader_key, true).unwrap();
    wait_for(|| {
        probe_soon(&owner, &reader_key);
        reader
            .assistant_owners()
            .unwrap()
            .contains(&owner_key)
            .then_some(())
    });
    // A permissão tem um sentido só: o dono não ganhou nada em troca.
    assert!(owner.assistant_owners().unwrap().is_empty());

    owner.allow_assistant(&reader_key, false).unwrap();
    wait_for(|| {
        probe_soon(&owner, &reader_key);
        reader.assistant_owners().unwrap().is_empty().then_some(())
    });
    assert!(owner.allow_assistant(&"f".repeat(64), true).is_err());
    owner.stop(false).unwrap();
    reader.stop(false).unwrap();
}
