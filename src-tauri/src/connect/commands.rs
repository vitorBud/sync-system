use tauri::{AppHandle, State, WebviewWindow};
#[cfg(any(windows, target_os = "macos"))]
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use super::shared::{Choices, Grant, Search, SearchPage};
use super::{
    service::{Connect, Status},
    Managed,
};
use crate::memory::service::MemoryService;

type Result<T> = std::result::Result<T, &'static str>;

async fn call<T: Send + 'static>(
    window: WebviewWindow,
    state: State<'_, Managed>,
    operation: impl FnOnce(Connect) -> std::io::Result<T> + Send + 'static,
) -> Result<T> {
    if window.label() != "main" {
        return Err("forbidden");
    }
    let connect = state.0.clone().ok_or("storageUnavailable")?;
    tauri::async_runtime::spawn_blocking(move || operation(connect))
        .await
        .map_err(|_| "connectUnavailable")?
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::PermissionDenied => "connectDenied",
            std::io::ErrorKind::AlreadyExists => "connectPairInProgress",
            std::io::ErrorKind::TimedOut => "connectPairExpired",
            std::io::ErrorKind::AddrInUse => "connectAddressInUse",
            std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput => {
                "connectInvalidFile"
            }
            std::io::ErrorKind::NotFound => "connectFileMissing",
            _ => "connectUnavailable",
        })
}

#[tauri::command]
pub(crate) async fn connect_status(
    window: WebviewWindow,
    state: State<'_, Managed>,
) -> Result<Status> {
    call(window, state, |connect| connect.status()).await
}

#[tauri::command]
pub(crate) async fn connect_set_enabled(
    window: WebviewWindow,
    state: State<'_, Managed>,
    memory: State<'_, MemoryService>,
    enabled: bool,
    name: String,
) -> Result<Status> {
    let memory = memory.inner().clone();
    call(window, state, move |connect| {
        if enabled {
            let id = memory
                .installation_id()
                .map_err(|_| std::io::Error::other("installation unavailable"))?;
            connect.enable(&id, name.trim())?;
        } else {
            connect.stop(true)?;
        }
        connect.status()
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_pair(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: Option<String>,
    address: Option<String>,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.ask_pair(fingerprint, address)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_pairing_code(
    window: WebviewWindow,
    state: State<'_, Managed>,
    pairing_id: String,
) -> Result<String> {
    call(window, state, move |connect| connect.pairing_code(&pairing_id)).await
}

#[tauri::command]
pub(crate) async fn connect_decide(
    window: WebviewWindow,
    state: State<'_, Managed>,
    pairing_id: String,
    code: Option<String>,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.decide(&pairing_id, code.as_deref())
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_revoke(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<()> {
    call(window, state, move |connect| connect.revoke(&fingerprint)).await
}

#[tauri::command]
pub(crate) async fn connect_sharing(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<(Grant, Choices)> {
    call(window, state, move |connect| connect.sharing(&fingerprint)).await
}

#[tauri::command]
pub(crate) async fn connect_save_sharing(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    grant: Grant,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.save_sharing(&fingerprint, &grant)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_sync_now(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<()> {
    call(window, state, move |connect| connect.sync_now(&fingerprint)).await
}

#[tauri::command]
pub(crate) async fn connect_search_shared(
    window: WebviewWindow,
    state: State<'_, Managed>,
    query: Search,
) -> Result<SearchPage> {
    call(window, state, move |connect| connect.search(query)).await
}

#[tauri::command]
pub(crate) async fn connect_clear_received(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    confirmed: bool,
) -> Result<()> {
    if !confirmed {
        return Err("connectDenied");
    }
    call(window, state, move |connect| {
        connect.clear_received(&fingerprint)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_send_files(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<usize> {
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, window, state, fingerprint);
        Err("connectUnavailable")
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let parent = window.clone();
        call(window, state, move |connect| {
            let Some(files) = app
                .dialog()
                .file()
                .set_parent(&parent)
                .set_title("Selecionar até quatro arquivos para envio")
                .blocking_pick_files()
            else {
                return Ok(0);
            };
            let paths = files
                .into_iter()
                .map(|file| {
                    file.into_path()
                        .map_err(|_| std::io::ErrorKind::InvalidInput.into())
                })
                .collect::<std::io::Result<Vec<_>>>()?;
            connect.send_files(&fingerprint, paths)
        })
        .await
    }
}

#[tauri::command]
pub(crate) async fn connect_transfer_respond(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Managed>,
    transfer_id: String,
    accept: bool,
) -> Result<bool> {
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, window, state, transfer_id, accept);
        Err("connectUnavailable")
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let parent = window.clone();
        call(window, state, move |connect| {
            let path = if accept {
                let Some(folder) = app
                    .dialog()
                    .file()
                    .set_parent(&parent)
                    .set_title("Escolher pasta para receber o arquivo")
                    .blocking_pick_folder()
                else {
                    return Ok(false);
                };
                Some(
                    folder
                        .into_path()
                        .map_err(|_| std::io::ErrorKind::InvalidInput)?,
                )
            } else {
                None
            };
            connect.transfer_decide(&transfer_id, path)?;
            Ok(true)
        })
        .await
    }
}

#[tauri::command]
pub(crate) async fn connect_cancel_transfer(
    window: WebviewWindow,
    state: State<'_, Managed>,
    transfer_id: String,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.transfer_cancel(&transfer_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_open_received(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Managed>,
    transfer_id: String,
) -> Result<()> {
    call(window, state, move |connect| {
        let path = connect.reveal_received(&transfer_id)?;
        app.opener()
            .open_path(path.to_string_lossy().into_owned(), None::<&str>)
            .map_err(std::io::Error::other)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_request_file(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    entity: String,
    revision: i64,
) -> Result<bool> {
    call(window, state, move |connect| {
        connect.request_file(&fingerprint, entity, revision)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_approve_file_request(
    window: WebviewWindow,
    state: State<'_, Managed>,
    request_id: String,
    approve: bool,
) -> Result<bool> {
    call(window, state, move |connect| {
        connect.respond_file_request(&request_id, approve)
    })
    .await
}
