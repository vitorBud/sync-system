mod bridge;
pub(crate) mod commands;
mod delivery;
pub(crate) mod dropped;
mod features;
mod internet;
mod keys;
mod protocol;
mod route;
mod service;
pub(crate) mod shared;
mod store;
mod transfer;
mod transport;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    thread,
    time::Duration,
};
use tauri::{App, AppHandle, Emitter, Manager};

use crate::{
    core::{backup::Copy, database, events::Events},
    memory::{models::MemoryError, service::MemoryService},
};
use commands::ConnectError;
#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) use service::tests as fixture;
pub(crate) use service::{ClipboardPeer, Connect, GamesPeer, RemotePeer, StoragePeer};
pub(crate) use store::RemoteRecord;
pub(crate) use transfer::Landing;

/// Um caminho relativo que vale no Windows e no macOS.
pub(crate) fn portable_path(path: &str) -> bool {
    delivery::valid_path(path)
}

/// A data de um arquivo como a entrega a compara antes de terminar o envio.
pub(crate) fn modified(meta: &std::fs::Metadata) -> Option<i64> {
    delivery::modified(meta)
}

/// O serviço pode faltar quando o banco não abre. Nesse caso a tela oferece uma cópia de
/// segurança, e o serviço volta sem reabrir o aplicativo.
pub(crate) struct Managed {
    connect: RwLock<Option<Connect>>,
    directory: Option<PathBuf>,
}

impl Managed {
    fn get(&self) -> Option<Connect> {
        self.connect.read().ok()?.clone()
    }

    /// Uma chave antiga que ainda responde é de outro computador, e não pode ser substituída.
    pub(crate) fn may_replace(&self, previous: &str) -> bool {
        self.get()
            .is_none_or(|connect| !connect.responding(previous))
    }

    /// Encerra o pareamento antigo de um cadastro que passou a usar outra chave.
    pub(crate) fn retire(&self, previous: &str) -> bool {
        self.get()
            .is_none_or(|connect| !connect.is_paired(previous) || connect.revoke(previous).is_ok())
    }

    pub(crate) fn is_paired(&self, fingerprint: &str) -> bool {
        self.get()
            .is_some_and(|connect| connect.is_paired(fingerprint))
    }
}

pub(crate) fn copies(app: &AppHandle) -> Vec<Copy> {
    app.state::<Managed>()
        .directory
        .as_deref()
        .map_or_else(Vec::new, |directory| store::COPIES.list(directory))
}

pub(crate) fn is_damaged(app: &AppHandle) -> bool {
    app.state::<Managed>()
        .directory
        .as_deref()
        .is_some_and(|directory| database::is_damaged(directory, &store::COPIES))
}

pub(crate) fn restore_copy(app: &AppHandle, id: &str) -> bool {
    replace(app, |directory| {
        store::COPIES.restore(directory, id, store::without_permissions)
    })
}

/// Recomeça sem pareamentos e desligado. Só um arquivo danificado pode ser trocado assim.
pub(crate) fn start_over(app: &AppHandle) -> bool {
    replace(app, |directory| {
        database::start_over(directory, &store::COPIES)
    })
}

fn replace(app: &AppHandle, change: impl FnOnce(&Path) -> std::io::Result<()>) -> bool {
    let state = app.state::<Managed>();
    let Some(directory) = state.directory.as_deref() else {
        return false;
    };
    {
        let Ok(mut current) = state.connect.write() else {
            return false;
        };
        if current.is_some() || change(directory).is_err() {
            return false;
        }
        *current = open(app, directory);
    }
    start(app);
    let _ = app.emit_to("main", "connect:changed", ());
    state.get().is_some()
}

pub(crate) fn measure(app: &AppHandle) -> Option<crate::core::diagnostics::Database> {
    let state = app.state::<Managed>();
    let directory = state.directory.as_deref()?;
    state.get()?.measure(directory).ok()
}

/// Sem Connect aberto não há o que compactar.
pub(crate) fn compact(app: &AppHandle) -> bool {
    app.state::<Managed>()
        .get()
        .is_none_or(|connect| connect.compact().is_ok())
}

/// Quantos computadores estão pareados e quantos respondem agora.
pub(crate) fn presence(app: &AppHandle) -> (usize, usize) {
    app.state::<Managed>()
        .get()
        .and_then(|connect| connect.presence().ok())
        .unwrap_or_default()
}

/// Serviço aberto, se houver.
pub(crate) fn service(app: &AppHandle) -> Option<Connect> {
    app.state::<Managed>().get()
}

/// Usa o Connect a partir de outro módulo do SYNC, com os mesmos erros das telas.
pub(crate) fn with<T>(
    app: &AppHandle,
    operation: impl FnOnce(&Connect) -> std::io::Result<T>,
) -> Result<T, ConnectError> {
    let connect = app
        .state::<Managed>()
        .get()
        .ok_or(ConnectError::StorageUnavailable)?;
    operation(&connect).map_err(ConnectError::from)
}

