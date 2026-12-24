use crate::core::actions::{commands::from_window, Action, Failure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard, TryLockError},
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum DeviceKind {
    WindowsDesktop,
    WindowsNotebook,
    Mac,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RemoteComputer {
    #[serde(default)]
    device_id: String,
    name: String,
    #[serde(default, alias = "id")]
    rustdesk_id: Option<String>,
    #[serde(default)]
    kind: Option<DeviceKind>,
    #[serde(default)]
    system_name: Option<String>,
    #[serde(default)]
    connect_fingerprint: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteDraft {
    device_id: Option<String>,
    name: String,
    rustdesk_id: Option<String>,
    kind: Option<DeviceKind>,
    connect_fingerprint: Option<String>,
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
            ("desktop", "PC gamer", DeviceKind::WindowsDesktop),
            ("notebook", "Notebook gamer", DeviceKind::WindowsNotebook),
            ("macbook", "MacBook M1", DeviceKind::Mac),
        ]
        .into_iter()
        .filter(|(key, _, _)| *key != local)
        .filter_map(|(key, name, kind)| {
            let id = self.ids.get(key)?;
            Some(RemoteComputer {
                device_id: String::new(),
                name: name.into(),
                rustdesk_id: Some(id.trim_start_matches('0').to_owned()),
                kind: Some(kind),
                system_name: None,
                connect_fingerprint: None,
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

fn legacy_kind(name: &str) -> Option<DeviceKind> {
    let name = name.to_lowercase();
    if ["macbook", "macos", "imac"]
        .iter()
        .any(|kind| name.contains(kind))
        || name == "mac"
    {
        Some(DeviceKind::Mac)
    } else if name.starts_with("note ")
        || ["notebook", "avell", "laptop"]
            .iter()
            .any(|kind| name.contains(kind))
    {
        Some(DeviceKind::WindowsNotebook)
    } else if name.starts_with("pc ") || name == "pc" || name.contains("desktop") {
        Some(DeviceKind::WindowsDesktop)
    } else {
        None
    }
}

impl RemoteSettings {
    /// ID do cadastro, nome escolhido pela pessoa, chave do Connect e se há acesso remoto.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &str, Option<&str>, bool)> {
        self.computers.iter().map(|computer| {
            (
                computer.device_id.as_str(),
                computer.name.as_str(),
                computer.connect_fingerprint.as_deref(),
                computer.rustdesk_id.is_some(),
            )
        })
    }

    fn initialize_identities(&mut self) -> bool {
        let mut changed = false;
        let mut assigned = HashSet::new();
        for computer in &mut self.computers {
            if uuid::Uuid::parse_str(&computer.device_id).is_err()
                || !assigned.insert(computer.device_id.clone())
            {
                computer.kind = computer.kind.or_else(|| legacy_kind(&computer.name));
                computer.device_id = uuid::Uuid::new_v4().to_string();
                assigned.insert(computer.device_id.clone());
                changed = true;
            }
        }
        changed
    }

    fn destination(&self, device_id: &str, local_id: Option<&str>) -> Result<&str, String> {
        let computer = self
            .computers
            .iter()
            .find(|computer| computer.device_id == device_id)
            .ok_or("O computador selecionado não está cadastrado.")?;
        let id = computer
            .rustdesk_id
            .as_deref()
            .filter(|id| rustdesk_id(id))
            .ok_or("Informe o ID numérico exibido no RustDesk do destino.")?;
        if Some(id) == local_id {
            return Err("Escolha outro computador para acessar.".into());
        }
        if self
            .computers
            .iter()
            .any(|other| other.device_id != device_id && other.rustdesk_id.as_deref() == Some(id))
        {
            return Err(
                "Este ID aparece em mais de um cadastro. Confira os IDs no RustDesk dos destinos."
                    .into(),
            );
        }
        Ok(id)
    }

    fn upsert(&mut self, draft: RemoteDraft, local_id: Option<&str>) -> Result<(), String> {
        let name = draft.name.trim();
        if name.is_empty()
            || name.chars().count() > 60
            || !name.chars().any(char::is_alphabetic)
            || name.chars().any(char::is_control)
        {
            return Err("Escolha um nome de exibição com letras e até 60 caracteres.".into());
        }
        if draft
            .rustdesk_id
            .as_deref()
            .is_some_and(|id| !rustdesk_id(id))
        {
            return Err("Informe o ID numérico exibido no RustDesk.".into());
        }
        if draft.rustdesk_id.is_some() && draft.rustdesk_id.as_deref() == local_id {
            return Err("Escolha outro computador para acessar.".into());
        }
        if draft.rustdesk_id.is_none() && draft.connect_fingerprint.is_none() {
            return Err("Configure o RustDesk ou vincule um dispositivo pareado.".into());
        }
        let duplicate = self.computers.iter().any(|computer| {
            Some(&computer.device_id) != draft.device_id.as_ref()
                && (draft.rustdesk_id.is_some() && computer.rustdesk_id == draft.rustdesk_id
                    || draft.connect_fingerprint.is_some()
                        && computer.connect_fingerprint == draft.connect_fingerprint)
        });
        if duplicate {
            return Err("Este acesso já pertence a outro cadastro.".into());
        }
        if let Some(device_id) = draft.device_id {
            let computer = self
                .computers
                .iter_mut()
                .find(|item| item.device_id == device_id)
                .ok_or("O computador selecionado não está cadastrado.")?;
            computer.name = name.to_owned();
            computer.rustdesk_id = draft.rustdesk_id;
            computer.kind = draft.kind;
            computer.connect_fingerprint = draft.connect_fingerprint;
        } else {
            if self.computers.len() >= 50 {
                return Err("Você pode cadastrar até 50 computadores.".into());
            }
            self.computers.push(RemoteComputer {
                device_id: uuid::Uuid::new_v4().to_string(),
                name: name.to_owned(),
                rustdesk_id: draft.rustdesk_id,
                kind: draft.kind,
                system_name: None,
                connect_fingerprint: draft.connect_fingerprint,
            });
        }
        Ok(())
    }
}

impl RemoteSettings {
    /// Liga um cadastro à chave nova do mesmo computador e devolve a anterior. Nome, UUID,
    /// RustDesk e tipo ficam como estão.
    fn relink(&mut self, device_id: &str, fingerprint: &str) -> Result<Option<String>, String> {
        if self.computers.iter().any(|computer| {
            computer.device_id != device_id
                && computer.connect_fingerprint.as_deref() == Some(fingerprint)
        }) {
            return Err("Este pareamento já pertence a outro cadastro.".into());
        }
        let computer = self
            .computers
            .iter_mut()
            .find(|computer| computer.device_id == device_id)
            .ok_or("O computador selecionado não está cadastrado.")?;
        Ok(computer
            .connect_fingerprint
            .replace(fingerprint.to_owned())
            .filter(|previous| previous != fingerprint))
    }
}

pub struct RemoteComputersStore {
    path: PathBuf,
    storage: Mutex<()>,
    local_id: Mutex<Option<String>>,
    launch: Mutex<Option<Instant>>,
}

impl RemoteComputersStore {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            storage: Mutex::new(()),
            local_id: Mutex::new(None),
            launch: Mutex::new(None),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, ()>, String> {
        self.storage
            .lock()
            .map_err(|_| "Não foi possível consultar os cadastros.".into())
    }

    fn load(&self) -> Result<RemoteSettings, String> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(RemoteSettings::default())
            }
            Err(_) => return Err("Não foi possível ler a lista de computadores.".into()),
        };
        let mut settings = match serde_json::from_slice(&bytes)
            .map_err(|_| "A configuração dos computadores está inválida.")?
        {
            StoredSettings::Current(settings) => settings,
            StoredSettings::Legacy(settings) => settings.migrate(),
        };
        if settings.initialize_identities() {
            self.save(&settings)?;
        }
        Ok(settings)
    }

    fn save(&self, settings: &RemoteSettings) -> Result<(), String> {
        let parent = self
            .path
            .parent()
            .ok_or("Pasta de configuração inválida.")?;
        let write_config = || -> io::Result<()> {
            fs::create_dir_all(parent)?;
            let mut file = tempfile::NamedTempFile::new_in(parent)?;
            file.write_all(&serde_json::to_vec_pretty(settings)?)?;
            file.as_file().sync_all()?;
            file.persist(&self.path)?;
            Ok(())
        };
        write_config().map_err(|_| "Não foi possível salvar a lista de computadores.".into())
    }
}

pub fn setup(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(RemoteComputersStore::new(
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
    let mut output = tempfile::tempfile().ok()?;
    let mut child = Command::new(client)
        .arg("--get-id")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    output.seek(SeekFrom::Start(0)).ok()?;
    let mut stdout = String::new();
    output.take(64).read_to_string(&mut stdout).ok()?;
    let id = stdout.trim();
    rustdesk_id(id).then(|| id.to_owned())
}

fn launch_rustdesk(client: &Path, destination: Option<&str>) -> Result<(), String> {
    let mut command = Command::new(client);
    if let Some(id) = destination {
        command.args(["--connect", id]);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|_| "Não foi possível abrir o RustDesk.")?;
    std::thread::sleep(Duration::from_millis(150));
    match child.try_wait() {
        Ok(Some(status)) if status.success() => {}
        Ok(None) => { std::thread::spawn(move || { let _ = child.wait(); }); }
        _ => return Err("O RustDesk encerrou antes de encaminhar a solicitação. Abra o cliente e tente novamente.".into()),
    }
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
pub fn remote_computers(
    window: WebviewWindow,
    store: State<'_, RemoteComputersStore>,
) -> Result<RemoteComputersState, String> {
    main_window(&window)?;
    let client_installed = rustdesk_path().is_some();
    let _guard = store.lock()?;
    let settings = store.load()?;
    let local_id = if client_installed {
        store.local_id.lock().ok().and_then(|cached| cached.clone())
    } else {
        None
    };
    Ok(RemoteComputersState {
        settings,
        client_installed,
        local_id,
    })
}

#[tauri::command]
pub async fn probe_local_rustdesk(window: WebviewWindow) -> Result<Option<String>, String> {
    main_window(&window)?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let local_id = rustdesk_path().as_deref().and_then(local_rustdesk_id);
        if let Ok(mut cached) = app.state::<RemoteComputersStore>().local_id.lock() {
            cached.clone_from(&local_id);
        }
        local_id
    })
    .await
    .map_err(|_| "Não foi possível consultar o ID local do RustDesk.".into())
}

#[tauri::command]
pub fn save_remote_computer(
    window: WebviewWindow,
    store: State<'_, RemoteComputersStore>,
    connect: State<'_, crate::connect::Managed>,
    draft: RemoteDraft,
) -> Result<RemoteSettings, String> {
    main_window(&window)?;
    let _guard = store.lock()?;
    let mut settings = store.load()?;
    if let Some(fingerprint) = &draft.connect_fingerprint {
        let current = settings
            .computers
            .iter()
            .find(|record| draft.device_id.as_ref() == Some(&record.device_id));
        if current.and_then(|record| record.connect_fingerprint.as_ref()) != Some(fingerprint)
            && !connect.is_paired(fingerprint)
        {
            return Err("Escolha um dispositivo pareado no SYNC Connect.".into());
        }
    }
    let local_id = store
        .local_id
        .lock()
        .map_err(|_| "Não foi possível validar o cadastro.")?;
    settings.upsert(draft, local_id.as_deref())?;
    store.save(&settings)?;
    Ok(settings)
}

/// Vincula um pareamento novo a um cadastro que já existe, depois da confirmação na tela. As
/// permissões da chave antiga não passam para a nova.
#[tauri::command]
pub fn relink_remote_computer(
    window: WebviewWindow,
    store: State<'_, RemoteComputersStore>,
    connect: State<'_, crate::connect::Managed>,
    device_id: String,
    fingerprint: String,
) -> Result<RemoteSettings, String> {
    main_window(&window)?;
    if !connect.is_paired(&fingerprint) {
        return Err("Escolha um dispositivo pareado no SYNC Connect.".into());
    }
    let _guard = store.lock()?;
    let mut settings = store.load()?;
    let previous = settings.relink(&device_id, &fingerprint)?;
    if previous
        .as_deref()
        .is_some_and(|key| !connect.may_replace(key))
    {
        return Err(
            "O computador deste cadastro está respondendo agora. Escolha outro cadastro.".into(),
        );
    }
    store.save(&settings)?;
    if previous.is_some_and(|key| !connect.retire(&key)) {
        return Err("O cadastro foi vinculado, mas o pareamento antigo não pôde ser removido. Remova-o em Dispositivos.".into());
    }
    Ok(settings)
}

#[tauri::command]
pub fn remove_remote_computer(
    window: WebviewWindow,
    store: State<'_, RemoteComputersStore>,
    device_id: String,
) -> Result<RemoteSettings, String> {
    main_window(&window)?;
    let _guard = store.lock()?;
    let mut settings = store.load()?;
    settings
        .computers
        .retain(|computer| computer.device_id != device_id);
    store.save(&settings)?;
    Ok(settings)
}

fn main_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Comando indisponível nesta janela.".into())
    }
}

#[tauri::command]
pub async fn connect_remote_computer(
    window: WebviewWindow,
    device_id: String,
) -> Result<(), Failure> {
    from_window(
        &window,
        Action::OpenRemoteAccess { device: device_id },
        false,
    )
    .await
    .map(|_| ())
}

pub(crate) fn registered(app: &tauri::AppHandle) -> Result<RemoteSettings, String> {
    app.state::<RemoteComputersStore>().load()
}

/// Entrega o pedido ao RustDesk. O destino vem sempre do cadastro, nunca de quem chama.
pub(crate) fn open_access(app: &tauri::AppHandle, device_id: &str) -> Result<(), String> {
    let store = app.state::<RemoteComputersStore>();
    let mut launch = match store.launch.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::WouldBlock) => {
            return Err("Aguarde a solicitação de acesso que está em andamento.".into())
        }
        Err(TryLockError::Poisoned(_)) => {
            return Err("Não foi possível abrir o acesso remoto.".into())
        }
    };
    if launch.is_some_and(|when| when.elapsed() < Duration::from_secs(2)) {
        return Err(
            "A solicitação acabou de ser encaminhada. Confira a janela do RustDesk.".into(),
        );
    }
    let _guard = store.lock()?;
    let settings = store.load()?;
    let local_id = store
        .local_id
        .lock()
        .map_err(|_| "Não foi possível verificar o RustDesk.")?;
    let target = settings.destination(device_id, local_id.as_deref())?;
    let client = rustdesk_path().ok_or("Instale o RustDesk neste computador para conectar.")?;
    launch_rustdesk(&client, Some(target))?;
    *launch = Some(Instant::now());
    Ok(())
}

