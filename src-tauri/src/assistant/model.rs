//! O que uma conversa guarda, igual para todos os provedores.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::actions::queries::Topic;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProviderId {
    /// A principal: a conta da pessoa no ChatGPT.
    Chatgpt,
    /// A de emergência: um modelo neste computador.
    Ollama,
}

impl ProviderId {
    pub(crate) const ALL: [Self; 2] = [Self::Chatgpt, Self::Ollama];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::Chatgpt => "chatgpt",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|provider| provider.key() == key)
    }

    /// Os dados saem deste computador.
    pub(crate) fn external(self) -> bool {
        self != Self::Ollama
    }
}

/// O que a pessoa autoriza, por provedor, a sair deste computador.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Category {
    Devices,
    Files,
    Projects,
    Activity,
    Games,
    Transfers,
    Storage,
}

impl Category {
    pub(crate) const ALL: [Self; 7] = [
        Self::Devices,
        Self::Files,
        Self::Projects,
        Self::Activity,
        Self::Games,
        Self::Transfers,
        Self::Storage,
    ];

    pub(crate) fn of(topic: Topic) -> Self {
        match topic {
            Topic::Files | Topic::Downloads => Self::Files,
            Topic::Projects => Self::Projects,
            Topic::Games => Self::Games,
            Topic::Applications | Topic::Activity => Self::Activity,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Devices => "computadores",
            Self::Files => "arquivos",
            Self::Projects => "projetos",
            Self::Activity => "atividade e aplicativos",
            Self::Games => "jogos",
            Self::Transfers => "transferências",
            Self::Storage => "armazenamento",
        }
    }
}

/// O item exato por trás de um nome curto como `f3`. Só o Rust faz essa tradução.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Target {
    /// Sem cadastro e sem chave, é este computador.
    Device {
        registered: Option<String>,
        fingerprint: Option<String>,
    },
    IndexedFile {
        id: String,
    },
    RecordedFile {
        id: String,
    },
    SharedFile {
        owner: String,
        id: String,
        revision: i64,
    },
    Project {
        id: String,
        owner: Option<String>,
    },
    /// Um jogo do catálogo, que pode ser aberto aqui.
    Game {
        id: String,
    },
    Item {
        id: String,
        owner: Option<String>,
    },
}

impl Target {
    pub(crate) fn prefix(&self) -> char {
        match self {
            Self::Device { .. } => 'd',
            Self::IndexedFile { .. } | Self::RecordedFile { .. } | Self::SharedFile { .. } => 'f',
            Self::Project { .. } => 'p',
            Self::Game { .. } => 'g',
            Self::Item { .. } => 'i',
        }
    }
}

/// De onde veio um dado da resposta. Escrito pelo Rust, e não pelo modelo.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Source {
    pub(crate) name: String,
    pub(crate) title: String,
    /// Vazio quando é deste computador.
    pub(crate) computer: Option<String>,
    /// O nome do computador veio dele mesmo, sem revisão no cadastro daqui.
    pub(crate) announced: bool,
    pub(crate) at_utc_ms: Option<i64>,
    /// Preenchido quando é uma cópia recebida de outro computador.
    pub(crate) copied_at_utc_ms: Option<i64>,
    /// Lido na hora da pergunta.
    pub(crate) live: bool,
    pub(crate) target: Target,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Call {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) input: Value,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Decision {
    Approved,
    Declined,
    Expired,
    Cancelled,
}

/// O que o cartão de confirmação mostra. O alvo e o efeito vêm do cadastro, e não do modelo.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Card {
    pub(crate) title: String,
    pub(crate) target: String,
    pub(crate) effect: String,
    pub(crate) details: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Decided {
    pub(crate) card: Card,
    pub(crate) decision: Decision,
    /// Foi confirmada, mas o pedido não chegou a ser feito.
    pub(crate) failed: bool,
    /// O que o SYNC observou. Vazio quando a ação não foi feita.
    pub(crate) message: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolResult {
    pub(crate) call_id: String,
    pub(crate) tool: String,
    /// O texto exato que o modelo recebeu.
    pub(crate) content: String,
    pub(crate) error: bool,
    pub(crate) categories: Vec<Category>,
    /// Chaves dos computadores cujas cópias aparecem no resultado.
    pub(crate) owners: Vec<String>,
    pub(crate) sources: Vec<Source>,
    pub(crate) decided: Option<Decided>,
}

/// Por que uma resposta não terminou, com texto próprio na tela.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Problem {
    Cancelled,
    /// Falta entrar na conta, ou a conexão foi encerrada.
    SignedOut,
    /// O cofre do sistema não abriu, e a conexão pode continuar válida.
    VaultLocked,
    /// A conta, a região ou o espaço de trabalho não permite usar o plano aqui.
    NotEligible,
    Network,
    PlanLimit,
    RateLimited,
    Overloaded,
    ModelMissing,
    TooLong,
    LengthLimit,
    Refused,
    TokenLimit,
    TooManySteps,
    NoConsent,
    ConsentChanged,
    LocalUnavailable,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Usage {
    pub(crate) input: i64,
    pub(crate) output: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(
    tag = "role",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Body {
    User {
        text: String,
        /// Data e hora locais, enviadas junto da pergunta.
        context: String,
        offset_minutes: i32,
    },
    Assistant {
        text: String,
        calls: Vec<Call>,
        /// Conteúdo original do provedor, devolvido a ele sem alteração.
        native: Option<Value>,
        problem: Option<Problem>,
        usage: Usage,
    },
    Tools {
        results: Vec<ToolResult>,
    },
}

impl Body {
    pub(super) fn searchable(&self) -> &str {
        match self {
            Self::User { text, .. } | Self::Assistant { text, .. } => text,
            Self::Tools { .. } => "",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Conversation {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) provider: ProviderId,
    pub(crate) model: String,
    #[serde(skip)]
    pub(crate) system: String,
    #[serde(skip)]
    pub(crate) tools: Value,
    pub(crate) has_tools: bool,
    pub(crate) updated_at_utc_ms: i64,
    pub(crate) usage: Usage,
    pub(crate) token_limit: i64,
}
