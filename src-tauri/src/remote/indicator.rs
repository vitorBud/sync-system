//! O aviso de que alguém está vendo esta tela: uma janela pequena, sempre à frente, com um botão
//! que encerra, e um atalho do teclado que faz o mesmo.

use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use super::desk::Alarm;
use crate::core::events::{Event, Events, RequestKind};

pub(crate) const LABEL: &str = "remote-indicator";
const SIZE: (f64, f64) = (344.0, 72.0);
/// Se outro programa já usa a primeira letra, as outras servem.
const LETTERS: [char; 3] = ['X', 'Q', 'K'];

type Stop = Arc<dyn Fn() + Send + Sync>;

pub(super) struct Indicator(pub(super) AppHandle);

/// O atalho em uso, para a tela dizer qual é.
#[derive(Default)]
pub(super) struct Letter(std::sync::Mutex<Option<char>>);
impl Letter {
    pub(super) fn get(&self) -> Option<char> {
        *self.0.lock().ok()?
    }
}

struct Raised {
    app: AppHandle,
    keys: Option<String>,
    over: Arc<AtomicBool>,
}

fn keys(letter: char) -> String {
    let with = if cfg!(target_os = "macos") {
        "Control+Alt+Super"
    } else {
        "Control+Shift+Alt"
    };
    format!("{with}+Key{letter}")
}

fn open(app: &AppHandle, stop: Stop, over: Arc<AtomicBool>) -> tauri::Result<bool> {
    let mut builder =
        WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("indicator.html".into()))
            .title(crate::core::language::tr("SYNC: acesso remoto ativo"))
            .inner_size(SIZE.0, SIZE.1)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .decorations(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(false);
    if let Some(monitor) = app.primary_monitor()? {
        let scale = monitor.scale_factor();
        let place: LogicalPosition<f64> = monitor.position().to_logical(scale);
        let area: LogicalSize<f64> = monitor.size().to_logical(scale);
        // Acima do Dock ou da barra de tarefas. Dá para arrastar.
        builder = builder.position(
            place.x + area.width - SIZE.0 - 20.0,
            place.y + area.height - SIZE.1 - 96.0,
        );
    }
    let window = builder.build()?;
    window.on_window_event(move |event| {
        // Fechar o aviso é uma forma de encerrar. Ele nunca some com a sessão aberta.
        if matches!(
            event,
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
        ) && !over.load(Ordering::Acquire)
        {
            stop();
        }
    });
    window.is_visible()
}

impl Alarm for Indicator {
    fn raise(&self, stop: Stop) -> io::Result<Box<dyn Send>> {
        // Se algo falhar daqui em diante, o `Drop` desfaz o que já foi feito.
        let mut raised = Raised {
            app: self.0.clone(),
            keys: None,
            over: Arc::new(AtomicBool::new(false)),
        };
        let shortcuts = self.0.global_shortcut();
        let letter = LETTERS.into_iter().find(|letter| {
            let stop = stop.clone();
            shortcuts
                .on_shortcut(keys(*letter).as_str(), move |_, _, event| {
                    if event.state == ShortcutState::Pressed {
                        stop();
                    }
                })
                .is_ok()
        });
        let letter = letter.ok_or_else(|| io::Error::other("no shortcut left"))?;
        raised.keys = Some(keys(letter));
        if let Some(shown) = self.0.try_state::<Letter>() {
            if let Ok(mut shown) = shown.0.lock() {
                *shown = Some(letter);
            }
        }
        match open(&self.0, stop, raised.over.clone()) {
            Ok(true) => Ok(Box::new(raised)),
            _ => Err(io::Error::other("session notice unavailable")),
        }
    }

    fn asking(&self) {
        self.0
            .state::<Events>()
            .publish(Event::Request(RequestKind::RemoteAccess));
    }
}

impl Drop for Raised {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Release);
        if let Some(keys) = &self.keys {
            let _ = self.app.global_shortcut().unregister(keys.as_str());
        }
        if let Some(window) = self.app.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
        // A próxima sessão usa o mesmo nome de janela.
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.app.get_webview_window(LABEL).is_some() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
    }
}