#[tauri::command]
pub async fn open_remote_client(window: WebviewWindow) -> Result<(), String> {
    main_window(&window)?;
    tauri::async_runtime::spawn_blocking(|| {
        let client = rustdesk_path().ok_or("Instale o RustDesk neste computador.")?;
        launch_rustdesk(&client, None)
    })
    .await
    .map_err(|_| "Não foi possível abrir o RustDesk.")?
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
        let store = RemoteComputersStore::new(temp.path().join("remote-computers.json"));
        assert!(store.load().unwrap().computers.is_empty());
        fs::write(
            &store.path,
            r#"{"localComputer":"desktop","ids":{"desktop":"456789123","macbook":"0123456789"}}"#,
        )
        .unwrap();
        let migrated = store.load().unwrap();
        assert_eq!(migrated.computers.len(), 1);
        assert_eq!(migrated.computers[0].name, "MacBook M1");
        let key = &migrated.computers[0].device_id;
        assert!(uuid::Uuid::parse_str(key).is_ok());
        let saved = store.load().unwrap();
        assert_eq!(&saved.computers[0].device_id, key);
        assert_eq!(saved.destination(key, None).unwrap(), "123456789");
        assert!(saved.destination(key, Some("123456789")).is_err());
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
        let mut settings = RemoteSettings::default();
        let draft = |name: &str| RemoteDraft {
            device_id: None,
            name: name.into(),
            rustdesk_id: Some("123456789".into()),
            kind: None,
            connect_fingerprint: None,
        };
        settings.upsert(draft("PC"), None).unwrap();
        assert!(settings.upsert(draft("Notebook"), None).is_err());
    }

    #[test]
    fn loading_and_failed_launch_resolution_leave_names_stable_across_restart() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("remote-computers.json");
        fs::write(&path, r#"{"computers":[{"name":"PC Gamer","id":"123456789"},{"name":"Notebook Avell","id":"000"}]}"#).unwrap();
        let store = RemoteComputersStore::new(path.clone());
        let mut migrated = store.load().unwrap();
        let pc = migrated.computers[0].device_id.clone();
        let avell = migrated.computers[1].device_id.clone();
        assert_eq!(migrated.destination(&pc, None).unwrap(), "123456789");
        assert!(migrated.destination(&avell, None).is_err());
        migrated
            .upsert(
                RemoteDraft {
                    device_id: Some(pc.clone()),
                    name: "PC Gamer".into(),
                    rustdesk_id: Some("987654321".into()),
                    kind: Some(DeviceKind::WindowsDesktop),
                    connect_fingerprint: None,
                },
                None,
            )
            .unwrap();
        store.save(&migrated).unwrap();
        let reopened = RemoteComputersStore::new(path).load().unwrap();
        assert_eq!(reopened.computers[0].name, "PC Gamer");
        assert_eq!(reopened.computers[1].name, "Notebook Avell");
        assert_eq!(reopened.computers[1].device_id, avell);
        assert_eq!(reopened.destination(&pc, None).unwrap(), "987654321");
    }

    #[test]
    fn relinking_keeps_the_record_and_never_takes_a_key_from_another_computer() {
        let mut settings = RemoteSettings::default();
        let (old, new, other) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        for (name, key) in [("PC Gamer", &old), ("Avell", &other)] {
            settings
                .upsert(
                    RemoteDraft {
                        device_id: None,
                        name: name.into(),
                        rustdesk_id: None,
                        kind: None,
                        connect_fingerprint: Some(key.clone()),
                    },
                    None,
                )
                .unwrap();
        }
        let id = settings.computers[0].device_id.clone();
        assert!(settings.relink(&id, &other).is_err());
        assert!(settings.relink("desconhecido", &new).is_err());
        assert_eq!(settings.relink(&id, &new).unwrap(), Some(old));
        assert_eq!(settings.relink(&id, &new).unwrap(), None);
        let computer = &settings.computers[0];
        assert_eq!(
            (&computer.device_id, &computer.name),
            (&id, &"PC Gamer".to_owned())
        );
        assert_eq!(settings.computers.len(), 2);
    }
}
