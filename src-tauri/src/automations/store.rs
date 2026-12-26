//! Regras guardadas em `automation-rules.json`. O que esta versão não entende por inteiro continua
//! no arquivo, desativado. Um arquivo ilegível ou mais novo nunca é substituído.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::{
    legacy,
    rules::{Draft, Rule},
};
use crate::core::settings::replace_file;

const VERSION: u8 = 2;
const MAX_RULES: usize = 100;
const MAX_NETWORKS: usize = 20;
const MAX_APPLICATIONS: usize = 50;

pub(super) fn invalid() -> String {
    "O arquivo de automações está danificado. Ele foi preservado e nada foi executado.".into()
}

/// Rede que a pessoa salvou. A chave identifica o roteador e nunca sai do backend.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Network {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) key: String,
}

/// Aplicativo escolhido no seletor do sistema. As regras só conhecem o ID.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Application {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) path: PathBuf,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreservedView {
    id: String,
    pub(super) name: String,
}

/// Regra de outra versão, como estava no arquivo.
#[derive(Clone)]
pub(super) struct Preserved(Value);

impl Preserved {
    pub(super) fn new(raw: Value) -> Self {
        Self(raw)
    }

    /// Identificada pelo conteúdo, já que pode não ter ID nem posição fixa.
    pub(super) fn view(&self) -> PreservedView {
        let name = self.0.get("name").and_then(Value::as_str).map(str::trim);
        PreservedView {
            id: super::hex(self.0.to_string().as_bytes()),
            name: name
                .filter(|name| !name.is_empty())
                .unwrap_or("Regra sem nome")
                .to_owned(),
        }
    }
}

pub(super) struct File {
    pub(super) enabled: bool,
    pub(super) poll_secs: u64,
    pub(super) retention_days: u16,
    pub(super) rules: Vec<Rule>,
    pub(super) networks: Vec<Network>,
    pub(super) applications: Vec<Application>,
    pub(super) preserved: Vec<Preserved>,
    /// Campos do arquivo que esta versão não conhece.
    pub(super) extra: Map<String, Value>,
}

impl Default for File {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_secs: 15,
            retention_days: 30,
            rules: Vec::new(),
            networks: Vec::new(),
            applications: Vec::new(),
            preserved: Vec::new(),
            extra: Map::new(),
        }
    }
}

/// O arquivo sem as regras, que são lidas uma a uma.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    version: u8,
    enabled: bool,
    poll_secs: u64,
    retention_days: u16,
    #[serde(default)]
    networks: Vec<Network>,
    #[serde(default)]
    applications: Vec<Application>,
}

fn parse(text: &str) -> Result<File, String> {
    let mut saved: Map<String, Value> = serde_json::from_str(text).map_err(|_| invalid())?;
    if saved
        .get("version")
        .and_then(Value::as_u64)
        .is_some_and(|version| version > u64::from(VERSION))
    {
        return Err("As automações foram gravadas por uma versão mais nova do SYNC. Atualize o SYNC para usá-las.".into());
    }
    let rules = match saved.remove("rules") {
        Some(Value::Array(rules)) => rules,
        _ => return Err(invalid()),
    };
    let header: Header = serde_json::from_value(saved.clone().into()).map_err(|_| invalid())?;
    if header.version != VERSION {
        return Err(invalid());
    }
    let known = serde_json::to_value(&header).map_err(|_| invalid())?;
    saved.retain(|key, _| known.get(key).is_none());
    let mut file = File {
        enabled: header.enabled,
        poll_secs: header.poll_secs.clamp(5, 300),
        retention_days: header.retention_days.clamp(1, 365),
        networks: header.networks,
        applications: header.applications,
        extra: saved,
        ..File::default()
    };
    for raw in rules {
        // Um campo ignorado mudaria o efeito da regra, então ela só vale entendida por inteiro.
        let understood = serde_json::from_value::<Rule>(raw.clone())
            .ok()
            .filter(|rule| {
                serde_json::to_value(rule).is_ok_and(|again| again == raw)
                    && rule.validate().is_ok()
                    && !file.rules.iter().any(|item| item.id == rule.id)
            });
        match understood {
            Some(rule) => file.rules.push(rule),
            None => file.preserved.push(Preserved(raw)),
        }
    }
    Ok(file)
}

