use super::{
    bridge, delivery,
    features::Names,
    shared::{Cursor, Page},
};
use crate::{
    clipboard::offer::{Answer, Offer},
    games::wire::Library,
    remote::wire,
    storage::report::Report,
};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;
use uuid::Uuid;

pub(super) const VERSION: u16 = 1;
pub(super) const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 93, 81);
pub(super) const DISCOVERY_PORT: u16 = 44762;
pub(super) const MAGIC: &str = "sync-connect";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Hello {
    pub(super) installation: String,
    pub(super) name: String,
    pub(super) port: u16,
}

impl Hello {
    pub(super) fn valid(&self) -> bool {
        valid_id(&self.installation) && valid_name(&self.name) && self.port > 0
    }
}

pub(super) fn valid_id(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|id| id.to_string() == value)
}

pub(super) fn valid_name(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 96 && printable(value)
}

/// Sem caracteres que escondam ou invertam o texto na tela.
pub(super) fn printable(value: &str) -> bool {
    !value
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

pub(super) fn valid_fingerprint(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(super) fn local(ip: Ipv4Addr, loopback: bool) -> bool {
    ip.is_private() || ip.is_link_local() || (loopback && ip.is_loopback())
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Announcement {
    pub(super) protocol: String,
    pub(super) version: u16,
    pub(super) name: String,
    pub(super) port: u16,
    pub(super) fingerprint: String,
}
impl Announcement {
    pub(super) fn valid(&self) -> bool {
        self.protocol == MAGIC
            && self.port > 0
            && valid_name(&self.name)
            && valid_fingerprint(&self.fingerprint)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Frame<T> {
    version: u16,
    pub(super) id: String,
    pub(super) body: T,
}
impl<T> Frame<T> {
    pub(super) fn new(id: String, body: T) -> Self {
        Self {
            version: VERSION,
            id,
            body,
        }
    }
    pub(super) fn valid(&self) -> bool {
        self.version == VERSION && valid_id(&self.id)
    }
    pub(super) fn matches(&self, id: &str) -> bool {
        self.valid() && self.id == id
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Request {
    pub(super) from: Hello,
    pub(super) operation: Operation,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Operation {
    Pair,
    Presence,
    Pull {
        cursor: Cursor,
    },
    Transfer {
        name: String,
        size: u64,
    },
    RequestFile {
        entity: String,
        revision: i64,
    },
    BridgeStatus {
        target: String,
    },
    BridgeWake {
        target: String,
        issued_at_utc_ms: i64,
    },
    /// Só é enviada a quem negociou `sync-connect/2` no handshake.
    Features {
        names: Names,
    },
    /// Uma entrega com um ou mais itens, com `Feature::Deliveries`. Repetir a mesma oferta
    /// depois de uma queda continua de onde parou.
    Deliver {
        offer: String,
        title: String,
        items: u32,
        size: u64,
    },
    /// Quem enviava desistiu desta entrega.
    DeliveryEnded {
        offer: String,
    },
    /// Endereço de quem pede na rede privada. Só pela rede local e com `Feature::Routes`.
    RouteOffer {
        endpoint: String,
    },
    /// Quem envia permite, ou não, que o par use os dados dele com um provedor de IA externo.
    /// Só com `Feature::AssistantUse`.
    AssistantUse {
        allowed: bool,
    },
    /// Um item da área de transferência. Os bytes só seguem depois de `Answer::Ready`.
    /// Só com `Feature::Clipboard`.
    Clipboard {
        offer: Offer,
    },
    /// Identificador e servidor de quem envia, para conexões pela internet, ou nada quando ele
    /// não aceita mais. Nunca chega pela própria internet. Só com `Feature::Internet`.
    Internet {
        address: Option<(String, String)>,
    },
    /// Pede para ver a tela. Depois de `wire::Answer::Started`, esta conexão leva os gestos.
    /// Só com `Feature::Remote`.
    Remote {
        ask: wire::Ask,
    },
    /// A segunda conexão da mesma sessão, por onde a imagem chega.
    RemoteStream {
        session: String,
    },
    /// Pede para falar com o serviço do sistema. Depois de `Reply::RemoteGuard` pronto, esta
    /// conexão leva outra conversa cifrada, direto com ele. Só com `Feature::RemoteGuard`.
    RemoteGuard,
    /// Pede os totais de armazenamento. Só com `Feature::Storage`.
    Storage,
    /// Começa uma conversa sobre workspaces. Só com `Feature::Workspace`.
    Workspace,
    /// Pede a lista de jogos. Só com `Feature::Games`.
    Games,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Reply {
    PairReady {
        from: Hello,
    },
    Presence {
        from: Hello,
    },
    Shared {
        from: Hello,
        page: Page,
    },
    Decision {
        accepted: bool,
    },
    Rejected,
    RouteUnavailable,
    TransferDecision {
        accepted: bool,
    },
    TransferSaved,
    FileRequested {
        queued: bool,
    },
    BridgeStatus {
        availability: bridge::Availability,
    },
    BridgeReceived,
    BridgeWake {
        outcome: bridge::Outcome,
    },
    Features {
        names: Names,
    },
    Delivery {
        answer: delivery::Answer,
    },
    /// Sem endereço quando a oferta não foi aceita.
    RouteDecision {
        endpoint: Option<String>,
    },
    Clipboard {
        answer: Answer,
    },
    Remote {
        answer: wire::Answer,
    },
    RemoteGuard {
        ready: bool,
    },
    /// Sem relatório quando este par não pode ver.
    Storage {
        report: Option<Report>,
    },
    /// Pronto para as perguntas de `workspace::wire`.
    Workspace,
    /// Sem lista quando este par não pode ver.
    Games {
        library: Option<Library>,
    },
}
