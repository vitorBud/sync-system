//! Núcleo de ações: o registro único do que o SYNC sabe consultar e fazer.
//!
//! Interface, automações e Assistente chamam as mesmas ações, com a mesma checagem. A lista é
//! fechada e tipada. Não existe ação genérica de shell, SQL ou caminho livre.

pub(crate) mod approvals;
pub(crate) mod audit;
pub(crate) mod commands;
mod effects;
pub(crate) mod runner;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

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
    SearchGames {
        term: String,
    },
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
    ShutdownThisComputer {},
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

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Text,
    Integer,
    Boolean,
}

#[allow(dead_code)] // Lido pelo esquema das ferramentas do Assistente, na etapa 3.
pub(crate) struct Field {
    pub(crate) name: &'static str,
    pub(crate) kind: Kind,
    pub(crate) required: bool,
    pub(crate) description: &'static str,
}

#[allow(dead_code)] // Descrição, permissão e campos aparecem no cartão do Assistente, na etapa 3.
pub(crate) struct Spec {
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    pub(crate) risk: Risk,
    pub(crate) permission: Permission,
    pub(crate) fields: &'static [Field],
}

const fn text(name: &'static str, description: &'static str) -> Field {
    Field {
        name,
        kind: Kind::Text,
        required: true,
        description,
    }
}

pub(crate) static CATALOG: &[Spec] = &[
    Spec {
        id: "list_devices",
        title: "Listar computadores",
        description: "Lista os computadores cadastrados e pareados, com a disponibilidade confirmada.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
        fields: &[],
    },
    Spec {
        id: "get_transfer_status",
        title: "Consultar transferências",
        description: "Mostra os envios e recebimentos de arquivos em andamento.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
        fields: &[],
    },
    Spec {
        id: "search_games",
        title: "Buscar jogos",
        description: "Busca pelo nome nos jogos instalados neste computador.",
        risk: Risk::Query,
        permission: Permission::ThisComputer,
        fields: &[text("term", "Parte do nome do jogo.")],
    },
    Spec {
        id: "wake_device",
        title: "Despertar pela rede local",
        description: "Envia o Wake-on-LAN ao destino salvo. O envio não confirma que o computador ligou.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
        fields: &[Field {
            name: "expectedTarget",
            kind: Kind::Text,
            required: false,
            description: "ID do computador que deveria ser despertado.",
        }],
    },
    Spec {
        id: "request_wake",
        title: "Pedir despertar pelo Bridge",
        description: "Pede a um computador ligado em casa que desperte outro. O pedido enviado não confirma que ele ligou.",
        risk: Risk::Sensitive,
        permission: Permission::BridgeGrant,
        fields: &[
            text("relay", "Computador pareado que está ligado em casa."),
            text("target", "Computador pareado que deve ser despertado."),
        ],
    },
    Spec {
        id: "request_file",
        title: "Pedir um arquivo",
        description: "Pede um arquivo compartilhado a outro computador. A origem precisa aprovar.",
        risk: Risk::Reversible,
        permission: Permission::SharedFile,
        fields: &[
            text("device", "Computador pareado de origem."),
            text("entity", "ID do arquivo no resultado da busca compartilhada."),
            Field {
                name: "revision",
                kind: Kind::Integer,
                required: true,
                description: "Revisão do arquivo no resultado da busca.",
            },
        ],
    },
    Spec {
        id: "open_remote_access",
        title: "Abrir acesso remoto",
        description: "Entrega o pedido de acesso ao RustDesk. A sessão é confirmada no próprio RustDesk.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
        fields: &[text("device", "ID do computador cadastrado.")],
    },
    Spec {
        id: "launch_game",
        title: "Abrir jogo",
        description: "Abre um jogo do catálogo deste computador.",
        risk: Risk::Reversible,
        permission: Permission::ThisComputer,
        fields: &[text("game", "ID do jogo no catálogo.")],
    },
    Spec {
        id: "open_project",
        title: "Abrir projeto",
        description: "Abre a pasta ou o editor de um projeto autorizado.",
        risk: Risk::Reversible,
        permission: Permission::AuthorizedProject,
        fields: &[
            text("project", "ID do projeto autorizado."),
            Field {
                name: "editor",
                kind: Kind::Boolean,
                required: true,
                description: "Verdadeiro abre no editor configurado; falso abre a pasta.",
            },
        ],
    },
    Spec {
        id: "shutdown_this_computer",
        title: "Desligar este computador",
        description: "Solicita o desligamento deste computador ao sistema.",
        risk: Risk::Sensitive,
        permission: Permission::ThisComputer,
        fields: &[],
    },
];

