use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RemoteComputer {
    name: String,
    id: String,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteSettings {
    computers: Vec<RemoteComputer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum LegacyComputer {
    Desktop,
    Notebook,
    Macbook,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LegacySettings {
    local_computer: Option<LegacyComputer>,
    ids: HashMap<String, String>,
}

impl LegacySettings {
    fn migrate(self) -> RemoteSettings {
        let local = match self.local_computer {
            Some(LegacyComputer::Desktop) => "desktop",
            Some(LegacyComputer::Notebook) => "notebook",
            Some(LegacyComputer::Macbook) => "macbook",
            None => "",
        };
        let computers = [
            ("desktop", "PC gamer"),
            ("notebook", "Notebook gamer"),
            ("macbook", "MacBook M1"),
        ]
        .into_iter()
        .filter(|(key, _)| *key != local)
        .filter_map(|(key, name)| {
            let id = self.ids.get(key)?.trim_start_matches('0');
            Some(RemoteComputer {
                name: name.into(),
                id: id.into(),
            })
        })
        .collect();
        RemoteSettings { computers }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredSettings {
    Current(RemoteSettings),
    Legacy(LegacySettings),
}

fn rustdesk_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 16
        && !id.starts_with('0')
        && id.bytes().all(|byte| byte.is_ascii_digit())
}

impl RemoteSettings {
    fn validate(&self) -> Result<(), String> {
        if self.computers.len() > 50 {
            return Err("Você pode cadastrar até 50 computadores.".into());
        }
        let mut ids = HashSet::new();
        for computer in &self.computers {
            if computer.name.trim().is_empty()
                || computer.name.chars().count() > 60
                || computer.name.chars().any(char::is_control)
            {
                return Err("Use um nome de até 60 caracteres para o computador.".into());
            }
            if !rustdesk_id(&computer.id) {
                return Err("Informe o ID numérico exibido no RustDesk.".into());
            }
            if !ids.insert(&computer.id) {
                return Err("Este ID já está cadastrado.".into());
            }
        }
        Ok(())
    }

    fn destination(&self, id: &str, local_id: Option<&str>) -> Result<&str, String> {
        if Some(id) == local_id {
            return Err("Escolha outro computador para acessar.".into());
        }
        self.computers
            .iter()
            .find(|computer| computer.id == id)
            .map(|computer| computer.id.as_str())
            .ok_or_else(|| "Cadastre o ID do outro computador antes de conectar.".into())
    }
}

pub struct RemoteComputersStore(PathBuf);

impl RemoteComputersStore {
    fn load(&self) -> Result<RemoteSettings, String> {
        let bytes = match fs::read(&self.0) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(RemoteSettings::default())
            }
            Err(_) => return Err("Não foi possível ler a lista de computadores.".into()),
        };
        let settings = match serde_json::from_slice(&bytes)
            .map_err(|_| "A configuração dos computadores está inválida.")?
        {
            StoredSettings::Current(settings) => settings,
            StoredSettings::Legacy(settings) => settings.migrate(),
        };
        settings.validate()?;
        Ok(settings)
    }

    fn save(&self, settings: &RemoteSettings) -> Result<(), String> {
        settings.validate()?;
        let parent = self.0.parent().ok_or("Pasta de configuração inválida.")?;
        let write_config = || -> io::Result<()> {
            fs::create_dir_all(parent)?;
            let mut file = tempfile::NamedTempFile::new_in(parent)?;
            file.write_all(&serde_json::to_vec_pretty(settings)?)?;
            file.as_file().sync_all()?;
            file.persist(&self.0)?;
            Ok(())
        };
        write_config().map_err(|_| "Não foi possível salvar a lista de computadores.".into())
    }
}

pub fn setup(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(RemoteComputersStore(
        app.path().app_config_dir()?.join("remote-computers.json"),
    ));
    Ok(())
}

fn rustdesk_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(|folder| PathBuf::from(folder).join("RustDesk").join("RustDesk.exe"))
            .find(|path| path.is_absolute() && path.is_file())
    }
    #[cfg(target_os = "macos")]
    {
        let bundle = "Applications/RustDesk.app/Contents/MacOS/RustDesk";
        [
            Some(PathBuf::from("/")),
            std::env::var_os("HOME").map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        .map(|folder| folder.join(bundle))
        .find(|path| path.is_absolute() && path.is_file())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    None
}

fn local_rustdesk_id(client: &Path) -> Option<String> {
    let output = Command::new(client).arg("--get-id").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let id = stdout.trim();
    rustdesk_id(id).then(|| id.to_owned())
}

fn launch_rustdesk(client: &Path, destination: Option<&str>) -> Result<(), String> {
    let mut command = Command::new(client);
    if let Some(id) = destination {
        command.args(["--connect", id]);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "Não foi possível abrir o RustDesk.")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteComputersState {
    settings: RemoteSettings,
    client_installed: bool,
    local_id: Option<String>,
}

#[tauri::command]
pub async fn remote_computers(
    store: State<'_, RemoteComputersStore>,
) -> Result<RemoteComputersState, String> {
    let settings = store.load()?;
    let client = rustdesk_path();
    let client_installed = client.is_some();
    let local_id =
        tauri::async_runtime::spawn_blocking(move || client.as_deref().and_then(local_rustdesk_id))
            .await
            .map_err(|_| "Não foi possível verificar o RustDesk.")?;
    Ok(RemoteComputersState {
        settings,
        client_installed,
        local_id,
    })
}

#[tauri::command]
pub fn save_remote_computers(
    store: State<'_, RemoteComputersStore>,
    settings: RemoteSettings,
) -> Result<(), String> {
    store.save(&settings)
}

#[tauri::command]
pub async fn connect_remote_computer(
    store: State<'_, RemoteComputersStore>,
    id: String,
) -> Result<(), String> {
    let settings = store.load()?;
    settings.destination(&id, None)?;
    let client = rustdesk_path().ok_or("Instale o RustDesk neste computador para conectar.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let local_id = local_rustdesk_id(&client);
        let target = settings.destination(&id, local_id.as_deref())?;
        launch_rustdesk(&client, Some(target))
    })
    .await
    .map_err(|_| "Não foi possível iniciar a conexão.")?
}

#[tauri::command]
pub fn open_remote_client() -> Result<(), String> {
    let client = rustdesk_path().ok_or("Instale o RustDesk neste computador.")?;
    launch_rustdesk(&client, None)
}

#[tauri::command]
pub fn open_rustdesk_guide(app: tauri::AppHandle) -> Result<(), String> {
    app.opener()
        .open_url("https://rustdesk.com/docs/en/client/", None::<&str>)
        .map_err(|_| "Não foi possível abrir o site do RustDesk.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_old_destinations_and_preserves_them_on_save() {
        let temp = tempfile::tempdir().unwrap();
        let store = RemoteComputersStore(temp.path().join("remote-computers.json"));
        assert!(store.load().unwrap().computers.is_empty());
        fs::write(
            &store.0,
            r#"{"localComputer":"desktop","ids":{"desktop":"456789123","macbook":"0123456789"}}"#,
        )
        .unwrap();
        let migrated = store.load().unwrap();
        assert_eq!(migrated.computers.len(), 1);
        assert_eq!(migrated.computers[0].name, "MacBook M1");
        store.save(&migrated).unwrap();
        let saved = store.load().unwrap();
        assert_eq!(saved.destination("123456789", None).unwrap(), "123456789");
        assert!(saved.destination("123456789", Some("123456789")).is_err());
        assert!(saved.destination("456789123", None).is_err());
    }

    #[test]
    fn rejects_invalid_and_duplicate_ids() {
        for invalid in [
            "",
            "--password",
            "192.168.0.10",
            "１２３",
            "0",
            "12345678901234567",
        ] {
            assert!(!rustdesk_id(invalid), "accepted {invalid}");
        }
        let settings = RemoteSettings {
            computers: ["PC", "Notebook"]
                .into_iter()
                .map(|name| RemoteComputer {
                    name: name.into(),
                    id: "123456789".into(),
                })
                .collect(),
        };
        assert!(settings.validate().is_err());
    }
}
