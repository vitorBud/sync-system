use serde::Deserialize;
use tauri::{AppHandle, State, WebviewWindow};

use super::{
    folders::{Folder, FolderUse},
    insights, local_directory,
    models::{
        DeviceIdentity, Exclusion, HistoryPage, HistoryQuery, MemoryError, MemoryResult,
        MemoryStatus, Preferences, RecordCounts,
    },
    personal_index::{IndexAction, IndexDetail, IndexKind, IndexPage, IndexQuery, IndexSource},
    projects::{Editor, Project, ProjectGit, ProjectSettings},
    service::MemoryService,
};
use crate::core::actions::{commands::from_window, Action, Failure};

#[tauri::command]
pub(crate) async fn memory_index_sources(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Vec<IndexSource>> {
    run(window, service, MemoryService::index_sources).await
}

#[tauri::command]
pub(crate) async fn memory_index_authorize(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    kind: IndexKind,
    accepted: bool,
    consent_version: u16,
) -> MemoryResult<IndexSource> {
    use tauri::Emitter;
    run(window, service, move |service| {
        // Pastas entram pela lista única, com o uso escolhido.
        if kind == IndexKind::Files {
            return Err(MemoryError::InvalidFolder);
        }
        let result = service.authorize_index(kind, None, accepted, consent_version)?;
        let _ = app.emit("memory:index-changed", false);
        Ok(result)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_index_action(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    source_id: String,
    action: IndexAction,
) -> MemoryResult<Vec<IndexSource>> {
    use tauri::Emitter;
    run(window, service, move |service| {
        let result = service.index_action(&source_id, action)?;
        let _ = app.emit(
            "memory:index-changed",
            matches!(action, IndexAction::Revoke),
        );
        Ok(result)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_index_search(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    query: IndexQuery,
) -> MemoryResult<IndexPage> {
    run(window, service, move |service| service.index_search(query)).await
}

#[tauri::command]
pub(crate) async fn memory_index_detail(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    entity_id: String,
) -> MemoryResult<IndexDetail> {
    run(window, service, move |service| {
        service.index_detail(&entity_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_index_reveal(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    entity_id: String,
) -> MemoryResult<()> {
    use tauri_plugin_opener::OpenerExt;
    run(window, service, move |service| {
        service.with_index_file(&entity_id, |path| {
            app.opener()
                .reveal_item_in_dir(path)
                .map_err(|_| MemoryError::ProjectActionUnavailable)
        })
    })
    .await
}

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
        // O histórico de arquivos é ligado pasta a pasta.
        if kind != super::models::CollectorKind::Applications {
            return Err(MemoryError::InvalidConsent);
        }
        service.set_collector(kind, enabled, accepted, consent_version)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_folders(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Vec<Folder>> {
    run(window, service, MemoryService::folders).await
}

fn downloads(app: &AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    app.path().download_dir().ok()?.canonicalize().ok()
}

fn folders_changed(app: &AppHandle, revoked: bool) {
    use tauri::Emitter;
    let _ = app.emit("memory:changed", false);
    let _ = app.emit("memory:index-changed", revoked);
}

/// A tela diz para que a pasta serve. O caminho vem só do seletor do sistema.
#[tauri::command]
pub(crate) async fn memory_choose_folder(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    uses: Vec<FolderUse>,
    other_disk: bool,
    accepted: bool,
    consent_version: u16,
) -> MemoryResult<Option<Vec<Folder>>> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let parent = window.clone();
        run(window, service, move |service| {
            use tauri::Manager;
            use tauri_plugin_dialog::DialogExt;
            folder_consent(accepted, consent_version)?;
            let mut picker = app
                .dialog()
                .file()
                .set_title(crate::core::language::tr("Autorizar uma pasta no SYNC"))
                .set_parent(&parent);
            if let Ok(documents) = app.path().document_dir() {
                picker = picker.set_directory(documents);
            }
            let Some(path) = picker.blocking_pick_folder() else {
                return Ok(None);
            };
            let path = path.into_path().map_err(|_| MemoryError::InvalidFolder)?;
            let folders =
                service.add_folder(&path, &uses, other_disk, downloads(&app).as_deref())?;
            folders_changed(&app, false);
            Ok(Some(folders))
        })
        .await
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (
            app,
            window,
            service,
            uses,
            other_disk,
            accepted,
            consent_version,
        );
        Err(MemoryError::CollectorUnavailable)
    }
}

fn folder_consent(accepted: bool, version: u16) -> MemoryResult<()> {
    (accepted && version == super::models::COLLECTOR_CONSENT_VERSION)
        .then_some(())
        .ok_or(MemoryError::InvalidConsent)
}

#[tauri::command]
pub(crate) async fn memory_set_folder_use(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    folder_id: String,
    folder_use: FolderUse,
    enabled: bool,
    accepted: bool,
    consent_version: u16,
) -> MemoryResult<Vec<Folder>> {
    run(window, service, move |service| {
        if enabled {
            folder_consent(accepted, consent_version)?;
        }
        let folders =
            service.set_folder_use(&folder_id, folder_use, enabled, downloads(&app).as_deref())?;
        folders_changed(&app, !enabled);
        Ok(folders)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_remove_folder(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    folder_id: String,
) -> MemoryResult<Vec<Folder>> {
    run(window, service, move |service| {
        let folders = service.remove_folder(&folder_id)?;
        folders_changed(&app, true);
        Ok(folders)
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

#[tauri::command]
pub(crate) async fn memory_search(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    query: HistoryQuery,
    filter: insights::Filter,
) -> MemoryResult<HistoryPage> {
    run(window, service, move |service| {
        service.search(query, filter)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_summary(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    query: HistoryQuery,
    filter: insights::Filter,
) -> MemoryResult<insights::Summary> {
    run(window, service, move |service| {
        service.summary(query, filter)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_recovery(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<insights::Recovery> {
    run(window, service, MemoryService::recovery).await
}

#[tauri::command]
pub(crate) async fn memory_projects(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Vec<Project>> {
    run(window, service, MemoryService::projects).await
}

#[tauri::command]
pub(crate) async fn memory_choose_project(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
) -> MemoryResult<Option<Project>> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let parent = window.clone();
        run(window, service, move |service| {
            use tauri_plugin_dialog::DialogExt;
            let Some(path) = app
                .dialog()
                .file()
                .set_title(crate::core::language::tr(
                    "Autorizar pasta de projeto no SYNC Memory",
                ))
                .set_parent(&parent)
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let path = path.into_path().map_err(|_| MemoryError::InvalidFolder)?;
            service.authorize_project(&path).map(Some)
        })
        .await
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, window, service);
        Err(MemoryError::CollectorUnavailable)
    }
}

#[tauri::command]
pub(crate) async fn memory_save_project(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    project_id: String,
    settings: ProjectSettings,
) -> MemoryResult<Project> {
    run(window, service, move |service| {
        service.save_project(&project_id, settings)
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_revoke_project(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    project_id: String,
    delete_git_history: Option<bool>,
) -> MemoryResult<()> {
    run(window, service, move |service| {
        service.revoke_project(&project_id, delete_git_history.unwrap_or(false))
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_project_git(
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    project_id: String,
    include_worktree: Option<bool>,
) -> MemoryResult<ProjectGit> {
    run(window, service, move |service| {
        service.project_git(&project_id, include_worktree.unwrap_or(true))
    })
    .await
}

#[tauri::command]
pub(crate) async fn memory_refresh_project_git(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    project_id: String,
) -> MemoryResult<ProjectGit> {
    use tauri::Emitter;
    run(window, service, move |service| {
        let data = service.project_git(&project_id, true)?;
        let _ = app.emit("memory:changed", true);
        Ok(data)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProjectAction {
    OpenFolder,
    OpenEditor,
}

pub(crate) fn vscode(app: &AppHandle, path: &std::path::Path) -> MemoryResult<()> {
    #[cfg(windows)]
    {
        use std::{path::PathBuf, process::Command};
        let _ = app;
        let candidates = [
            ("LOCALAPPDATA", "Programs/Microsoft VS Code/Code.exe"),
            ("ProgramW6432", "Microsoft VS Code/Code.exe"),
            ("ProgramFiles", "Microsoft VS Code/Code.exe"),
        ];
        let program = candidates
            .into_iter()
            .filter_map(|(base, relative)| {
                std::env::var_os(base).map(|base| PathBuf::from(base).join(relative))
            })
            .find(|path| path.is_absolute() && path.is_file())
            .ok_or(MemoryError::ProjectActionUnavailable)?;
        let path = super::project_git::display_path(path);
        let mut child = Command::new(program)
            .arg("--")
            .arg(path)
            .spawn()
            .map_err(|_| MemoryError::ProjectActionUnavailable)?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        use tauri_plugin_opener::OpenerExt;
        let editor = "/Applications/Visual Studio Code.app";
        if !std::path::Path::new(editor).is_dir() {
            return Err(MemoryError::ProjectActionUnavailable);
        }
        app.opener()
            .open_path(super::project_git::display_path(path), Some(editor))
            .map_err(|_| MemoryError::ProjectActionUnavailable)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, path);
        Err(MemoryError::ProjectActionUnavailable)
    }
}

#[tauri::command]
pub(crate) async fn memory_open_project(
    window: WebviewWindow,
    project_id: String,
    action: ProjectAction,
) -> Result<(), Failure> {
    let action = Action::OpenProject {
        project: project_id,
        editor: matches!(action, ProjectAction::OpenEditor),
    };
    from_window(&window, action, false).await.map(|_| ())
}

/// Abre um projeto autorizado. O caminho é revalidado pelo serviço a cada uso.
pub(crate) fn open_project(app: &AppHandle, id: &str, editor: bool) -> MemoryResult<()> {
    use tauri::Manager;
    use tauri_plugin_opener::OpenerExt;
    app.state::<MemoryService>()
        .with_project_path(id, |path, configured| {
            if !editor {
                return app
                    .opener()
                    .open_path(super::project_git::display_path(path), None::<&str>)
                    .map_err(|_| MemoryError::ProjectActionUnavailable);
            }
            match configured {
                Some(Editor::Vscode) => vscode(app, path),
                None => Err(MemoryError::ProjectActionUnavailable),
            }
        })
}

#[tauri::command]
pub(crate) async fn memory_reveal_file(
    app: AppHandle,
    window: WebviewWindow,
    service: State<'_, MemoryService>,
    record_id: String,
) -> MemoryResult<()> {
    use tauri_plugin_opener::OpenerExt;
    run(window, service, move |service| {
        service.with_file_path(&record_id, |path| {
            app.opener()
                .reveal_item_in_dir(path)
                .map_err(|_| MemoryError::ProjectActionUnavailable)
        })
    })
    .await
}
