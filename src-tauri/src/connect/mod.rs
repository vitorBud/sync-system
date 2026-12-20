mod bridge;
pub(crate) mod commands;
mod keys;
mod protocol;
mod route;
mod service;
pub(crate) mod shared;
mod store;
mod transfer;
mod transport;

use std::{sync::Arc, thread, time::Duration};
use tauri::{App, AppHandle, Emitter, Manager};

use crate::memory::service::MemoryService;
use service::Connect;

pub(crate) struct Managed(Option<Connect>);

impl Managed {
    pub(crate) fn is_paired(&self, fingerprint: &str) -> bool {
        self.0
            .as_ref()
            .is_some_and(|connect| connect.is_paired(fingerprint))
    }
}

pub(crate) fn setup(app: &App) {
    let handle = app.handle().clone();
    let memory = app.state::<MemoryService>().inner().clone();
    let callback = Arc::new(move || {
        let _ = handle.emit_to("main", "connect:changed", ());
    });
    let connect =
        app.path().app_local_data_dir().ok().and_then(|path| {
            Connect::open(path.join("connect"), callback, Some(memory.clone())).ok()
        });
    app.manage(Managed(connect.clone()));
    let Some(connect) = connect else {
        return;
    };
    tauri::async_runtime::spawn_blocking(move || {
        let Ok((true, name)) = connect.stored_preferences() else {
            return;
        };
        for _ in 0..30 {
            if let Ok(id) = memory.installation_id() {
                if connect.restore(&id, &name).is_err() {
                    connect.temporarily_unavailable();
                }
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        connect.temporarily_unavailable();
    });
}

pub(crate) fn stop(app: &AppHandle) {
    if let Some(state) = app.try_state::<Managed>() {
        if let Some(connect) = &state.0 {
            let _ = connect.stop(false);
        }
    }
}
