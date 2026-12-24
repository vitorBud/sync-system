mod bridge;
pub(crate) mod commands;
mod features;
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
        // Restauração persistente (D5): a identidade do Memory pode demorar no primeiro início,
        // e a abertura do serviço pode falhar por algo passageiro, como a rede ainda subindo.
        // O Connect tenta de novo com espera crescente, sem desistir. `restore` encerra sozinho
        // quando o usuário desliga o Connect ou quando o serviço já está ativo.
        let mut attempt = 0u32;
        loop {
            let Ok((true, name)) = connect.stored_preferences() else {
                return;
            };
            let restored = memory
                .installation_id()
                .ok()
                .is_some_and(|id| connect.restore(&id, &name).is_ok());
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
        if let Some(connect) = &state.0 {
            let _ = connect.stop(false);
        }
    }
}
