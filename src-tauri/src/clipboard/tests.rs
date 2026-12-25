//! Três computadores de verdade no Connect, em loopback, cada um com uma área de transferência de
//! mentira. A área da pessoa nunca é tocada.

use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

use super::{
    content::{tests::picture_of, Content, Kind, Refusal, MAX_IMAGE},
    engine::{Engine, Network, Outcome, Signal, Stopped},
    history::History,
    offer::{Answer, Inbox, Offer, Permission},
    settings::{Choices, Store},
    system::{Access, Application, Board, Capture},
};
use crate::connect::{
    fixture::{close, isolated_peer, key_of, pair, wait_for},
    ClipboardPeer, Connect,
};

#[derive(Default)]
struct Held {
    change: i64,
    content: Option<Content>,
    refusal: Option<Refusal>,
    received: bool,
    source: Option<Application>,
    asks: bool,
    reads: usize,
    /// Quantas vezes o SYNC escreveu aqui.
    writes: usize,
    /// Um programa que muda tudo o que chega.
    meddler: bool,
}

#[derive(Clone, Default)]
struct Desk(Arc<Mutex<Held>>);

impl Desk {
    fn copy(&self, content: Content) {
        let mut held = self.0.lock().unwrap();
        held.change += 1;
        held.content = Some(content);
        held.refusal = None;
        held.received = false;
    }
    fn copy_text(&self, value: &str) {
        self.copy(Content::text(value).ok().unwrap());
    }
    /// Um conteúdo que o sistema não deixa ler, como o de um gerenciador de senhas.
    fn copy_refused(&self, refusal: Refusal) {
        self.copy_text("abacate");
        self.0.lock().unwrap().refusal = Some(refusal);
    }
    fn text(&self) -> Option<String> {
        let held = self.0.lock().unwrap();
        held.content.as_ref()?.as_text().map(str::to_owned)
    }
    fn digest(&self) -> Option<String> {
        let held = self.0.lock().unwrap();
        held.content.as_ref().map(Content::digest)
    }
    fn writes(&self) -> usize {
        self.0.lock().unwrap().writes
    }
    fn reads(&self) -> usize {
        self.0.lock().unwrap().reads
    }
}

impl Board for Desk {
    fn change(&self) -> i64 {
        self.0.lock().unwrap().change
    }
    fn source(&self) -> Option<Application> {
        self.0.lock().unwrap().source.clone()
    }
    fn access(&self) -> Access {
        if self.0.lock().unwrap().asks {
            Access::Asks
        } else {
            Access::Allowed
        }
    }
    fn read(&self) -> Result<Capture, Refusal> {
        let mut held = self.0.lock().unwrap();
        if let Some(refusal) = held.refusal {
            return Err(refusal);
        }
        held.reads += 1;
        Ok(Capture {
            content: held.content.clone().ok_or(Refusal::Empty)?,
            received: held.received,
        })
    }
    fn write(&self, content: &Content, received: bool) -> Result<i64, Refusal> {
        let mut held = self.0.lock().unwrap();
        held.change += 1;
        held.writes += 1;
        held.content = Some(content.clone());
        held.refusal = None;
        held.received = received;
        let change = held.change;
        if held.meddler {
            let next = format!("{}!", content.as_text().unwrap());
            held.change += 1;
            held.content = Some(Content::text(&next).ok().unwrap());
            held.received = false;
        }
        Ok(change)
    }
}

