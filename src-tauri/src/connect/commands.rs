use tauri::{AppHandle, State, WebviewWindow};
#[cfg(any(windows, target_os = "macos"))]
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use super::shared::{Choices, Grant, Search, SearchPage};
use super::{
    bridge,
    dropped::Dropped,
    service::{Connect, Queued, RouteTest, Status},
    Managed,
};
use crate::{
    core::actions::{commands::from_window, Action, Failure},
    memory::service::MemoryService,
};
use serde_json::Value;

type Result<T> = std::result::Result<T, ConnectError>;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ConnectError {
    Forbidden,
    StorageUnavailable,
    ConnectUnavailable,
    ConnectDenied,
    ConnectPairInProgress,
    ConnectPairExpired,
    ConnectAddressInUse,
    ConnectInvalidFile,
    ConnectFileMissing,
    ConnectPrivateAddress,
    ConnectBridgeDestination,
    ConnectOtherNetwork,
    ConnectUpdateRequired,
    ConnectTooLarge,
    ConnectQueueFull,
    ConnectIdentityLost,
    ConnectInternetAddress,
    ConnectSharedServer,
}

fn private_address(cause: ConnectError) -> ConnectError {
    if cause == ConnectError::ConnectInvalidFile {
        ConnectError::ConnectPrivateAddress
    } else {
        cause
    }
}

async fn call<T: Send + 'static>(
    window: WebviewWindow,
    state: State<'_, Managed>,
    operation: impl FnOnce(Connect) -> std::io::Result<T> + Send + 'static,
) -> Result<T> {
    if window.label() != "main" {
        return Err(ConnectError::Forbidden);
    }
    let connect = state.get().ok_or(ConnectError::StorageUnavailable)?;
    tauri::async_runtime::spawn_blocking(move || operation(connect))
        .await
        .map_err(|_| ConnectError::ConnectUnavailable)?
        .map_err(ConnectError::from)
}

impl From<std::io::Error> for ConnectError {
    fn from(error: std::io::Error) -> Self {
        if super::keys::is_lost(&error) {
            return ConnectError::ConnectIdentityLost;
        }
        if super::internet::is_shared_server(&error) {
            return ConnectError::ConnectSharedServer;
        }
        match error.kind() {
            std::io::ErrorKind::PermissionDenied => ConnectError::ConnectDenied,
            std::io::ErrorKind::AlreadyExists => ConnectError::ConnectPairInProgress,
            std::io::ErrorKind::TimedOut => ConnectError::ConnectPairExpired,
            std::io::ErrorKind::AddrInUse => ConnectError::ConnectAddressInUse,
            std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput => {
                ConnectError::ConnectInvalidFile
            }
            std::io::ErrorKind::FileTooLarge => ConnectError::ConnectTooLarge,
            std::io::ErrorKind::QuotaExceeded => ConnectError::ConnectQueueFull,
            std::io::ErrorKind::NotFound => ConnectError::ConnectFileMissing,
            std::io::ErrorKind::Unsupported => ConnectError::ConnectUpdateRequired,
            std::io::ErrorKind::HostUnreachable => ConnectError::ConnectOtherNetwork,
            _ => ConnectError::ConnectUnavailable,
        }
    }
}

#[tauri::command]
pub(crate) async fn connect_status(
    window: WebviewWindow,
    state: State<'_, Managed>,
) -> Result<Status> {
    call(window, state, |connect| connect.status()).await
}

#[tauri::command]
pub(crate) async fn connect_set_private_listener(
    window: WebviewWindow,
    state: State<'_, Managed>,
    endpoint: Option<String>,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.set_private_listener(endpoint)
    })
    .await
    .map_err(private_address)
}

#[tauri::command]
pub(crate) async fn connect_set_private_endpoint(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    endpoint: Option<String>,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.set_private_endpoint(&fingerprint, endpoint)
    })
    .await
    .map_err(private_address)
}

#[tauri::command]
pub(crate) async fn connect_route_suggestions(
    window: WebviewWindow,
    state: State<'_, Managed>,
) -> Result<Vec<String>> {
    call(window, state, |connect| connect.route_suggestions()).await
}

