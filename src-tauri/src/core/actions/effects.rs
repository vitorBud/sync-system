//! Liga cada ação ao serviço que já a executava. A autorização do domínio (pareamento,
//! permissão de compartilhamento, projeto autorizado, regra do Bridge) continua no serviço.

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::{
    queries::Sources,
    runner::{Cancel, Effects, Failure, Outcome},
    Action,
};
use crate::{
    automations::Automations,
    connect,
    core::{notifications, settings::SettingsStore},
    games::Games,
    integrations::power,
    memory::{self, service::MemoryService},
    remote_computers,
};

pub(crate) struct Desktop(pub(crate) AppHandle);

pub(super) fn to_value(value: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|_| "Não foi possível preparar o resultado.".into())
}

impl Desktop {
    fn sources(&self) -> Result<Sources<'_>, Failure> {
        let app = &self.0;
        Ok(Sources {
            memory: app.state::<MemoryService>().inner(),
            connect: connect::service(app),
            registered: remote_computers::registered(app)?,
            wake_target: app
                .state::<SettingsStore>()
                .load()?
                .wake_target
                .and_then(|target| target.device_id),
        })
    }
}

impl Effects for Desktop {
    fn perform(&self, action: &Action, cancel: &Cancel) -> Result<Outcome, Failure> {
        let app = &self.0;
        match action {
            Action::ListDevices {}
            | Action::GetDeviceStatus { .. }
            | Action::SearchMemory { .. }
            | Action::GetRecentContext { .. }
            | Action::GetProjectStatus { .. }
            | Action::GetProjectTime { .. }
            | Action::ListUncommittedProjects {} => self.sources()?.perform(action, cancel),
            Action::GetTransferStatus {} => {
                let status = to_value(
                    connect::with(app, |connect| connect.status())
                        .map_err(|code| Failure::coded(&code))?,
                )?;
                Ok(Outcome::completed(
                    "Transferências consultadas.",
                    json!({ "active": status["transfers"], "recent": status["transferHistory"] }),
                ))
            }
            Action::GetStorageReport {} => {
                let report = app
                    .state::<crate::storage::Storage>()
                    .report()
                    .map_err(|problem| Failure::from(problem.explain()))?;
                Ok(Outcome::completed(
                    "Armazenamento consultado.",
                    to_value(report)?,
                ))
            }
            Action::SearchGames { term } => Ok(Outcome::completed(
                "Jogos consultados.",
                to_value(
                    app.state::<Games>()
                        .search(term)
                        .map_err(|problem| Failure::from(problem.explain()))?,
                )?,
            )),
            Action::WakeDevice { expected_target } => {
                let target = app
                    .state::<SettingsStore>()
                    .load()?
                    .wake_target
                    .ok_or("Configure o destino Wake-on-LAN primeiro.")?;
                if expected_target.is_some() && *expected_target != target.device_id {
                    return Err(
                        "O destino de despertar foi alterado. Confira a configuração.".into(),
                    );
                }
                power::wake(&target.mac, &target.broadcast)?;
                Ok(Outcome::requested(
                    "Pacote de despertar enviado. O estado do PC ainda não foi confirmado.",
                    Value::Null,
                ))
            }
            Action::RequestWake { relay, target } => {
                let receipt =
                    connect::with(app, |connect| connect.request_bridge_wake(relay, target))
                        .map_err(|code| Failure::coded(&code))?;
                Ok(Outcome::requested(
                    "Pedido de despertar entregue ao Bridge.",
                    to_value(receipt)?,
                ))
            }
            Action::RequestFile {
                device,
                entity,
                revision,
            } => {
                let queued = connect::with(app, |connect| {
                    connect.request_file(device, entity.clone(), *revision)
                })
                .map_err(|code| Failure::coded(&code))?;
                Ok(Outcome::requested(
                    if queued {
                        "Pedido enviado. A origem precisa aprovar o envio."
                    } else {
                        "A origem não aceitou o pedido. Busque o arquivo de novo."
                    },
                    Value::Bool(queued),
                ))
            }
            Action::OpenRemoteAccess { device } => {
                remote_computers::open_access(app, device)?;
                Ok(Outcome::requested(
                    "Pedido entregue ao RustDesk. Confira a janela dele.",
                    Value::Null,
                ))
            }
            Action::LaunchGame { game } => app
                .state::<Games>()
                .launch(app, game)
                .map(|message| Outcome::requested(message, Value::Null))
                .map_err(|problem| Failure::from(problem.explain())),
            Action::OpenProject { project, editor } => {
                memory::commands::open_project(app, project, *editor)
                    .map(|()| Outcome::requested("Projeto aberto.", Value::Null))
                    .map_err(|code| Failure::coded(&code))
            }
            Action::ProposeAutomation {
                name,
                trigger,
                steps,
            } => {
                app.state::<Automations>().propose(name, trigger, steps)?;
                Ok(Outcome::completed(
                    "Automação guardada, desligada. Revise e ative em Automações.",
                    Value::Null,
                ))
            }
            Action::OpenApplication { application } => {
                app.state::<Automations>()
                    .open_application(app, application)?;
                Ok(Outcome::requested(
                    "O sistema recebeu o pedido para abrir o aplicativo.",
                    Value::Null,
                ))
            }
            Action::Notify { text } => {
                notifications::show(app, text)?;
                Ok(Outcome::requested(
                    "Aviso entregue ao sistema.",
                    Value::Null,
                ))
            }
            Action::DailySummary {} => {
                let summary = app
                    .state::<MemoryService>()
                    .today(
                        crate::automations::minutes_today()
                            .ok_or("A hora local não pôde ser lida.")?,
                    )
                    .map_err(|code| Failure::coded(&code))?;
                notifications::show(app, &summary)?;
                Ok(Outcome::requested(summary, Value::Null))
            }
            Action::SendFile { device, file } => {
                let path = app
                    .state::<MemoryService>()
                    .authorized_file(&file.folder, &file.path)
                    .map_err(|code| Failure::coded(&code))?;
                connect::with(app, |connect| connect.send_file(device, path))
                    .map_err(|code| Failure::coded(&code))?;
                Ok(Outcome::requested(
                    "Arquivo na fila de envio. O outro computador precisa aceitar.",
                    Value::Null,
                ))
            }
            Action::SuspendThisComputer {} => {
                power::suspend_local()?;
                Ok(Outcome::requested(
                    "Suspensão solicitada ao sistema.",
                    Value::Null,
                ))
            }
            Action::ShutdownThisComputer {} => {
                power::shutdown_local(true)?;
                Ok(Outcome::requested(
                    "Desligamento solicitado ao Windows.",
                    Value::Null,
                ))
            }
        }
    }
}
