//! Entregas entre duas instalações na mesma máquina, com dados e pastas temporários.

use std::{fs, path::Path};

use super::tests::{isolated_peer, key_of, pair, peer_with_identity, wait_for};
use super::*;
use crate::connect::delivery::{
    self,
    store::{self as saved, Delivery},
    Answer, Kept, Manifest, Part,
};

const MIB: usize = 1024 * 1024;

struct Fixture {
    _root: tempfile::TempDir,
    root: PathBuf,
    a: Connect,
    b: Connect,
    a_key: String,
    b_key: String,
}

fn content(size: usize) -> Vec<u8> {
    let mut seed = 0x9e37_79b9_u32;
    (0..size)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        })
        .collect()
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        // A pasta temporária do macOS fica atrás de um link, que as transferências recusam.
        let root = directory.path().canonicalize().unwrap();
        for name in ["a", "b", "origem", "destino"] {
            fs::create_dir(root.join(name)).unwrap();
        }
        let a = isolated_peer(&root.join("a"), "Computador A");
        let b = isolated_peer(&root.join("b"), "Computador B");
        pair(&a, &b);
        let (a_key, b_key) = (key_of(&a), key_of(&b));
        Self {
            _root: directory,
            root,
            a,
            b,
            a_key,
            b_key,
        }
        .ready()
    }

    fn ready(self) -> Self {
        wait_for(|| {
            let state = self.a.state().unwrap();
            (Connect::require(&state, &self.b_key, Feature::Deliveries).is_ok()
                && Connect::transfer_target(&state, &self.b_key).is_ok())
            .then_some(())
        });
        self
    }

    fn source(&self, name: &str) -> PathBuf {
        self.root.join("origem").join(name)
    }

    fn inbox(&self) -> PathBuf {
        self.root.join("destino")
    }

    fn offer(&self) -> TransferView {
        wait_for(|| find(&self.b, |view| view.state == "awaitingDestination"))
    }

    fn accept(&self) -> String {
        let offer = self.offer();
        self.b
            .transfer_decide(&offer.id, Some(self.inbox()))
            .unwrap();
        offer.id
    }

    /// Entrega já aceita, com um arquivo parcial no destino e parada até `resume`.
    fn paused(&self, file: &Path, partial: &[u8]) -> (String, PathBuf) {
        let manifest = Manifest::scan(&[file.to_owned()]).unwrap();
        let offer = Uuid::new_v4().to_string();
        let sources = serde_json::to_string(&[file]).unwrap();
        {
            let mut state = self.a.state().unwrap();
            saved::queue(
                &mut state.db,
                &offer,
                (&self.b_key, "Computador B"),
                &manifest,
                Some(&sources),
                None,
                now_ms(),
            )
            .unwrap();
            saved::accepted(&state.db, &offer, now_ms()).unwrap();
            state.paces.insert(
                offer.clone(),
                deliveries::Pace::after(Duration::from_secs(600)),
            );
        }
        let id = Uuid::new_v4().to_string();
        let name = delivery::partial_name(&id);
        let delivery = Delivery {
            id: id.clone(),
            fingerprint: self.a_key.clone(),
            offer: offer.clone(),
            incoming: true,
            peer_name: "Computador A".into(),
            title: manifest.title.clone(),
            items: 1,
            size: manifest.size,
            accepted: true,
            next: 0,
            bytes: 0,
            skipped: 0,
            closing: false,
            created_at: now_ms(),
            sources: None,
            shared: None,
            directory: Some(self.inbox()),
            partial: Some(name.clone()),
            roots: Default::default(),
            part: Some((manifest.title.clone(), manifest.size)),
            saved_path: None,
        };
        let state = self.b.state().unwrap();
        saved::accept(&state.db, &delivery, now_ms()).unwrap();
        assert!(saved::save(&state.db, &delivery, now_ms()).unwrap());
        let partial_path = self.inbox().join(name);
        fs::write(&partial_path, partial).unwrap();
        (offer, partial_path)
    }

    fn resume(&self, offer: &str) {
        self.a.transfer_retry(offer).unwrap();
    }

    /// Espera o fim enquanto a entrega avança. Muitos arquivos pequenos demoram num disco lento, e
    /// cada um é gravado de verdade antes do próximo. Parada por 12 segundos é falha.
    fn finished(&self, connect: &Connect, name: &str) -> TransferView {
        let mut arrived = 0;
        loop {
            let (done, bytes) = wait_for(|| {
                let status = connect.status().unwrap();
                let done = (status.transfer_history.into_iter()).find(|view| view.name == name);
                let bytes = (status.transfers.iter())
                    .find(|view| view.name == name)
                    .map_or(0, |view| view.bytes);
                (done.is_some() || bytes > arrived).then_some((done, bytes))
            });
            if let Some(done) = done {
                return done;
            }
            arrived = bytes;
        }
    }

    fn names(&self) -> Vec<String> {
        let mut names = fs::read_dir(self.inbox())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        names.sort_unstable();
        names
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.a.stop(false);
        let _ = self.b.stop(false);
    }
}

