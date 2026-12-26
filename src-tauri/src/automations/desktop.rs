//! O computador de verdade, para o motor das automações.

use tauri::{AppHandle, Emitter, Manager};

use super::{
    clock,
    engine::Host,
    program,
    rules::{FileRef, Task},
    Automations,
};
use crate::{
    connect,
    core::{
        actions::{commands, Action, Authority, Cancel, Failure, Outcome},
        events::{Event, Events},
        notifications, processes,
        settings::SettingsStore,
    },
    games::Games,
    integrations::{
        power,
        surroundings::{self, Place},
    },
    memory::service::MemoryService,
};

pub(super) struct Desktop(pub(super) AppHandle);

const UNPAIRED: &str = "O computador escolhido não está mais pareado.";
const SILENT: &str = "O outro computador não está respondendo agora.";

impl Desktop {
    /// O computador precisa estar pareado. O segundo caso aceita que ele não responda.
    fn peer(&self, id: &str, responding: bool) -> Result<(), String> {
        match self.device(id) {
            None => Err(UNPAIRED.into()),
            Some(false) if responding => Err(SILENT.into()),
            Some(_) => Ok(()),
        }
    }
}

impl Host for Desktop {
    fn now_ms(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64
    }

    fn local_minute(&self) -> Option<i64> {
        clock::local_minute()
    }

    fn device(&self, id: &str) -> Option<bool> {
        connect::service(&self.0)?
            .peer_summaries()
            .ok()?
            .into_iter()
            .find(|peer| peer.fingerprint == id)
            .map(|peer| peer.responding)
    }

    fn network(&self, id: &str) -> Option<bool> {
        let file = self.0.state::<Automations>().0.store.read().ok()?;
        let known = file.networks.into_iter().find(|item| item.id == id)?;
        match surroundings::place() {
            Place::At(key) => Some(key == known.key),
            Place::Nowhere => Some(false),
            Place::Unknown => None,
        }
    }

    fn plugged(&self) -> Option<bool> {
        surroundings::plugged()
    }

    fn program(&self, process: &str) -> Option<bool> {
        processes::running().map(|names| names.contains(&process.trim().to_lowercase()))
    }

    fn revision(&self, device: &str, entity: &str) -> Option<i64> {
        connect::service(&self.0)?
            .received_revision(device, entity)
            .ok()?
    }

    fn check(&self, task: &Task, added: Option<&FileRef>) -> Result<(), String> {
        let app = &self.0;
        match task {
            Task::Wake {} => {
                let settings = app.state::<SettingsStore>().load()?;
                let target = settings
                    .wake_target
                    .ok_or("Configure o destino Wake-on-LAN em Dispositivos.")?;
                match power::wake_route(&target.broadcast)? {
                    power::WakeRoute::LocalLink | power::WakeRoute::LocalBroadcast => Ok(()),
                    route => Err(route.message().into()),
                }
            }
            Task::WakeThrough { relay, target } => {
                self.peer(target, false)?;
                self.peer(relay, true)
            }
            Task::OpenApplication { application } => {
                let file = app.state::<Automations>().0.store.read()?;
                let found = file
                    .applications
                    .iter()
                    .any(|item| item.id == *application && program(&item.path));
                found.then_some(()).ok_or_else(|| {
                    "O aplicativo não está mais no lugar em que foi escolhido.".into()
                })
            }
            Task::LaunchGame { game } => {
                let games = app
                    .state::<Games>()
                    .list()
                    .map_err(|problem| problem.explain())?;
                let found = games.iter().any(|item| item.id == *game);
                found
                    .then_some(())
                    .ok_or_else(|| "O jogo não está mais na Biblioteca deste computador.".into())
            }
            Task::OpenProject { project, editor } => {
                let ready =
                    app.state::<MemoryService>()
                        .with_project_path(project, |_, configured| {
                            Ok(!editor || configured.is_some())
                        });
                match ready {
                    Ok(true) => Ok(()),
                    Ok(false) => Err("Escolha o editor deste projeto em Memória.".into()),
                    Err(code) => Err(Failure::coded(&code).explain()),
                }
            }
            Task::SendFile { device, file } => {
                self.peer(device, false)?;
                let file = file
                    .as_ref()
                    .or(added)
                    .ok_or("Escolha o arquivo que será enviado.")?;
                app.state::<MemoryService>()
                    .authorized_file(&file.folder, &file.path)
                    .map_err(|code| Failure::coded(&code).explain())?;
                if self.device(device) == Some(false) {
                    return Err(
                        "O outro computador não está respondendo agora. O envio esperaria na fila."
                            .into(),
                    );
                }
                Ok(())
            }
            Task::RequestFile { device, entity, .. } => {
                self.peer(device, true)?;
                self.revision(device, entity).map(|_| ()).ok_or_else(|| {
                    "O arquivo não está mais na lista recebida do outro computador.".into()
                })
            }
            Task::DailySummary {} => app
                .state::<MemoryService>()
                .enabled()
                .then_some(())
                .ok_or_else(|| "Ative a Memória para ter o resumo do dia.".into()),
            Task::Shutdown {} if !cfg!(windows) => {
                Err("O desligamento por automação só está disponível no Windows.".into())
            }
            Task::Shutdown {}
            | Task::Suspend {}
            | Task::Notify { .. }
            | Task::Wait { .. }
            | Task::Confirm { .. } => Ok(()),
        }
    }

    fn act(&self, action: &Action, allowed: bool, cancel: &Cancel) -> Result<Outcome, Failure> {
        let authority = Authority::Automation {
            allows_sensitive: allowed,
        };
        commands::run(&self.0, action, authority, cancel).map_err(|failure| {
            let text = failure.explain();
            failure.saying(&text)
        })
    }

    fn asked(&self) {
        // Sem o texto da pergunta: o aviso pode aparecer na tela bloqueada.
        let _ = notifications::show(&self.0, "Uma automação espera a sua resposta no SYNC.");
    }

    fn changed(&self) {
        let _ = self.0.emit_to("main", "automations:changed", ());
    }

    fn finished(&self, success: bool) {
        self.0
            .state::<Events>()
            .publish(Event::AutomationFinished { success });
    }
}
