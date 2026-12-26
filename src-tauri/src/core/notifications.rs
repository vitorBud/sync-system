//! Notificações do sistema, por categoria. O texto nunca leva nome, arquivo ou endereço, porque
//! aparece fora do SYNC e até na tela bloqueada.

use std::{
    collections::HashMap,
    fs, io,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_notification::NotificationExt;

use super::{
    events::{ClipboardNotice, Event, Events, Received, RequestKind, Topic, TransferResult},
    language::tr,
    settings::replace_file,
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub(crate) struct Preferences {
    requests: bool,
    transfers: bool,
    automations: bool,
    devices: bool,
    clipboard: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            requests: true,
            transfers: true,
            automations: true,
            // Computadores entram e saem o dia todo.
            devices: false,
            clipboard: true,
        }
    }
}

pub(crate) struct Store {
    path: PathBuf,
    writing: Mutex<()>,
}

impl Store {
    fn load(&self) -> Result<Preferences, String> {
        match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|_| "As preferências de notificação foram salvas por outra versão. O arquivo foi preservado.".into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
            Err(_) => Err("Não foi possível ler as preferências de notificação.".into()),
        }
    }

    fn save(&self, preferences: Preferences) -> Result<(), String> {
        let _guard = self
            .writing
            .lock()
            .map_err(|_| "As preferências de notificação estão indisponíveis.")?;
        self.load()?;
        let bytes =
            serde_json::to_vec_pretty(&preferences).map_err(|_| "Preferências inválidas.")?;
        replace_file(&self.path, &bytes)
    }
}

/// Texto de um evento, quando a categoria dele está ligada.
fn message(event: &Event, wanted: Preferences) -> Option<&'static str> {
    let (enabled, text) = match event {
        Event::Request(kind) => (
            wanted.requests,
            match kind {
                RequestKind::Pairing => {
                    "Um computador quer parear com este. Compare o código no SYNC."
                }
                RequestKind::Route => {
                    "Um computador pareado quer configurar o acesso de fora de casa."
                }
                RequestKind::RemoteAccess => {
                    "Um computador pareado quer ver a tela deste. Responda no SYNC."
                }
                RequestKind::SharedFile => "Um computador pareado pediu um arquivo.",
                RequestKind::IncomingFile => {
                    "Um computador pareado quer enviar um arquivo. Escolha onde salvar."
                }
            },
        ),
        Event::Transfer { incoming, result } => (
            wanted.transfers,
            match (result, incoming) {
                (TransferResult::Completed, true) => "Um arquivo foi recebido.",
                (TransferResult::Completed, false) => "Um arquivo foi entregue.",
                (TransferResult::Declined, false) => "O outro computador não aceitou o arquivo.",
                (TransferResult::Failed, _) => {
                    "Uma transferência não terminou. Abra o SYNC para ver o motivo."
                }
                // Foi uma escolha sua.
                (TransferResult::Declined, true) | (TransferResult::Cancelled, _) => return None,
            },
        ),
        Event::AutomationFinished { success } => (
            wanted.automations,
            if *success {
                "Uma automação foi executada."
            } else {
                "Uma automação falhou. Abra o SYNC para ver o motivo."
            },
        ),
        Event::Presence { reachable, .. } => (
            wanted.devices,
            if *reachable {
                "Um computador pareado está disponível."
            } else {
                "Um computador pareado parou de responder. Isso não confirma que ele foi desligado."
            },
        ),
        Event::Clipboard(notice) => (
            wanted.clipboard,
            match notice {
                ClipboardNotice::Arrived => {
                    "Um computador pareado enviou algo para a sua área de transferência."
                }
                ClipboardNotice::Sent => "A área de transferência foi enviada.",
                ClipboardNotice::PartlySent => {
                    "Nem todos os computadores receberam. Abra o SYNC para ver quais."
                }
                ClipboardNotice::Unsent => {
                    "Nenhum computador confirmou o recebimento. Abra o SYNC para ver o motivo."
                }
                ClipboardNotice::Stopped => {
                    "A área de transferência não foi enviada. Abra o SYNC para ver o motivo."
                }
            },
        ),
        _ => return None,
    };
    enabled.then_some(text)
}

