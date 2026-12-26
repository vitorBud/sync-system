//! O que dois computadores dizem sobre um workspace. Só perguntas: nenhuma mensagem manda o
//! outro lado gravar, abrir ou executar algo.

use serde::{Deserialize, Serialize};

use super::{
    merge::Known,
    rules::{self, composed},
};

/// Workspaces que um computador mostra a outro.
pub(crate) const SPACES: usize = 20;
/// Arquivos em um workspace.
pub(crate) const FILES: usize = 20_000;
/// Tamanho somado dos nomes numa página, bem abaixo do limite de uma mensagem.
pub(super) const PAGE: usize = 96 * 1024;
pub(super) const LARGEST: u64 = 4 << 30;
/// Quantos commits bastam para comparar dois computadores.
pub(super) const COMMITS: usize = 30;
pub(super) const RECENT: usize = 6;
pub(super) const LINKS: usize = 6;
pub(super) const NOTE: usize = 500;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Ask {
    /// Que workspaces este par pode ver.
    Offers,
    /// Pede uma leitura nova da pasta e diz se ela já terminou.
    Look { space: String },
    /// Os arquivos conhecidos, em ordem, depois de uma chave.
    List {
        space: String,
        after: Option<String>,
    },
    /// O conteúdo de uma versão exata. `blocks` são os resumos do que já chegou.
    File {
        space: String,
        key: String,
        hash: String,
        blocks: Vec<String>,
    },
    /// Sinal de vida de quem está trabalhando no próprio disco.
    Alive,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Answer {
    Offers {
        spaces: Vec<Offer>,
    },
    Look {
        look: Look,
    },
    List {
        files: Vec<Known>,
        next: Option<String>,
    },
    /// Este par não tem permissão para isso, ou o workspace não existe mais.
    Denied,
    Alive,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Halt {
    /// O Git está no meio de uma operação.
    GitBusy,
    /// Alguém precisa decidir algo naquele computador.
    Decision,
    /// A pasta não está acessível, ou tem arquivos demais.
    Unavailable,
    Paused,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Look {
    /// Aumenta a cada leitura terminada.
    pub(super) reads: u64,
    pub(super) branch: Option<String>,
    pub(super) halt: Option<Halt>,
}

/// Um workspace visto por outro computador.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Offer {
    pub(crate) id: String,
    pub(crate) name: String,
    /// Quem oferece deixa este par receber os arquivos.
    pub(crate) sends: bool,
    /// Quem oferece aceita alterações deste par.
    pub(crate) receives: bool,
    pub(crate) context: Context,
}

/// Onde a pessoa parou.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Context {
    pub(crate) at_utc_ms: i64,
    pub(crate) git: Option<Git>,
    /// Arquivos alterados por último.
    pub(crate) recent: Vec<String>,
    /// O que a pessoa escreveu que falta fazer.
    pub(crate) note: Option<String>,
    pub(crate) links: Vec<Link>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Git {
    pub(crate) branch: Option<String>,
    /// Do mais novo ao mais antigo, só os identificadores.
    pub(crate) commits: Vec<String>,
    /// Arquivos com alterações que ainda não viraram commit.
    pub(crate) pending: Option<u32>,
    /// Commits que o servidor remoto ainda não tem, pela última consulta daquele computador.
    pub(crate) unsent: Option<u32>,
    pub(crate) behind: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Link {
    pub(crate) label: String,
    pub(crate) url: String,
}

/// Texto curto, em uma linha, que não engana na tela.
pub(super) fn valid_text(text: &str, limit: usize) -> bool {
    let hidden = |c: char| {
        c.is_control() && c != '\n'
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    !text.trim().is_empty() && text.chars().count() <= limit && !text.chars().any(hidden)
}

pub(super) fn valid_name(text: &str) -> bool {
    valid_text(text, 80) && !text.contains('\n') && text == text.trim()
}

/// Só páginas, e nunca com uma senha no endereço.
pub(super) fn valid_url(text: &str) -> bool {
    text.len() <= 300
        && tauri::Url::parse(text).is_ok_and(|url| {
            matches!(url.scheme(), "https" | "http")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
        && !crate::clipboard::secrets::in_source(text)
}

pub(super) fn valid_hash(text: &str) -> bool {
    text.len() == 64 && hex(text)
}

fn hex(text: &str) -> bool {
    text.bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

impl Link {
    pub(super) fn valid(&self) -> bool {
        valid_name(&self.label) && valid_url(&self.url)
    }
}

impl Git {
    fn valid(&self) -> bool {
        self.branch.as_deref().is_none_or(valid_branch)
            && self.commits.len() <= COMMITS
            && self
                .commits
                .iter()
                .all(|commit| matches!(commit.len(), 40 | 64) && hex(commit))
    }
}

pub(super) fn valid_branch(name: &str) -> bool {
    name.len() <= 255 && valid_text(name, 255) && !name.contains(char::is_whitespace)
}

impl Offer {
    pub(super) fn valid(&self, now: i64) -> bool {
        let context = &self.context;
        uuid::Uuid::parse_str(&self.id).is_ok_and(|id| id.to_string() == self.id)
            && valid_name(&self.name)
            // Relógios diferentes são comuns. Uma data absurda é recusada.
            && (0..=now.saturating_add(2 * 86_400_000)).contains(&context.at_utc_ms)
            && context.git.as_ref().is_none_or(Git::valid)
            && context.recent.len() <= RECENT
            && context.recent.iter().all(|path| rules::acceptable(path))
            && context
                .note
                .as_deref()
                .is_none_or(|note| valid_text(note, NOTE))
            && context.links.len() <= LINKS
            && context.links.iter().all(Link::valid)
    }
}

impl Look {
    pub(super) fn valid(&self) -> bool {
        self.branch.as_deref().is_none_or(valid_branch)
    }
}

impl Known {
    /// A forma de uma versão que chegou. As regras de nome são conferidas à parte.
    pub(super) fn valid(&self) -> bool {
        self.version.valid()
            && self.size <= LARGEST
            && self.hash.as_deref().is_none_or(valid_hash)
            && composed(&self.path) == self.path
            && crate::connect::portable_path(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        Offer {
            id: uuid::Uuid::new_v4().to_string(),
            name: "Projeto".into(),
            sends: true,
            receives: false,
            context: Context {
                at_utc_ms: 1_000,
                git: Some(Git {
                    branch: Some("feat/nova".into()),
                    commits: vec!["a".repeat(40)],
                    pending: Some(2),
                    unsent: None,
                    behind: None,
                }),
                recent: vec!["src/main.rs".into()],
                note: Some("Falta o teste\ne a revisão".into()),
                links: vec![Link {
                    label: "Quadro".into(),
                    url: "https://exemplo.com/quadro".into(),
                }],
            },
        }
    }

    #[test]
    fn what_another_computer_says_is_checked_before_it_is_shown() {
        assert!(offer().valid(2_000));
        let refused = |change: fn(&mut Offer)| {
            let mut offer = offer();
            change(&mut offer);
            !offer.valid(2_000)
        };
        assert!(refused(|o| o.id = "../x".into()));
        assert!(refused(|o| o.name = "a\u{202e}b".into()));
        assert!(refused(|o| o.context.at_utc_ms = 10 * 86_400_000));
        assert!(refused(
            |o| o.context.recent = vec!["../../etc/passwd".into()]
        ));
        assert!(refused(|o| o.context.recent = vec![".env".into()]));
        assert!(refused(
            |o| o.context.links[0].url = "file:///etc/passwd".into()
        ));
        assert!(refused(
            |o| o.context.links[0].url = "vscode://comando".into()
        ));
        assert!(refused(
            |o| o.context.links[0].url = "https://a:b@c.com".into()
        ));
        assert!(refused(
            |o| o.context.git.as_mut().unwrap().commits = vec!["--upload".into()]
        ));
        assert!(refused(|o| o.context.note = Some("x".repeat(NOTE + 1))));
    }

    #[test]
    fn a_full_answer_fits_in_one_message() {
        let mut heavy = offer();
        heavy.name = "ã".repeat(80);
        heavy.context.note = Some("ã".repeat(NOTE));
        heavy.context.recent = vec![format!("{}/{}", "a".repeat(250), "b".repeat(250)); RECENT];
        heavy.context.links = vec![
            Link {
                label: "ã".repeat(80),
                url: format!("https://exemplo.com/{}", "a".repeat(280)),
            };
            LINKS
        ];
        heavy.context.git.as_mut().unwrap().commits = vec!["a".repeat(64); COMMITS];
        assert!(heavy.valid(2_000));
        let answer = Answer::Offers {
            spaces: vec![heavy; SPACES],
        };
        assert!(serde_json::to_vec(&answer).unwrap().len() < 190 * 1024);
    }
}
