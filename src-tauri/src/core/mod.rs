pub(crate) mod actions;
pub(crate) mod backup;
#[cfg(target_os = "macos")]
pub(crate) mod bundle;
pub(crate) mod database;
pub(crate) mod diagnostics;
pub(crate) mod events;
pub(crate) mod language;
pub mod login_item;
pub(crate) mod metrics;
pub(crate) mod notifications;
pub(crate) mod processes;
pub(crate) mod recovery;
#[cfg(windows)]
pub(crate) mod registry;
pub(crate) mod secrets;
pub mod settings;

use crate::integrations::power;
use actions::{Action, ActionCore, Failure};
use serde::{Deserialize, Serialize};
use settings::{Settings, SettingsStore};
use tauri::{Manager, State, WebviewWindow};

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

fn route_action(request: &ActionRequest) -> Result<Action, String> {
    match (request.device_id, request.action_id) {
        (DeviceId::LocalPc, ActionId::Shutdown) => Ok(Action::ShutdownThisComputer {}),
        (DeviceId::GamerWake, ActionId::Wake) => Ok(Action::WakeDevice {
            expected_target: request.wake_target_id.clone(),
        }),
        _ => Err("Esta ação não pertence ao dispositivo selecionado.".into()),
    }
}

pub(crate) fn read_catalog(settings: &Settings) -> Catalog {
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
    app.manage(ActionCore::new(
        app.path().app_local_data_dir().ok().as_deref(),
    ));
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
    window: WebviewWindow,
    request: ActionRequest,
) -> Result<ActionResult, Failure> {
    let action = route_action(&request)?;
    let outcome = actions::commands::from_window(&window, action, request.confirmed).await?;
    Ok(ActionResult {
        message: outcome.message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_cannot_be_routed_to_the_wrong_device() {
        assert!(route_action(&ActionRequest {
            device_id: DeviceId::GamerWake,
            action_id: ActionId::Shutdown,
            confirmed: true,
            wake_target_id: None
        })
        .is_err());
    }

    #[test]
    fn arbitrary_shell_actions_are_rejected_during_deserialization() {
        assert!(serde_json::from_str::<ActionRequest>(
            r#"{"deviceId":"local_pc","actionId":"run_shell","confirmed":true}"#
        )
        .is_err());
    }
}
