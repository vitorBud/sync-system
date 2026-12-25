//! O que uma regra é: gatilho, condições e passos. Tudo aqui é uma lista fechada de tipos. Um campo
//! desconhecido torna a regra incompreendida, e uma regra incompreendida nunca roda.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::core::actions::{Action, Risk};

pub(crate) const MAX_STEPS: usize = 20;
const MAX_GROUPS: usize = 4;
const MAX_CONDITIONS: usize = 6;
const NAME_CHARS: usize = 80;
const TEXT_CHARS: usize = 200;
const DAY_MINUTES: u16 = 1440;
pub(super) const DEFAULT_PER_HOUR: u16 = 12;
pub(super) const DEFAULT_TIMEOUT: u16 = 60;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Trigger {
    Manual {},
    Startup {},
    Schedule {
        hour: u8,
        minute: u8,
        /// 0 é domingo.
        days: BTreeSet<u8>,
    },
    /// Um aplicativo ou jogo, pelo nome do executável.
    Program {
        process: String,
        opened: bool,
    },
    /// Um computador pareado que passou a responder, ou parou.
    Device {
        device: String,
        reachable: bool,
    },
    Network {
        network: String,
        connected: bool,
    },
    /// Arquivo novo numa pasta com busca autorizada.
    FileAdded {
        folder: String,
    },
    TransferCompleted {
        /// Vazio vale para os dois sentidos.
        incoming: Option<bool>,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Condition {
    /// Minutos do dia. Um intervalo que passa da meia-noite pertence ao dia em que começou.
    Time {
        from: u16,
        to: u16,
        days: BTreeSet<u8>,
    },
    Device {
        device: String,
        reachable: bool,
    },
    Network {
        network: String,
        connected: bool,
    },
    Power {
        plugged: bool,
    },
    Program {
        process: String,
        running: bool,
    },
}

/// Arquivo dentro de uma pasta autorizada. O caminho é conferido de novo a cada uso.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FileRef {
    pub(crate) folder: String,
    pub(crate) path: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Task {
    Wake {},
    /// Pede a um computador em casa que desperte outro.
    WakeThrough {
        relay: String,
        target: String,
    },
    OpenApplication {
        application: String,
    },
    LaunchGame {
        game: String,
    },
    OpenProject {
        project: String,
        editor: bool,
    },
    Notify {
        text: String,
    },
    SendFile {
        device: String,
        /// Vazio é o arquivo que disparou a regra.
        file: Option<FileRef>,
    },
    RequestFile {
        device: String,
        entity: String,
        /// Nome mostrado na regra.
        title: String,
    },
    DailySummary {},
    Suspend {},
    Shutdown {},
    Wait {
        seconds: u16,
    },
    Confirm {
        text: String,
        seconds: u16,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OnError {
    #[default]
    Stop,
    Continue,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Step {
    pub(crate) task: Task,
    /// Prazo em segundos. A espera e a confirmação têm o próprio tempo.
    pub(crate) timeout: u16,
    pub(crate) retries: u8,
    pub(crate) on_error: OnError,
}

/// O que a pessoa autorizou, preso ao conteúdo exato da regra.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Authorization {
    digest: String,
    steps: BTreeSet<usize>,
}

/// O que a tela pode escrever. A autorização fica de fora: só o comando próprio a cria.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Draft {
    /// Vazio cria uma regra.
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) trigger: Trigger,
    /// Grupos ligados por OU. Dentro de um grupo, todas precisam valer.
    pub(crate) conditions: Vec<Vec<Condition>>,
    pub(crate) steps: Vec<Step>,
    pub(crate) per_hour: u16,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Rule {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) trigger: Trigger,
    pub(crate) conditions: Vec<Vec<Condition>>,
    pub(crate) steps: Vec<Step>,
    pub(crate) per_hour: u16,
    pub(crate) authorized: Option<Authorization>,
}

fn process(name: &str) -> Result<(), String> {
    // Só o nome, nunca um caminho.
    if name.trim().is_empty() || name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        return Err("Informe só o nome do programa, como eldenring.exe.".into());
    }
    Ok(())
}

fn days(days: &BTreeSet<u8>) -> Result<(), String> {
    if days.is_empty() || days.iter().any(|day| *day > 6) {
        return Err("Escolha ao menos um dia da semana.".into());
    }
    Ok(())
}

fn chosen(value: &str, message: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > 300 || value.chars().any(char::is_control) {
        return Err(message.into());
    }
    Ok(())
}

fn text(value: &str) -> Result<(), String> {
    if value.trim().is_empty()
        || value.chars().count() > TEXT_CHARS
        || value.chars().any(char::is_control)
    {
        return Err(format!("Escreva um texto de até {TEXT_CHARS} caracteres."));
    }
    Ok(())
}

const DEVICE: &str = "Escolha um computador pareado.";
const NETWORK: &str = "Escolha uma rede conhecida.";

impl Trigger {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Manual {} | Self::Startup {} | Self::TransferCompleted { .. } => Ok(()),
            Self::Schedule {
                hour,
                minute,
                days: chosen,
            } => {
                if *hour > 23 || *minute > 59 {
                    return Err("O horário não existe. Confira a hora e o minuto.".into());
                }
                days(chosen)
            }
            Self::Program { process: name, .. } => process(name),
            Self::Device { device, .. } => chosen(device, DEVICE),
            Self::Network { network, .. } => chosen(network, NETWORK),
            Self::FileAdded { folder } => chosen(folder, "Escolha uma pasta autorizada."),
        }
    }
}

