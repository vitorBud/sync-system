//! O que pode ser sincronizado, decidido pelo nome e pelo conteúdo. As mesmas regras valem para
//! o que sai e para o que chega.

use std::{borrow::Cow, path::Path};

use icu_normalizer::ComposingNormalizerBorrowed;
use serde::{Deserialize, Serialize};

use crate::{clipboard::secrets, storage::place};

/// Pasta do SYNC dentro da pasta sincronizada. Fica no mesmo disco, para que mover um arquivo
/// para a área recuperável seja uma troca de nome, e não uma cópia.
pub(super) const OWN: &str = ".sync-system";

/// Por que um item ficou de fora.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Skip {
    /// Histórico do Git, que só o próprio Git pode transportar.
    Git,
    /// Chaves, senhas e arquivos `.env`. Nunca saem.
    Secret,
    /// Parece ter uma credencial. A pessoa pode liberar este arquivo.
    Suspect,
    /// Ajustes do editor, que podem conter comandos.
    Editor,
    /// Dependências e resultados de compilação, que o projeto cria de novo.
    Generated,
    Link,
    /// O nome não vale nos dois sistemas.
    Name,
    /// Dois nomes que só mudam em maiúsculas ou na forma dos acentos.
    Clash,
    TooLarge,
    TooMany,
    /// Existe só na nuvem. Ler baixaria o arquivo.
    Cloud,
    OtherDisk,
    Unreadable,
}

/// Uma forma só para cada nome com acento.
pub(crate) fn composed(text: &str) -> Cow<'_, str> {
    ComposingNormalizerBorrowed::new_nfc().normalize(text)
}

/// Igual para os nomes que o Windows e o macOS tratam como o mesmo arquivo.
pub(crate) fn key(path: &str) -> String {
    composed(&composed(path).to_lowercase()).into_owned()
}

/// Arquivos do sistema e temporários. Ficam de fora sem aviso.
fn noise(name: &str) -> bool {
    matches!(
        name,
        ".ds_store"
            | "thumbs.db"
            | "desktop.ini"
            | "icon\r"
            | ".spotlight-v100"
            | ".trashes"
            | ".fseventsd"
            | ".temporaryitems"
            | "$recycle.bin"
            | "system volume information"
    ) || name == OWN
        || name.starts_with(".sync-partial-")
        || name.starts_with("~$")
        || name.starts_with("._")
        || [".swp", ".swx", ".tmp", ".crdownload", ".part", ".partial"]
            .iter()
            .any(|end| name.ends_with(end))
}

fn secret(name: &str) -> bool {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    name == ".env"
        || name.starts_with(".env.")
        || name.starts_with(".env-")
        || matches!(
            name,
            ".envrc"
                | ".ssh"
                | ".gnupg"
                | ".aws"
                | ".azure"
                | ".kube"
                | ".docker"
                | ".netrc"
                | "_netrc"
                | ".npmrc"
                | ".pypirc"
                | ".pgpass"
                | ".my.cnf"
                | ".htpasswd"
                | ".git-credentials"
                | "credentials"
                | "keychains"
        )
        || ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"]
            .iter()
            .any(|key| name.starts_with(key))
        || matches!(
            end,
            "env"
                | "pem"
                | "p8"
                | "p12"
                | "pfx"
                | "ppk"
                | "kdb"
                | "kdbx"
                | "jks"
                | "keystore"
                | "ovpn"
                | "keychain"
                | "keychain-db"
        )
        || matches!(stem, "credentials" | "secrets" | "service-account") && data(end)
}

/// Um formato que guarda dados, e não código.
fn data(end: &str) -> bool {
    matches!(
        end,
        "" | "txt"
            | "json"
            | "yml"
            | "yaml"
            | "toml"
            | "ini"
            | "cfg"
            | "conf"
            | "properties"
            | "xml"
            | "csv"
            | "env"
    )
}

fn suspect(name: &str) -> bool {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    // `.key` também é uma apresentação do Keynote.
    end == "key"
        || (data(end) || matches!(end, "md" | "rtf" | "docx" | "xlsx" | "numbers" | "pages"))
            && [
                "password",
                "passwd",
                "senha",
                "secret",
                "segredo",
                "token",
                "credential",
                "credencia",
            ]
            .iter()
            .any(|word| stem.starts_with(word))
}