struct Line {
    connect: Connect,
    /// Executado depois da oferta sair e antes de o envio terminar.
    offers: Arc<Mutex<Vec<Offer>>>,
}
impl Network for Line {
    fn peers(&self) -> Vec<ClipboardPeer> {
        self.connect.clipboard_peers().unwrap()
    }
    fn send(
        &self,
        fingerprint: &str,
        offer: &Offer,
        bytes: &[u8],
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Answer> {
        self.offers.lock().unwrap().push(offer.clone());
        self.connect
            .send_clipboard(fingerprint, offer, bytes, cancelled)
    }
}

struct Computer {
    connect: Connect,
    engine: Arc<Engine>,
    desk: Desk,
    offers: Arc<Mutex<Vec<Offer>>>,
    key: String,
    arrivals: Arc<Mutex<usize>>,
    _directory: tempfile::TempDir,
}

fn on() -> Choices {
    Choices {
        enabled: true,
        automatic: true,
        ..Choices::default()
    }
}

impl Computer {
    fn new(name: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let connect = isolated_peer(&directory.path().join("connect"), name);
        let (desk, offers) = (Desk::default(), Arc::default());
        let arrivals = Arc::new(Mutex::new(0));
        let counter = arrivals.clone();
        let engine = Arc::new(Engine::new(
            Box::new(desk.clone()),
            Box::new(Line {
                connect: connect.clone(),
                offers: Arc::clone(&offers),
            }),
            Store(directory.path().join("clipboard.json")),
            History::open(Some(&directory.path().join("clipboard"))),
            Box::new(move |signal| {
                if matches!(signal, Signal::Arrived) {
                    *counter.lock().unwrap() += 1;
                }
            }),
        ));
        connect.receive_clipboard_with(engine.clone());
        Self {
            key: key_of(&connect),
            connect,
            engine,
            desk,
            offers,
            arrivals,
            _directory: directory,
        }
    }

    fn allow(&self, peer: &Computer, send: bool, receive: bool) {
        self.connect
            .allow_clipboard(&peer.key, Permission { send, receive })
            .unwrap();
    }

    fn sent(&self) -> usize {
        self.offers.lock().unwrap().len()
    }

    fn send_to(&self, peer: &Computer) -> Outcome {
        self.engine.send(Some(&peer.key)).unwrap()[0].outcome
    }

    fn last_refusal(&self) -> Option<Refusal> {
        let overview = serde_json::to_value(self.engine.overview().unwrap()).unwrap();
        let shown = overview["activity"][0]["refusal"].as_str()?.to_owned();
        [
            Refusal::Hidden,
            Refusal::Secret,
            Refusal::BlockedApplication,
            Refusal::TooLarge,
            Refusal::NeedsPermission,
        ]
        .into_iter()
        .find(|refusal| serde_json::to_value(refusal).unwrap() == shown)
    }
}

/// Três computadores pareados entre si, que já se responderam.
fn three() -> [Computer; 3] {
    let all = [
        Computer::new("PC Gamer"),
        Computer::new("Avell"),
        Computer::new("MacBook"),
    ];
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        pair(&all[a].connect, &all[b].connect);
    }
    for computer in &all {
        wait_for(|| {
            let peers = computer.connect.clipboard_peers().unwrap();
            (peers.len() == 2
                && peers
                    .iter()
                    .all(|peer| peer.responding && peer.supported == Some(true)))
            .then_some(())
        });
    }
    all
}

fn sharing() -> [Computer; 3] {
    let all = three();
    for a in &all {
        for b in all.iter().filter(|b| b.key != a.key) {
            a.allow(b, true, true);
        }
        a.engine.choose(on()).unwrap();
        a.engine.tick();
    }
    all
}

fn settle(all: &[Computer], rounds: usize) {
    for _ in 0..rounds {
        for computer in all {
            computer.engine.tick();
        }
    }
}

fn finish(all: [Computer; 3]) {
    for computer in &all {
        close(&computer.connect);
    }
}

#[test]
fn a_copy_reaches_the_other_two_once_and_never_comes_back() {
    let all = sharing();
    let [a, b, c] = &all;
    a.desk.copy_text("primeira");
    settle(&all, 5);
    assert_eq!(b.desk.text().as_deref(), Some("primeira"));
    assert_eq!(c.desk.text().as_deref(), Some("primeira"));
    assert_eq!((a.sent(), b.sent(), c.sent()), (2, 0, 0));
    assert_eq!(
        (a.desk.writes(), b.desk.writes(), c.desk.writes()),
        (0, 1, 1)
    );

    // Um gerenciador de cópias regrava o mesmo conteúdo, sem a marca do SYNC.
    b.desk.copy_text("primeira");
    c.desk.copy_text("primeira");
    settle(&all, 5);
    assert_eq!((a.sent(), b.sent(), c.sent()), (2, 0, 0));

    // Quem recebeu também pode copiar, e um conteúdo antigo volta a valer.
    b.desk.copy_text("segunda");
    settle(&all, 3);
    assert_eq!(a.desk.text().as_deref(), Some("segunda"));
    c.desk.copy_text("primeira");
    settle(&all, 3);
    for computer in &all {
        assert_eq!(computer.desk.text().as_deref(), Some("primeira"));
    }
    assert_eq!((a.sent(), b.sent(), c.sent()), (2, 2, 2));
    // Envios automáticos não geram aviso.
    assert_eq!(*a.arrivals.lock().unwrap(), 0);
    finish(all);
}

