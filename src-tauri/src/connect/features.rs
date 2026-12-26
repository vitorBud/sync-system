//! Capacidades de cada par. O handshake TLS diz se o outro lado sabe trocar capacidades
//! (`sync-connect/2`). A 0.2.3 só conhece `sync-connect/1`, então nunca recebe uma operação
//! que não entende, e a conversa antiga continua igual.

use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

/// Uma troca vale por este tempo. Uma queda ou uma mudança de versão também a renova.
const FRESH: Duration = Duration::from_secs(300);
const MAX_NAMES: usize = 64;
const MAX_NAME: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Feature {
    SharedMemory,
    Files,
    Bridge,
    Routes,
    /// Entregas com fila, pastas e retomada.
    Deliveries,
    /// Aviso de que as cópias deste computador podem ir a um provedor de IA externo.
    AssistantUse,
    /// Texto, links e imagens da área de transferência.
    Clipboard,
    /// Troca do identificador usado pela internet.
    Internet,
    /// Ver e controlar a tela pelo próprio SYNC.
    Remote,
    /// Senha para entrar sem ninguém aceitar.
    RemotePassword,
    /// Sessão com senha direto com o serviço do sistema, que alcança a tela de login.
    RemoteGuard,
    /// Totais de armazenamento, só para ver.
    Storage,
    /// Onde a pessoa parou e os arquivos dos workspaces divididos.
    Workspace,
    /// Quais jogos estão instalados, só para ver.
    Games,
}

/// O que esta versão oferece.
const LOCAL: &[Feature] = &[
    Feature::SharedMemory,
    Feature::Files,
    Feature::Bridge,
    Feature::Routes,
    Feature::Deliveries,
    Feature::AssistantUse,
    Feature::Clipboard,
    Feature::Internet,
    Feature::Remote,
    Feature::RemotePassword,
    Feature::RemoteGuard,
    Feature::Storage,
    Feature::Workspace,
    Feature::Games,
];
/// O que a 0.2.3 já fazia, sem anunciar.
const BASELINE: &[Feature] = &[Feature::SharedMemory, Feature::Files, Feature::Bridge];

impl Feature {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::SharedMemory => "sharedMemory",
            Self::Files => "files",
            Self::Bridge => "bridge",
            Self::Routes => "routes",
            Self::Deliveries => "deliveries",
            Self::AssistantUse => "assistantUse",
            Self::Clipboard => "clipboard",
            Self::Internet => "internet",
            Self::Remote => "remote",
            Self::RemotePassword => "remotePassword",
            Self::RemoteGuard => "remoteGuard",
            Self::Storage => "storage",
            Self::Workspace => "workspace",
            Self::Games => "games",
        }
    }
}

/// Lista trocada entre os pares. Nomes desconhecidos são aceitos e ignorados, para que uma
/// versão futura possa anunciar funções que esta não conhece.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct Names(Vec<String>);

impl Names {
    pub(super) fn local() -> Self {
        Self(LOCAL.iter().map(|item| item.name().to_owned()).collect())
    }

    pub(super) fn valid(&self) -> bool {
        self.0.len() <= MAX_NAMES
            && self.0.iter().all(|name| {
                (1..=MAX_NAME).contains(&name.len())
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
            })
    }
}

#[derive(Clone, Debug)]
pub(super) enum Known {
    /// O par usa a 0.2.3 ou anterior.
    Legacy,
    Announced {
        names: BTreeSet<String>,
        at: Instant,
    },
}

impl Known {
    pub(super) fn announced(names: Names) -> Self {
        Self::Announced {
            names: names.0.into_iter().collect(),
            at: Instant::now(),
        }
    }

    pub(super) fn supports(&self, feature: Feature) -> bool {
        match self {
            Self::Legacy => BASELINE.contains(&feature),
            Self::Announced { names, .. } => names.contains(feature.name()),
        }
    }

    pub(super) fn stale(&self) -> bool {
        matches!(self, Self::Announced { at, .. } if at.elapsed() >= FRESH)
    }

    /// O par não tem alguma função que este computador oferece.
    pub(super) fn update_required(&self) -> bool {
        LOCAL.iter().any(|feature| !self.supports(*feature))
    }
}

/// Sem resposta do par ainda, vale o que toda versão pareável já fazia.
pub(super) fn supports(known: Option<&Known>, feature: Feature) -> bool {
    known.map_or_else(
        || BASELINE.contains(&feature),
        |item| item.supports(feature),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_names_are_kept_out_of_the_way_and_abusive_lists_are_refused() {
        let future: Names = serde_json::from_str(r#"["files","quantum.v9"]"#).unwrap();
        assert!(future.valid());
        let known = Known::announced(future);
        assert!(known.supports(Feature::Files));
        assert!(!known.supports(Feature::Bridge));
        assert!(known.update_required());
        assert!(!Known::announced(Names::local()).update_required());

        assert!(!Names(vec!["a".into(); MAX_NAMES + 1]).valid());
        assert!(!Names(vec!["a".repeat(MAX_NAME + 1)]).valid());
        assert!(!Names(vec!["com espaço".into()]).valid());
        assert!(!Names(vec![String::new()]).valid());
    }

    #[test]
    fn an_older_computer_keeps_the_functions_it_already_had() {
        for feature in BASELINE {
            assert!(Known::Legacy.supports(*feature));
            assert!(supports(None, *feature));
        }
        let gained = LOCAL.iter().any(|feature| !BASELINE.contains(feature));
        assert_eq!(Known::Legacy.update_required(), gained);
    }
}