fn open(app: &AppHandle, directory: &Path) -> Option<Connect> {
    let handle = app.clone();
    let attendant = crate::remote::attendant(app);
    let told = attendant.clone();
    let callback = Arc::new(move || {
        let _ = handle.emit_to("main", "connect:changed", ());
        // Uma permissão retirada chega ao serviço do sistema na hora.
        if let Some(attendant) = &told {
            attendant.nudge();
        }
    });
    let memory = app.state::<MemoryService>().inner().clone();
    let events = app.state::<Events>().inner().clone();
    let connect = Connect::open(directory.to_owned(), callback, Some(memory), events).ok()?;
    connect.receive_clipboard_with(crate::clipboard::inbox(app));
    connect.serve_remote_with(crate::remote::host(app));
    if let Some(attendant) = attendant {
        connect.guard_with(attendant);
    }
    connect.report_storage_with(crate::storage::source(app));
    connect.list_games_with(crate::games::source(app));
    connect.serve_workspace_with(crate::workspace::host(app));
    Some(connect)
}

pub(crate) fn setup(app: &App) {
    let handle = app.handle();
    let directory = app
        .path()
        .app_local_data_dir()
        .ok()
        .map(|path| path.join("connect"));
    app.manage(dropped::Dropped::default());
    app.manage(Managed {
        connect: RwLock::new(directory.as_deref().and_then(|path| open(handle, path))),
        directory,
    });
    start(handle);
}

fn start(app: &AppHandle) {
    let Some(connect) = app.state::<Managed>().get() else {
        return;
    };
    let memory = app.state::<MemoryService>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Restauração persistente (D5): a identidade do Memory pode demorar no primeiro início,
        // e a abertura do serviço pode falhar por algo passageiro, como a rede ainda subindo.
        // O Connect tenta de novo com espera crescente, sem desistir. `restore` encerra sozinho
        // quando o usuário desliga o Connect ou quando o serviço já está ativo.
        let mut attempt = 0u32;
        loop {
            let Ok((true, name)) = connect.stored_preferences() else {
                return;
            };
            let restored =
                identity(&connect, &memory).is_some_and(|id| connect.restore(&id, &name).is_ok());
            if restored {
                return;
            }
            // Avisa só depois de alguns segundos, para não piscar um erro num início lento.
            if attempt == RESTORE_NOTICE_AFTER {
                connect.temporarily_unavailable();
            }
            thread::sleep(restore_delay(attempt));
            attempt = attempt.saturating_add(1);
        }
    });
}

/// Identidade para ligar o Connect. A Memória só faz falta na primeira vez; depois disso, uma
/// Memória com problema não desliga os pareamentos.
fn identity(connect: &Connect, memory: &MemoryService) -> Option<String> {
    match memory.installation_id() {
        Ok(id) => {
            let _ = connect.note_memory(&id);
            Some(id)
        }
        Err(MemoryError::Initializing) => None,
        Err(_) => connect.installation(),
    }
}

/// Tentativas rápidas antes de mostrar que o Connect está indisponível (cerca de 3 s).
const RESTORE_NOTICE_AFTER: u32 = 14;

/// Espera antes da próxima tentativa de restaurar o Connect: 100 ms nas primeiras,
/// dobrando depois até 30 s.
fn restore_delay(attempt: u32) -> Duration {
    if attempt < 10 {
        return Duration::from_millis(100);
    }
    let millis = 250u64.saturating_mul(1u64 << (attempt - 10).min(7));
    Duration::from_millis(millis.min(30_000))
}

#[cfg(test)]
mod restore_tests {
    use super::{restore_delay, RESTORE_NOTICE_AFTER};
    use std::time::Duration;

    #[test]
    fn restore_retries_quickly_then_backs_off_without_giving_up() {
        assert_eq!(restore_delay(0), Duration::from_millis(100));
        assert_eq!(restore_delay(9), Duration::from_millis(100));
        assert!(restore_delay(11) > restore_delay(10));
        assert_eq!(restore_delay(40), Duration::from_secs(30));
        assert_eq!(restore_delay(u32::MAX), Duration::from_secs(30));
        let before_notice: Duration = (0..RESTORE_NOTICE_AFTER).map(restore_delay).sum();
        assert!(before_notice >= Duration::from_secs(2) && before_notice <= Duration::from_secs(5));
    }
}

pub(crate) fn stop(app: &AppHandle) {
    if let Some(state) = app.try_state::<Managed>() {
        if let Some(connect) = state.get() {
            let _ = connect.stop(false);
        }
    }
}
