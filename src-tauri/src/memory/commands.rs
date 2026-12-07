use serde::Deserialize;
use tauri::{AppHandle, State, WebviewWindow};

use super::{
    local_directory,
    models::{
        DeviceIdentity, Exclusion, HistoryPage, HistoryQuery, MemoryError, MemoryResult,
        MemoryStatus, Preferences, RecordCounts,
    },
    service::MemoryService,
};

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Retention {
    Limited { days: u16 },
    Unlimited,
}

async fn run<T: Send + 'static>(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    operation: impl FnOnce(&MemoryService) -> MemoryResult<T> + Send + 'static,
) -> MemoryResult<T> {
    if window.label() != "main" {
        return Err(MemoryError::Forbidden);
    }
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || operation(&service))
        .await
        .map_err(|_| MemoryError::Database)?
}

#[tauri::command]
pub(crate) async fn memory_status(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<MemoryStatus> {
    run(window, service, MemoryService::status).await
}

#[tauri::command]
pub(crate) async fn memory_identity(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<DeviceIdentity> {
    run(window, service, MemoryService::identity).await
}

#[tauri::command]
pub(crate) async fn memory_preferences(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Preferences> {
    run(window, service, MemoryService::preferences).await
}

#[tauri::command]
pub(crate) async fn memory_counts(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<RecordCounts> {
    run(window, service, MemoryService::counts).await
}

#[tauri::command]
pub(crate) async fn memory_history(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    query: HistoryQuery,
) -> MemoryResult<HistoryPage> {
    run(window, service, move |service| service.history(query)).await
}

#[tauri::command]
pub(crate) async fn memory_enable(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    accepted: bool,
    consent_version: u16,
) -> MemoryResult<Preferences> {
    run(window, service, move |service| {
        service.enable(accepted, consent_version)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_disable(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Preferences> {
    run(window, service, MemoryService::disable).await
}

#[tauri::command]
pub(crate) async fn memory_set_paused(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    paused: bool,
) -> MemoryResult<Preferences> {
    run(window, service, move |service| service.set_paused(paused)).await
}

#[tauri::command]
pub(crate) async fn memory_set_retention(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    retention: Retention,
) -> MemoryResult<Preferences> {
    let days = match retention {
        Retention::Limited { days } => Some(days),
        Retention::Unlimited => None,
    };
    run(window, service, move |service| service.set_retention(days)).await
}

#[tauri::command]
pub(crate) async fn memory_exclusions(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Vec<Exclusion>> {
    run(window, service, MemoryService::exclusions).await
}

#[tauri::command]
pub(crate) async fn memory_add_exclusion(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    exclusion: Exclusion,
) -> MemoryResult<Exclusion> {
    run(window, service, move |service| {
        service.add_exclusion(exclusion)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_remove_exclusion(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    exclusion: Exclusion,
) -> MemoryResult<bool> {
    run(window, service, move |service| {
        service.remove_exclusion(exclusion)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_clear_history(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    confirmed: bool,
) -> MemoryResult<RecordCounts> {
    run(window, service, move |service| {
        service.clear_history(confirmed)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_retry(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<MemoryStatus> {
    run(window, service, move |service| {
        service.initialize(local_directory(&app))
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_set_collector(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    kind: super::models::CollectorKind,
    enabled: bool,
    accepted: bool,
    consent_version: u16,
) -> MemoryResult<MemoryStatus> {
    run(window, service, move |service| {
        service.set_collector(kind, enabled, accepted, consent_version)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_watched_folders(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Vec<super::models::WatchedFolder>> {
    run(window, service, MemoryService::watched_folders).await
}

#[tauri::command]
pub(crate) async fn memory_choose_folder(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    kind: super::models::CollectorKind,
) -> MemoryResult<Option<Vec<super::models::WatchedFolder>>> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        if kind == super::models::CollectorKind::Applications {
            return Err(MemoryError::InvalidFolder);
        }
        let parent = window.clone();
        run(window, service, move |service| {
            use tauri::{Emitter, Manager};
            use tauri_plugin_dialog::DialogExt;
            let mut picker = app
                .dialog()
                .file()
                .set_title("Autorizar pasta para o SYNC Memory")
                .set_parent(&parent);
            if kind == super::models::CollectorKind::Downloads {
                if let Ok(downloads) = app.path().download_dir() {
                    picker = picker.set_directory(downloads);
                }
            }
            let Some(path) = picker.blocking_pick_folder() else {
                return Ok(None);
            };
            let path = path.into_path().map_err(|_| MemoryError::InvalidFolder)?;
            let folders = service.authorize_folder(&path, kind)?;
            let _ = app.emit("memory:changed", false);
            Ok(Some(folders))
        })
        .await
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, window, service, kind);
        Err(MemoryError::CollectorUnavailable)
    }
}

#[tauri::command]
pub(crate) async fn memory_revoke_folder(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    folder_id: String,
) -> MemoryResult<Vec<super::models::WatchedFolder>> {
    run(window, service, move |service| {
        service.revoke_folder(&folder_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_record_location(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    record_id: String,
) -> MemoryResult<Option<super::models::FileLocation>> {
    run(window, service, move |service| {
        service.record_location(&record_id)
    })
    .await
}
