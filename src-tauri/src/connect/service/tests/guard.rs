//! A sessão que termina no serviço do sistema: quem vê, o SYNC da pessoa que só repassa e o
//! serviço com a própria lista. As telas são simuladas, e um TCP local faz o papel do canal.

use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream},
};

use super::*;
use crate::remote::{
    fake::Lab,
    guard::{
        attendant::{Attendant, Door},
        station::{Station, Vault},
        Call, Duct, Enrollment, Return,
    },
    host::Host,
    password::Secret,
    viewer::Viewer,
    wire::{Answer, Ask, Gesture, Message, Permission, HEADER, VIDEO},
};

const PASSWORD: &str = "varanda-azul-42";

struct Cable(TcpStream);
impl Duct for Cable {
    fn read(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.0.set_read_timeout(Some(wait))?;
        self.0.read(data)
    }
    fn write(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        self.0.set_write_timeout(Some(wait))?;
        self.0.write(data)
    }
    fn twin(&self) -> Box<dyn Duct> {
        Box::new(Self(self.0.try_clone().unwrap()))
    }
    fn close(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

fn cable() -> (Box<dyn Duct>, Box<dyn Duct>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let left = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (right, _) = listener.accept().unwrap();
    for end in [&left, &right] {
        end.set_nodelay(true).unwrap();
    }
    (Box::new(Cable(left)), Box::new(Cable(right)))
}

/// A mesma chave do SYNC da pessoa, na memória em vez de no cofre do sistema.
struct Pocket(Vec<u8>);
impl Vault for Pocket {
    fn keep(&self, _: &Connect, enrollment: &Enrollment) -> io::Result<()> {
        assert_eq!(*enrollment.key, self.0);
        Ok(())
    }
    fn start(&self, connect: &Connect) -> io::Result<()> {
        connect.start_guard_with(true, |_| Tls::new(&self.0))
    }
}

struct Rig {
    a: Connect,
    b: Connect,
    a_key: String,
    b_key: String,
    material: Vec<u8>,
    /// A tela do serviço, e a do SYNC da pessoa, que não pode ser tocada por aqui.
    lab: Arc<Lab>,
    own: Arc<Lab>,
    host: Host,
    station: Arc<Station>,
    attendant: Arc<Attendant>,
    viewer: Viewer,
    seen: Arc<Mutex<Vec<Vec<u8>>>>,
    over: Arc<AtomicBool>,
    _folders: [tempfile::TempDir; 3],
}

fn knock(station: &Arc<Station>, admin: bool) -> Box<dyn Duct> {
    let (here, there) = cable();
    let station = station.clone();
    thread::spawn(move || {
        let _ = station.serve(there, || admin);
    });
    here
}

impl Rig {
    fn new() -> Self {
        Self::with(None)
    }

    /// `service` leva a outro serviço, no lugar do simulado.
    fn with(service: Option<Door>) -> Self {
        let folders = [(); 3].map(|()| tempfile::tempdir().unwrap());
        let material = material();
        let a = isolated_peer(folders[0].path(), "Notebook");
        let b = peer_with_identity(
            folders[1].path(),
            "PC",
            None,
            &Uuid::new_v4().to_string(),
            || Tls::new(&material),
        );
        pair(&a, &b);
        let (a_key, b_key) = (key_of(&a), key_of(&b));
        let (lab, own) = (Lab::new(), Lab::new());
        let host = own.host(b.remote_journal());
        b.serve_remote_with(host.clone());
        let desk = lab.clone();
        let station = Station::open(
            folders[2].path().join("guard"),
            Box::new(Pocket(material.clone())),
            move |_| desk.desk(),
        );
        let station = Arc::new(station.unwrap());
        let door = station.clone();
        let service = service.unwrap_or_else(|| Box::new(move || Ok(knock(&door, false))));
        let attendant = Attendant::new(service, host.clone());
        b.guard_with(attendant.clone());
        let rig = Self {
            a,
            b,
            a_key,
            b_key,
            material,
            lab,
            own,
            host,
            station,
            attendant,
            viewer: Viewer::default(),
            seen: Arc::default(),
            over: Arc::default(),
            _folders: folders,
        };
        rig.reachable();
        rig
    }

    fn reachable(&self) {
        wait_for(|| {
            probe_soon(&self.a, &self.b_key);
            self.a
                .remote_peers()
                .unwrap()
                .iter()
                .any(|peer| peer.responding && peer.supported == Some(true))
                .then_some(())
        });
    }

    /// O SYNC da pessoa aberto, falando com o serviço.
    fn attend(&self) {
        let (attendant, b, over) = (self.attendant.clone(), self.b.clone(), self.over.clone());
        thread::spawn(move || {
            let mut shown = None;
            while !over.load(Ordering::SeqCst) {
                let _ = attendant.round(&b, &mut shown);
                thread::sleep(Duration::from_millis(40));
            }
        });
    }

    fn allow(&self, control: bool) {
        let permission = Permission {
            view: true,
            control,
            audio: false,
        };
        self.b.allow_remote(&self.a_key, permission).unwrap();
        let secret = Secret::new(PASSWORD);
        self.b
            .set_unattended(&self.a_key, Some((None, &secret)))
            .unwrap();
    }

    fn enroll(&self, admin: bool) -> bool {
        let key = zeroize::Zeroizing::new(self.material.clone());
        let enrollment = Box::new(self.b.enrollment(&self.a_key, key, None).unwrap());
        let mut duct = knock(&self.station, admin);
        let wait = Duration::from_secs(10);
        crate::remote::guard::send(&mut *duct, &Call::Enroll { enrollment }, wait).unwrap();
        let reply = crate::remote::guard::receive::<Return>(&mut *duct, wait).unwrap();
        matches!(reply, Return::Done)
    }

    fn known(&self, wanted: bool) {
        wait_for(|| {
            let report = self.attendant.report()?;
            (report.peers.len() == wanted as usize).then_some(())
        });
    }

    fn open(&self, password: Option<&str>) -> Answer {
        let seen = self.seen.clone();
        let ask = Ask {
            control: true,
            audio: false,
            resume: None,
            password: password.map(Secret::new),
        };
        let output = Arc::new(move |packet| {
            seen.lock().unwrap().push(packet);
            true
        });
        self.viewer
            .open(Arc::new(self.a.clone()), &self.b_key, ask, output)
            .unwrap()
    }

    fn frames(&self) -> usize {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|packet| packet[0] == VIDEO).count()
    }

    fn watching(&self) {
        let before = self.frames();
        wait_for(|| (self.frames() > before + 3).then_some(()));
    }

    fn event(&self, text: &str) -> bool {
        self.seen.lock().unwrap().iter().any(|packet| {
            packet[0] == 3 && String::from_utf8_lossy(&packet[HEADER..]).contains(text)
        })
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        self.viewer.close();
        self.station.stop();
        close(&self.a);
        close(&self.b);
    }
}

#[test]
fn a_password_session_ends_in_the_service_even_with_the_screen_locked() {
    let rig = Rig::new();
    rig.allow(true);
    rig.attend();
    assert!(!rig.enroll(false), "só um administrador aumenta a lista");
    rig.known(false);
    assert!(rig.enroll(true));
    rig.known(true);

    // O SYNC da pessoa continua recusando com a tela bloqueada. Quem atende é o serviço.
    rig.host.lock_screen(true);
    let Answer::WrongPassword { left } = rig.open(Some("outra-senha-77")) else {
        panic!("a senha errada precisa ser recusada");
    };
    assert_eq!(left, 4);
    let answer = rig.open(Some(PASSWORD));
    assert!(matches!(answer, Answer::Started { control: true, .. }));
    rig.watching();
    assert_eq!(rig.own.capturing.load(Ordering::SeqCst), 0);
    assert_eq!(rig.own.alarms.load(Ordering::SeqCst), 1);
    assert!(rig.host.controlled());
    let gesture = Gesture::Key {
        code: "Enter".into(),
        down: true,
    };
    rig.viewer.send(vec![Message::Gesture { gesture }]).unwrap();
    wait_for(|| {
        rig.lab
            .did(r#"1:{"do":"key","code":"Enter","down":true}"#)
            .then_some(())
    });

    // O atalho do aviso encerra a sessão que está no serviço, e ela entra no registro daqui.
    rig.own.press_stop();
    wait_for(|| rig.event("\"end\":\"local\"").then_some(()));
    wait_for(|| (rig.host.active().is_none() && rig.lab.quiet()).then_some(()));
    let sessions = wait_for(|| {
        Some(rig.b.remote_sessions().unwrap())
            .filter(|sessions| sessions.first().is_some_and(|item| item.ending.is_some()))
    });
    assert_eq!(sessions.len(), 1);
    assert!(sessions[0].unattended && sessions[0].control);
}

#[test]
fn withdrawing_here_reaches_the_service_and_nothing_here_can_widen_it() {
    let rig = Rig::new();
    rig.allow(true);
    rig.attend();
    assert!(rig.enroll(true));
    rig.known(true);
    assert!(matches!(rig.open(Some(PASSWORD)), Answer::Started { .. }));
    rig.watching();
    // Menos permissão chega à sessão aberta.
    let view = |control| Permission {
        view: true,
        control,
        audio: false,
    };
    rig.b.allow_remote(&rig.a_key, view(false)).unwrap();
    wait_for(|| rig.event("controlOff").then_some(()));
    // Mais permissão não: o serviço só a recebe de um administrador.
    rig.own.press_stop();
    wait_for(|| rig.host.active().is_none().then_some(()));
    wait_for(|| (!rig.viewer.busy()).then_some(()));
    rig.b.allow_remote(&rig.a_key, view(true)).unwrap();
    thread::sleep(Duration::from_millis(300));
    let there = rig.attendant.report().unwrap().peers[0].permission;
    assert!(there.view && !there.control);
    // Enquanto o serviço permite menos, quem atende é o SYNC da pessoa, com as regras dele.
    rig.host.lock_screen(true);
    assert_eq!(rig.open(Some(PASSWORD)), Answer::Locked);
    rig.host.lock_screen(false);
    let answer = rig.open(Some(PASSWORD));
    assert!(matches!(answer, Answer::Started { control: true, .. }));
    rig.watching();
    assert!(rig.own.capturing.load(Ordering::SeqCst) == 1 && rig.lab.quiet());
    // Desligar a senha aqui encerra a sessão e apaga o par do serviço.
    rig.b.set_unattended(&rig.a_key, None).unwrap();
    rig.known(false);
    wait_for(|| rig.host.active().is_none().then_some(()));
    wait_for(|| (!rig.viewer.busy()).then_some(()));
    assert!(rig.event("\"ended\""));
    assert_eq!(rig.open(Some(PASSWORD)), Answer::PasswordOff);
}

#[test]
fn without_the_notice_on_the_screen_the_service_shows_nothing() {
    let rig = Rig::new();
    rig.allow(true);
    rig.own.alarm_fails.store(true, Ordering::SeqCst);
    rig.attend();
    assert!(rig.enroll(true));
    rig.known(true);
    assert_eq!(rig.open(Some(PASSWORD)), Answer::Unsafe);
    assert_eq!(rig.frames(), 0);
}

#[test]
fn before_anyone_signs_in_the_service_answers_and_then_hands_over() {
    let rig = Rig::new();
    rig.allow(true);
    assert!(rig.enroll(true));
    // Com alguém no computador e o SYNC fechado, ninguém responde.
    let port = |connect: &Connect| connect.state().unwrap().running.as_ref().unwrap().address;
    rig.station.tick(true);
    let door = port(rig.station.connect());
    thread::sleep(Duration::from_millis(500));
    assert!(TcpStream::connect(door).is_err());

    // O computador ligou e ninguém entrou: o SYNC da pessoa não existe ainda.
    close(&rig.b);
    rig.station.tick(false);
    let find = |address: SocketAddrV4| {
        let mut state = rig.a.state().unwrap();
        let mut peer = store::find(&state.db, &rig.b_key).unwrap().unwrap();
        peer.address = address.to_string();
        store::seen(&state.db, &peer).unwrap();
        state.reach.remove(&rig.b_key);
    };
    find(door);
    rig.reachable();
    let cursor = || shared::read_cursor(&rig.a.state().unwrap().db, &rig.b_key).unwrap();
    let before = cursor();
    // Sem senha não há quem aceite, e nada além da tela é atendido.
    assert_eq!(rig.open(None), Answer::Locked);
    assert!(matches!(rig.open(Some(PASSWORD)), Answer::Started { .. }));
    rig.watching();
    // Alguém entra: a sessão segue até o SYNC da pessoa abrir.
    rig.station.tick(true);
    rig.watching();
    assert!(rig.a.is_paired(&rig.b_key));
    assert_eq!(cursor(), before);

    // O SYNC abre com a mesma chave. A sessão cai e volta sozinha por dentro dele, sem senha.
    let reopened = rig.b.installation().unwrap();
    rig.b
        .enable_with(&reopened, "PC", true, false, |_, _| Tls::new(&rig.material))
        .unwrap();
    rig.attend();
    wait_for(|| rig.event("reconnecting").then_some(()));
    find(port(&rig.b));
    wait_up_to(30, || {
        probe_soon(&rig.a, &rig.b_key);
        rig.event("resumed").then_some(())
    });
    rig.watching();
    assert!(rig.host.active().is_some());
    assert_eq!(rig.own.alarms.load(Ordering::SeqCst), 1);
}

/// Instala o serviço de verdade, mostra a tela, bloqueia o Windows e continua mostrando. Precisa
/// de um computador descartável e de um administrador: só roda no CI, com o programa pronto em
/// `SYNC_GUARD_PROGRAM` e a senha da conta em `SYNC_GUARD_LOGIN`. O vídeo de cada parte vai para `SYNC_GUARD_FILMS`.
#[cfg(windows)]
#[test]
#[ignore = "instala um serviço no Windows"]
fn the_installed_service_shows_the_locked_screen_and_unlocks_it() {
    use crate::remote::win::guard;
    use windows_sys::Win32::System::Shutdown::LockWorkStation;

    let path = |name| std::path::PathBuf::from(std::env::var_os(name).expect(name));
    let (program, films) = (path("SYNC_GUARD_PROGRAM"), path("SYNC_GUARD_FILMS"));
    struct Clean;
    impl Drop for Clean {
        fn drop(&mut self) {
            println!("registro do serviço: {}", guard::log());
            let removed = guard::remove();
            println!("retirada: {removed:?}");
            assert!(removed.is_ok() || thread::panicking());
        }
    }
    let _clean = Clean;
    let rig = Rig::with(Some(Box::new(guard::knock)));
    rig.allow(true);
    rig.attend();
    let key = zeroize::Zeroizing::new(rig.material.clone());
    let mut enrollment = rig.b.enrollment(&rig.a_key, key, None).unwrap();
    // O programa pronto recusa rotas para o próprio computador. Este teste não usa a rede dele.
    enrollment.peer.route.address = "192.168.77.1:50000".into();
    guard::trial(enrollment, &program).unwrap();
    rig.known(true);

    let film = |name: &str| {
        let seen = rig.seen.lock().unwrap();
        let video: Vec<u8> = seen
            .iter()
            .filter(|packet| packet[0] == VIDEO)
            .flat_map(|packet| packet[HEADER..].iter().copied())
            .collect();
        println!("{name}: {} bytes", video.len());
        for packet in seen.iter().filter(|packet| packet[0] == 3) {
            let text = String::from_utf8_lossy(&packet[HEADER..]);
            if !text.contains("latency") {
                println!("aviso: {text}");
            }
        }
        std::fs::write(films.join(name), video).unwrap();
    };
    let answer = rig.open(Some(PASSWORD));
    println!("resposta: {answer:?}");
    assert!(matches!(answer, Answer::Started { control: true, .. }));
    let moving = |seconds: u64| {
        // Uma tela parada não gera quadros novos: o mouse faz a imagem mudar.
        for step in 0..seconds * 10 {
            let gesture = Gesture::Move {
                x: 10_000 + (step % 20) as u16 * 2_000,
                y: 30_000,
            };
            // Os gestos só têm por onde ir depois que a imagem abre.
            let _ = rig.viewer.send(vec![Message::Gesture { gesture }]);
            thread::sleep(Duration::from_millis(100));
        }
    };
    moving(5);
    film("aberta.h264");
    let before = rig.frames();
    assert!(before > 3, "{before} quadros");

    assert_ne!(unsafe { LockWorkStation() }, 0);
    moving(12);
    film("bloqueada.h264");
    let after = rig.frames();
    println!("quadros: {before} e {after}");
    assert!(after > before + 3, "{before} e {after} quadros");
    assert!(!rig.event("\"ended\""));
    assert!(rig.host.active().is_some());
    assert_ne!(guard::front().as_deref(), Some("Default"));

    // A pessoa digita a senha do Windows de longe, como faria no teclado dele.
    let login = std::env::var("SYNC_GUARD_LOGIN").expect("SYNC_GUARD_LOGIN");
    let press = |code: &str| {
        for down in [true, false] {
            let code = code.into();
            let gesture = Gesture::Key { code, down };
            rig.viewer.send(vec![Message::Gesture { gesture }]).unwrap();
        }
        thread::sleep(Duration::from_secs(3));
    };
    press("Space");
    for letter in login.chars() {
        let text = letter.to_string();
        let gesture = Gesture::Text { text };
        rig.viewer.send(vec![Message::Gesture { gesture }]).unwrap();
        thread::sleep(Duration::from_millis(60));
    }
    film("senha.h264");
    press("Enter");
    moving(8);
    film("desbloqueada.h264");
    assert_eq!(guard::front().as_deref(), Some("Default"));
    assert!(!rig.event("\"ended\""));

    // Um programa comum pede administrador, e a pessoa responde "Sim" de longe.
    let allowed = films.join("permitido.txt");
    if std::env::var_os("SYNC_GUARD_PROMPT").is_some() {
        let task = |words: &[&str]| {
            let run = std::process::Command::new("schtasks").args(words).status();
            assert!(run.unwrap().success());
        };
        task(&["/run", "/tn", "sync-prompt"]);
        wait_up_to(40, || {
            (guard::front().as_deref() != Some("Default")).then_some(())
        });
        moving(4);
        film("aviso.h264");
        assert!(!allowed.exists());
        for (code, down) in [
            ("AltLeft", true),
            ("KeyY", true),
            ("KeyY", false),
            ("AltLeft", false),
        ] {
            let code = code.into();
            let gesture = Gesture::Key { code, down };
            rig.viewer.send(vec![Message::Gesture { gesture }]).unwrap();
            thread::sleep(Duration::from_millis(80));
        }
        wait_up_to(20, || allowed.exists().then_some(()));
        moving(3);
        film("respondido.h264");
        assert_eq!(guard::front().as_deref(), Some("Default"));
        assert!(!rig.event("\"ended\""));
    } else {
        println!("aviso de administrador: não conferido");
    }

    rig.own.press_stop();
    wait_for(|| rig.event("\"end\":\"local\"").then_some(()));
}