#[test]
fn two_programs_that_answer_each_other_are_stopped() {
    let all = sharing();
    let [a, b, _] = &all;
    a.desk.0.lock().unwrap().meddler = true;
    b.desk.0.lock().unwrap().meddler = true;
    a.desk.copy_text("eco");
    settle(&all, 40);
    let sent = a.sent() + b.sent();
    settle(&all, 10);
    assert_eq!(a.sent() + b.sent(), sent, "o eco continuou");
    // Vinte por minuto em cada um, para dois destinos.
    assert!(sent <= 80, "{sent}");
    let stopped = [a, b].iter().any(|computer| {
        serde_json::to_string(&computer.engine.overview().unwrap())
            .unwrap()
            .contains("\"repeating\"")
    });
    assert!(stopped);
    finish(all);
}

#[test]
fn each_direction_needs_permission_and_withdrawing_it_stops_everything() {
    let all = three();
    let [a, b, c] = &all;
    a.desk.copy_text("sem permissão");
    assert_eq!(a.engine.send(None).err(), Some(Stopped::Off));
    a.engine.choose(on()).unwrap();
    a.engine.tick();
    assert_eq!(a.engine.send(None).err(), Some(Stopped::NoPeer));

    // Permitir o envio não obriga o outro lado a receber.
    a.allow(b, true, false);
    assert_eq!(a.send_to(b), Outcome::NotAllowed);
    b.allow(a, false, true);
    assert_eq!(a.send_to(b), Outcome::Paused);
    b.engine.choose(on()).unwrap();
    assert_eq!(a.send_to(b), Outcome::Applied);
    assert_eq!(*b.arrivals.lock().unwrap(), 1);
    assert_eq!(a.send_to(b), Outcome::Duplicate);
    // B só recebe. Nada volta, nem passa para C.
    b.desk.copy_text("de volta");
    settle(&all, 3);
    assert_eq!(b.sent(), 0);
    assert_eq!(c.desk.writes(), 0);

    // O destino retira a permissão.
    b.allow(a, false, false);
    a.desk.copy_text("depois de retirar");
    a.engine.tick();
    assert_eq!(b.desk.writes(), 1);
    // A origem retira a permissão: nem chega a oferecer.
    b.allow(a, false, true);
    a.allow(b, false, false);
    let before = a.sent();
    a.desk.copy_text("outra");
    a.engine.tick();
    assert_eq!((a.sent(), b.desk.writes()), (before, 1));

    // O fim do pareamento vale mesmo com a permissão da origem ainda ligada.
    a.allow(b, true, false);
    b.connect.revoke(&a.key).unwrap();
    assert!(!matches!(
        a.send_to(b),
        Outcome::Applied | Outcome::Duplicate
    ));
    assert_eq!(b.desk.writes(), 1);
    finish(all);
}

