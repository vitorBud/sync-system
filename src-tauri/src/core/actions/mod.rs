//! Núcleo de ações: o registro único do que o SYNC sabe consultar e fazer.
//!
//! Interface, automações e Assistente chamam as mesmas ações, com a mesma checagem. A lista é
//! fechada e tipada. Não existe ação genérica de shell, SQL ou caminho livre.

pub(crate) mod approvals;
pub(crate) mod audit;
pub(crate) mod commands;
pub(crate) mod effects;
pub(crate) mod queries;
pub(crate) mod runner;

use serde::{Deserialize, Serialize};

use crate::automations::rules::{FileRef, Task, Trigger};
use queries::Topic;
pub(crate) use runner::{ActionCore, Authority, Cancel, Failure, Outcome};

/// Uma ação com a entrada dela. Um campo desconhecido ou uma ação fora da lista é recusado na
/// leitura, antes de qualquer checagem.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(
    tag = "action",
    content = "input",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Action {
    ListDevices {},
    GetTransferStatus {},
    /// Só totais. A limpeza não é uma ação: nenhuma automação e nenhuma IA consegue pedi-la.
    GetStorageReport {},
    SearchGames {
        term: String,
    },
    GetDeviceStatus {
        /// Cadastro local ou chave do Connect. Vazio é este computador.
        device: Option<String>,
    },
    SearchMemory {
        term: String,
        /// Vazio busca arquivos, projetos, aplicativos e jogos.
        topic: Option<Topic>,
        period: Option<Period>,
    },
    GetRecentContext {
        /// Chave do Connect. Vazio é este computador.
        device: Option<String>,
    },
    GetProjectStatus {
        project: String,
        device: Option<String>,
    },
    GetProjectTime {
        project: String,
        period: Period,
    },
    ListUncommittedProjects {},
    WakeDevice {
        /// Destino que a tela mostrava. Se a configuração mudou, a ação é recusada.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_target: Option<String>,
    },
    RequestWake {
        relay: String,
        target: String,
    },
    RequestFile {
        device: String,
        entity: String,
        revision: i64,
    },
    OpenRemoteAccess {
        device: String,
    },
    LaunchGame {
        game: String,
    },
    OpenProject {
        project: String,
        editor: bool,
    },
    /// Guarda uma automação desligada. Só a pessoa ativa, na tela de Automações.
    ProposeAutomation {
        name: String,
        trigger: Trigger,
        steps: Vec<Task>,
    },
    OpenApplication {
        /// Aplicativo escolhido antes no seletor do sistema, nunca um caminho.
        application: String,
    },
    Notify {
        text: String,
    },
    DailySummary {},
    SendFile {
        device: String,
        file: FileRef,
    },
    SuspendThisComputer {},
    ShutdownThisComputer {},
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Period {
    pub(crate) from_utc_ms: i64,
    pub(crate) to_utc_ms: i64,
}

impl Period {
    pub(crate) fn last_days(days: i64) -> Self {
        let now = runner::now_ms();
        Self {
            from_utc_ms: now - days * 86_400_000,
            to_utc_ms: now + 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Risk {
    /// Só lê dados locais.
    Query,
    /// Tem efeito visível, fácil de desfazer.
    Reversible,
    /// Interrompe trabalho ou age em outro computador. Sempre pede confirmação.
    Sensitive,
}

/// Autorização conferida pelo serviço que executa a ação.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Permission {
    ThisComputer,
    SharedFile,
    BridgeGrant,
    AuthorizedProject,
}

pub(crate) struct Spec {
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    pub(crate) risk: Risk,
    pub(crate) permission: Permission,
}

pub(crate) static CATALOG: &[Spec] = &[
    Spec {
        id: "list_devices",
        title: "Listar computadores",
        description: "Lista os computadores cadastrados e pareados, com a disponibilidade confirmada.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "get_transfer_status",
        title: "Consultar transferências",
        description: "Mostra os envios e recebimentos de arquivos em andamento.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "get_storage_report",
        title: "Consultar o armazenamento",
        description: "Mostra os totais da última análise de espaço deste computador.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "search_games",
        title: "Buscar jogos",
        description: "Busca pelo nome nos jogos instalados neste computador.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "get_device_status",
        title: "Consultar um computador",
        description: "Mostra a disponibilidade confirmada de um computador.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "search_memory",
        title: "Buscar na Memória",
        description: "Busca arquivos, projetos, aplicativos e jogos deste computador e das cópias recebidas.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "get_recent_context",
        title: "Consultar o contexto recente",
        description: "Mostra o que estava em uso por último em um computador.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "get_project_status",
        title: "Consultar um projeto",
        description: "Mostra o ramo e as alterações de um projeto autorizado.",
        risk: Risk::Query,
        permission: Permission::AuthorizedProject,
    },
    Spec {
        id: "get_project_time",
        title: "Consultar o tempo de um projeto",
        description: "Estima o tempo pelas evidências registradas de um projeto.",
        risk: Risk::Query,
        permission: Permission::AuthorizedProject,
    },
    Spec {
        id: "list_uncommitted_projects",
        title: "Listar projetos com alterações",
        description: "Confere no Git quais projetos têm alterações locais ou commits por enviar.",
        risk: Risk::Query,
        permission: Permission::AuthorizedProject,
    },
    Spec {
        id: "wake_device",
        title: "Despertar pela rede local",
        description: "Envia o Wake-on-LAN ao destino salvo. O envio não confirma que o computador ligou.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "request_wake",
        title: "Pedir despertar pelo Bridge",
        description: "Pede a um computador ligado em casa que desperte outro. O pedido enviado não confirma que ele ligou.",
        risk: Risk::Sensitive,
        permission: Permission::BridgeGrant,
    },
    Spec {
        id: "request_file",
        title: "Pedir um arquivo",
        description: "Pede um arquivo compartilhado a outro computador. A origem precisa aprovar.",
        risk: Risk::Reversible,
        permission: Permission::SharedFile,
    },
    Spec {
        id: "open_remote_access",
        title: "Abrir acesso remoto",
        description: "Entrega o pedido de acesso ao RustDesk. A sessão é confirmada no próprio RustDesk.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "launch_game",
        title: "Abrir jogo",
        description: "Abre um jogo do catálogo deste computador.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "open_project",
        title: "Abrir projeto",
        description: "Abre a pasta ou o editor de um projeto autorizado.",
        risk: Risk::Reversible,
        permission: Permission::AuthorizedProject,
    },
    Spec {
        id: "propose_automation",
        title: "Guardar uma automação desligada",
        description: "Guarda a automação proposta, desligada. Ela só funciona depois que você a ativar.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "open_application",
        title: "Abrir aplicativo",
        description: "Abre um aplicativo que você escolheu para as automações.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "notify",
        title: "Mostrar um aviso",
        description: "Mostra uma notificação neste computador, com um texto seu.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "daily_summary",
        title: "Mostrar o resumo do dia",
        description: "Mostra uma notificação com os totais do dia, sem nomes.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "send_file",
        title: "Enviar um arquivo",
        description: "Põe um arquivo de uma pasta autorizada na fila de envio para outro computador.",
        risk: Risk::Sensitive,
        permission: Permission::SharedFile,
    },
    Spec {
        id: "suspend_this_computer",
        title: "Suspender este computador",
        description: "Solicita a suspensão deste computador ao sistema.",
        risk: Risk::Sensitive,
        permission: Permission::ThisComputer,
    },
    Spec {
        id: "shutdown_this_computer",
        title: "Desligar este computador",
        description: "Solicita o desligamento deste computador ao sistema.",
        risk: Risk::Sensitive,
        permission: Permission::ThisComputer,
    },
];

impl Action {
    pub(crate) fn id(&self) -> &'static str {
        match self {
            Self::ListDevices {} => "list_devices",
            Self::GetTransferStatus {} => "get_transfer_status",
            Self::GetStorageReport {} => "get_storage_report",
            Self::SearchGames { .. } => "search_games",
            Self::GetDeviceStatus { .. } => "get_device_status",
            Self::SearchMemory { .. } => "search_memory",
            Self::GetRecentContext { .. } => "get_recent_context",
            Self::GetProjectStatus { .. } => "get_project_status",
            Self::GetProjectTime { .. } => "get_project_time",
            Self::ListUncommittedProjects {} => "list_uncommitted_projects",
            Self::WakeDevice { .. } => "wake_device",
            Self::RequestWake { .. } => "request_wake",
            Self::RequestFile { .. } => "request_file",
            Self::OpenRemoteAccess { .. } => "open_remote_access",
            Self::LaunchGame { .. } => "launch_game",
            Self::OpenProject { .. } => "open_project",
            Self::ProposeAutomation { .. } => "propose_automation",
            Self::OpenApplication { .. } => "open_application",
            Self::Notify { .. } => "notify",
            Self::DailySummary {} => "daily_summary",
            Self::SendFile { .. } => "send_file",
            Self::SuspendThisComputer {} => "suspend_this_computer",
            Self::ShutdownThisComputer {} => "shutdown_this_computer",
        }
    }

    pub(crate) fn spec(&self) -> &'static Spec {
        CATALOG
            .iter()
            .find(|spec| spec.id == self.id())
            .expect("toda ação tem uma entrada no catálogo")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn samples() -> Vec<Value> {
        let period = json!({ "fromUtcMs": 1, "toUtcMs": 2 });
        [
            ("list_devices", json!({})),
            ("get_transfer_status", json!({})),
            ("get_storage_report", json!({})),
            ("search_games", json!({ "term": "x" })),
            ("get_device_status", json!({ "device": "x" })),
            (
                "search_memory",
                json!({ "term": "x", "topic": "files", "period": period }),
            ),
            ("get_recent_context", json!({ "device": "x" })),
            (
                "get_project_status",
                json!({ "project": "x", "device": null }),
            ),
            (
                "get_project_time",
                json!({ "project": "x", "period": period }),
            ),
            ("list_uncommitted_projects", json!({})),
            ("wake_device", json!({ "expectedTarget": "x" })),
            ("request_wake", json!({ "relay": "x", "target": "y" })),
            (
                "request_file",
                json!({ "device": "x", "entity": "y", "revision": 1 }),
            ),
            ("open_remote_access", json!({ "device": "x" })),
            ("launch_game", json!({ "game": "x" })),
            ("open_project", json!({ "project": "x", "editor": true })),
            (
                "propose_automation",
                json!({ "name": "x", "trigger": { "type": "manual" },
                    "steps": [{ "type": "wake" }] }),
            ),
            ("open_application", json!({ "application": "x" })),
            ("notify", json!({ "text": "x" })),
            ("daily_summary", json!({})),
            (
                "send_file",
                json!({ "device": "x", "file": { "folder": "y", "path": "z" } }),
            ),
            ("suspend_this_computer", json!({})),
            ("shutdown_this_computer", json!({})),
        ]
        .into_iter()
        .map(|(action, input)| json!({ "action": action, "input": input }))
        .collect()
    }

    #[test]
    fn every_catalog_entry_matches_one_typed_action_with_its_required_fields() {
        let samples = samples();
        assert_eq!(samples.len(), CATALOG.len());
        for (index, spec) in CATALOG.iter().enumerate() {
            assert!(CATALOG[..index].iter().all(|other| other.id != spec.id));
            let value = samples
                .iter()
                .find(|sample| sample["action"] == spec.id)
                .unwrap_or_else(|| panic!("{} sem exemplo", spec.id));
            let action: Action = serde_json::from_value(value.clone())
                .unwrap_or_else(|error| panic!("{}: {error}", spec.id));
            assert_eq!(action.spec().id, spec.id);
            assert_eq!(serde_json::to_value(&action).unwrap(), *value);
            // Só os campos opcionais podem faltar.
            for field in value["input"].as_object().unwrap().keys() {
                let mut incomplete = value.clone();
                incomplete["input"].as_object_mut().unwrap().remove(field);
                let optional = matches!(
                    (spec.id, field.as_str()),
                    ("wake_device", "expectedTarget")
                        | ("search_memory", "topic" | "period")
                        | (
                            "get_device_status" | "get_recent_context" | "get_project_status",
                            "device"
                        )
                );
                assert_eq!(
                    serde_json::from_value::<Action>(incomplete).is_ok(),
                    optional,
                    "{} {field}",
                    spec.id
                );
            }
        }
    }

    #[test]
    fn generic_actions_and_extra_fields_are_refused_while_reading() {
        for value in [
            json!({ "action": "run_shell", "input": { "command": "ls" } }),
            json!({ "action": "launch_game", "input": { "game": "x", "path": "/bin/sh" } }),
            // A limpeza aparece no registro, mas não existe como ação.
            json!({ "action": "clean_storage", "input": {} }),
            json!({ "action": "get_storage_report", "input": { "clean": true } }),
            json!({ "action": "shutdown_this_computer", "input": { "force": true } }),
            json!({ "action": "open_application", "input": { "application": "x", "path": "/bin/sh" } }),
            json!({ "action": "send_file", "input": { "device": "x", "file": "/etc/passwd" } }),
            json!({ "action": "launch_game", "input": { "game": "x" }, "confirmed": true }),
        ] {
            assert!(serde_json::from_value::<Action>(value).is_err());
        }
    }
}
