//! Comandos da tela da área de transferência. O conteúdo só vai para a tela em
//! `clipboard_reveal`, quando a pessoa pede para ver um item do histórico.

use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{
    engine::{Delivery, Engine, Overview},
    history::Entry,
    offer::Permission,
    settings::Choices,
    system::Application,
    Clipboard,
};
use crate::connect;

/// Texto mostrado na tela. O item inteiro continua no histórico.
const SHOWN: usize = 4_000;

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Revealed {
    Text { text: String, cut: bool },
    Image { source: String },
}

async fn call<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Arc<Engine>, &AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app.state::<Clipboard>().0, &app))
        .await
        .unwrap_or_else(|_| Err("A área de transferência não respondeu. Tente de novo.".into()))
}

async fn change(
    window: &WebviewWindow,
    run: impl FnOnce(&Engine) -> Result<(), String> + Send + 'static,
) -> Result<Overview, String> {
    call(window, move |engine, _| {
        run(engine)?;
        engine.overview()
    })
    .await
}

fn unread<E>(_: E) -> String {
    "O histórico não respondeu. Tente de novo.".into()
}

#[tauri::command]
pub(crate) async fn clipboard_overview(window: WebviewWindow) -> Result<Overview, String> {
    call(&window, |engine, _| engine.overview()).await
}

#[tauri::command]
pub(crate) async fn clipboard_choose(
    window: WebviewWindow,
    choices: Choices,
) -> Result<Overview, String> {
    call(&window, move |engine, app| {
        let before = engine
            .choices()
            .and_then(|choices| choices.active_shortcut());
        let after = choices.active_shortcut();
        if before != after {
            if let Err(problem) = super::register(app, after) {
                let _ = super::register(app, before);
                return Err(problem);
            }
        }
        if let Err(problem) = engine.choose(choices) {
            if before != after {
                let _ = super::register(app, before);
            }
            return Err(problem);
        }
        engine.overview()
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_pause(
    window: WebviewWindow,
    minutes: Option<u32>,
) -> Result<Overview, String> {
    change(&window, move |engine| engine.pause(minutes)).await
}

#[tauri::command]
pub(crate) async fn clipboard_resume(window: WebviewWindow) -> Result<Overview, String> {
    change(&window, |engine| engine.resume()).await
}

#[tauri::command]
pub(crate) async fn clipboard_allow(
    window: WebviewWindow,
    fingerprint: String,
    send: bool,
    receive: bool,
) -> Result<Overview, String> {
    call(&window, move |engine, app| {
        connect::with(app, |connect| {
            connect.allow_clipboard(&fingerprint, Permission { send, receive })
        })
        .map_err(|_| {
            "A permissão não foi salva. Confira se o computador continua pareado em Dispositivos."
        })?;
        engine.overview()
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_send(
    window: WebviewWindow,
    fingerprint: Option<String>,
) -> Result<Vec<Delivery>, String> {
    call(&window, move |engine, _| {
        engine
            .send(fingerprint.as_deref())
            .map_err(|stopped| stopped.message().into())
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_applications(
    window: WebviewWindow,
) -> Result<Vec<Application>, String> {
    call(&window, |engine, _| engine.running()).await
}

#[tauri::command]
pub(crate) async fn clipboard_block(
    window: WebviewWindow,
    application: Application,
) -> Result<Overview, String> {
    change(&window, move |engine| engine.block(application)).await
}

#[tauri::command]
pub(crate) async fn clipboard_unblock(
    window: WebviewWindow,
    id: String,
) -> Result<Overview, String> {
    change(&window, move |engine| engine.unblock(&id)).await
}

#[tauri::command]
pub(crate) async fn clipboard_history(
    window: WebviewWindow,
    search: String,
) -> Result<Vec<Entry>, String> {
    call(&window, move |engine, _| {
        engine.expire_history(true);
        engine.history.list(&search).map_err(unread)
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_reveal(
    window: WebviewWindow,
    id: String,
) -> Result<Revealed, String> {
    call(&window, move |engine, _| {
        let content = engine
            .history
            .read(&id)
            .map_err(unread)?
            .ok_or("Este item não está mais no histórico.")?;
        Ok(match content.as_text() {
            Some(text) => Revealed::Text {
                cut: text.chars().nth(SHOWN).is_some(),
                text: text.chars().take(SHOWN).collect(),
            },
            None => Revealed::Image {
                source: format!("data:image/png;base64,{}", STANDARD.encode(content.bytes())),
            },
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_copy(window: WebviewWindow, id: String) -> Result<(), String> {
    call(&window, move |engine, _| engine.copy(&id)).await
}

#[tauri::command]
pub(crate) async fn clipboard_pin(
    window: WebviewWindow,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    call(&window, move |engine, _| {
        engine
            .history
            .pin(&id, pinned)
            .map_err(unread)?
            .then_some(())
            .ok_or_else(|| "O item expirou, ou já há 50 fixados. Solte um para fixar outro.".into())
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_forget(window: WebviewWindow, id: String) -> Result<(), String> {
    call(&window, move |engine, _| {
        engine.history.forget(&id).map_err(unread)
    })
    .await
}

#[tauri::command]
pub(crate) async fn clipboard_clear(window: WebviewWindow, confirmed: bool) -> Result<(), String> {
    call(&window, move |engine, _| {
        if !confirmed {
            return Err("Confirme antes de continuar.".into());
        }
        engine.history.clear().map_err(unread)
    })
    .await
}