impl Condition {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Time {
                from,
                to,
                days: chosen,
            } => {
                if *from >= DAY_MINUTES || *to >= DAY_MINUTES || from == to {
                    return Err(
                        "O intervalo de horário precisa ter início e fim diferentes.".into(),
                    );
                }
                days(chosen)
            }
            Self::Device { device, .. } => chosen(device, DEVICE),
            Self::Network { network, .. } => chosen(network, NETWORK),
            Self::Power { .. } => Ok(()),
            Self::Program { process: name, .. } => process(name),
        }
    }
}

impl Task {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Wake {} | Self::DailySummary {} | Self::Suspend {} | Self::Shutdown {} => Ok(()),
            Self::WakeThrough { relay, target } => {
                chosen(relay, DEVICE)?;
                chosen(target, DEVICE)?;
                if relay == target {
                    return Err(
                        "O computador que envia e o que desperta precisam ser diferentes.".into(),
                    );
                }
                Ok(())
            }
            Self::OpenApplication { application } => chosen(application, "Escolha um aplicativo."),
            Self::LaunchGame { game } => chosen(game, "Escolha um jogo."),
            Self::OpenProject { project, .. } => chosen(project, "Escolha um projeto autorizado."),
            Self::Notify { text: message } => text(message),
            Self::SendFile { device, file } => {
                chosen(device, DEVICE)?;
                file.as_ref().map_or(Ok(()), |file| {
                    if file.folder.trim().is_empty()
                        || file.path.trim().is_empty()
                        || file.path.len() > 4096
                    {
                        return Err("Escolha um arquivo de uma pasta autorizada.".into());
                    }
                    Ok(())
                })
            }
            Self::RequestFile {
                device,
                entity,
                title,
            } => {
                chosen(device, DEVICE)?;
                chosen(entity, "Escolha um arquivo compartilhado.")?;
                chosen(title, "Escolha um arquivo compartilhado.")
            }
            Self::Wait { seconds } if !(1..=3600).contains(seconds) => {
                Err("A espera deve ficar entre 1 segundo e 1 hora.".into())
            }
            Self::Wait { .. } => Ok(()),
            Self::Confirm {
                text: message,
                seconds,
            } => {
                if !(15..=3600).contains(seconds) {
                    return Err(
                        "O prazo para responder deve ficar entre 15 segundos e 1 hora.".into(),
                    );
                }
                text(message)
            }
        }
    }

    /// A ação do núcleo que faz este passo. `None` para o que a própria automação resolve, e
    /// também para um envio sem arquivo.
    pub(super) fn action(&self, added: Option<&FileRef>, revision: Option<i64>) -> Option<Action> {
        Some(match self {
            Self::Wake {} => Action::WakeDevice {
                expected_target: None,
            },
            Self::WakeThrough { relay, target } => Action::RequestWake {
                relay: relay.clone(),
                target: target.clone(),
            },
            Self::OpenApplication { application } => Action::OpenApplication {
                application: application.clone(),
            },
            Self::LaunchGame { game } => Action::LaunchGame { game: game.clone() },
            Self::OpenProject { project, editor } => Action::OpenProject {
                project: project.clone(),
                editor: *editor,
            },
            Self::Notify { text } => Action::Notify { text: text.clone() },
            Self::SendFile { device, file } => Action::SendFile {
                device: device.clone(),
                file: file.as_ref().or(added)?.clone(),
            },
            Self::RequestFile { device, entity, .. } => Action::RequestFile {
                device: device.clone(),
                entity: entity.clone(),
                revision: revision?,
            },
            Self::DailySummary {} => Action::DailySummary {},
            Self::Suspend {} => Action::SuspendThisComputer {},
            Self::Shutdown {} => Action::ShutdownThisComputer {},
            Self::Wait { .. } | Self::Confirm { .. } => return None,
        })
    }

    /// Se o passo precisa de autorização própria. A resposta vem do risco declarado no núcleo.
    pub(super) fn sensitive(&self) -> bool {
        let any = FileRef {
            folder: String::new(),
            path: String::new(),
        };
        self.action(Some(&any), Some(0))
            .is_some_and(|action| action.spec().risk == Risk::Sensitive)
    }
}

