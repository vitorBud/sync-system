//! Reconhece o que parece ser uma credencial, para não sair deste computador. É uma proteção a
//! mais: nenhum padrão reconhece toda senha, e por isso o envio automático começa desligado.

/// Começos usados por serviços conhecidos, com o tamanho mínimo do que vem depois.
const PREFIXES: &[(&str, usize)] = &[
    ("ghp_", 30),
    ("gho_", 30),
    ("ghu_", 30),
    ("ghs_", 30),
    ("ghr_", 30),
    ("github_pat_", 30),
    ("glpat-", 18),
    ("xoxb-", 20),
    ("xoxp-", 20),
    ("xoxa-", 20),
    ("xoxr-", 20),
    ("xoxs-", 20),
    ("xapp-", 20),
    ("sk-", 28),
    ("sk_live_", 16),
    ("sk_test_", 16),
    ("rk_live_", 16),
    ("whsec_", 20),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("ya29.", 20),
    ("GOCSPX-", 20),
    ("npm_", 30),
    ("pypi-", 30),
    ("hf_", 30),
    ("SG.", 30),
    ("dop_v1_", 30),
    ("tskey-", 16),
    ("AGE-SECRET-KEY-", 30),
];

/// Nomes que costumam vir antes de uma credencial, já em minúsculas.
const LABELS: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "senha",
    "secret",
    "segredo",
    "token",
    "api_key",
    "apikey",
    "api-key",
    "access_key",
    "accesskey",
    "private_key",
    "client_secret",
    "authorization",
];

pub(super) fn found(text: &str) -> bool {
    private_key(text)
        || text.split(separator).any(known_token)
        || text.lines().any(labelled)
        || text.split_whitespace().any(address_with_password)
        || generated_password(text.trim())
}

/// Só o que tem a forma de uma credencial. Num código, um nome como `token` antes de um valor
/// é comum e não prova nada.
pub(crate) fn in_source(text: &str) -> bool {
    text.split(separator).any(known_token) || text.split_whitespace().any(address_with_password)
}

pub(crate) fn private_key(text: &str) -> bool {
    text.contains("PRIVATE KEY-----")
        || text.contains("PRIVATE KEY BLOCK-----")
        || text.contains("PuTTY-User-Key-File-")
}

fn separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\''
                | '`'
                | ','
                | ';'
                | '='
                | ':'
                | '('
                | ')'
                | '<'
                | '>'
                | '&'
                | '/'
                | '?'
                | '@'
        )
}

fn token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

fn known_token(word: &str) -> bool {
    if !word.bytes().all(token_byte) {
        return false;
    }
    let mixed = |rest: &str| {
        rest.bytes().any(|byte| byte.is_ascii_digit())
            && rest.bytes().any(|byte| byte.is_ascii_alphabetic())
    };
    if PREFIXES.iter().any(|(prefix, least)| {
        word.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() >= *least && mixed(rest))
    }) {
        return true;
    }
    // Um JWT são três partes, e a primeira sempre começa assim.
    let mut parts = word.split('.');
    word.starts_with("eyJ")
        && parts
            .by_ref()
            .take(3)
            .filter(|part| part.len() >= 10)
            .count()
            == 3
        && parts.next().is_none()
}

/// `senha: valor`, `API_KEY=valor`, `Authorization: Bearer valor`.
fn labelled(line: &str) -> bool {
    let lower = line.to_lowercase();
    LABELS.iter().any(|label| {
        lower.match_indices(label).any(|(at, _)| {
            let rest = lower[at + label.len()..].trim_start_matches(['"', '\'', ' ']);
            let Some(value) = rest.strip_prefix([':', '=']) else {
                return false;
            };
            let value = value.trim_start().trim_start_matches("bearer ");
            let value = value.trim_matches(['"', '\'', ' ', ',', ';']);
            // Uma frase depois dos dois-pontos é conversa. Uma chamada ou um tipo é código.
            value.chars().count() >= 6
                && !value.contains(char::is_whitespace)
                && !value.ends_with("()")
                && !["string", "number", "boolean", "undefined"].contains(&value)
        })
    })
}

/// `https://pessoa:senha@servidor`, `postgres://…`.
fn address_with_password(word: &str) -> bool {
    word.split_once("://").is_some_and(|(_, rest)| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        authority
            .rsplit_once('@')
            .and_then(|(person, _)| person.split_once(':'))
            .is_some_and(|(_, password)| !password.is_empty())
    })
}

/// Uma palavra só, com minúscula, maiúscula, número e símbolo, como as de um gerador de senhas.
fn generated_password(text: &str) -> bool {
    let length = text.chars().count();
    let any = |test: fn(char) -> bool| text.chars().any(test);
    (10..=128).contains(&length)
        && !any(char::is_whitespace)
        && any(|c| c.is_ascii_lowercase())
        && any(|c| c.is_ascii_uppercase())
        && any(|c| c.is_ascii_digit())
        && any(|c| "!#$%^&*+=~|".contains(c))
        && !text.contains("://")
        && !text.contains('/')
        && !text.contains('\\')
}

#[cfg(test)]
mod tests {
    use super::*;

    // Montados em partes, para que nenhuma ferramenta confunda o teste com uma credencial real.
    fn filler(length: usize) -> String {
        "a1B2c3D4e5".chars().cycle().take(length).collect()
    }

    #[test]
    fn keys_and_tokens_are_recognized_alone_and_inside_other_text() {
        for (prefix, least) in PREFIXES {
            let token = format!("{prefix}{}", filler(*least));
            assert!(found(&token), "{prefix}");
            assert!(found(&format!("use {token}, por favor")), "{prefix}");
            assert!(
                found(&format!("curl https://a.b/c?x={token}&y=1")),
                "{prefix}"
            );
        }
        let jwt = format!("eyJ{}.{}.{}", filler(20), filler(30), filler(40));
        assert!(found(&jwt));
        assert!(found(&format!("Authorization: Bearer {}", filler(24))));
        for kind in ["", "RSA ", "OPENSSH ", "EC "] {
            assert!(found(&format!("-----BEGIN {kind}PRIVATE KEY-----\nabc")));
        }
    }

    #[test]
    fn labelled_values_addresses_and_generated_passwords_are_recognized() {
        for text in [
            "senha: abacate7",
            "SENHA=abacate7",
            "export API_KEY=\"abc123def\"",
            "{\"client_secret\": \"abc123def\"}",
            "postgres://ana:abacate@banco.local/app",
            "kT9#vQ2!mZx7",
        ] {
            assert!(found(text), "{text}");
        }
    }

    #[test]
    fn common_text_is_not_mistaken_for_a_credential() {
        for text in [
            "Reunião amanhã às 10h, sala 3",
            "A senha: eu te conto quando chegar",
            "https://github.com/tauri-apps/tauri/pull/1234?tab=files#diff-1",
            "https://ana@exemplo.com/caminho",
            "86cc6f9b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f",
            "123e4567-e89b-12d3-a456-426614174000",
            "482913",
            "ana.silva+lista@exemplo.com",
            "C:\\Users\\Ana\\Relatorio_2026.docx",
            "sk-learn",
            "let token = next();",
            "password: string;",
            "R$ 1.234,56",
        ] {
            assert!(!found(text), "{text}");
        }
    }
}
