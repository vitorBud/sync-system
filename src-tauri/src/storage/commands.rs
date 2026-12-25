//! Comandos da tela de armazenamento. O caminho de uma pasta vem só do seletor do sistema, e a
//! limpeza só aceita a confirmação de uma prévia.

use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use super::{
    found::{Group, Spot},
    Entry, Overview, Preview, Problem, Storage, Verdict,
};
use crate::core::actions::ActionCore;

async fn call<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Storage, &AppHandle) -> Result<T, Problem> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app.state::<Storage>(), &app))
        .await
        .map_err(|_| "O armazenamento não respondeu. Tente de novo.".to_owned())?
        .map_err(|problem| problem.explain().into())
}

#[tauri::command]
pub(crate) async fn storage_overview(window: WebviewWindow) -> Result<Overview, String> {
    call(&window, |storage, _| storage.overview()).await
}

/// Falso quando a pessoa fecha o seletor sem escolher.
#[tauri::command]
pub(crate) async fn storage_add_folder(window: WebviewWindow, whole: bool) -> Result<bool, String> {
    let parent = window.clone();
    call(&window, move |storage, app| {
        let home = storage.home()?.path.clone();
        if whole {
            return storage.add(&home).map(|()| true);
        }
        let picked = app
            .dialog()
            .file()
            .set_title("Autorizar uma pasta para a análise")
            .set_parent(&parent)
            .set_directory(home)
            .blocking_pick_folder();
        let Some(path) = picked else {
            return Ok(false);
        };
        let path = path
            .into_path()
            .map_err(|_| Problem::Folder(super::Refusal::Unavailable))?;
        storage.add(&path).map(|()| true)
    })
    .await
}

#[tauri::command]
pub(crate) async fn storage_remove_folder(window: WebviewWindow, id: String) -> Result<(), String> {
    call(&window, move |storage, _| storage.remove(&id)).await
}

#[tauri::command]
pub(crate) async fn storage_forget(window: WebviewWindow) -> Result<(), String> {
    call(&window, |storage, _| storage.forget()).await
}

#[tauri::command]
pub(crate) async fn storage_start(window: WebviewWindow) -> Result<(), String> {
    call(&window, |storage, _| storage.start()).await
}

#[tauri::command]
pub(crate) async fn storage_pause(window: WebviewWindow, paused: bool) -> Result<(), String> {
    call(&window, move |storage, _| {
        storage.pause(paused);
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn storage_cancel(window: WebviewWindow) -> Result<(), String> {
    call(&window, |storage, _| {
        storage.cancel();
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn storage_items(
    window: WebviewWindow,
    group: Group,
    offset: u32,
) -> Result<Vec<Entry>, String> {
    call(&window, move |storage, _| storage.items(group, offset)).await
}

#[tauri::command]
pub(crate) async fn storage_map(
    window: WebviewWindow,
    folder: String,
) -> Result<Vec<Spot>, String> {
    call(&window, move |storage, _| storage.map(&folder)).await
}

/// Mostra o item no Finder ou no Explorador, sem abrir.
#[tauri::command]
pub(crate) async fn storage_reveal(window: WebviewWindow, id: i64) -> Result<(), String> {
    call(&window, move |storage, app| {
        let path = storage.locate(id)?;
        app.opener()
            .reveal_item_in_dir(path)
            .map_err(|_| Problem::NotFound)
    })
    .await
}

#[tauri::command]
pub(crate) async fn storage_preview(
    window: WebviewWindow,
    ids: Vec<i64>,
) -> Result<Preview, String> {
    call(&window, move |storage, _| storage.preview(&ids)).await
}

#[tauri::command]
pub(crate) async fn storage_clean(
    window: WebviewWindow,
    token: String,
) -> Result<Vec<Verdict>, String> {
    call(&window, move |storage, app| {
        storage.clean(&token, &app.state::<ActionCore>().audit)
    })
    .await
}