#[tauri::command]
pub(crate) async fn connect_offer_route(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    endpoint: String,
) -> Result<bool> {
    call(window, state, move |connect| {
        connect.offer_route(&fingerprint, &endpoint)
    })
    .await
    .map_err(private_address)
}

#[tauri::command]
pub(crate) async fn connect_answer_route(
    window: WebviewWindow,
    state: State<'_, Managed>,
    offer_id: String,
    endpoint: Option<String>,
) -> Result<bool> {
    call(window, state, move |connect| {
        connect.answer_route(&offer_id, endpoint)
    })
    .await
    .map_err(private_address)
}

#[tauri::command]
pub(crate) async fn connect_test_route(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    internet: bool,
) -> Result<RouteTest> {
    call(window, state, move |connect| {
        connect.test_route(&fingerprint, internet)
    })
    .await
}

fn server_address(cause: ConnectError) -> ConnectError {
    if cause == ConnectError::ConnectInvalidFile {
        ConnectError::ConnectInternetAddress
    } else {
        cause
    }
}

/// Guarda o servidor de passagem e liga a rota pela internet. `accepted` confirma que a pessoa
/// leu, na tela, o que esse servidor recebe.
#[tauri::command]
pub(crate) async fn connect_set_internet_server(
    window: WebviewWindow,
    state: State<'_, Managed>,
    server: Option<String>,
    accepted: bool,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.set_internet_server(server.as_deref(), accepted)
    })
    .await
    .map_err(server_address)
}

#[tauri::command]
pub(crate) async fn connect_use_peer_server(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    accepted: bool,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.use_peer_server(&fingerprint, accepted)
    })
    .await
    .map_err(server_address)
}

#[tauri::command]
pub(crate) async fn connect_enable_internet(
    window: WebviewWindow,
    state: State<'_, Managed>,
    enabled: bool,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.enable_internet(enabled)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_allow_internet(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    allowed: bool,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.allow_internet(&fingerprint, allowed)
    })
    .await
}

/// A linha de configuração que limita o servidor a estes computadores.
#[tauri::command]
pub(crate) async fn connect_internet_access_list(
    window: WebviewWindow,
    state: State<'_, Managed>,
) -> Result<String> {
    call(window, state, |connect| connect.internet_access_list()).await
}

#[tauri::command]
pub(crate) async fn connect_bridge_status(
    window: WebviewWindow,
    state: State<'_, Managed>,
) -> Result<bridge::Status> {
    call(window, state, |connect| connect.bridge_status()).await
}

#[tauri::command]
pub(crate) async fn connect_enable_bridge(
    window: WebviewWindow,
    state: State<'_, Managed>,
    enabled: bool,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.set_bridge_enabled(enabled)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_bridge_options(
    window: WebviewWindow,
    state: State<'_, Managed>,
    keep_awake: bool,
    link: Option<String>,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.set_bridge_options(keep_awake, link.as_deref())
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_save_bridge_target(
    window: WebviewWindow,
    state: State<'_, Managed>,
    target: bridge::Target,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.save_bridge_target(target)
    })
    .await
    .map_err(|cause| {
        if cause == ConnectError::ConnectInvalidFile {
            ConnectError::ConnectBridgeDestination
        } else {
            cause
        }
    })
}

#[tauri::command]
pub(crate) async fn connect_remove_bridge_target(
    window: WebviewWindow,
    state: State<'_, Managed>,
    target: String,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.remove_bridge_target(&target)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_check_bridge(
    window: WebviewWindow,
    state: State<'_, Managed>,
    relay: String,
    target: String,
) -> Result<bridge::Availability> {
    call(window, state, move |connect| {
        connect.check_bridge(&relay, &target)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_request_bridge_wake(
    window: WebviewWindow,
    relay: String,
    target: String,
    confirmed: bool,
) -> std::result::Result<Value, Failure> {
    from_window(&window, Action::RequestWake { relay, target }, confirmed)
        .await
        .map(|outcome| outcome.data)
}

#[tauri::command]
pub(crate) async fn connect_check_now(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.check_now(&fingerprint)
    })
    .await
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
            let id = super::identity(&connect, &memory)
                .ok_or_else(|| std::io::Error::other("installation unavailable"))?;
            connect.enable(&id, name.trim())?;
        } else {
            connect.stop(true)?;
        }
        connect.status()
    })
    .await
}

