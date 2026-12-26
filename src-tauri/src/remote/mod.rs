//! Acesso remoto próprio: ver e controlar a tela de um computador pareado. O Connect cuida de
//! identidade e permissão. Aqui ficam a sessão, a captura e o que acontece em cada lado.

pub(crate) mod commands;
pub(crate) mod desk;
#[cfg(test)]
pub(crate) mod fake;
pub(crate) mod guard;
pub(crate) mod host;
mod indicator;
mod keys;
#[cfg(target_os = "macos")]
mod mac;
mod pace;
pub(crate) mod password;
pub(crate) mod viewer;
#[cfg(target_os = "windows")]
pub(crate) mod win;
pub(crate) mod wire;

use std::{
    io,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use tauri::{App, AppHandle, Emitter, Manager};

use crate::{
    connect,
    core::events::{Event, Events, Power, Received, Topic},
};
use guard::attendant::{Attendant, Door};
use host::{Host, Journal};
pub(crate) use indicator::LABEL as INDICATOR;
use viewer::Viewer;
use wire::{End, Guest, Permission};

pub(crate) struct Remote {
    host: Host,
    viewer: Viewer,
    flow: Mutex<Arc<Flow>>,
    /// O serviço que alcança a tela de login, onde ele existe.
    guard: Option<Arc<Attendant>>,
}

/// Quantos pacotes a tela daqui ainda não leu. Uma tela que não acompanha segura a rede, e o
/// outro computador passa a codificar menos.
#[derive(Default)]
struct Flow {
    waiting: Mutex<u32>,
    read: Condvar,
}

impl Flow {
    const LIMIT: u32 = 240;
    const GONE: Duration = Duration::from_secs(8);

    /// Falso quando a tela deixou de ler.
    fn enter(&self) -> bool {
        let Ok(waiting) = self.waiting.lock() else {
            return false;
        };
        let deadline = Instant::now() + Self::GONE;
        let mut waiting = waiting;
        while *waiting >= Self::LIMIT {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            match self.read.wait_timeout(waiting, left) {
                Ok((next, _)) => waiting = next,
                Err(_) => return false,
            }
        }
        *waiting += 1;
        true
    }

    fn seen(&self, count: u32) {
        if let Ok(mut waiting) = self.waiting.lock() {
            *waiting = waiting.saturating_sub(count);
        }
        self.read.notify_all();
    }
}

/// O Connect pode ser reaberto depois de uma recuperação. O registro acompanha o que está aberto.
struct Records(AppHandle);
impl Records {
    fn open(&self) -> io::Result<Box<dyn Journal>> {
        connect::service(&self.0)
            .map(|connect| connect.remote_journal())
            .ok_or_else(|| io::ErrorKind::NotConnected.into())
    }
}
impl Journal for Records {
    fn started(
        &self,
        session: &str,
        guest: &Guest,
        used: Permission,
        unattended: bool,
    ) -> io::Result<()> {
        self.open()?.started(session, guest, used, unattended)
    }
    fn ended(&self, session: &str, end: End) {
        if let Ok(journal) = self.open() {
            journal.ended(session, end);
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
struct Nothing;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl desk::Desk for Nothing {
    fn native(&self) -> desk::Native {
        desk::Native::default()
    }
    fn displays(&self) -> io::Result<Vec<wire::Display>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn capture(&self, _: desk::Shot, _: Arc<dyn desk::Sink>) -> io::Result<Box<dyn desk::Capture>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    fn hands(&self, _: u32) -> io::Result<Box<dyn desk::Hands>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

fn desk() -> Arc<dyn desk::Desk> {
    #[cfg(target_os = "macos")]
    return Arc::new(mac::Mac);
    #[cfg(target_os = "windows")]
    return Arc::new(win::Windows);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Arc::new(Nothing);
}

/// Quem responde pela tela daqui. Chamado quando o Connect abre.
pub(crate) fn host(app: &AppHandle) -> Host {
    app.state::<Remote>().host.clone()
}

/// O caminho até o serviço do sistema. Só o Windows tem um.
fn door() -> Option<Door> {
    #[cfg(target_os = "windows")]
    return Some(Box::new(win::guard::knock));
    #[cfg(not(target_os = "windows"))]
    None
}

/// Quem fala com o serviço do sistema, para o Connect repassar as conexões.
pub(crate) fn attendant(app: &AppHandle) -> Option<Arc<Attendant>> {
    app.state::<Remote>().guard.clone()
}

/// Os outros papéis deste programa no Windows: o serviço, quem filma e quem instala. Falso quando
/// ele foi aberto para ser o SYNC da pessoa.
pub(crate) fn play_part() -> bool {
    #[cfg(target_os = "windows")]
    return win::guard::play_part();
    #[cfg(not(target_os = "windows"))]
    false
}

/// Precisa vir depois do Connect, que diz quem ainda pode entrar.
pub(crate) fn start(app: &App) -> io::Result<()> {
    let handle = app.handle().clone();
    let Some(attendant) = attendant(&handle) else {
        return Ok(());
    };
    std::thread::Builder::new()
        .name("sync-remote-guard".into())
        .spawn(move || {
            attendant.run(
                || connect::service(&handle),
                || {
                    let _ = handle.emit_to("main", "remote:changed", ());
                },
            );
        })?;
    Ok(())
}

/// Precisa vir antes do Connect, que entrega aqui os pedidos.
pub(crate) fn setup(app: &App) -> io::Result<()> {
    let handle = app.handle().clone();
    let told = handle.clone();
    let host = Host::new(
        desk(),
        Box::new(indicator::Indicator(handle.clone())),
        Box::new(Records(handle)),
        Box::new(move || {
            let _ = told.emit_to("main", "remote:changed", ());
        }),
    );
    app.manage(indicator::Letter::default());
    app.manage(Remote {
        host: host.clone(),
        viewer: Viewer::default(),
        flow: Mutex::default(),
        guard: door().map(|door| Attendant::new(door, host.clone())),
    });
    let power = app.state::<Events>().subscribe(&[Topic::Power]);
    std::thread::Builder::new()
        .name("sync-remote-power".into())
        .spawn(move || loop {
            match power.next(None) {
                Received::Event(Event::Power(Power::Locked)) => host.lock_screen(true),
                Received::Event(Event::Power(Power::Unlocked)) => host.lock_screen(false),
                Received::Closed => return,
                _ => {}
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_stops_reading_holds_the_network() {
        let flow = Arc::new(Flow::default());
        for _ in 0..Flow::LIMIT {
            assert!(flow.enter());
        }
        let blocked = flow.clone();
        let waiting = std::thread::spawn(move || {
            let began = Instant::now();
            (blocked.enter(), began.elapsed())
        });
        std::thread::sleep(Duration::from_millis(120));
        flow.seen(16);
        let (entered, waited) = waiting.join().unwrap();
        assert!(entered && waited >= Duration::from_millis(80));
    }
}
