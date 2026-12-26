//! Restauração de um banco que não abre, a partir das cópias de segurança.

use serde::Deserialize;
use tauri::{AppHandle, WebviewWindow};

use super::backup::Copy;
use crate::{connect, memory};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Store {
    Memory,
    Connect,
}

#[tauri::command]
pub(crate) async fn storage_copies(
    app: AppHandle,
    window: WebviewWindow,
    store: Store,
) -> Result<Vec<Copy>, String> {
    if window.label() != "main" {
        return Err("Janela não autorizada.".into());
    }
    tauri::async_runtime::spawn_blocking(move || match store {
        Store::Memory => memory::copies(&app),
        Store::Connect => connect::copies(&app),
    })
    .await
    .map_err(|_| "Não foi possível consultar as cópias de segurança.".into())
}

/// O banco está danificado, e não só indisponível agora ou feito por uma versão mais nova?
#[tauri::command]
pub(crate) async fn storage_damaged(app: AppHandle, store: Store) -> bool {
    tauri::async_runtime::spawn_blocking(move || match store {
        Store::Memory => memory::is_damaged(&app),
        Store::Connect => connect::is_damaged(&app),
    })
    .await
    .unwrap_or(false)
}

/// Sem cópia para restaurar, a pessoa pode recomeçar. O arquivo danificado é guardado.
#[tauri::command]
pub(crate) async fn storage_start_over(
    app: AppHandle,
    store: Store,
    confirmed: bool,
) -> Result<(), String> {
    if !confirmed {
        return Err("Confirme antes de recomeçar.".into());
    }
    let started = tauri::async_runtime::spawn_blocking(move || match store {
        Store::Memory => memory::start_over(&app),
        Store::Connect => connect::start_over(&app),
    })
    .await
    .unwrap_or(false);
    if started {
        Ok(())
    } else {
        Err("Não foi possível recomeçar. O arquivo atual foi preservado.".into())
    }
}

#[tauri::command]
pub(crate) async fn storage_restore(
    app: AppHandle,
    window: WebviewWindow,
    store: Store,
    id: String,
    confirmed: bool,
) -> Result<(), String> {
    if window.label() != "main" || !confirmed {
        return Err("Confirme a restauração antes de continuar.".into());
    }
    let restored = tauri::async_runtime::spawn_blocking(move || match store {
        Store::Memory => memory::restore_copy(&app, &id),
        Store::Connect => connect::restore_copy(&app, &id),
    })
    .await
    .unwrap_or(false);
    if restored {
        Ok(())
    } else {
        Err("A cópia não pôde ser restaurada. O arquivo atual foi preservado.".into())
    }
}
