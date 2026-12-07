pub(crate) mod commands;
mod db;
mod migrations;
pub(crate) mod models;
mod privacy;
mod repository;
pub(crate) mod service;
#[cfg(test)]
mod tests;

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

pub(crate) fn setup(app: &App) {
    let handle = app.handle().clone();
    let service = MemoryService::new();
    app.manage(service.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let _ = service.initialize(local_directory(&handle));
    });
}
