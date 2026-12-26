//! O que outro computador da pessoa recebe: nome, plataforma e tamanho de cada jogo. Nenhum
//! caminho, tempo de jogo, conta ou coleção.

use serde::{Deserialize, Serialize};

use super::{readers, GameSource};

const GAMES: usize = 2_000;
/// Cabe com folga num quadro do Connect.
const BYTES: usize = 160 * 1024;
const LARGEST: u64 = 1 << 50;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Shared {
    pub(super) name: String,
    pub(super) source: GameSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) size_bytes: Option<u64>,
    /// O número público do jogo na loja da Steam, para a capa e as horas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) steam_app: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Library {
    pub(super) games: Vec<Shared>,
    /// A lista não coube inteira.
    pub(super) partial: bool,
}

impl Library {
    pub(super) fn new(all: impl IntoIterator<Item = Shared>) -> Self {
        let mut library = Self::default();
        let mut bytes = 0;
        for game in all {
            bytes += serde_json::to_string(&game).map_or(BYTES, |text| text.len() + 1);
            if library.games.len() == GAMES || bytes > BYTES {
                library.partial = true;
                break;
            }
            library.games.push(game);
        }
        library
    }

    /// O que chega de fora passa por aqui antes de ser guardado.
    pub(crate) fn plausible(&self) -> bool {
        self.games.len() <= GAMES
            && self.games.iter().all(|game| {
                readers::clean(&game.name) && game.size_bytes.is_none_or(|size| size <= LARGEST)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str) -> Shared {
        Shared {
            name: name.into(),
            source: GameSource::Steam,
            size_bytes: Some(1),
            steam_app: None,
        }
    }

    #[test]
    fn a_huge_library_is_cut_and_says_so() {
        let small = Library::new([game("a"), game("b")]);
        assert!(!small.partial && small.plausible());
        let long = "x".repeat(190);
        let cut = Library::new((0..GAMES).map(|_| game(&long)));
        assert!(cut.partial && cut.plausible());
        assert!(serde_json::to_vec(&cut).unwrap().len() < 170 * 1024);
    }

    #[test]
    fn a_list_from_outside_is_checked() {
        for bad in ["", "a\u{202e}b", &*"x".repeat(201)] {
            assert!(!Library {
                games: vec![game(bad)],
                partial: false
            }
            .plausible());
        }
        let big = Shared {
            size_bytes: Some(u64::MAX),
            ..game("a")
        };
        assert!(!Library {
            games: vec![big],
            partial: false
        }
        .plausible());
        // Uma plataforma que só uma versão futura conhece não derruba a lista.
        let future: Library = serde_json::from_str(
            r#"{"games":[{"name":"a","source":"nova_loja"}],"partial":false}"#,
        )
        .unwrap();
        assert_eq!(future.games[0].source, GameSource::Other);
        assert!(serde_json::from_str::<Library>(
            r#"{"games":[{"name":"a","source":"steam","path":"/x"}],"partial":false}"#
        )
        .is_err());
    }
}
