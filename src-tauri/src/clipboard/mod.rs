//! Área de transferência entre computadores pareados. Começa desligada, pede permissão por
//! computador e nunca envia o que o sistema ou o aplicativo de origem marcou como oculto.

pub(crate) mod commands;
pub(crate) mod content;
mod engine;
mod history;
pub(crate) mod offer;
pub(crate) mod secrets;
mod settings;
mod system;
#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests;

use std::{
    io,
    sync::{atomic::AtomicBool, Arc},
};

use tauri::{App, AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{
    connect::{self, ClipboardPeer},
    core::{
        diagnostics,
        events::{ClipboardNotice, Event, Events, Power, Received, Topic},
    },
};
use engine::{Engine, Network, Outcome, Signal};
use history::History;
use offer::{Answer, Inbox, Offer};
use settings::{Shortcut, Store};
use system::System;

pub(crate) struct Clipboard(Arc<Engine>);

struct Peers(AppHandle);
impl Network for Peers {
    fn peers(&self) -> Vec<ClipboardPeer> {
        connect::service(&self.0)
            .and_then(|connect| connect.clipboard_peers().ok())
            .unwrap_or_default()
    }

    fn send(
        &self,
        fingerprint: &str,
        offer: &Offer,
        bytes: &[u8],
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Answer> {
        connect::service(&self.0)
            .ok_or(io::ErrorKind::NotConnected)?
            .send_clipboard(fingerprint, offer, bytes, cancelled)
    }
}

/// Destino do que chega pelo Connect. Chamado quando o serviço abre.
pub(crate) fn inbox(app: &AppHandle) -> Arc<dyn Inbox> {
    app.state::<Clipboard>().0.clone()
}

pub(crate) fn measure(app: &AppHandle) -> Option<diagnostics::Database> {
    app.state::<Clipboard>().0.history.measure()
}

/// Precisa vir antes do Connect, que entrega aqui o que recebe.
pub(crate) fn setup(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let directory = app.path().app_local_data_dir().ok();
    let signals = handle.clone();
    let engine = Arc::new(Engine::new(
        Box::new(System::new()),
        Box::new(Peers(handle.clone())),
        Store(app.path().app_config_dir()?.join("clipboard.json")),
        History::open(directory.map(|path| path.join("clipboard")).as_deref()),
        Box::new(move |signal| match signal {
            Signal::Changed => {
                show_in_tray(&signals);
                let _ = signals.emit_to("main", "clipboard:changed", ());
            }
            Signal::Arrived => publish(&signals, ClipboardNotice::Arrived),
        }),
    ));
    app.manage(Clipboard(engine.clone()));

    let power = app.state::<Events>().subscribe(&[Topic::Power]);
    let watched = engine.clone();
    std::thread::Builder::new()
        .name("sync-clipboard-power".into())
        .spawn(move || loop {
            match power.next(None) {
                Received::Event(Event::Power(Power::Locked)) => watched.lock_screen(true),
                Received::Event(Event::Power(Power::Unlocked)) => watched.lock_screen(false),
                Received::Closed => return,
                _ => {}
            }
        })?;
    let watcher = engine.clone();
    std::thread::Builder::new()
        .name("sync-clipboard".into())
        .spawn(move || watcher.run())?;

    if let Some(shortcut) = engine
        .choices()
        .and_then(|choices| choices.active_shortcut())
    {
        // Sem o atalho, o botão e a bandeja continuam valendo.
        let _ = register(&handle, Some(shortcut));
    }
    Ok(())
}

/// Mostra na bandeja o que dá para fazer agora.
pub(crate) fn show_in_tray(app: &AppHandle) {
    if let Some((sharing, active, paused)) = app
        .try_state::<Clipboard>()
        .and_then(|clipboard| clipboard.0.summary())
    {
        crate::desktop::show_clipboard(app, sharing, active, paused);
    }
}

fn publish(app: &AppHandle, notice: ClipboardNotice) {
    app.state::<Events>().publish(Event::Clipboard(notice));
}

/// Troca o atalho global. O sistema avisa só quando a combinação exata é usada; nenhuma outra
/// tecla chega ao SYNC.
fn register(app: &AppHandle, shortcut: Option<Shortcut>) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    // Só os atalhos daqui. O que encerra um acesso remoto precisa continuar valendo.
    for shortcut in Shortcut::ALL {
        let _ = shortcuts.unregister(shortcut.keys().as_str());
    }
    let Some(shortcut) = shortcut else {
        return Ok(());
    };
    shortcuts
        .on_shortcut(shortcut.keys().as_str(), |app, _, event| {
            if event.state == ShortcutState::Pressed {
                send_in_background(app);
            }
        })
        .map_err(|_| "Outro programa já usa este atalho. Escolha outra letra.".into())
}

/// Envio sem a janela do SYNC à vista. O resultado chega como notificação.
pub(crate) fn send_in_background(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sent = app.state::<Clipboard>().0.send(None);
        let arrived = |outcome| matches!(outcome, Outcome::Applied | Outcome::Duplicate);
        publish(
            &app,
            match sent {
                Ok(deliveries) if deliveries.iter().all(|item| arrived(item.outcome)) => {
                    ClipboardNotice::Sent
                }
                Ok(deliveries) if deliveries.iter().any(|item| arrived(item.outcome)) => {
                    ClipboardNotice::PartlySent
                }
                Ok(_) => ClipboardNotice::Unsent,
                Err(_) => ClipboardNotice::Stopped,
            },
        );
    });
}

/// Pausa ou retoma pela bandeja.
pub(crate) fn toggle_pause(app: &AppHandle) {
    let engine = app.state::<Clipboard>().0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = if engine.summary().is_some_and(|(_, _, paused)| paused) {
            engine.resume()
        } else {
            engine.pause(None)
        };
    });
}
