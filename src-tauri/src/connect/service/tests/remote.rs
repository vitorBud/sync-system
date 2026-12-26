//! Ver e controlar entre dois computadores pareados, com tela, mouse e teclado simulados.

use super::*;
use crate::remote::{
    fake::Lab,
    host::{Decision, Host},
    viewer::{Output, Viewer},
    wire::{Answer, Ask, Button, Gesture, Message, Permission, Quality, AUDIO, HEADER, VIDEO},
};

const ALL: Permission = Permission {
    view: true,
    control: true,
    audio: true,
};
const VIEW: Permission = Permission {
    view: true,
    control: false,
    audio: false,
};

struct Rig {
    /// Quem vê.
    a: Connect,
    /// O computador controlado.
    b: Connect,
    a_key: String,
    b_key: String,
    lab: Arc<Lab>,
    host: Host,
    viewer: Viewer,
    seen: Arc<Mutex<Vec<Vec<u8>>>>,
    _folders: [tempfile::TempDir; 2],
}

fn ask(control: bool, audio: bool) -> Ask {
    Ask {
        control,
        audio,
        resume: None,
    }
}

impl Rig {
    fn new() -> Self {
        let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let a = isolated_peer(folders[0].path(), "PC");
        let b = isolated_peer(folders[1].path(), "Mac");
        pair(&a, &b);
        let (a_key, b_key) = (key_of(&a), key_of(&b));
        let lab = Lab::new();
        let host = lab.host(b.remote_journal());
        b.serve_remote_with(host.clone());
        wait_for(|| {
            probe_soon(&a, &b_key);
            a.remote_peers()
                .unwrap()
                .iter()
                .any(|peer| peer.responding && peer.supported == Some(true))
                .then_some(())
        });
        Self {
            a,
            b,
            a_key,
            b_key,
            lab,
            host,
            viewer: Viewer::default(),
            seen: Arc::default(),
            _folders: folders,
        }
    }

    fn output(&self) -> Output {
        let seen = self.seen.clone();
        Arc::new(move |packet| {
            seen.lock().unwrap().push(packet);
            true
        })
    }

    fn open(&self, ask: Ask) -> Answer {
        self.viewer
            .open(Arc::new(self.a.clone()), &self.b_key, ask, self.output())
            .unwrap()
    }

    /// Pede e responde pelo outro lado.
    fn open_with(&self, ask: Ask, decision: Decision) -> Answer {
        thread::scope(|scope| {
            scope.spawn(|| {
                let request = wait_for(|| self.host.request());
                let id = serde_json::to_value(&request).unwrap()["id"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                assert!(self.host.decide(&id, decision));
                assert!(!self.host.decide(&id, Decision::Accept));
            });
            self.open(ask)
        })
    }

    fn allow(&self, permission: Permission) {
        self.b.allow_remote(&self.a_key, permission).unwrap();
    }

    fn frames(&self, kind: u8) -> usize {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|packet| packet[0] == kind).count()
    }

    fn event(&self, text: &str) -> bool {
        let seen = self.seen.lock().unwrap();
        seen.iter().any(|packet| {
            packet[0] == 3 && String::from_utf8_lossy(&packet[HEADER..]).contains(text)
        })
    }

    fn watching(&self) {
        let before = self.frames(VIDEO);
        wait_for(|| (self.frames(VIDEO) > before + 3).then_some(()));
    }

    /// A sessão terminou dos dois lados, com este motivo, e nada ficou ligado.
    #[track_caller]
    fn ended(&self, how: &str) {
        wait_for(|| {
            self.event(&format!("\"ended\",\"end\":\"{how}\""))
                .then_some(())
        });
        wait_for(|| (self.lab.quiet() && self.host.active().is_none()).then_some(()));
        wait_for(|| (!self.viewer.busy()).then_some(()));
        let ending = self.b.remote_sessions().unwrap()[0].ending.clone();
        assert_eq!(ending.as_deref(), Some(how));
        self.seen.lock().unwrap().clear();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.viewer.close();
        close(&self.a);
        close(&self.b);
    }
}

fn started(answer: &Answer) -> (bool, bool) {
    match answer {
        Answer::Started { control, audio, .. } => (*control, *audio),
        other => panic!("not started: {other:?}"),
    }
}

fn key(code: &str, down: bool) -> Message {
    Message::Gesture {
        gesture: Gesture::Key {
            code: code.into(),
            down,
        },
    }
}

