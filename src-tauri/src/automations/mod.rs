//! Automações: regras com gatilho, condições e passos, executadas pelo mesmo núcleo de ações que a
//! interface usa.

mod clock;
pub(crate) mod commands;
mod desktop;
mod engine;
mod history;
mod legacy;
pub(crate) mod rules;
mod store;
#[cfg(test)]
mod tests;
mod watch;

use std::{path::Path, sync::Arc, time::Duration};

use tauri::{App, AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::core::{
    diagnostics,
    events::{Event, Events},
};
use engine::Engine;
use history::History;
use rules::{Draft, Step, Task, Trigger, DEFAULT_PER_HOUR};
use store::Store;

/// Tipos de programa que uma automação pode abrir. Roteiros e comandos ficam de fora.
#[cfg(target_os = "macos")]
pub(crate) const PROGRAMS: &[&str] = &["app"];
#[cfg(not(target_os = "macos"))]
pub(crate) const PROGRAMS: &[&str] = &["exe", "lnk"];

fn hex(content: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, content);
    digest.as_ref()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Minutos desde a meia-noite local.
pub(crate) fn minutes_today() -> Option<i64> {
    clock::local_minute().map(|minute| minute.rem_euclid(1440))
}

/// Um programa que ainda existe, sem link e de um tipo permitido.
pub(crate) fn program(path: &Path) -> bool {
    let allowed = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| PROGRAMS.contains(&extension.to_ascii_lowercase().as_str()));
    let real = path.symlink_metadata().is_ok_and(|item| {
        if cfg!(target_os = "macos") {
            item.is_dir()
        } else {
            item.is_file()
        }
    });
    allowed && path.is_absolute() && real
}

pub(crate) struct Automations(Arc<Engine>);

impl Automations {
    /// Guarda uma proposta desligada. Só a pessoa revisa, autoriza e ativa.
    pub(crate) fn propose(
        &self,
        name: &str,
        trigger: &Trigger,
        steps: &[Task],
    ) -> Result<(), String> {
        self.0.store.save(draft(name, trigger, steps)).map(|_| ())
    }

    pub(crate) fn open_application(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let file = self.0.store.read()?;
        let chosen = file
            .applications
            .iter()
            .find(|item| item.id == id)
            .filter(|item| program(&item.path))
            .ok_or("O aplicativo não está mais no lugar em que foi escolhido. Escolha de novo.")?;
        app.opener()
            .open_path(chosen.path.to_string_lossy(), None::<&str>)
            .map_err(|_| "O sistema não abriu o aplicativo.".into())
    }
}

fn draft(name: &str, trigger: &Trigger, steps: &[Task]) -> Draft {
    Draft {
        id: None,
        name: name.to_owned(),
        trigger: trigger.clone(),
        conditions: Vec::new(),
        steps: steps.iter().cloned().map(Step::new).collect(),
        per_hour: DEFAULT_PER_HOUR,
    }
}

/// Se uma proposta pode ser guardada, sem guardar.
pub(crate) fn acceptable(name: &str, trigger: &Trigger, steps: &[Task]) -> Result<(), String> {
    draft(name, trigger, steps)
        .into_rule("proposta".into())
        .map(|_| ())
}

pub(crate) fn measure(app: &AppHandle) -> Option<diagnostics::Database> {
    app.state::<Automations>().0.history.measure()
}

pub(crate) fn setup(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::new(&app.path().app_config_dir()?);
    let history = History::open(app.path().app_local_data_dir().ok().as_deref());
    let handle = app.handle().clone();
    let host = desktop::Desktop(handle.clone());
    let engine = Arc::new(Engine::new(
        store,
        history,
        Arc::new(host),
        Duration::from_secs(1),
    ));
    app.manage(Automations(engine.clone()));
    watch::start(handle, engine);
    Ok(())
}

/// As regras mudaram, então a observação relê o que precisa acompanhar.
fn announce(app: &AppHandle) {
    app.state::<Events>().publish(Event::AutomationsChanged);
}