/// Segura repetições do mesmo aviso, como vários arquivos seguidos.
#[derive(Default)]
struct Pace(HashMap<&'static str, Instant>);

impl Pace {
    const QUIET: Duration = Duration::from_secs(20);

    fn allow(&mut self, text: &'static str, now: Instant) -> bool {
        if self
            .0
            .get(text)
            .is_some_and(|last| now.saturating_duration_since(*last) < Self::QUIET)
        {
            return false;
        }
        self.0.insert(text, now);
        true
    }
}

/// Aviso que uma automação da pessoa pediu.
pub(crate) fn show(app: &tauri::AppHandle, text: &str) -> Result<(), String> {
    app.notification()
        .builder()
        .title("SYNC")
        .body(tr(text))
        .show()
        .map_err(|_| {
            "O sistema não aceitou o aviso. Confira a permissão de notificações do SYNC.".into()
        })
}

pub(crate) fn setup(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(Store {
        path: app.path().app_config_dir()?.join("notifications.json"),
        writing: Mutex::default(),
    });
    let subscription = app.state::<Events>().subscribe(&[
        Topic::Requests,
        Topic::Transfers,
        Topic::Automations,
        Topic::Presence,
        Topic::Clipboard,
    ]);
    let app = app.handle().clone();
    std::thread::Builder::new()
        .name("sync-notifications".into())
        .spawn(move || {
            let mut pace = Pace::default();
            loop {
                let event = match subscription.next(None) {
                    Received::Event(event) => event,
                    Received::Closed => return,
                    Received::Missed | Received::TimedOut => continue,
                };
                // Com o SYNC em primeiro plano, a própria tela já mostra.
                if app
                    .get_webview_window("main")
                    .is_some_and(|window| window.is_focused().unwrap_or(false))
                {
                    continue;
                }
                let Ok(wanted) = app.state::<Store>().load() else {
                    continue;
                };
                if let Some(text) = message(&event, wanted) {
                    if pace.allow(text, Instant::now()) {
                        let _ = app
                            .notification()
                            .builder()
                            .title("SYNC")
                            .body(tr(text))
                            .show();
                    }
                }
            }
        })?;
    Ok(())
}

fn main_window(window: &WebviewWindow) -> Result<(), String> {
    (window.label() == "main")
        .then_some(())
        .ok_or_else(|| "Comando indisponível nesta janela.".into())
}

#[tauri::command]
pub(crate) fn notification_preferences(
    window: WebviewWindow,
    store: State<'_, Store>,
) -> Result<Preferences, String> {
    main_window(&window)?;
    store.load()
}

#[tauri::command]
pub(crate) fn save_notification_preferences(
    window: WebviewWindow,
    store: State<'_, Store>,
    preferences: Preferences,
) -> Result<(), String> {
    main_window(&window)?;
    store.save(preferences)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_category_controls_its_own_messages() {
        let none = Preferences {
            requests: false,
            transfers: false,
            automations: false,
            devices: false,
            clipboard: false,
        };
        let away = Event::Presence {
            fingerprint: "segredo".into(),
            reachable: false,
        };
        assert!(message(&away, Preferences::default()).is_none());
        let text = message(
            &away,
            Preferences {
                devices: true,
                ..none
            },
        )
        .unwrap();
        assert!(!text.contains("segredo"));
        let pairing = Event::Request(RequestKind::Pairing);
        assert!(message(&pairing, Preferences::default()).is_some());
        assert!(message(&pairing, none).is_none());
        // Uma recusa ou um cancelamento feito aqui não precisa de aviso.
        for result in [TransferResult::Declined, TransferResult::Cancelled] {
            let event = Event::Transfer {
                incoming: true,
                result,
            };
            assert!(message(&event, Preferences::default()).is_none());
        }
        assert!(message(&Event::Network, Preferences::default()).is_none());
    }

    #[test]
    fn repeated_messages_are_held_back() {
        let mut pace = Pace::default();
        let now = Instant::now();
        assert!(pace.allow("a", now));
        assert!(!pace.allow("a", now + Duration::from_secs(5)));
        assert!(pace.allow("b", now + Duration::from_secs(5)));
        assert!(pace.allow("a", now + Pace::QUIET));
    }

    #[test]
    fn preferences_survive_and_an_unreadable_file_is_preserved() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store {
            path: directory.path().join("notifications.json"),
            writing: Mutex::default(),
        };
        let chosen = Preferences {
            devices: true,
            transfers: false,
            ..store.load().unwrap()
        };
        store.save(chosen).unwrap();
        assert_eq!(store.load().unwrap(), chosen);
        fs::write(&store.path, b"{\"futuro\":true}").unwrap();
        assert!(store.save(chosen).is_err());
        assert_eq!(fs::read(&store.path).unwrap(), b"{\"futuro\":true}");
    }
}
