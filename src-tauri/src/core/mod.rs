pub mod automation;
pub(crate) mod backup;
pub mod login_item;
pub(crate) mod recovery;
pub mod settings;

use crate::integrations::power;
use serde::{Deserialize, Serialize};
use settings::{Settings, SettingsStore};
use tauri::{Manager, State};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DeviceId {
    LocalPc,
    GamerWake,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ActionId {
    Wake,
    Shutdown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    pub action_id: ActionId,
    pub enabled: bool,
    pub reason: Option<String>,
    pub confirmation_required: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub status: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wake_route: Option<power::WakeRoute>,
    pub capabilities: Vec<Capability>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub devices: Vec<Device>,
    pub checked_at: u128,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActionRequest {
    pub device_id: DeviceId,
    pub action_id: ActionId,
    #[serde(default)]
    pub confirmed: bool,
    pub wake_target_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    message: String,
}

fn capability(
    action_id: ActionId,
    enabled: bool,
    reason: &str,
    confirmation_required: bool,
) -> Capability {
    Capability {
        action_id,
        enabled,
        reason: (!enabled).then(|| reason.to_owned()),
        confirmation_required,
    }
}

fn validate_action(request: &ActionRequest) -> Result<(), String> {
    let allowed = matches!(
        (request.device_id, request.action_id),
        (DeviceId::LocalPc, ActionId::Shutdown) | (DeviceId::GamerWake, ActionId::Wake)
    );
    if !allowed {
        return Err("Esta ação não pertence ao dispositivo selecionado.".into());
    }
    if request.action_id == ActionId::Shutdown && !request.confirmed {
        return Err("Confirme o desligamento deste computador antes de continuar.".into());
    }
    Ok(())
}

fn read_catalog(settings: &Settings) -> Catalog {
    let machine_name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok();
    let wake_configured = settings.wake_target.is_some();
    let wake_route = settings
        .wake_target
        .as_ref()
        .and_then(|target| power::wake_route(&target.broadcast).ok());
    let wake_ready = matches!(
        wake_route,
        Some(power::WakeRoute::LocalLink | power::WakeRoute::LocalBroadcast)
    );
    let wake_detail = wake_route.map_or(
        "Salve o MAC e o endereço de despertar do computador.",
        power::WakeRoute::message,
    );

    let devices = vec![
        Device {
            id: DeviceId::LocalPc,
            name: "Este computador".into(),
            status: "Online".into(),
            detail: if cfg!(target_os = "macos") {
                "macOS".into()
            } else if cfg!(windows) {
                "Windows".into()
            } else {
                std::env::consts::OS.into()
            },
            system_name: machine_name,
            wake_route: None,
            capabilities: vec![capability(
                ActionId::Shutdown,
                cfg!(target_os = "windows"),
                "Disponível no Windows.",
                true,
            )],
        },
        Device {
            id: DeviceId::GamerWake,
            name: "Acordar PC gamer".into(),
            status: if !wake_configured {
                "A configurar"
            } else if !wake_ready {
                "Sem rota local"
            } else {
                "Destino salvo"
            }
            .into(),
            detail: wake_detail.into(),
            system_name: None,
            wake_route,
            capabilities: vec![capability(ActionId::Wake, wake_ready, wake_detail, false)],
        },
    ];
    Catalog {
        devices,
        checked_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    }
}

pub fn setup_store(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let path = app.path().app_config_dir()?.join("controls.json");
    app.manage(SettingsStore::new(path));
    Ok(())
}

#[tauri::command]
pub fn control_settings(store: State<'_, SettingsStore>) -> Result<Settings, String> {
    store.load()
}

#[tauri::command]
pub fn save_control_settings(
    settings: Settings,
    store: State<'_, SettingsStore>,
) -> Result<(), String> {
    store.save(&settings)
}

#[tauri::command]
pub async fn device_catalog(store: State<'_, SettingsStore>) -> Result<Catalog, String> {
    let settings = store.load()?;
    tauri::async_runtime::spawn_blocking(move || read_catalog(&settings))
        .await
        .map_err(|_| "Não foi possível consultar os dispositivos locais.".into())
}

#[tauri::command]
pub async fn execute_action(
    store: State<'_, SettingsStore>,
    request: ActionRequest,
) -> Result<ActionResult, String> {
    validate_action(&request)?;
    let settings = store.load()?;
    let message = match (request.device_id, request.action_id) {
        (DeviceId::GamerWake, ActionId::Wake) => {
            let target = settings
                .wake_target
                .ok_or("Configure o destino Wake-on-LAN primeiro.")?;
            if request.wake_target_id.is_some() && request.wake_target_id != target.device_id {
                return Err("O destino de despertar foi alterado. Confira a configuração.".into());
            }
            tauri::async_runtime::spawn_blocking(move || {
                power::wake(&target.mac, &target.broadcast)
            })
            .await
            .map_err(|_| "Não foi possível enviar o despertar.")??;
            "Pacote de despertar enviado. O estado do PC ainda não foi confirmado."
        }
        (DeviceId::LocalPc, ActionId::Shutdown) => {
            power::shutdown_local(true)?;
            "Desligamento solicitado ao Windows."
        }
        _ => return Err("Ação não suportada.".into()),
    };
    Ok(ActionResult {
        message: message.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_cannot_be_routed_to_the_wrong_device() {
        assert!(validate_action(&ActionRequest {
            device_id: DeviceId::GamerWake,
            action_id: ActionId::Shutdown,
            confirmed: true,
            wake_target_id: None
        })
        .is_err());
    }

    #[test]
    fn local_shutdown_requires_confirmation_before_dispatch() {
        assert!(validate_action(&ActionRequest {
            device_id: DeviceId::LocalPc,
            action_id: ActionId::Shutdown,
            confirmed: false,
            wake_target_id: None
        })
        .is_err());
        assert!(validate_action(&ActionRequest {
            device_id: DeviceId::LocalPc,
            action_id: ActionId::Shutdown,
            confirmed: true,
            wake_target_id: None
        })
        .is_ok());
    }

    #[test]
    fn arbitrary_shell_actions_are_rejected_during_deserialization() {
        assert!(serde_json::from_str::<ActionRequest>(
            r#"{"deviceId":"local_pc","actionId":"run_shell","confirmed":true}"#
        )
        .is_err());
    }
}
