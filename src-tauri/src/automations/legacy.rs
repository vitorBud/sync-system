//! Leitura do `automations.json` da 0.2.3 e anteriores. O arquivo antigo nunca é alterado: quem
//! voltar àquela versão encontra as próprias regras como estavam.

use serde::Deserialize;
use serde_json::Value;

use super::{
    rules::{Rule, Step, Task, Trigger, DEFAULT_PER_HOUR},
    store::{File, Preserved},
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum OldTrigger {
    Manual {},
    AppStartup {},
    Schedule { hour: u8, minute: u8 },
    GameStarted { process_name: String },
    GameStopped { process_name: String },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum OldStep {
    WakeGamerPc {},
    LaunchGame { game_id: String },
    Delay { seconds: u16 },
    ShutdownLocalPc {},
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldRule {
    id: String,
    name: String,
    enabled: bool,
    trigger: OldTrigger,
    steps: Vec<OldStep>,
}

fn yes() -> bool {
    true
}
fn interval() -> u64 {
    15
}

/// Campos que a versão antiga gravava. O início com o sistema já saiu daqui na 0.2.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldFile {
    version: u8,
    enabled: bool,
    #[serde(default = "interval")]
    poll_interval_secs: u64,
    #[serde(default = "yes")]
    confirm_destructive: bool,
    #[serde(default)]
    rules: Vec<Value>,
}

/// `allowed`: a pessoa tinha desligado a confirmação de desligamento, então o desligamento que já
/// estava numa regra continua autorizado, preso ao conteúdo dela.
fn convert(raw: &Value, allowed: bool) -> Option<Rule> {
    let old: OldRule = serde_json::from_value(raw.clone()).ok()?;
    let trigger = match old.trigger {
        OldTrigger::Manual {} => Trigger::Manual {},
        OldTrigger::AppStartup {} => Trigger::Startup {},
        OldTrigger::Schedule { hour, minute } => Trigger::Schedule {
            hour,
            minute,
            days: (0..7).collect(),
        },
        OldTrigger::GameStarted { process_name } => Trigger::Program {
            process: process_name,
            opened: true,
        },
        OldTrigger::GameStopped { process_name } => Trigger::Program {
            process: process_name,
            opened: false,
        },
    };
    let steps = old
        .steps
        .into_iter()
        .map(|step| match step {
            OldStep::WakeGamerPc {} => Task::Wake {},
            OldStep::LaunchGame { game_id } => Task::LaunchGame { game: game_id },
            OldStep::Delay { seconds } => Task::Wait { seconds },
            OldStep::ShutdownLocalPc {} => Task::Shutdown {},
        })
        .map(Step::new)
        .collect();
    let mut rule = Rule {
        id: old.id,
        name: old.name,
        enabled: old.enabled,
        trigger,
        conditions: Vec::new(),
        steps,
        per_hour: DEFAULT_PER_HOUR,
        authorized: None,
    };
    rule.validate().ok()?;
    if allowed && !rule.sensitive().is_empty() {
        rule.authorize();
    }
    Some(rule)
}

pub(super) fn read(text: &str) -> Result<File, String> {
    let old: OldFile = serde_json::from_str(text).map_err(|_| super::store::invalid())?;
    if old.version != 1 {
        return Err("As automações antigas foram gravadas por uma versão que este SYNC não conhece. O arquivo foi preservado.".into());
    }
    let mut file = File {
        enabled: old.enabled,
        poll_secs: old.poll_interval_secs.clamp(5, 300),
        ..File::default()
    };
    for raw in old.rules {
        match convert(&raw, !old.confirm_destructive) {
            Some(rule) if !file.rules.iter().any(|item| item.id == rule.id) => {
                file.rules.push(rule)
            }
            _ => file.preserved.push(Preserved::new(raw)),
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn old(confirm: bool) -> String {
        json!({
            "version": 1, "enabled": false, "launchOnStartup": true, "pollIntervalSecs": 40,
            "confirmDestructive": confirm,
            "rules": [
                { "id": "rule-1", "name": "Manhã", "enabled": true,
                  "trigger": { "type": "schedule", "hour": 7, "minute": 30 },
                  "steps": [{ "type": "wake_gamer_pc" }, { "type": "delay", "seconds": 300 }] },
                { "id": "rule-2", "name": "Jogo", "enabled": false,
                  "trigger": { "type": "game_started", "process_name": "Elden.exe" },
                  "steps": [{ "type": "launch_game", "game_id": "steam:1" }] },
                { "id": "rule-3", "name": "Noite", "enabled": true,
                  "trigger": { "type": "game_stopped", "process_name": "elden.exe" },
                  "steps": [{ "type": "shutdown_local_pc" }] },
                { "id": "rule-4", "name": "Manual", "enabled": true,
                  "trigger": { "type": "manual" }, "steps": [{ "type": "wake_gamer_pc" }] },
                { "id": "rule-5", "name": "Início", "enabled": true,
                  "trigger": { "type": "app_startup" }, "steps": [{ "type": "wake_gamer_pc" }] },
                { "id": "rule-6", "name": "Do futuro", "enabled": true, "conditions": [1],
                  "trigger": { "type": "manual" }, "steps": [{ "type": "shutdown_local_pc" }] },
                { "id": "rule-1", "name": "Repetida", "enabled": true,
                  "trigger": { "type": "manual" }, "steps": [{ "type": "wake_gamer_pc" }] },
            ]
        })
        .to_string()
    }

    #[test]
    fn every_old_rule_is_converted_or_kept_and_nothing_gains_permission() {
        let file = read(&old(true)).unwrap();
        assert!(!file.enabled);
        assert_eq!(file.poll_secs, 40);
        let names: Vec<_> = file.rules.iter().map(|rule| rule.name.as_str()).collect();
        assert_eq!(names, ["Manhã", "Jogo", "Noite", "Manual", "Início"]);
        assert_eq!(
            file.rules[0].trigger,
            Trigger::Schedule {
                hour: 7,
                minute: 30,
                days: (0..7).collect()
            }
        );
        assert_eq!(file.rules[0].steps[1].task, Task::Wait { seconds: 300 });
        assert!(file.rules[0].enabled && !file.rules[1].enabled);
        assert_eq!(
            file.rules[1].trigger,
            Trigger::Program {
                process: "Elden.exe".into(),
                opened: true
            }
        );
        // O desligamento automático já era recusado com a confirmação ligada, e continua assim.
        assert_eq!(file.rules[2].missing(), [0]);
        let kept: Vec<_> = file.preserved.iter().map(|item| item.view().name).collect();
        assert_eq!(kept, ["Do futuro", "Repetida"]);
    }

    #[test]
    fn a_shutdown_that_already_ran_alone_stays_authorized_until_the_rule_changes() {
        let mut file = read(&old(false)).unwrap();
        assert!(file.rules[2].missing().is_empty());
        assert!(file.rules[0].authorized.is_none());
        file.rules[2].trigger = Trigger::Startup {};
        assert_eq!(file.rules[2].missing(), [0]);
    }

    #[test]
    fn refuses_a_damaged_or_newer_file() {
        assert!(read("{").is_err());
        assert!(read(r#"{"version":2,"enabled":true}"#).is_err());
        assert!(read(r#"{"version":1,"enabled":true}"#)
            .unwrap()
            .rules
            .is_empty());
    }
}