impl Spec {
    /// Esquema JSON da entrada, no formato usado por ferramentas de modelos de linguagem.
    #[cfg_attr(not(test), allow(dead_code))] // Usado pela etapa 3.
    pub(crate) fn input_schema(&self) -> Value {
        let properties: serde_json::Map<_, _> = self
            .fields
            .iter()
            .map(|field| {
                let kind = match field.kind {
                    Kind::Text => "string",
                    Kind::Integer => "integer",
                    Kind::Boolean => "boolean",
                };
                (
                    field.name.to_owned(),
                    json!({ "type": kind, "description": field.description }),
                )
            })
            .collect();
        let required: Vec<_> = self
            .fields
            .iter()
            .filter(|field| field.required)
            .map(|field| field.name)
            .collect();
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
    }
}

impl Action {
    pub(crate) fn id(&self) -> &'static str {
        match self {
            Self::ListDevices {} => "list_devices",
            Self::GetTransferStatus {} => "get_transfer_status",
            Self::SearchGames { .. } => "search_games",
            Self::WakeDevice { .. } => "wake_device",
            Self::RequestWake { .. } => "request_wake",
            Self::RequestFile { .. } => "request_file",
            Self::OpenRemoteAccess { .. } => "open_remote_access",
            Self::LaunchGame { .. } => "launch_game",
            Self::OpenProject { .. } => "open_project",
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

    fn sample(spec: &Spec) -> Value {
        let input: serde_json::Map<_, _> = spec
            .fields
            .iter()
            .map(|field| {
                let value = match field.kind {
                    Kind::Text => json!("x"),
                    Kind::Integer => json!(1),
                    Kind::Boolean => json!(true),
                };
                (field.name.to_owned(), value)
            })
            .collect();
        json!({ "action": spec.id, "input": input })
    }

    #[test]
    fn every_catalog_entry_matches_the_typed_action_and_its_schema() {
        for (index, spec) in CATALOG.iter().enumerate() {
            assert!(CATALOG[..index].iter().all(|other| other.id != spec.id));
            let value = sample(spec);
            let action: Action = serde_json::from_value(value.clone())
                .unwrap_or_else(|error| panic!("{}: {error}", spec.id));
            assert_eq!(action.spec().id, spec.id);
            // O esquema descreve todos os campos, com os nomes usados na entrada.
            assert_eq!(serde_json::to_value(&action).unwrap(), value);
            for field in spec.fields.iter().filter(|field| field.required) {
                let mut incomplete = value.clone();
                incomplete["input"]
                    .as_object_mut()
                    .unwrap()
                    .remove(field.name);
                assert!(serde_json::from_value::<Action>(incomplete).is_err());
            }
            assert_eq!(spec.input_schema()["additionalProperties"], false);
        }
    }

    #[test]
    fn generic_actions_and_extra_fields_are_refused_while_reading() {
        for value in [
            json!({ "action": "run_shell", "input": { "command": "ls" } }),
            json!({ "action": "launch_game", "input": { "game": "x", "path": "/bin/sh" } }),
            json!({ "action": "shutdown_this_computer", "input": { "force": true } }),
            json!({ "action": "launch_game", "input": { "game": "x" }, "confirmed": true }),
        ] {
            assert!(serde_json::from_value::<Action>(value).is_err());
        }
    }
}
