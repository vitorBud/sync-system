//! Liga cada ação ao serviço que já a executava. A autorização do domínio (pareamento,
//! permissão de compartilhamento, projeto autorizado, regra do Bridge) continua no serviço.

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::{
    runner::{Cancel, Effects, Failure, Outcome},
    Action,
};
use crate::{
    connect,
    core::{read_catalog, settings::SettingsStore},
    integrations::{games, power},
    memory, remote_computers,
};

pub(crate) struct Desktop(pub(crate) AppHandle);

fn to_value(value: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|_| "Não foi possível preparar o resultado.".into())
}

impl Effects for Desktop {
    fn perform(&self, action: &Action, _: &Cancel) -> Result<Outcome, Failure> {
        let app = &self.0;
        match action {
            Action::ListDevices {} => {
                let settings = app.state::<SettingsStore>().load()?;
                let connect = connect::with(app, |connect| connect.status())
                    .map(to_value)
                    .unwrap_or(Ok(Value::Null))?;
                Ok(Outcome::completed(
                    "Computadores consultados.",
                    json!({
                        "local": to_value(read_catalog(&settings))?,
                        "registered": to_value(remote_computers::registered(app)?)?,
                        "paired": connect["peers"],
                    }),
                ))
            }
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
            Action::SearchGames { term } => Ok(Outcome::completed(
                "Jogos consultados.",
                to_value(games::search(
                    &app.state::<games::GamesStore>().load()?,
                    term,
                ))?,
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
            Action::LaunchGame { game } => {
                games::launch_game_by_id(app, &app.state::<games::GamesStore>(), game)
                    .map(|message| Outcome::requested(message, Value::Null))
                    .map_err(Failure::from)
            }
            Action::OpenProject { project, editor } => {
                memory::commands::open_project(app, project, *editor)
                    .map(|()| Outcome::requested("Projeto aberto.", Value::Null))
                    .map_err(|code| Failure::coded(&code))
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
