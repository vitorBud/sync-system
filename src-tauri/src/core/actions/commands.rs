use tauri::{AppHandle, Manager, WebviewWindow};

use super::{
    audit::Entry, effects::Desktop, Action, ActionCore, Authority, Cancel, Failure, Outcome,
};

/// Executa uma ação já montada por um comando específico ou por uma automação.
pub(crate) fn run(
    app: &AppHandle,
    action: &Action,
    authority: Authority<'_>,
    cancel: &Cancel,
) -> Result<Outcome, Failure> {
    app.state::<ActionCore>()
        .run(&Desktop(app.clone()), action, authority, cancel)
}

/// O mesmo, para um gesto na janela principal, fora da linha da interface.
pub(crate) async fn from_window(
    window: &WebviewWindow,
    action: Action,
    confirmed: bool,
) -> Result<Outcome, Failure> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        run(
            &app,
            &action,
            Authority::Interface { confirmed },
            &Cancel::default(),
        )
    })
    .await
    .unwrap_or_else(|_| Err("Não foi possível concluir a ação.".into()))
}

async fn audit<T: Send + 'static>(
    window: WebviewWindow,
    read: impl FnOnce(&ActionCore) -> std::io::Result<T> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || read(&app.state::<ActionCore>()))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| "O registro de ações está indisponível.".into())
}

#[tauri::command]
pub(crate) async fn action_audit(window: WebviewWindow) -> Result<Vec<Entry>, String> {
    audit(window, |core| core.audit.recent(50)).await
}

#[tauri::command]
pub(crate) async fn clear_action_audit(window: WebviewWindow) -> Result<(), String> {
    audit(window, |core| core.audit.clear()).await
}