impl File {
    fn write(self, path: &Path) -> Result<(), String> {
        let failed = |_| "Não foi possível preparar as automações.".to_owned();
        let header = Header {
            version: VERSION,
            enabled: self.enabled,
            poll_secs: self.poll_secs,
            retention_days: self.retention_days,
            networks: self.networks,
            applications: self.applications,
        };
        let mut value = serde_json::to_value(header).map_err(failed)?;
        let mut rules = Vec::new();
        for rule in &self.rules {
            rules.push(serde_json::to_value(rule).map_err(failed)?);
        }
        rules.extend(self.preserved.into_iter().map(|item| item.0));
        value["rules"] = rules.into();
        if let Value::Object(file) = &mut value {
            for (key, extra) in self.extra {
                file.entry(key).or_insert(extra);
            }
        }
        replace_file(path, &serde_json::to_vec_pretty(&value).map_err(failed)?)
    }

    pub(super) fn rule(&self, id: &str) -> Result<&Rule, String> {
        self.rules
            .iter()
            .find(|rule| rule.id == id)
            .ok_or_else(|| "Esta automação não existe mais.".into())
    }

    fn rule_mut(&mut self, id: &str) -> Result<&mut Rule, String> {
        self.rules
            .iter_mut()
            .find(|rule| rule.id == id)
            .ok_or_else(|| "Esta automação não existe mais.".into())
    }
}

pub(crate) struct Store {
    path: PathBuf,
    old: PathBuf,
    writing: Mutex<()>,
}

impl Store {
    pub(super) fn new(directory: &Path) -> Self {
        Self {
            path: directory.join("automation-rules.json"),
            old: directory.join("automations.json"),
            writing: Mutex::default(),
        }
    }