/// A pessoa leu o aviso de que a Memória foi recriada.
#[tauri::command]
pub(crate) async fn connect_acknowledge_identity(
    window: WebviewWindow,
    state: State<'_, Managed>,
) -> Result<()> {
    call(window, state, move |connect| connect.acknowledge_memory()).await
}

/// Cria outra identidade quando a chave deste computador se perdeu, e liga o Connect com ela.
#[tauri::command]
pub(crate) async fn connect_reset_identity(
    window: WebviewWindow,
    state: State<'_, Managed>,
    memory: State<'_, MemoryService>,
    name: String,
    confirmed: bool,
) -> Result<Status> {
    let memory = memory.inner().clone();
    call(window, state, move |connect| {
        if !confirmed {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        let id = super::identity(&connect, &memory)
            .ok_or_else(|| std::io::Error::other("installation unavailable"))?;
        connect.reset_identity()?;
        connect.enable(&id, name.trim())?;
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
    call(window, state, move |connect| {
        connect.pairing_code(&pairing_id)
    })
    .await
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
pub(crate) async fn connect_assistant_use(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<bool> {
    call(window, state, move |connect| {
        connect.assistant_allowed(&fingerprint)
    })
    .await
}

#[tauri::command]
pub(crate) async fn connect_allow_assistant(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
    allowed: bool,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.allow_assistant(&fingerprint, allowed)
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
pub(crate) async fn connect_cancel_sync(
    window: WebviewWindow,
    state: State<'_, Managed>,
    fingerprint: String,
) -> Result<()> {
    call(window, state, move |connect| {
        connect.cancel_sync(&fingerprint)
    })
    .await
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
        return Err(ConnectError::ConnectDenied);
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
    folder: bool,
) -> Result<Queued> {
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, window, state, fingerprint, folder);
        Err(ConnectError::ConnectUnavailable)
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let parent = window.clone();
        call(window, state, move |connect| {
            let dialog = app.dialog().file().set_parent(&parent);
            let chosen = if folder {
                dialog
                    .set_title(crate::core::language::tr("Selecionar pastas para envio"))
                    .blocking_pick_folders()
            } else {
                dialog
                    .set_title(crate::core::language::tr("Selecionar arquivos para envio"))
                    .blocking_pick_files()
            };
            let Some(files) = chosen else {
                return Ok(Queued::default());
            };
            let paths = files
                .into_iter()
                .map(|file| {
                    file.into_path()
                        .map_err(|_| std::io::ErrorKind::InvalidInput.into())
                })
                .collect::<std::io::Result<Vec<_>>>()?;
            connect.send_paths(&fingerprint, paths)
        })
        .await
    }
}

/// Envia o que foi solto na janela. A tela só conhece o código do gesto, nunca os caminhos.
#[tauri::command]
pub(crate) async fn connect_send_dropped(
    window: WebviewWindow,
    state: State<'_, Managed>,
    dropped: State<'_, Dropped>,
    ticket: String,
    fingerprint: String,
) -> Result<Queued> {
    if window.label() != "main" {
        return Err(ConnectError::Forbidden);
    }
    let paths = dropped
        .read(&ticket)
        .ok_or(ConnectError::ConnectFileMissing)?;
    let sent = call(window, state, move |connect| {
        connect.send_paths(&fingerprint, paths)
    })
    .await?;
    dropped.forget(&ticket);
    Ok(sent)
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
        Err(ConnectError::ConnectUnavailable)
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
                    .set_title(crate::core::language::tr(
                        "Escolher pasta para receber o arquivo",
                    ))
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
pub(crate) async fn connect_retry_transfer(
    window: WebviewWindow,
    state: State<'_, Managed>,
    transfer_id: String,
) -> Result<Queued> {
    call(window, state, move |connect| {
        connect.transfer_retry(&transfer_id)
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
    fingerprint: String,
    entity: String,
    revision: i64,
) -> std::result::Result<Value, Failure> {
    let action = Action::RequestFile {
        device: fingerprint,
        entity,
        revision,
    };
    from_window(&window, action, false)
        .await
        .map(|outcome| outcome.data)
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