impl Step {
    pub(super) fn new(task: Task) -> Self {
        Self {
            task,
            timeout: DEFAULT_TIMEOUT,
            retries: 0,
            on_error: OnError::Stop,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !(5..=600).contains(&self.timeout) {
            return Err("O prazo de uma ação deve ficar entre 5 segundos e 10 minutos.".into());
        }
        if self.retries > 3 {
            return Err("Uma ação pode tentar de novo até 3 vezes.".into());
        }
        self.task.validate()
    }
}

impl Draft {
    /// Regras escritas agora seguem todos os limites. As antigas são aceitas como estavam.
    pub(super) fn check(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty()
            || name.chars().count() > NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(format!("Dê um nome de até {NAME_CHARS} caracteres."));
        }
        if self.steps.len() > MAX_STEPS {
            return Err(format!("Uma automação pode ter até {MAX_STEPS} ações."));
        }
        if self.conditions.len() > MAX_GROUPS
            || self
                .conditions
                .iter()
                .any(|group| group.len() > MAX_CONDITIONS)
        {
            return Err(format!(
                "Use até {MAX_GROUPS} grupos com {MAX_CONDITIONS} condições cada."
            ));
        }
        let from_trigger = |step: &Step| matches!(step.task, Task::SendFile { file: None, .. });
        if self.steps.iter().any(from_trigger) && !matches!(self.trigger, Trigger::FileAdded { .. })
        {
            return Err(
                "Só o gatilho de arquivo novo tem um arquivo para enviar. Escolha um arquivo."
                    .into(),
            );
        }
        Ok(())
    }

    pub(super) fn into_rule(self, id: String) -> Result<Rule, String> {
        self.check()?;
        let rule = Rule {
            id,
            name: self.name.trim().to_owned(),
            enabled: false,
            trigger: self.trigger,
            conditions: self.conditions,
            steps: self.steps,
            per_hour: self.per_hour,
            authorized: None,
        };
        rule.validate()?;
        Ok(rule)
    }
}

