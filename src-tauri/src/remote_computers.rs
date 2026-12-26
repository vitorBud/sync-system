use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};
use tauri::{Manager, State, WebviewWindow};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum DeviceKind {
    WindowsDesktop,
    WindowsNotebook,
    Mac,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RemoteComputer {
    #[serde(default)]
    device_id: String,
    name: String,
    /// ID do RustDesk, usado até a 0.7.1. Nada mais o lê: ele só continua no arquivo, para uma
    /// atualização não apagar o que a pessoa cadastrou.
    #[serde(
        default,
        alias = "id",
        rename = "rustdeskId",
        skip_serializing_if = "Option::is_none"
    )]
    retired_id: Option<String>,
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
    kind: Option<DeviceKind>,
    connect_fingerprint: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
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
                retired_id: Some(id.trim_start_matches('0').to_owned()),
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
    /// O que a tela recebe, sem o ID fora de uso.
    fn visible(mut self) -> Self {
        for computer in &mut self.computers {
            computer.retired_id = None;
        }
        self
    }

    /// ID do cadastro, nome escolhido pela pessoa e chave do Connect.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &str, Option<&str>)> {
        self.computers.iter().map(|computer| {
            (
                computer.device_id.as_str(),
                computer.name.as_str(),
                computer.connect_fingerprint.as_deref(),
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

    fn upsert(&mut self, draft: RemoteDraft) -> Result<(), String> {
        let name = draft.name.trim();
        if name.is_empty()
            || name.chars().count() > 60
            || !name.chars().any(char::is_alphabetic)
            || name.chars().any(char::is_control)
        {
            return Err("Escolha um nome de exibição com letras e até 60 caracteres.".into());
        }
        // Um cadastro do antigo acesso remoto pode não ter pareamento, e ainda assim ser renomeado.
        let unpaired = |computer: &RemoteComputer| {
            draft.device_id.as_ref() == Some(&computer.device_id)
                && computer.connect_fingerprint.is_none()
        };
        if draft.connect_fingerprint.is_none() && !self.computers.iter().any(unpaired) {
            return Err("Escolha um dispositivo pareado no SYNC Connect.".into());
        }
        let duplicate = self.computers.iter().any(|computer| {
            Some(&computer.device_id) != draft.device_id.as_ref()
                && draft.connect_fingerprint.is_some()
                && computer.connect_fingerprint == draft.connect_fingerprint
        });
        if duplicate {
            return Err("Este pareamento já pertence a outro cadastro.".into());
        }
        if let Some(device_id) = draft.device_id {
            let computer = self
                .computers
                .iter_mut()
                .find(|item| item.device_id == device_id)
                .ok_or("O computador selecionado não está cadastrado.")?;
            computer.name = name.to_owned();
            computer.kind = draft.kind;
            computer.connect_fingerprint = draft.connect_fingerprint;
        } else {
            if self.computers.len() >= 50 {
                return Err("Você pode cadastrar até 50 computadores.".into());
            }
            self.computers.push(RemoteComputer {
                device_id: uuid::Uuid::new_v4().to_string(),
                name: name.to_owned(),
                retired_id: None,
                kind: draft.kind,
                system_name: None,
                connect_fingerprint: draft.connect_fingerprint,
            });
        }
        Ok(())
    }
}

impl RemoteSettings {
    /// Liga um cadastro à chave nova do mesmo computador e devolve a anterior. Nome, UUID
    /// e tipo ficam como estão.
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
}

impl RemoteComputersStore {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            storage: Mutex::new(()),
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteComputersState {
    settings: RemoteSettings,
}

#[tauri::command]
pub fn remote_computers(
    window: WebviewWindow,
    store: State<'_, RemoteComputersStore>,
) -> Result<RemoteComputersState, String> {
    main_window(&window)?;
    let _guard = store.lock()?;
    Ok(RemoteComputersState {
        settings: store.load()?.visible(),
    })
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
    settings.upsert(draft)?;
    store.save(&settings)?;
    Ok(settings.visible())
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
    Ok(settings.visible())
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
    Ok(settings.visible())
}

fn main_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Comando indisponível nesta janela.".into())
    }
}

pub(crate) fn registered(app: &tauri::AppHandle) -> Result<RemoteSettings, String> {
    app.state::<RemoteComputersStore>().load()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(device_id: Option<&str>, name: &str, key: Option<&str>) -> RemoteDraft {
        RemoteDraft {
            device_id: device_id.map(str::to_owned),
            name: name.into(),
            kind: None,
            connect_fingerprint: key.map(str::to_owned),
        }
    }

    #[test]
    fn the_first_format_becomes_records_with_a_stable_identity() {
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
        assert_eq!(&store.load().unwrap().computers[0].device_id, key);
    }

    #[test]
    fn records_from_the_old_remote_access_survive_and_the_screen_never_sees_their_id() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("remote-computers.json");
        fs::write(&path, r#"{"computers":[{"name":"PC Gamer","id":"123456789"},{"name":"Notebook Avell","rustdeskId":"987654321"}]}"#).unwrap();
        let store = RemoteComputersStore::new(path.clone());
        let mut settings = store.load().unwrap();
        let ids: Vec<_> = settings
            .computers
            .iter()
            .map(|computer| computer.device_id.clone())
            .collect();
        // Sem pareamento, o cadastro ainda aceita outro nome e o vínculo quando ele existir.
        settings
            .upsert(draft(Some(&ids[0]), "PC da sala", None))
            .unwrap();
        let key = "a".repeat(64);
        settings
            .upsert(draft(Some(&ids[1]), "Notebook Avell", Some(&key)))
            .unwrap();
        store.save(&settings).unwrap();

        let reopened = RemoteComputersStore::new(path.clone()).load().unwrap();
        assert_eq!(reopened.computers[0].name, "PC da sala");
        assert_eq!(reopened.computers[1].connect_fingerprint, Some(key));
        for (computer, id) in reopened.computers.iter().zip(&ids) {
            assert_eq!(&computer.device_id, id);
        }
        let stored = fs::read_to_string(&path).unwrap();
        let shown = serde_json::to_string(&reopened.visible()).unwrap();
        for id in ["123456789", "987654321"] {
            assert!(stored.contains(id));
            assert!(!shown.contains(id));
        }
        assert!(!shown.contains("rustdesk"));
    }

    #[test]
    fn a_new_record_needs_its_own_pairing() {
        let mut settings = RemoteSettings::default();
        let key = "a".repeat(64);
        assert!(settings.upsert(draft(None, "PC", None)).is_err());
        settings.upsert(draft(None, "PC", Some(&key))).unwrap();
        assert!(settings
            .upsert(draft(None, "Notebook", Some(&key)))
            .is_err());
        let id = settings.computers[0].device_id.clone();
        assert!(settings.upsert(draft(Some(&id), "PC", None)).is_err());
        assert_eq!(settings.computers.len(), 1);
    }

    #[test]
    fn relinking_keeps_the_record_and_never_takes_a_key_from_another_computer() {
        let mut settings = RemoteSettings::default();
        let (old, new, other) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        for (name, key) in [("PC Gamer", &old), ("Avell", &other)] {
            settings.upsert(draft(None, name, Some(key))).unwrap();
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