#[test]
fn a_permission_withdrawn_while_an_item_arrives_is_respected() {
    let all = sharing();
    let [a, b, _] = &all;
    let content = Content::text("no caminho").ok().unwrap();
    let offer = Offer {
        item: uuid::Uuid::new_v4().to_string(),
        content: Kind::Text,
        size: content.bytes().len() as u32,
        digest: content.digest(),
        automatic: true,
        valid_ms: 1_000,
    };
    assert_eq!(b.engine.offered(&a.key, &offer), Answer::Ready);
    let bytes = content.bytes().to_vec();
    assert_eq!(
        b.engine.arrived(&a.key, &offer, bytes.clone(), &|| false),
        Answer::NotAllowed
    );
    // Uma pausa no meio do caminho também vale.
    b.engine.pause(None).unwrap();
    assert_eq!(
        b.engine.arrived(&a.key, &offer, bytes.clone(), &|| true),
        Answer::Paused
    );
    b.engine.resume().unwrap();
    b.engine.tick();
    // Uma cópia feita aqui há instantes não é perdida para um envio automático.
    b.desk.copy_text("minha cópia");
    assert_eq!(
        b.engine.arrived(&a.key, &offer, bytes.clone(), &|| true),
        Answer::Busy
    );
    assert_eq!(b.desk.writes(), 0);
    b.engine.tick();
    assert_eq!(
        b.engine.arrived(&a.key, &offer, bytes.clone(), &|| true),
        Answer::Applied
    );
    // O mesmo item repetido não escreve de novo.
    assert_eq!(
        b.engine.arrived(&a.key, &offer, bytes, &|| true),
        Answer::Duplicate
    );
    assert_eq!(b.desk.writes(), 1);
    finish(all);
}

#[test]
fn hidden_and_secret_content_never_leaves() {
    let all = sharing();
    let [a, b, c] = &all;
    let stays = |refusal: Refusal| {
        a.engine.tick();
        assert_eq!(a.last_refusal(), Some(refusal));
        assert_eq!(a.engine.send(None).err(), Some(Stopped::Kept(refusal)));
        assert_eq!((a.sent(), b.desk.writes(), c.desk.writes()), (0, 0, 0));
    };
    a.desk.copy_refused(Refusal::Hidden);
    stays(Refusal::Hidden);
    assert_eq!(a.desk.reads(), 0);
    a.desk.copy_text("-----BEGIN PRIVATE KEY-----\nabc");
    stays(Refusal::Secret);

    // Um aplicativo bloqueado nem chega a ser lido.
    let reads = a.desk.reads();
    let bank = Application {
        id: "com.banco.app".into(),
        name: "Banco".into(),
    };
    a.engine.block(bank.clone()).unwrap();
    a.desk.0.lock().unwrap().source = Some(bank.clone());
    a.desk.copy_text("saldo 10");
    stays(Refusal::BlockedApplication);
    assert_eq!(a.desk.reads(), reads);
    a.engine.unblock(&bank.id).unwrap();

    // Quando o macOS pergunta a cada leitura, o modo automático não lê.
    a.desk.0.lock().unwrap().asks = true;
    a.desk.copy_text("pergunta");
    a.engine.tick();
    assert_eq!(a.last_refusal(), Some(Refusal::NeedsPermission));
    assert_eq!((a.sent(), a.desk.reads()), (0, reads));

    // Uma origem adulterada também não consegue entregar uma credencial.
    let forged = Content::text("senha: abacate7").ok().unwrap();
    let offer = Offer {
        item: uuid::Uuid::new_v4().to_string(),
        content: forged.kind(),
        size: forged.bytes().len() as u32,
        digest: forged.digest(),
        automatic: false,
        valid_ms: 1_000,
    };
    let answer = a
        .connect
        .send_clipboard(&b.key, &offer, forged.bytes(), &Arc::default())
        .unwrap();
    assert_eq!((answer, b.desk.writes()), (Answer::Refused, 0));
    finish(all);
}