impl Rule {
    pub(super) fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("Toda automação precisa de um nome.".into());
        }
        if self.steps.is_empty() {
            return Err("Acrescente ao menos uma ação.".into());
        }
        if self.conditions.iter().any(Vec::is_empty) {
            return Err(
                "Um grupo de condições está vazio. Remova o grupo ou acrescente uma condição."
                    .into(),
            );
        }
        if !(1..=60).contains(&self.per_hour) {
            return Err("O limite deve ficar entre 1 e 60 execuções por hora.".into());
        }
        self.trigger.validate()?;
        self.conditions
            .iter()
            .flatten()
            .try_for_each(Condition::validate)?;
        self.steps.iter().try_for_each(Step::validate)
    }

    /// Resume o comportamento da regra. O nome e o estado ligado não mudam o que ela faz.
    pub(super) fn digest(&self) -> String {
        let content = serde_json::json!([self.trigger, self.conditions, self.steps, self.per_hour]);
        super::hex(content.to_string().as_bytes())
    }

    /// Passos que precisam de autorização própria.
    pub(super) fn sensitive(&self) -> BTreeSet<usize> {
        self.steps
            .iter()
            .enumerate()
            .filter(|(_, step)| step.task.sensitive())
            .map(|(index, _)| index)
            .collect()
    }

    pub(super) fn uses_network(&self, id: &str) -> bool {
        matches!(&self.trigger, Trigger::Network { network, .. } if network == id)
            || self
                .conditions
                .iter()
                .flatten()
                .any(|item| matches!(item, Condition::Network { network, .. } if network == id))
    }

    pub(super) fn applications(&self) -> impl Iterator<Item = &str> {
        self.steps.iter().filter_map(|step| match &step.task {
            Task::OpenApplication { application } => Some(application.as_str()),
            _ => None,
        })
    }

    pub(super) fn authorize(&mut self) {
        self.authorized = Some(Authorization {
            digest: self.digest(),
            steps: self.sensitive(),
        });
    }

    /// Se este passo foi autorizado com a regra exatamente como ela está agora.
    pub(super) fn allows(&self, step: usize) -> bool {
        self.authorized
            .as_ref()
            .is_some_and(|given| given.steps.contains(&step) && given.digest == self.digest())
    }

    /// Passos sensíveis que ainda esperam autorização.
    pub(super) fn missing(&self) -> Vec<usize> {
        self.sensitive()
            .into_iter()
            .filter(|step| !self.allows(*step))
            .collect()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn rule(trigger: Trigger, tasks: Vec<Task>) -> Rule {
        Rule {
            id: "regra".into(),
            name: "Regra".into(),
            enabled: true,
            trigger,
            conditions: Vec::new(),
            steps: tasks.into_iter().map(Step::new).collect(),
            per_hour: DEFAULT_PER_HOUR,
            authorized: None,
        }
    }

    fn all_days() -> BTreeSet<u8> {
        (0..7).collect()
    }

    #[test]
    fn any_change_in_what_a_rule_does_cancels_its_authorization() {
        let schedule = |hour| Trigger::Schedule {
            hour,
            minute: 0,
            days: all_days(),
        };
        let send = |device: &str| Task::SendFile {
            device: device.into(),
            file: Some(FileRef {
                folder: "f".into(),
                path: "a.txt".into(),
            }),
        };
        let mut original = rule(
            schedule(23),
            vec![
                Task::Notify { text: "oi".into() },
                send("a"),
                Task::Shutdown {},
            ],
        );
        assert_eq!(original.missing(), [1, 2]);
        original.authorize();
        assert!(original.missing().is_empty());
        assert!(!original.allows(0));

        let changes: [fn(&mut Rule); 7] = [
            |rule| rule.trigger = Trigger::Startup {},
            |rule| rule.conditions = vec![vec![Condition::Power { plugged: true }]],
            |rule| rule.steps.swap(0, 2),
            |rule| rule.per_hour = 60,
            |rule| {
                rule.steps[0].task = Task::Notify {
                    text: "outro".into(),
                }
            },
            |rule| rule.steps[1].retries = 3,
            |rule| {
                if let Task::SendFile { device, .. } = &mut rule.steps[1].task {
                    *device = "b".into();
                }
            },
        ];
        for change in changes {
            let mut changed = original.clone();
            change(&mut changed);
            assert_eq!(changed.missing().len(), 2);
        }
        let mut renamed = original;
        renamed.name = "Outro nome".into();
        renamed.enabled = false;
        assert!(renamed.missing().is_empty());
    }

    #[test]
    fn sensitive_steps_follow_the_risk_declared_by_the_action() {
        let file = || {
            Some(FileRef {
                folder: "f".into(),
                path: "p".into(),
            })
        };
        for task in [
            Task::Shutdown {},
            Task::Suspend {},
            Task::WakeThrough {
                relay: "a".into(),
                target: "b".into(),
            },
            Task::SendFile {
                device: "a".into(),
                file: file(),
            },
            Task::SendFile {
                device: "a".into(),
                file: None,
            },
        ] {
            assert!(task.sensitive(), "{task:?}");
        }
        for task in [
            Task::Wake {},
            Task::Wait { seconds: 1 },
            Task::Notify { text: "x".into() },
            Task::Confirm {
                text: "x".into(),
                seconds: 60,
            },
            Task::DailySummary {},
            Task::LaunchGame { game: "x".into() },
        ] {
            assert!(!task.sensitive(), "{task:?}");
        }
    }

    #[test]
    fn refuses_what_does_not_exist_or_goes_over_the_limits() {
        let draft = |trigger, tasks: Vec<Task>| Draft {
            id: None,
            name: "x".into(),
            trigger,
            conditions: Vec::new(),
            steps: tasks.into_iter().map(Step::new).collect(),
            per_hour: 5,
        };
        let refused = |draft: Draft| draft.into_rule("id".into()).is_err();
        let ok = || vec![Task::Wake {}];
        assert!(!refused(draft(Trigger::Manual {}, ok())));
        assert!(refused(draft(Trigger::Manual {}, vec![])));
        assert!(refused(draft(
            Trigger::Manual {},
            vec![Task::Wake {}; MAX_STEPS + 1]
        )));
        assert!(refused(draft(
            Trigger::Schedule {
                hour: 24,
                minute: 0,
                days: all_days()
            },
            ok()
        )));
        assert!(refused(draft(
            Trigger::Schedule {
                hour: 1,
                minute: 0,
                days: BTreeSet::new()
            },
            ok()
        )));
        assert!(refused(draft(
            Trigger::Schedule {
                hour: 1,
                minute: 0,
                days: [7].into()
            },
            ok()
        )));
        assert!(refused(draft(
            Trigger::Program {
                process: "/bin/sh".into(),
                opened: true
            },
            ok()
        )));
        assert!(refused(draft(
            Trigger::Manual {},
            vec![Task::Wait { seconds: 0 }]
        )));
        assert!(refused(draft(
            Trigger::Manual {},
            vec![Task::Confirm {
                text: "x".into(),
                seconds: 5
            }]
        )));
        let send = vec![Task::SendFile {
            device: "a".into(),
            file: None,
        }];
        assert!(refused(draft(Trigger::Manual {}, send.clone())));
        assert!(!refused(draft(
            Trigger::FileAdded { folder: "f".into() },
            send
        )));
        let mut empty_group = draft(Trigger::Manual {}, ok());
        empty_group.conditions = vec![vec![]];
        assert!(refused(empty_group));
        let mut many = draft(Trigger::Manual {}, ok());
        many.per_hour = 61;
        assert!(refused(many));
    }

    #[test]
    fn unknown_steps_and_fields_are_refused_while_reading() {
        for value in [
            json!({ "type": "runShell", "command": "ls" }),
            json!({ "type": "openApplication", "application": "x", "path": "/bin/sh" }),
            json!({ "type": "shutdown", "force": true }),
        ] {
            assert!(serde_json::from_value::<Task>(value).is_err());
        }
        let draft = json!({ "id": null, "name": "x", "trigger": { "type": "manual" }, "conditions": [],
            "steps": [], "perHour": 1, "authorized": { "digest": "x", "steps": [0] } });
        assert!(serde_json::from_value::<Draft>(draft).is_err());
    }
}