/// O que o nome de um item, em qualquer nível, já decide. `Ok(None)` pode seguir, e o erro é
/// um item sem interesse, que não entra no aviso.
pub(super) fn by_name(name: &str) -> Result<Option<Skip>, ()> {
    let name = key(name);
    if noise(&name) {
        return Err(());
    }
    Ok(match name.as_str() {
        ".git" => Some(Skip::Git),
        ".vscode" | ".idea" | ".fleet" | ".zed" | ".vs" => Some(Skip::Editor),
        "node_modules" | ".venv" | "__pycache__" | ".gradle" | ".next" | ".nuxt" | ".turbo"
        | ".cache" | ".parcel-cache" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox"
        | "deriveddata" => Some(Skip::Generated),
        name if secret(name) => Some(Skip::Secret),
        _ => None,
    })
}

/// Uma pasta que o projeto cria de novo, com a prova ao lado dela.
pub(super) fn generated(path: &Path) -> bool {
    place::generated(path).is_some()
}

pub(super) fn suspect_name(path: &str) -> bool {
    suspect(&key(path.rsplit('/').next().unwrap_or(path)))
}

/// Um caminho que chegou de outro computador e pode ser usado aqui.
pub(super) fn acceptable(path: &str) -> bool {
    crate::connect::portable_path(path)
        && composed(path) == path
        && path.split('/').all(|part| by_name(part) == Ok(None))
}

/// O que o começo do conteúdo mostra.
pub(super) fn by_content(start: &[u8]) -> Option<Skip> {
    // Um arquivo cortado no meio de um caractere continua sendo texto.
    let text = match std::str::from_utf8(start) {
        Ok(text) => text,
        Err(error) if error.error_len().is_none() => {
            std::str::from_utf8(&start[..error.valid_up_to()]).unwrap_or_default()
        }
        Err(_) => return None,
    };
    if secrets::private_key(text) {
        Some(Skip::Secret)
    } else if secrets::in_source(text) {
        Some(Skip::Suspect)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_name_has_one_key_on_both_systems() {
        assert_eq!(
            key("Relatório/AÇÃO.txt"),
            key("relato\u{301}rio/ac\u{327}a\u{303}o.TXT")
        );
        assert_eq!(composed("a\u{301}"), "á");
        assert_ne!(key("a.txt"), key("b.txt"));
    }

    #[test]
    fn credentials_never_pass_and_code_about_them_does() {
        for name in [
            ".env",
            ".env.local",
            "prod.env",
            ".envrc",
            "id_ed25519",
            "id_rsa.pub",
            "servidor.PEM",
            "Secrets.json",
            "credentials",
            ".npmrc",
            ".ssh",
            "cofre.kdbx",
        ] {
            assert_eq!(by_name(name), Ok(Some(Skip::Secret)), "{name}");
        }
        for name in [
            "secrets.rs",
            "auth",
            "tokens.css",
            "ambiente.ts",
            "history",
            ".gitignore",
            ".github",
        ] {
            assert_eq!(by_name(name), Ok(None), "{name}");
        }
        assert!(suspect_name("notas/Senhas.txt") && suspect_name("chave.key"));
        assert!(!suspect_name("src/token.rs") && !suspect_name("leia.md"));
        assert_eq!(by_name(".git"), Ok(Some(Skip::Git)));
        assert_eq!(by_name(".VSCode"), Ok(Some(Skip::Editor)));
        assert_eq!(by_name(".DS_Store"), Err(()));
        assert_eq!(by_name(OWN), Err(()));
    }

    #[test]
    fn paths_from_another_computer_follow_the_same_rules() {
        for path in [
            "a/.git/config",
            ".git/hooks/post-checkout",
            "../fora",
            "/etc/hosts",
            "a/NUL.txt",
            "a/.env",
            ".sync-system/kept/x",
            ".vscode/tasks.json",
            "cafe\u{301}.txt",
            "a\\b",
        ] {
            assert!(!acceptable(path), "{path}");
        }
        assert!(acceptable("src/módulo/Ação.rs"));
    }

    #[test]
    fn content_with_a_key_is_recognized() {
        let key = ["-----BEGIN ", "PRIVATE KEY-----\nabc"].concat();
        assert_eq!(by_content(key.as_bytes()), Some(Skip::Secret));
        let token = ["const T = \"ghp", "_a1B2c3D4e5a1B2c3D4e5a1B2c3D4e5a1B2\""].concat();
        assert_eq!(by_content(token.as_bytes()), Some(Skip::Suspect));
        assert_eq!(by_content("let senha = ler();".as_bytes()), None);
        assert_eq!(by_content(&[0, 159, 146, 150]), None);
    }
}