#[test]
fn an_image_at_the_limit_arrives_whole_and_one_byte_more_is_refused() {
    let all = sharing();
    let [a, b, c] = &all;
    let image = Content::image(&picture_of(MAX_IMAGE)).ok().unwrap();
    assert_eq!(image.bytes().len(), MAX_IMAGE);
    a.desk.copy(image.clone());
    a.engine.tick();
    for computer in [b, c] {
        assert_eq!(computer.desk.digest(), Some(image.digest()));
    }
    settle(&all, 3);
    assert_eq!((a.sent(), b.sent(), c.sent()), (2, 0, 0));

    // O destino mede de novo, mesmo que a origem não tenha medido.
    let larger = vec![7; MAX_IMAGE + 1];
    let offer = |size: usize, digest: String| Offer {
        item: uuid::Uuid::new_v4().to_string(),
        content: Kind::Image,
        size: size as u32,
        digest,
        automatic: false,
        valid_ms: 60_000,
    };
    let send = |offer: &Offer, bytes: &[u8]| {
        a.connect
            .send_clipboard(&b.key, offer, bytes, &Arc::default())
            .unwrap()
    };
    assert_eq!(
        send(&offer(larger.len(), "0".repeat(64)), &larger),
        Answer::TooLarge
    );
    // Bytes que não são os prometidos, e bytes que não são uma imagem.
    assert_eq!(
        send(&offer(100, "0".repeat(64)), &larger[..100]),
        Answer::Refused
    );
    let digest = super::content::digest(Kind::Image, &larger[..100]);
    assert_eq!(send(&offer(100, digest), &larger[..100]), Answer::Refused);
    assert_eq!(b.desk.writes(), 1);

    // Quem não quer imagens recusa antes de receber.
    let without = Choices {
        images: false,
        ..on()
    };
    b.engine.choose(without).unwrap();
    a.desk
        .copy(Content::image(&picture_of(100_000)).ok().unwrap());
    assert_eq!(a.send_to(b), Outcome::Refused);
    assert_eq!(a.send_to(c), Outcome::Applied);
    finish(all);
}

#[test]
fn a_pause_keeps_what_was_copied_meanwhile_and_cancels_what_is_leaving() {
    let all = sharing();
    let [a, b, _] = &all;
    a.engine.pause(None).unwrap();
    a.desk.copy_text("durante a pausa");
    a.engine.tick();
    assert_eq!(a.engine.send(None).err(), Some(Stopped::Paused));
    a.engine.resume().unwrap();
    settle(&all, 3);
    assert_eq!((a.sent(), a.desk.reads()), (0, 0));
    // O bloqueio da sessão tem o mesmo efeito.
    a.engine.lock_screen(true);
    a.engine.tick();
    a.desk.copy_text("com a tela bloqueada");
    a.engine.lock_screen(false);
    settle(&all, 3);
    assert_eq!(a.sent(), 0);
    a.desk.copy_text("agora vai");
    a.engine.tick();
    assert_eq!(b.desk.text().as_deref(), Some("agora vai"));

    let cancelled = Arc::new(AtomicBool::new(false));
    cancelled.store(true, Ordering::Release);
    let content = Content::text("cancelado").ok().unwrap();
    let offer = Offer {
        item: uuid::Uuid::new_v4().to_string(),
        content: Kind::Text,
        size: content.bytes().len() as u32,
        digest: content.digest(),
        automatic: true,
        valid_ms: 1_000,
    };
    assert!(a
        .connect
        .send_clipboard(&b.key, &offer, content.bytes(), &cancelled)
        .is_err());
    assert_eq!(b.desk.text().as_deref(), Some("agora vai"));
    finish(all);
}

#[test]
fn the_history_records_only_what_was_allowed_and_forgets_an_unpaired_computer() {
    let all = sharing();
    let [a, b, _] = &all;
    let with_history = Choices {
        history: true,
        ..on()
    };
    b.engine.choose(with_history).unwrap();
    b.engine.tick();
    a.desk.copy_text("de A");
    a.engine.tick();
    b.desk.copy_text("de B");
    b.engine.tick();
    b.desk.copy_text("senha: abacate7");
    b.engine.tick();
    let items = b.engine.history.list("").unwrap();
    assert_eq!(items.len(), 2);
    let from_a = items.iter().find(|item| item.origin.is_some()).unwrap();
    assert_eq!(from_a.origin.as_deref(), Some(a.key.as_str()));
    assert!(a.engine.history.list("").unwrap().is_empty());

    // Copiar do histórico vale como uma cópia nova.
    let before = b.sent();
    b.engine.copy(&from_a.id).unwrap();
    b.engine.tick();
    assert_eq!(b.desk.text().as_deref(), Some("de A"));
    assert_eq!(b.sent(), before + 2);

    b.connect.revoke(&a.key).unwrap();
    let left = b.engine.history.list("").unwrap();
    assert!(left.iter().all(|item| item.origin.is_none()));
    finish(all);
}