fn find(connect: &Connect, matches: impl Fn(&TransferView) -> bool) -> Option<TransferView> {
    connect
        .status()
        .unwrap()
        .transfers
        .into_iter()
        .find(|view| matches(view))
}

#[test]
fn folders_and_files_arrive_with_one_acceptance_and_never_replace_anything() {
    let fixture = Fixture::new();
    let folder = fixture.source("Projeto");
    fs::create_dir_all(folder.join("src/vazia")).unwrap();
    for index in 0..40 {
        fs::write(
            folder.join(format!("src/{index}.txt")),
            format!("arquivo {index}"),
        )
        .unwrap();
    }
    fs::write(folder.join("vazio.txt"), b"").unwrap();
    let big = content(5 * MIB + 17);
    fs::write(fixture.source("video.bin"), &big).unwrap();
    fs::create_dir(fixture.inbox().join("Projeto")).unwrap();
    fs::write(fixture.inbox().join("video.bin"), b"meu").unwrap();

    let queued = fixture
        .a
        .send_paths(
            &fixture.b_key,
            vec![folder.clone(), fixture.source("video.bin")],
        )
        .unwrap();
    assert_eq!((queued.items, queued.ignored), (43, 0));
    let offer = fixture.offer();
    assert_eq!((offer.name.as_str(), offer.items), ("Projeto", 43));
    fixture.accept();

    let received = fixture.finished(&fixture.b, "Projeto");
    assert_eq!(received.state, "complete");
    assert!(received.saved);
    let sent = fixture.finished(&fixture.a, "Projeto");
    assert_eq!((sent.state.as_str(), sent.can_retry), ("complete", false));
    assert_eq!(
        fixture.names(),
        ["Projeto", "Projeto (1)", "video (1).bin", "video.bin"]
    );
    let copy = fixture.inbox().join("Projeto (1)");
    assert_eq!(fs::read(copy.join("src/39.txt")).unwrap(), b"arquivo 39");
    assert_eq!(fs::read(copy.join("vazio.txt")).unwrap(), b"");
    assert!(copy.join("src/vazia").is_dir());
    assert_eq!(
        fs::read(fixture.inbox().join("video (1).bin")).unwrap(),
        big
    );
    assert_eq!(fs::read(fixture.inbox().join("video.bin")).unwrap(), b"meu");
    assert_eq!(
        fs::read_dir(fixture.inbox().join("Projeto"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(
        fixture.b.reveal_received(&received.id).unwrap(),
        fixture.inbox()
    );
}

#[test]
fn a_dropped_delivery_continues_after_the_destination_restarts() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    for name in ["a", "b", "origem", "destino"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let a = isolated_peer(&root.join("a"), "Computador A");
    let material =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let installation = Uuid::new_v4().to_string();
    let storage = root.join("b");
    let open = || {
        peer_with_identity(&storage, "Computador B", None, &installation, || {
            Tls::new(material.as_ref())
        })
    };
    let b = open();
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    let mut fixture = Fixture {
        _root: directory,
        root,
        a,
        b,
        a_key,
        b_key,
    }
    .ready();

    let data = content(160 * MIB);
    fs::write(fixture.source("grande.bin"), &data).unwrap();
    fixture
        .a
        .send_paths(&fixture.b_key, vec![fixture.source("grande.bin")])
        .unwrap();
    let id = fixture.accept();
    wait_for(|| {
        find(&fixture.b, |view| {
            view.id == id && view.bytes > 9 * MIB as u64
        })
    });
    fixture.b.stop(false).unwrap();
    assert!(fixture.b.status().unwrap().transfer_history.is_empty());
    let paused = wait_for(|| find(&fixture.b, |view| view.state == "paused"));
    assert!(paused.bytes >= 9 * MIB as u64 && paused.bytes < data.len() as u64);
    assert!(!fixture.inbox().join("grande.bin").exists());

    fixture.b = open();
    let offer = wait_for(|| find(&fixture.a, |view| view.state == "paused"));
    let received = wait_for(|| {
        // O usuário também pode pedir para tentar agora.
        fixture.a.transfer_retry(&offer.id).ok();
        fixture
            .b
            .status()
            .unwrap()
            .transfer_history
            .into_iter()
            .next()
    });
    assert_eq!((received.id, received.state.as_str()), (id, "complete"));
    assert_eq!(fixture.finished(&fixture.a, "grande.bin").state, "complete");
    assert_eq!(fixture.names(), ["grande.bin"]);
    assert!(fs::read(fixture.inbox().join("grande.bin")).unwrap() == data);
}

#[test]
fn a_file_waits_for_a_computer_that_has_not_answered_since_this_one_opened() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    for name in ["a", "b", "origem", "destino"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let a = isolated_peer(&root.join("a"), "Computador A");
    let material =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let installation = Uuid::new_v4().to_string();
    let storage = root.join("b");
    let open = || {
        peer_with_identity(&storage, "Computador B", None, &installation, || {
            Tls::new(material.as_ref())
        })
    };
    let b = open();
    pair(&a, &b);
    let (a_key, b_key) = (key_of(&a), key_of(&b));
    let mut fixture = Fixture {
        _root: directory,
        root,
        a,
        b,
        a_key,
        b_key,
    }
    .ready();
    fixture.b.stop(false).unwrap();
    {
        // Como depois de abrir o SYNC de novo, com o outro desligado.
        let mut state = fixture.a.state().unwrap();
        state.features.clear();
        state.reach.clear();
    }

    let folder = fixture.source("Fotos");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("praia.jpg"), b"imagem").unwrap();
    let queued = fixture.a.send_paths(&fixture.b_key, vec![folder]).unwrap();
    assert_eq!((queued.items, queued.ignored), (1, 0));
    assert!(find(&fixture.a, |view| view.state == "queued").is_some());
    assert!(fixture.names().is_empty());
    // Só vale para um computador conectado.
    let stranger = "f".repeat(64);
    assert!(fixture
        .a
        .send_paths(&stranger, vec![fixture.source("Fotos")])
        .is_err());

    fixture.b = open();
    fixture.accept();
    assert_eq!(fixture.finished(&fixture.b, "Fotos").state, "complete");
    // A resposta a quem enviou só sai depois de o parcial ser apagado.
    assert_eq!(fixture.finished(&fixture.a, "Fotos").state, "complete");
    assert_eq!(fixture.names(), ["Fotos"]);
}

#[test]
fn damaged_blocks_are_sent_again_and_the_final_file_is_exact() {
    let fixture = Fixture::new();
    let data = content(13 * MIB);
    fs::write(fixture.source("dados.bin"), &data).unwrap();
    let mut partial = data[..9 * MIB].to_vec();
    partial[5 * MIB] ^= 1;
    let (offer, partial) = fixture.paused(&fixture.source("dados.bin"), &partial);
    fixture.resume(&offer);
    assert_eq!(fixture.finished(&fixture.b, "dados.bin").state, "complete");
    assert_eq!(fixture.finished(&fixture.a, "dados.bin").state, "complete");
    assert!(fs::read(fixture.inbox().join("dados.bin")).unwrap() == data);
    assert!(!partial.exists());
}

/// Dois lados de uma conexão autenticada, sem o serviço por cima.
fn channels(fixture: &Fixture) -> (Channel, Channel) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let live = fixture.b.state().unwrap().running.clone().unwrap();
    let server = thread::spawn(move || live.tls.accept(listener.accept().unwrap().0).unwrap());
    let live = fixture.a.state().unwrap().running.clone().unwrap();
    let client = live.tls.dial(address, Some(&fixture.b_key)).unwrap();
    (client, server.join().unwrap())
}

#[test]
fn only_verified_blocks_are_skipped() {
    let fixture = Fixture::new();
    let data = content(17 * MIB);
    let path = fixture.source("dados.bin");
    fs::write(&path, &data).unwrap();
    // Bloco de 4 MiB: dois íntegros, um danificado e um pedaço incompleto.
    for (damaged, expected) in [(None, 12), (Some(9 * MIB), 8), (Some(0), 0)] {
        let mut partial = data[..14 * MIB].to_vec();
        if let Some(at) = damaged {
            partial[at] ^= 1;
        }
        let kept_path = fixture.inbox().join("parcial");
        fs::write(&kept_path, partial).unwrap();
        let (mut client, mut server) = channels(&fixture);
        let id = Uuid::new_v4().to_string();
        let mut kept_file = File::options()
            .read(true)
            .write(true)
            .open(&kept_path)
            .unwrap();
        let size = data.len() as u64;
        let kept = Kept::read(&mut server, &mut kept_file, size, |channel| {
            delivery::answer(channel, &id, delivery::Answer::Checking)
        })
        .unwrap();
        assert_eq!(kept.blocks.len(), 3);
        let (blocks, source, sender_id) = (kept.blocks.clone(), path.clone(), id.clone());
        let sender = thread::spawn(move || {
            let expected = delivery::modified(&source.metadata().unwrap());
            let mut file = delivery::open_item(&source, size, expected).unwrap();
            delivery::send_file(
                &mut client,
                &sender_id,
                ("dados.bin", size, expected),
                &mut file,
                &blocks,
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap()
        });
        let offset = loop {
            match server.receive::<Frame<Part>>(None).unwrap().body {
                Part::Checking => {}
                Part::File { offset, .. } => break offset,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(offset, expected * MIB as u64);
        assert!(delivery::receive_file(
            &mut server,
            &mut kept_file,
            (size, offset),
            &kept,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap());
        assert!(sender.join().unwrap());
        assert!(fs::read(&kept_path).unwrap() == data);
    }
}

#[test]
fn a_source_that_changed_is_never_mixed_with_what_already_arrived() {
    let fixture = Fixture::new();
    let data = content(9 * MIB);
    let path = fixture.source("dados.bin");
    fs::write(&path, &data).unwrap();
    let (offer, partial) = fixture.paused(&path, &data[..5 * MIB]);
    // Mesmo tamanho, conteúdo novo.
    thread::sleep(Duration::from_millis(20));
    fs::write(
        &path,
        content(9 * MIB).into_iter().rev().collect::<Vec<_>>(),
    )
    .unwrap();
    fixture.resume(&offer);
    assert_eq!(
        fixture.finished(&fixture.b, "dados.bin").state,
        "sourceChanged"
    );
    let sent = fixture.finished(&fixture.a, "dados.bin");
    assert_eq!(
        (sent.state.as_str(), sent.can_retry),
        ("sourceChanged", true)
    );
    assert!(!partial.exists());
    assert!(fixture.names().is_empty());

    // Tentar de novo lê a origem outra vez e pede um novo aceite.
    fixture.a.transfer_retry(&sent.id).unwrap();
    fixture.accept();
    wait_for(|| fixture.inbox().join("dados.bin").exists().then_some(()));
}

#[test]
fn cancelling_or_revoking_removes_the_partial_file_on_the_other_side() {
    let fixture = Fixture::new();
    let data = content(9 * MIB);
    fs::write(fixture.source("um.bin"), &data).unwrap();
    let (offer, partial) = fixture.paused(&fixture.source("um.bin"), &data[..5 * MIB]);
    fixture.a.transfer_cancel(&offer).unwrap();
    assert_eq!(fixture.finished(&fixture.a, "um.bin").state, "cancelled");
    assert_eq!(fixture.finished(&fixture.b, "um.bin").state, "cancelled");
    wait_for(|| (!partial.exists()).then_some(()));
    // O aviso entregue não fica guardado.
    wait_for(|| {
        saved::all(&fixture.a.state().unwrap().db)
            .unwrap()
            .is_empty()
            .then_some(())
    });

    fs::write(fixture.source("dois.bin"), &data).unwrap();
    let (offer, partial) = fixture.paused(&fixture.source("dois.bin"), &data[..5 * MIB]);
    let id = find(&fixture.b, |view| view.name == "dois.bin").unwrap().id;
    fixture.b.transfer_cancel(&id).unwrap();
    assert!(!partial.exists());
    fixture.resume(&offer);
    assert_eq!(fixture.finished(&fixture.a, "dois.bin").state, "cancelled");

    fs::write(fixture.source("tres.bin"), &data).unwrap();
    let (_, partial) = fixture.paused(&fixture.source("tres.bin"), &data[..5 * MIB]);
    assert!(partial.exists());
    fixture.b.revoke(&fixture.a_key).unwrap();
    assert!(!partial.exists());
    assert!(fixture.b.status().unwrap().transfers.is_empty());
}

#[test]
fn a_peer_cannot_go_beyond_what_was_accepted() {
    let fixture = Fixture::new();
    let live = fixture.a.state().unwrap().running.clone().unwrap();
    let address = fixture
        .b
        .status()
        .unwrap()
        .address
        .unwrap()
        .parse()
        .unwrap();
    let offer = |title: &str, items, size| {
        let mut channel = live.tls.dial(address, Some(&fixture.b_key)).unwrap();
        let id = Uuid::new_v4().to_string();
        channel
            .send(&Frame::new(
                id.clone(),
                Request {
                    from: live.hello.clone(),
                    operation: Operation::Deliver {
                        offer: Uuid::new_v4().to_string(),
                        title: title.into(),
                        items,
                        size,
                    },
                },
            ))
            .unwrap();
        (channel, id)
    };
    for (title, items, size) in [
        ("../a", 1, 1),
        ("a", 0, 1),
        ("a", 1_000_000, 1),
        ("a", 1, u64::MAX >> 1),
    ] {
        let (mut channel, _) = offer(title, items, size);
        assert!(channel.receive::<Frame<Reply>>(None).is_err());
    }

    let attempts = [
        ("maior.txt", 11),
        ("../fora.txt", 1),
        ("/fora.txt", 1),
        ("pasta/../../fora.txt", 1),
    ];
    for (index, (path, size)) in attempts.into_iter().enumerate() {
        let title = format!("oferta {index}");
        let (mut channel, id) = offer(&title, 1, 10);
        fixture.accept();
        let reply: Frame<Reply> = channel.receive(None).unwrap();
        assert!(matches!(
            reply.body,
            Reply::Delivery {
                answer: Answer::Ready { next: 0, .. }
            }
        ));
        delivery::part(
            &mut channel,
            &id,
            Part::File {
                path: path.into(),
                size,
                offset: 0,
            },
        )
        .unwrap();
        assert_eq!(fixture.finished(&fixture.b, &title).state, "invalidFile");
    }
    // O parcial é apagado logo depois do registro.
    wait_for(|| fixture.names().is_empty().then_some(()));
    assert!(!fixture.root.join("fora.txt").exists());
}
