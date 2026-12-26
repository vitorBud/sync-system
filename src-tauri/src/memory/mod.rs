mod answers;
mod collection_store;
pub(crate) mod collectors;
pub(crate) mod commands;
mod connect_export;
mod db;
pub(crate) mod folders;
mod insights;
mod migrations;
pub(crate) mod models;
mod personal_index;
mod privacy;
pub(crate) mod project_git;
mod project_service;
mod projects;
mod repository;
pub(crate) use personal_index::fold as connect_fold;
#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) use personal_index::{connect_test_file_change, connect_test_index};
pub(crate) mod service;
#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;

use tauri::{App, AppHandle, Manager};

use self::{
    models::{MemoryError, MemoryResult},
    service::MemoryService,
};

fn local_directory(app: &AppHandle) -> MemoryResult<PathBuf> {
    app.path()
        .app_local_data_dir()
        .map_err(|_| MemoryError::StorageUnavailable)
}

pub(crate) fn copies(app: &AppHandle) -> Vec<crate::core::backup::Copy> {
    local_directory(app).map_or_else(|_| Vec::new(), |directory| db::copies(&directory))
}

pub(crate) fn restore_copy(app: &AppHandle, id: &str) -> bool {
    let service = app.state::<MemoryService>().inner().clone();
    local_directory(app)
        .and_then(|directory| service.restore_copy(&directory, id))
        .is_ok_and(|status| matches!(status.database, models::DatabaseStatus::Available { .. }))
}

pub(crate) fn is_damaged(app: &AppHandle) -> bool {
    local_directory(app).is_ok_and(|directory| db::is_damaged(&directory))
}

pub(crate) fn start_over(app: &AppHandle) -> bool {
    let service = app.state::<MemoryService>().inner().clone();
    local_directory(app)
        .and_then(|directory| service.start_over(&directory))
        .is_ok_and(|status| matches!(status.database, models::DatabaseStatus::Available { .. }))
}

pub(crate) fn measure(app: &AppHandle) -> Option<crate::core::diagnostics::Database> {
    app.state::<MemoryService>()
        .with_connection(|connection| db::measure(connection))
        .ok()
}

pub(crate) fn compact(app: &AppHandle) -> bool {
    app.state::<MemoryService>()
        .with_connection(|connection| Ok(connection.execute_batch("VACUUM")?))
        .is_ok()
}

pub(crate) fn setup(app: &App) {
    let handle = app.handle().clone();
    let service = MemoryService::new().with_home(app.path().home_dir().ok());
    app.manage(service.clone());
    app.manage(collectors::start(handle.clone(), service.clone()));
    tauri::async_runtime::spawn_blocking(move || {
        let _ = service.initialize(local_directory(&handle));
    });
}

pub(crate) fn stop(app: &AppHandle) {
    if let Some(worker) = app.try_state::<collectors::Worker>() {
        worker.stop();
    }
}