#[test]
fn seeing_and_controlling_need_permission_acceptance_and_a_visible_notice() {
    let rig = Rig::new();
    // Pareado não quer dizer autorizado.
    assert_eq!(rig.open(ask(true, true)), Answer::NotAllowed);
    assert!(rig.host.request().is_none());
    assert!(!rig.viewer.busy());

    rig.allow(ALL);
    assert_eq!(
        rig.open_with(ask(true, true), Decision::Refuse),
        Answer::Declined
    );
    assert_eq!(rig.open(ask(true, false)), Answer::Expired);
    assert!(rig.host.request().is_none());
    assert!(rig.lab.quiet());

    rig.lab.alarm_fails.store(true, Ordering::SeqCst);
    assert_eq!(
        rig.open_with(ask(true, false), Decision::Accept),
        Answer::Unsafe
    );
    rig.lab.alarm_fails.store(false, Ordering::SeqCst);
    assert!(rig.b.remote_sessions().unwrap().is_empty());
    assert!(rig.lab.shots.lock().unwrap().is_empty());

    let answer = rig.open_with(ask(true, true), Decision::Accept);
    assert_eq!(started(&answer), (true, true));
    rig.watching();
    wait_for(|| (rig.frames(AUDIO) > 0 && rig.event("latency")).then_some(()));
    assert_eq!(rig.lab.alarms.load(Ordering::SeqCst), 1);
    assert_eq!(rig.lab.shots.lock().unwrap()[0].display, 1);
    let active = rig.host.active().unwrap();
    assert!(active.control && active.audio && !active.unattended);

    let click = Gesture::Button {
        button: Button::Left,
        down: true,
    };
    rig.viewer
        .send(vec![
            Message::Gesture {
                gesture: Gesture::Move { x: 1, y: 2 },
            },
            Message::Gesture { gesture: click },
            key("KeyA", true),
        ])
        .unwrap();
    wait_for(|| {
        rig.lab
            .did(r#"1:{"do":"key","code":"KeyA","down":true}"#)
            .then_some(())
    });
    assert!(rig.lab.did(r#"1:{"do":"move","x":1,"y":2}"#));
    assert!(rig.viewer.send(vec![key("Power", true)]).is_err());

    // Outra tela, outro tamanho e um quadro novo.
    let quality = Quality {
        auto: false,
        height: 720,
        fps: 30,
    };
    rig.viewer
        .send(vec![
            Message::Display { id: 7 },
            Message::Quality { quality },
        ])
        .unwrap();
    wait_for(|| {
        let shots = rig.lab.shots.lock().unwrap();
        let last = shots.last().unwrap();
        (last.display == 7 && last.height == 720 && last.fps == 30).then_some(())
    });
    rig.viewer
        .send(vec![Message::Refresh, key("KeyB", true)])
        .unwrap();
    wait_for(|| (rig.lab.refreshed.load(Ordering::SeqCst) > 0).then_some(()));
    wait_for(|| {
        rig.lab
            .did(r#"7:{"do":"key","code":"KeyB","down":true}"#)
            .then_some(())
    });
    assert!(!rig.lab.did("released"));

    rig.viewer.close();
    rig.ended("viewer");
    assert!(rig.lab.did("released"));
    let record = &rig.b.remote_sessions().unwrap()[0];
    assert!(record.control && !record.unattended && record.name == "PC");
}

#[test]
fn the_controlled_computer_ends_at_once_and_keeps_the_last_word() {
    let rig = Rig::new();
    rig.allow(ALL);
    started(&rig.open_with(ask(true, false), Decision::Accept));
    rig.watching();
    rig.viewer.send(vec![key("ShiftLeft", true)]).unwrap();
    wait_for(|| (!rig.lab.done.lock().unwrap().is_empty()).then_some(()));
    let pressed = Instant::now();
    rig.lab.press_stop();
    wait_for(|| rig.lab.did("released").then_some(()));
    assert!(pressed.elapsed() < Duration::from_secs(1));
    // Quem encerrou não vê a sessão voltar sozinha.
    rig.ended("local");
    assert!(rig.host.request().is_none());

    // Só mostrar, mesmo com o controle permitido.
    let answer = rig.open_with(ask(true, false), Decision::View);
    assert_eq!(started(&answer), (false, false));
    rig.watching();
    rig.lab.done.lock().unwrap().clear();
    rig.viewer
        .send(vec![key("KeyA", true), Message::Refresh])
        .unwrap();
    wait_for(|| (rig.lab.refreshed.load(Ordering::SeqCst) > 0).then_some(()));
    assert!(rig.lab.done.lock().unwrap().is_empty());

    // Bloquear a tela encerra, e ninguém entra enquanto isso.
    rig.host.lock_screen(true);
    rig.ended("locked");
    assert_eq!(rig.open(ask(false, false)), Answer::Locked);
    rig.host.lock_screen(false);

    // Desligar o Connect não é uma revogação.
    started(&rig.open_with(ask(false, false), Decision::Accept));
    rig.watching();
    close(&rig.b);
    wait_for(|| rig.host.active().is_none().then_some(()));
    let ending = rig.b.remote_sessions().unwrap()[0].ending.clone();
    assert_eq!(ending.as_deref(), Some("closed"));
}

#[test]
fn withdrawing_a_permission_or_the_pairing_reaches_the_open_session() {
    let rig = Rig::new();
    rig.allow(ALL);
    started(&rig.open_with(ask(true, false), Decision::Accept));
    rig.watching();
    rig.viewer.send(vec![key("KeyA", true)]).unwrap();
    wait_for(|| (!rig.lab.done.lock().unwrap().is_empty()).then_some(()));

    // Sem o controle, a imagem continua e as teclas são soltas.
    rig.allow(VIEW);
    wait_for(|| rig.event("controlOff").then_some(()));
    wait_for(|| rig.lab.did("released").then_some(()));
    rig.watching();
    rig.lab.done.lock().unwrap().clear();
    rig.viewer.send(vec![key("KeyB", true)]).unwrap();
    rig.watching();
    assert!(rig.lab.done.lock().unwrap().is_empty());
    rig.allow(Permission::default());
    rig.ended("revoked");
    assert_eq!(rig.open(ask(true, false)), Answer::NotAllowed);

    // Retirada enquanto o pedido espera.
    rig.allow(ALL);
    thread::scope(|scope| {
        scope.spawn(|| {
            wait_for(|| rig.host.request());
            rig.allow(Permission::default());
        });
        assert_eq!(rig.open(ask(false, false)), Answer::NotAllowed);
    });

    rig.allow(ALL);
    started(&rig.open_with(ask(true, false), Decision::Accept));
    rig.watching();
    rig.b.revoke(&rig.a_key).unwrap();
    wait_for(|| (rig.lab.quiet() && rig.host.active().is_none()).then_some(()));
    let ending = rig.b.remote_sessions().unwrap()[0].ending.clone();
    assert_eq!(ending.as_deref(), Some("revoked"));
}

#[test]
fn unattended_access_is_a_separate_choice_with_a_deadline() {
    let rig = Rig::new();
    let now = now_ms();
    // Sem permissão para ver, não há o que ligar.
    assert!(rig.b.set_unattended(&rig.a_key, Some(None)).is_err());
    rig.allow(ALL);
    assert!(rig
        .b
        .set_unattended(&rig.a_key, Some(Some(now - 1)))
        .is_err());
    let far = now + 400 * 24 * 60 * 60 * 1000;
    assert!(rig.b.set_unattended(&rig.a_key, Some(Some(far))).is_err());
    // Contado daqui: uma máquina lenta não pode gastar o prazo antes de ele começar.
    rig.b
        .set_unattended(&rig.a_key, Some(Some(now_ms() + 10_000)))
        .unwrap();
    assert!(rig.b.remote_peers().unwrap()[0].unattended);

    started(&rig.open(ask(true, false)));
    rig.watching();
    assert!(rig.host.active().unwrap().unattended);
    // Quem controla de longe não pode aumentar o próprio acesso.
    assert!(rig.b.set_unattended(&rig.a_key, Some(None)).is_err());
    // O prazo vale também para a sessão aberta.
    rig.ended("revoked");
    assert!(!rig.b.remote_peers().unwrap()[0].unattended);
    assert!(rig.b.remote_sessions().unwrap()[0].unattended);
    assert_eq!(
        rig.open_with(ask(true, false), Decision::Refuse),
        Answer::Declined
    );

    // Deixar de ver leva junto a entrada sem aceite.
    rig.b.set_unattended(&rig.a_key, Some(None)).unwrap();
    rig.allow(Permission::default());
    rig.allow(ALL);
    assert!(!rig.b.remote_peers().unwrap()[0].unattended);
}

#[test]
fn a_dropped_connection_returns_without_gaining_anything() {
    let rig = Rig::new();
    rig.allow(ALL);
    // Um quadro grande atravessa em pedaços.
    rig.lab.frame.store(700_000, Ordering::SeqCst);
    started(&rig.open_with(ask(true, false), Decision::Accept));
    rig.watching();
    let whole = rig.seen.lock().unwrap().iter().any(|packet| {
        packet[0] == VIDEO
            && packet.len() == 700_000 + HEADER
            && packet[HEADER..].iter().all(|b| *b == 5)
    });
    assert!(whole);

    // Um segundo pedido encontra o lugar ocupado.
    let other = Viewer::default();
    let busy = other
        .open(
            Arc::new(rig.a.clone()),
            &rig.b_key,
            ask(false, false),
            rig.output(),
        )
        .unwrap();
    assert_eq!(busy, Answer::Busy);

    let live = rig.a.state().unwrap().running.clone().unwrap();
    live.disconnect(Some(&rig.b_key));
    wait_for(|| rig.event("resumed").then_some(()));
    assert!(rig.host.request().is_none());
    rig.watching();
    let records = rig.b.remote_sessions().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[1].ending.as_deref(), Some("dropped"));
    rig.lab.press_stop();
    rig.ended("local");

    // Uma captura que não abre termina com o motivo certo.
    rig.lab.capture_fails.store(true, Ordering::SeqCst);
    started(&rig.open_with(ask(false, false), Decision::Accept));
    rig.ended("captureFailed");
}

#[test]
fn native_limits_are_told_apart() {
    let rig = Rig::new();
    rig.allow(ALL);
    let native = |screen, input| {
        let mut native = rig.lab.native.lock().unwrap();
        (native.screen, native.input) = (screen, input);
    };
    native(false, true);
    assert_eq!(rig.open(ask(true, false)), Answer::NeedsScreenPermission);
    native(true, false);
    let answer = rig.open_with(ask(true, false), Decision::Accept);
    assert!(matches!(
        answer,
        Answer::Started {
            control: false,
            input_blocked: true,
            ..
        }
    ));
}
