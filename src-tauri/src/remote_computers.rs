use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::PathBuf,
    process::Command,
};
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Computer {
    Desktop,
    Notebook,
    Macbook,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteSettings {
    local_computer: Option<Computer>,
    ids: HashMap<Computer, String>,
}

impl RemoteSettings {
    fn validate(&self) -> Result<(), String> {
        let mut unique_ids = HashSet::new();
        for id in self.ids.values() {
            if id.is_empty() || id.len() > 16 || !id.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("Use apenas os números do ID exibido no RustDesk.".into());
            }
            if !unique_ids.insert(id.trim_start_matches('0')) {
                return Err("Cada computador precisa de um ID diferente.".into());
            }
        }
        Ok(())
    }

    fn destination(&self, computer: Computer) -> Result<&str, String> {
        let local = self
            .local_computer
            .ok_or("Identifique este computador na configuração.")?;
        if computer == local {
            return Err("Selecione outro computador para acessar.".into());
        }
        self.ids
            .get(&computer)
            .map(String::as_str)
            .ok_or_else(|| "Cadastre o ID do RustDesk deste computador.".into())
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
        let settings: RemoteSettings = serde_json::from_slice(&bytes)
            .map_err(|_| "A configuração dos computadores está inválida.")?;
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteComputersState {
    settings: RemoteSettings,
    client_installed: bool,
}

#[tauri::command]
pub fn remote_computers(
    store: State<'_, RemoteComputersStore>,
) -> Result<RemoteComputersState, String> {
    Ok(RemoteComputersState {
        settings: store.load()?,
        client_installed: rustdesk_path().is_some(),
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
pub fn connect_remote_computer(
    store: State<'_, RemoteComputersStore>,
    computer: Computer,
) -> Result<(), String> {
    let settings = store.load()?;
    let id = settings.destination(computer)?;
    let client = rustdesk_path().ok_or("Instale o RustDesk neste computador para conectar.")?;
    let mut child = Command::new(client)
        .args(["--connect", id])
        .spawn()
        .map_err(|_| "Não foi possível abrir o RustDesk.")?;
    // A sessão roda em outra janela. Aguarde o processo fora do comando do Sync.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command]
pub fn open_rustdesk_guide(app: tauri::AppHandle) -> Result<(), String> {
    app.opener()
        .open_url("https://rustdesk.com/docs/en/client/", None::<&str>)
        .map_err(|_| "Não foi possível abrir o guia do RustDesk.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_uses_only_saved_peer_ids() {
        let temp = tempfile::tempdir().unwrap();
        let store = RemoteComputersStore(temp.path().join("remote-computers.json"));

        assert!(store
            .load()
            .unwrap()
            .destination(Computer::Desktop)
            .is_err());
        let mut settings = RemoteSettings {
            local_computer: Some(Computer::Desktop),
            ids: HashMap::from([
                (Computer::Desktop, "123456789".into()),
                (Computer::Macbook, "234567890".into()),
            ]),
        };
        store.save(&settings).unwrap();
        let saved = store.load().unwrap();
        assert!(saved.destination(Computer::Desktop).is_err());
        assert!(saved.destination(Computer::Notebook).is_err());
        assert_eq!(saved.destination(Computer::Macbook).unwrap(), "234567890");

        settings.ids.remove(&Computer::Macbook);
        store.save(&settings).unwrap();
        assert!(store
            .load()
            .unwrap()
            .destination(Computer::Macbook)
            .is_err());
    }

    #[test]
    fn rejects_invalid_and_duplicate_ids() {
        let mut settings = RemoteSettings::default();
        for invalid in [
            "",
            "--password",
            "192.168.0.10",
            "１２３",
            "01234567890123456",
        ] {
            settings.ids.insert(Computer::Desktop, invalid.into());
            assert!(settings.validate().is_err(), "accepted {invalid}");
        }
        settings.ids.insert(Computer::Desktop, "0123456789".into());
        settings.ids.insert(Computer::Macbook, "123456789".into());
        assert!(settings.validate().is_err());
    }
}
