//! Comandos da tela de armazenamento. O caminho de uma pasta vem só do seletor do sistema, e a
//! limpeza só aceita a confirmação de uma prévia.

use std::io;

use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use super::{
    found::{Group, Spot},
    report::Report,
    sweep::DriveView,
    Entry, Overview, Preview, Problem, Storage, Verdict,
};
use crate::{
    connect::{self, Connect, StoragePeer},
    core::actions::ActionCore,
};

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
            .set_title(crate::core::language::tr(
                "Autorizar uma pasta para a análise",
            ))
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

/// Os discos fixos e o que a última procura achou em cada um.
#[tauri::command]
pub(crate) async fn storage_drives(window: WebviewWindow) -> Result<Vec<DriveView>, String> {
    call(&window, |storage, _| storage.drives()).await
}

/// Procura sobras nos discos escolhidos. Não move nada.
#[tauri::command]
pub(crate) async fn storage_sweep(
    window: WebviewWindow,
    drives: Vec<String>,
) -> Result<(), String> {
    call(&window, move |storage, _| storage.sweep(&drives)).await
}

/// Mostra a Lixeira. Esvaziar continua sendo com a pessoa.
#[tauri::command]
pub(crate) async fn storage_open_trash(window: WebviewWindow) -> Result<(), String> {
    call(&window, |storage, app| {
        let opened = if cfg!(windows) {
            app.opener()
                .open_url("shell:RecycleBinFolder", None::<&str>)
        } else {
            let trash = storage.home()?.path.join(".Trash");
            app.opener()
                .open_path(trash.to_string_lossy(), None::<&str>)
        };
        opened.map_err(|_| Problem::NotFound)
    })
    .await
}

/// Abre a limpeza do próprio sistema, para o que só ele pode remover.
#[tauri::command]
pub(crate) async fn storage_open_system(window: WebviewWindow) -> Result<(), String> {
    call(&window, |_, app| {
        let page = if cfg!(windows) {
            "ms-settings:storagesense"
        } else {
            "x-apple.systempreferences:com.apple.settings.Storage"
        };
        app.opener()
            .open_url(page, None::<&str>)
            .map_err(|_| Problem::NotFound)
    })
    .await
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

/// Os computadores pareados e quais podem ver os totais daqui.
#[tauri::command]
pub(crate) async fn storage_peers(window: WebviewWindow) -> Result<Vec<StoragePeer>, String> {
    peers(&window, Connect::storage_peers).await
}

#[tauri::command]
pub(crate) async fn storage_allow(
    window: WebviewWindow,
    fingerprint: String,
    allowed: bool,
) -> Result<(), String> {
    peers(&window, move |connect| {
        connect.allow_storage(&fingerprint, allowed)
    })
    .await
}

/// Vazio quando o outro computador não permite.
#[tauri::command]
pub(crate) async fn storage_of_peer(
    window: WebviewWindow,
    fingerprint: String,
) -> Result<Option<Report>, String> {
    peers(&window, move |connect| connect.storage_of(&fingerprint)).await
}

async fn peers<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Connect) -> io::Result<T> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let connect = connect::service(&app)
            .ok_or("O SYNC Connect não abriu. Veja a tela do Connect para tentar de novo.")?;
        run(&connect).map_err(|problem| match problem.kind() {
            io::ErrorKind::NotConnected => "O outro computador não respondeu. Abra o SYNC nele e tente de novo.",
            io::ErrorKind::Unsupported => "O SYNC do outro computador ainda não mostra o armazenamento. Atualize-o e tente de novo.",
            io::ErrorKind::PermissionDenied => "Os dois computadores precisam estar pareados. Confira na tela do Connect.",
            _ => "Não foi possível falar com o outro computador. Tente de novo.",
        })
    })
    .await
    .map_err(|_| "O SYNC Connect não respondeu. Tente de novo.".to_owned())?
    .map_err(str::to_owned)
}
