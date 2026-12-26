//! O SYNC da pessoa falando com o serviço do sistema: conta quem ainda pode entrar, mostra o
//! aviso das sessões que ele atende e repassa a conexão dos pares.

use std::{
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use super::{receive, send, Call, Duct, Guard, Report, Return, PROTOCOL};
use crate::{
    connect::Connect,
    remote::{
        host::{Host, Outside},
        wire::Permission,
    },
};

const TALK: Duration = Duration::from_secs(5);
const CALM: Duration = Duration::from_secs(2);
const BUSY: Duration = Duration::from_millis(250);
/// Depois de repassar uma conexão, uma sessão pode começar a qualquer momento.
const ALERT: Duration = Duration::from_secs(15);

/// Abre um canal com o serviço. Falha quando ele não está instalado.
pub(crate) type Door = Box<dyn Fn() -> io::Result<Box<dyn Duct>> + Send + Sync>;

#[derive(Default)]
struct State {
    report: Option<Report>,
    alert: Option<Instant>,
    nudged: bool,
}

pub(crate) struct Attendant {
    door: Door,
    host: Host,
    state: Mutex<State>,
    wake: Condvar,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// O serviço permite pelo menos o que o SYNC da pessoa permite.
pub(crate) fn covers(there: Permission, here: Permission) -> bool {
    there.view && (there.control || !here.control) && (there.audio || !here.audio)
}

impl Guard for Attendant {
    fn tunnel(
        &self,
        fingerprint: &str,
        permission: Permission,
    ) -> io::Result<Option<Box<dyn Duct>>> {
        // Uma sessão aceita aqui ocupa a tela. Uma do próprio serviço abre a segunda conexão.
        if !self.host.open_to(fingerprint) || !self.serves(fingerprint, permission) {
            return Ok(None);
        }
        let mut duct = (self.door)()?;
        let call = Call::Tunnel {
            fingerprint: fingerprint.to_owned(),
        };
        send(&mut *duct, &call, TALK)?;
        match receive(&mut *duct, TALK)? {
            Return::Ready => {
                held(&self.state).alert = Some(Instant::now());
                self.nudge();
                Ok(Some(duct))
            }
            _ => Ok(None),
        }
    }
}

impl Attendant {
    pub(crate) fn new(door: Door, host: Host) -> Arc<Self> {
        Arc::new(Self {
            door,
            host,
            state: Mutex::default(),
            wake: Condvar::new(),
        })
    }

    /// A última notícia do serviço. `None` quando ele não respondeu.
    pub(crate) fn report(&self) -> Option<Report> {
        held(&self.state).report.clone()
    }

    fn serves(&self, fingerprint: &str, permission: Permission) -> bool {
        self.report().is_some_and(|report| {
            report.protocol == PROTOCOL
                && report.peers.iter().any(|peer| {
                    peer.fingerprint == fingerprint && covers(peer.permission, permission)
                })
        })
    }

    /// Espera a próxima notícia mostrar o que acabou de ser pedido.
    pub(crate) fn wait_for(&self, wanted: impl Fn(&Report) -> bool, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        loop {
            self.nudge();
            std::thread::sleep(Duration::from_millis(150));
            if self.report().is_some_and(|report| wanted(&report)) {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
        }
    }

    /// Algo mudou aqui e o serviço precisa saber já.
    pub(crate) fn nudge(&self) {
        held(&self.state).nudged = true;
        self.wake.notify_all();
    }

    pub(crate) fn call(&self, call: &Call) -> io::Result<Return> {
        let mut duct = (self.door)()?;
        send(&mut *duct, call, TALK)?;
        receive(&mut *duct, TALK)
    }

    fn talk(&self, connect: &Connect, showing: bool) -> io::Result<Report> {
        // Sem o serviço, não há o que ler nem o que contar.
        let mut duct = (self.door)()?;
        let call = Call::Report {
            standings: connect.guard_standings()?,
            showing,
        };
        send(&mut *duct, &call, TALK)?;
        match receive(&mut *duct, TALK)? {
            Return::Report { report } => Ok(report),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    /// Uma rodada: conta, ouve e deixa o aviso igual ao que o serviço diz.
    pub(crate) fn round(
        self: &Arc<Self>,
        connect: &Connect,
        shown: &mut Option<Outside>,
    ) -> io::Result<bool> {
        let report = match self.talk(connect, shown.is_some()) {
            Ok(report) => report,
            Err(problem) => {
                let known = held(&self.state).report.take().is_some();
                *shown = None;
                return if known { Ok(true) } else { Err(problem) };
            }
        };
        match (&report.active, &shown) {
            (None, _) => *shown = None,
            (Some(active), Some(outside)) => outside.update(active.clone()),
            (Some(active), None) => {
                let attendant = Arc::downgrade(self);
                let stop = Arc::new(move || {
                    if let Some(attendant) = attendant.upgrade() {
                        std::thread::spawn(move || {
                            let _ = attendant.call(&Call::Stop);
                        });
                    }
                });
                // Sem o aviso, o serviço não começa a mostrar a tela.
                *shown = self.host.outside(active.clone(), stop).ok();
                if shown.is_some() {
                    self.talk(connect, true)?;
                }
            }
        }
        let imported = connect.note_guard_sessions(&report.sessions)?;
        let mut state = held(&self.state);
        let key = |report: &Report| {
            let peers = report.peers.iter();
            let peers: Vec<_> = peers
                .map(|peer| {
                    (
                        peer.fingerprint.clone(),
                        peer.since,
                        peer.failures,
                        covers(
                            peer.permission,
                            Permission {
                                view: true,
                                control: true,
                                audio: true,
                            },
                        ),
                    )
                })
                .collect();
            (report.version.clone(), peers)
        };
        let changed = state.report.as_ref().map(key) != Some(key(&report));
        state.report = Some(report);
        Ok(imported || changed)
    }

    /// Fica até o SYNC fechar. `connect` pode mudar depois de uma recuperação.
    pub(crate) fn run(self: &Arc<Self>, connect: impl Fn() -> Option<Connect>, changed: impl Fn()) {
        let mut shown = None;
        loop {
            if let Some(connect) = connect() {
                if self.round(&connect, &mut shown).unwrap_or(false) {
                    changed();
                }
            }
            let state = held(&self.state);
            let alert = state.alert.is_some_and(|since| since.elapsed() < ALERT);
            let wait = if shown.is_some() || alert { BUSY } else { CALM };
            let (mut state, _) = self
                .wake
                .wait_timeout_while(state, wait, |state| !state.nudged)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.nudged = false;
        }
    }
}
