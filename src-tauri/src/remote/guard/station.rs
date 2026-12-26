//! O serviço do sistema, sem nada do Windows: quem pode falar com ele, quando ele atende pela
//! rede e quando uma sessão pode começar.

use std::{
    io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

use super::{receive, send, Call, Duct, Enrollment, Report, Return, Standings, PROTOCOL};
use crate::{
    connect::Connect,
    remote::{
        desk::{Alarm, Desk},
        host::Host,
        wire::End,
    },
};

const TALK: Duration = Duration::from_secs(5);
/// O SYNC da pessoa fala a cada poucos segundos. Depois deste silêncio, ele não está aberto.
const GONE: Duration = Duration::from_secs(10);
/// Tempo para o aviso de sessão aparecer na tela da pessoa.
const RING: Duration = Duration::from_secs(6);
const SESSIONS: usize = 30;

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

type Stop = Arc<dyn Fn() + Send + Sync>;

/// O que quem filma a tela protegida precisa saber da sessão.
#[derive(Default)]
pub(crate) struct Signs {
    /// Ninguém mais mostra o aviso de sessão: ele tem de aparecer em toda tela.
    outdoors: AtomicBool,
    stop: Mutex<Option<Stop>>,
}

impl Signs {
    pub(crate) fn outdoors(&self) -> bool {
        self.outdoors.load(Ordering::Acquire)
    }

    /// Alguém na frente do computador clicou no aviso.
    pub(crate) fn stop(&self) {
        let stop = held(&self.stop).clone();
        if let Some(stop) = stop {
            stop();
        }
    }
}

/// O aviso de sessão. Com alguém usando o computador, quem o mostra é o SYNC da pessoa, e a
/// sessão espera por ele. Sem ninguém, quem captura a tela mostra uma faixa nela.
#[derive(Default)]
struct Bell {
    signs: Arc<Signs>,
    showing: Mutex<bool>,
    changed: Condvar,
}

struct Ring(Arc<Bell>);
struct Rung(Arc<Bell>);
impl Drop for Rung {
    fn drop(&mut self) {
        *held(&self.0.showing) = false;
        *held(&self.0.signs.stop) = None;
    }
}

impl Alarm for Ring {
    fn raise(&self, stop: Stop) -> io::Result<Box<dyn Send>> {
        let rung = Box::new(Rung(self.0.clone()));
        *held(&self.0.signs.stop) = Some(stop);
        if self.0.signs.outdoors() {
            return Ok(rung);
        }
        let (showing, _) = self
            .0
            .changed
            .wait_timeout_while(held(&self.0.showing), RING, |showing| !*showing)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *showing {
            drop(showing);
            Ok(rung)
        } else {
            Err(io::ErrorKind::TimedOut.into())
        }
    }
    /// Ninguém aceita pedidos por aqui: só a senha abre.
    fn asking(&self) {}
}

/// Onde ficam as chaves deste computador para o serviço.
pub(crate) trait Vault: Send + Sync {
    fn keep(&self, connect: &Connect, enrollment: &Enrollment) -> io::Result<()>;
    fn start(&self, connect: &Connect) -> io::Result<()>;
}

/// O cofre da conta do serviço.
pub(crate) struct Account;
impl Vault for Account {
    fn keep(&self, connect: &Connect, enrollment: &Enrollment) -> io::Result<()> {
        connect.keep_guard_keys(enrollment)
    }
    fn start(&self, connect: &Connect) -> io::Result<()> {
        connect.start_guard()
    }
}

pub(crate) struct Station {
    connect: Connect,
    host: Host,
    bell: Arc<Bell>,
    vault: Box<dyn Vault>,
    /// Última notícia do SYNC da pessoa.
    heard: Mutex<Option<Instant>>,
    standings: Mutex<Option<Standings>>,
}

impl Station {
    pub(crate) fn open(
        directory: PathBuf,
        vault: Box<dyn Vault>,
        desk: impl FnOnce(Arc<Signs>) -> Arc<dyn Desk>,
    ) -> io::Result<Self> {
        let connect = Connect::open_guard(directory)?;
        let bell = Arc::new(Bell::default());
        let host = Host::with_password_only(
            desk(bell.signs.clone()),
            Box::new(Ring(bell.clone())),
            connect.remote_journal(),
            Box::new(|| {}),
        );
        connect.serve_remote_with(host.clone());
        let station = Self {
            connect,
            host,
            bell,
            vault,
            heard: Mutex::default(),
            standings: Mutex::default(),
        };
        if !station.connect.enrolled()?.is_empty() {
            station.vault.start(&station.connect)?;
        }
        Ok(station)
    }

    #[cfg(test)]
    pub(crate) fn connect(&self) -> &Connect {
        &self.connect
    }

    pub(crate) fn stop(&self) {
        let _ = self.connect.stop(false);
    }

    /// Chamado a cada segundo. `occupied` diz que alguém entrou no Windows.
    pub(crate) fn tick(&self, occupied: bool) {
        let app = held(&self.heard).is_some_and(|heard| heard.elapsed() < GONE);
        let before = self.bell.signs.outdoors();
        // Uma sessão que abriu a tela de login continua até o SYNC da pessoa abrir e assumir.
        let useful = !occupied || (before && self.host.active().is_some());
        let wanted = !app
            && useful
            && self
                .connect
                .enrolled()
                .is_ok_and(|enrolled| !enrolled.is_empty());
        self.outdoors(wanted);
    }

    fn outdoors(&self, wanted: bool) {
        self.bell.signs.outdoors.store(wanted, Ordering::Release);
        self.connect.go_outdoors(wanted);
    }

    fn report(&self) -> io::Result<Report> {
        let mut sessions = self.connect.remote_sessions()?;
        sessions.truncate(SESSIONS);
        Ok(Report {
            protocol: PROTOCOL,
            version: env!("CARGO_PKG_VERSION").into(),
            peers: self.connect.enrolled()?,
            active: self.host.active(),
            sessions,
        })
    }

    fn enroll(&self, enrollment: &Enrollment) -> io::Result<()> {
        // Confere e grava antes de guardar as chaves: um pedido inválido não troca nada.
        self.connect.stop(false)?;
        let result = self
            .connect
            .enroll(enrollment)
            .and_then(|()| self.vault.keep(&self.connect, enrollment));
        *held(&self.standings) = None;
        if !self.connect.enrolled()?.is_empty() {
            self.vault.start(&self.connect)?;
        }
        result
    }

    /// Atende um canal. `admin` confere se quem o abriu é um administrador com permissão elevada,
    /// e só é chamado depois de o pedido chegar.
    pub(crate) fn serve(
        &self,
        mut duct: Box<dyn Duct>,
        admin: impl FnOnce() -> bool,
    ) -> io::Result<()> {
        let call: Call = receive(&mut *duct, TALK)?;
        let done = |ok: bool| if ok { Return::Done } else { Return::Refused };
        let reply = match call {
            Call::Report { standings, showing } => {
                *held(&self.heard) = Some(Instant::now());
                self.outdoors(false);
                if held(&self.standings).as_ref() != Some(&standings) {
                    self.connect.keep_only(&standings)?;
                    *held(&self.standings) = Some(standings);
                }
                if showing && self.host.active().is_some() {
                    *held(&self.bell.showing) = true;
                    self.bell.changed.notify_all();
                }
                Return::Report {
                    report: self.report()?,
                }
            }
            Call::Tunnel { fingerprint } => {
                let known = self
                    .connect
                    .enrolled()?
                    .iter()
                    .any(|peer| peer.fingerprint == fingerprint);
                if known {
                    send(&mut *duct, &Return::Ready, TALK)?;
                    return self.connect.serve_inside(duct);
                }
                Return::Refused
            }
            Call::Stop => {
                self.host.stop(End::Local);
                Return::Done
            }
            Call::Forget { fingerprint } => done(self.connect.revoke(&fingerprint).is_ok()),
            Call::Enroll { enrollment } => done(admin() && self.enroll(&enrollment).is_ok()),
        };
        send(&mut *duct, &reply, TALK)
    }
}