    /// Sem o arquivo novo, valem as regras antigas convertidas. Elas são gravadas no formato novo
    /// só na primeira alteração.
    pub(super) fn read(&self) -> Result<File, String> {
        let unreadable = || "Não foi possível ler as automações deste computador.".to_owned();
        match fs::read_to_string(&self.path) {
            Ok(text) => return parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(unreadable()),
        }
        match fs::read_to_string(&self.old) {
            Ok(text) => legacy::read(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(File::default()),
            Err(_) => Err(unreadable()),
        }
    }

    fn change<T>(&self, edit: impl FnOnce(&mut File) -> Result<T, String>) -> Result<T, String> {
        let _writing = self
            .writing
            .lock()
            .map_err(|_| "As automações estão indisponíveis.")?;
        let mut file = self.read()?;
        let result = edit(&mut file)?;
        file.write(&self.path)?;
        Ok(result)
    }

    /// Guarda uma regra nova ou editada. Ela só continua ligada e autorizada se fizer exatamente o
    /// mesmo que antes. Uma regra nova começa desligada.
    pub(super) fn save(&self, draft: Draft) -> Result<Rule, String> {
        self.change(|file| {
            let id = draft
                .id
                .clone()
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let editing = draft.id.is_some();
            let mut rule = draft.into_rule(id)?;
            if !editing {
                if file.rules.len() >= MAX_RULES {
                    return Err(format!(
                        "O SYNC guarda até {MAX_RULES} automações. Exclua uma antes."
                    ));
                }
                file.rules.push(rule.clone());
                return Ok(rule);
            }
            let saved = file.rule_mut(&rule.id)?;
            rule.authorized = saved.authorized.clone();
            let complete = rule.missing().is_empty();
            rule.enabled = saved.enabled && complete;
            if !complete {
                rule.authorized = None;
            }
            *saved = rule.clone();
            Ok(rule)
        })
    }

    /// Liga ou desliga. Uma regra com ações sensíveis só liga depois de autorizada.
    pub(super) fn enable(&self, id: &str, enabled: bool) -> Result<(), String> {
        self.change(|file| {
            let rule = file.rule_mut(id)?;
            if enabled && !rule.missing().is_empty() {
                return Err("Autorize as ações sensíveis desta automação antes de ativar.".into());
            }
            rule.enabled = enabled;
            Ok(())
        })
    }

    /// `digest` é o conteúdo que a tela mostrou à pessoa. Se a regra mudou, nada é autorizado.
    pub(super) fn authorize(&self, id: &str, digest: &str) -> Result<(), String> {
        self.change(|file| {
            let rule = file.rule_mut(id)?;
            if rule.digest() != digest {
                return Err("A automação mudou enquanto você revisava. Revise de novo.".into());
            }
            rule.authorize();
            rule.enabled = true;
            Ok(())
        })
    }

    pub(super) fn remove(&self, id: &str) -> Result<(), String> {
        self.change(|file| {
            file.rule(id)?;
            file.rules.retain(|rule| rule.id != id);
            Ok(())
        })
    }

    pub(super) fn discard(&self, id: &str) -> Result<(), String> {
        self.change(|file| {
            let before = file.preserved.len();
            file.preserved.retain(|item| item.view().id != id);
            if file.preserved.len() == before {
                return Err("Esta regra não existe mais.".into());
            }
            Ok(())
        })
    }

    pub(super) fn preferences(
        &self,
        enabled: bool,
        poll_secs: u64,
        retention_days: u16,
    ) -> Result<(), String> {
        if !(5..=300).contains(&poll_secs) {
            return Err("A verificação de programas deve ficar entre 5 e 300 segundos.".into());
        }
        if ![7, 30, 90].contains(&retention_days) {
            return Err("O histórico pode ficar guardado por 7, 30 ou 90 dias.".into());
        }
        self.change(|file| {
            (file.enabled, file.poll_secs, file.retention_days) =
                (enabled, poll_secs, retention_days);
            Ok(())
        })
    }

    pub(super) fn add_network(&self, name: &str, key: String) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("Dê um nome de até 60 caracteres à rede.".into());
        }
        self.change(|file| {
            if let Some(known) = file.networks.iter_mut().find(|item| item.key == key) {
                known.name = name.to_owned();
                return Ok(());
            }
            if file.networks.len() >= MAX_NETWORKS {
                return Err(format!(
                    "O SYNC guarda até {MAX_NETWORKS} redes. Exclua uma antes."
                ));
            }
            file.networks.push(Network {
                id: Uuid::new_v4().to_string(),
                name: name.to_owned(),
                key,
            });
            Ok(())
        })
    }

    pub(super) fn remove_network(&self, id: &str) -> Result<(), String> {
        self.change(|file| {
            if file.rules.iter().any(|rule| rule.uses_network(id)) {
                return Err(
                    "Uma automação usa esta rede. Altere ou exclua a automação primeiro.".into(),
                );
            }
            file.networks.retain(|item| item.id != id);
            Ok(())
        })
    }

    /// Guarda um aplicativo escolhido no seletor do sistema e devolve o ID dele.
    pub(super) fn add_application(&self, name: String, path: PathBuf) -> Result<String, String> {
        self.change(|file| {
            if let Some(known) = file.applications.iter().find(|item| item.path == path) {
                return Ok(known.id.clone());
            }
            let used: HashSet<_> = file
                .rules
                .iter()
                .flat_map(Rule::applications)
                .map(str::to_owned)
                .collect();
            if file.applications.len() >= MAX_APPLICATIONS {
                file.applications.retain(|item| used.contains(&item.id));
            }
            if file.applications.len() >= MAX_APPLICATIONS {
                return Err(format!(
                    "As automações usam até {MAX_APPLICATIONS} aplicativos."
                ));
            }
            let id = Uuid::new_v4().to_string();
            file.applications.push(Application {
                id: id.clone(),
                name,
                path,
            });
            Ok(id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automations::rules::{Step, Task, Trigger};
    use serde_json::json;

    fn draft(id: Option<String>, tasks: Vec<Task>) -> Draft {
        Draft {
            id,
            name: "Noite".into(),
            trigger: Trigger::Manual {},
            conditions: Vec::new(),
            steps: tasks.into_iter().map(Step::new).collect(),
            per_hour: 5,
        }
    }

    #[test]
    fn a_rule_only_turns_on_with_every_sensitive_step_authorized() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path());
        let rule = store.save(draft(None, vec![Task::Shutdown {}])).unwrap();
        assert!(!rule.enabled);
        assert!(store.enable(&rule.id, true).is_err());
        assert!(store.authorize(&rule.id, "outro").is_err());
        store.authorize(&rule.id, &rule.digest()).unwrap();
        assert!(store.read().unwrap().rule(&rule.id).unwrap().enabled);

        // Só o nome mudou: continua valendo.
        let mut same = draft(Some(rule.id.clone()), vec![Task::Shutdown {}]);
        same.name = "Outro".into();
        assert!(store.save(same).unwrap().enabled);

        // A regra mudou: desliga e pede tudo de novo, e voltar atrás não devolve a permissão.
        let changed = store
            .save(draft(
                Some(rule.id.clone()),
                vec![Task::Wake {}, Task::Shutdown {}],
            ))
            .unwrap();
        assert!(!changed.enabled && changed.authorized.is_none());
        let back = store
            .save(draft(Some(rule.id.clone()), vec![Task::Shutdown {}]))
            .unwrap();
        assert_eq!(back.missing(), [0]);

        let plain = store.save(draft(None, vec![Task::Wake {}])).unwrap();
        store.enable(&plain.id, true).unwrap();
        store.remove(&rule.id).unwrap();
        assert!(store
            .save(draft(Some(rule.id), vec![Task::Wake {}]))
            .is_err());
    }

    #[test]
    fn old_rules_stay_in_their_file_and_move_on_the_first_change() {
        let directory = tempfile::tempdir().unwrap();
        let old = json!({ "version": 1, "enabled": true, "rules": [
            { "id": "a", "name": "Antiga", "enabled": true, "trigger": { "type": "manual" },
              "steps": [{ "type": "wake_gamer_pc" }] },
            { "id": "b", "name": "Do futuro", "novo": 1 },
        ] })
        .to_string();
        let path = directory.path().join("automations.json");
        fs::write(&path, &old).unwrap();
        let store = Store::new(directory.path());
        assert_eq!(store.read().unwrap().rules.len(), 1);
        assert!(!store.path.exists());
        store.enable("a", false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), old);
        let file = store.read().unwrap();
        assert!(!file.rules[0].enabled);
        assert_eq!(file.preserved[0].view().name, "Do futuro");
        store.discard(&file.preserved[0].view().id).unwrap();
        assert!(store.read().unwrap().preserved.is_empty());
    }

    #[test]
    fn what_another_version_wrote_survives_and_never_runs() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path());
        let rule = store.save(draft(None, vec![Task::Wake {}])).unwrap();
        let mut value: Value =
            serde_json::from_str(&fs::read_to_string(&store.path).unwrap()).unwrap();
        let mut future = value["rules"][0].clone();
        future["id"] = "futura".into();
        future["enabled"] = true.into();
        future["novo"] = true.into();
        value["rules"].as_array_mut().unwrap().push(future.clone());
        value["futuro"] = json!({ "a": 1 });
        fs::write(&store.path, value.to_string()).unwrap();

        store.enable(&rule.id, true).unwrap();
        let file = store.read().unwrap();
        assert_eq!(file.rules.len(), 1);
        assert_eq!(file.preserved.len(), 1);
        let saved: Value = serde_json::from_str(&fs::read_to_string(&store.path).unwrap()).unwrap();
        assert_eq!(saved["futuro"], json!({ "a": 1 }));
        assert_eq!(saved["rules"][1], future);
    }

    #[test]
    fn a_damaged_or_newer_file_is_never_replaced() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path());
        for text in ["{", r#"{"version":3,"rules":[]}"#, r#"{"version":2}"#] {
            fs::write(&store.path, text).unwrap();
            assert!(store.save(draft(None, vec![Task::Wake {}])).is_err());
            assert_eq!(fs::read_to_string(&store.path).unwrap(), text);
        }
    }

    #[test]
    fn a_network_in_use_cannot_be_removed() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::new(directory.path());
        store.add_network("Casa", "k".into()).unwrap();
        store.add_network("Minha casa", "k".into()).unwrap();
        let file = store.read().unwrap();
        assert_eq!(file.networks.len(), 1);
        assert_eq!(file.networks[0].name, "Minha casa");
        let id = file.networks[0].id.clone();
        let mut using = draft(None, vec![Task::Wake {}]);
        using.trigger = Trigger::Network {
            network: id.clone(),
            connected: true,
        };
        let rule = store.save(using).unwrap();
        assert!(store.remove_network(&id).is_err());
        store.remove(&rule.id).unwrap();
        store.remove_network(&id).unwrap();
        assert!(store.read().unwrap().networks.is_empty());
    }
}
