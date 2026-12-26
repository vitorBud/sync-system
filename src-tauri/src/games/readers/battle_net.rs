//! Battle.net: os jogos aparecem na lista de programas do Windows, com `--uid=` no comando de
//! desinstalação. O cliente abre cada um pelo código do produto.

use std::collections::HashSet;

use super::{main_process, programs::Program, Found, Game, Launch, Reading};
use crate::games::GameSource;

/// Começo do `uid` e código de abertura. Um `uid` leva sufixos de idioma ou de região.
const PRODUCTS: &[(&str, &str)] = &[
    ("anbs", "ANBS"),
    ("aqua", "AQUA"),
    ("aris", "ARIS"),
    ("arkansas", "ARK"),
    ("auks", "AUKS"),
    ("d1", "D1"),
    ("diablo3", "D3"),
    ("fen", "Fen"),
    ("fore", "FORE"),
    ("gryphon", "GRY"),
    ("heroes", "Hero"),
    ("hs_beta", "WTCG"),
    ("lazarus", "LAZR"),
    ("libra", "LBRA"),
    ("odin", "ODIN"),
    ("osi", "OSI"),
    ("pinta", "PNTA"),
    ("prometheus", "Pro"),
    ("rtro", "RTRO"),
    ("s1", "S1"),
    ("s2", "S2"),
    ("scorpio", "SCOR"),
    ("viper", "VIPR"),
    ("w1", "W1"),
    ("w1r", "W1R"),
    ("w2", "W2"),
    ("w2r", "W2R"),
    ("w3", "W3"),
    ("wlby", "WLBY"),
    ("wow", "WoW"),
    ("zeus", "ZEUS"),
];

/// O `uid` de um comando do desinstalador da Blizzard, em minúsculas.
fn uid(command: &str) -> Option<String> {
    let command = command.to_lowercase();
    let (before, rest) = command.split_once("--uid=")?;
    if !before.contains("battle.net") {
        return None;
    }
    let uid = rest.split([' ', '"']).next()?;
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-');
    ((1..=64).contains(&uid.len()) && uid.bytes().all(plain)).then(|| uid.to_owned())
}

/// O produto mais específico: `w1r` não é `w1`.
fn product(uid: &str) -> Option<&'static str> {
    PRODUCTS
        .iter()
        .filter(|(prefix, _)| uid.starts_with(prefix))
        .max_by_key(|(prefix, _)| prefix.len())
        .map(|(_, code)| *code)
}

pub(super) fn read(programs: &[Program]) -> Reading {
    let entries: Vec<_> = programs
        .iter()
        .filter_map(|program| Some((uid(program.uninstall.as_deref()?)?, program)))
        .collect();
    if entries.is_empty() {
        return Ok(None);
    }
    let own = |uid: &str| uid.starts_with("battle.net") || uid.starts_with("agent");
    let client = entries
        .iter()
        .filter(|(uid, _)| own(uid))
        .find_map(|(_, program)| program.folder.as_ref())
        .map(|folder| folder.join("Battle.net.exe"))
        .filter(|path| path.is_file());
    let mut found = Found::default();
    let mut seen = HashSet::new();
    for (uid, program) in &entries {
        if own(uid) {
            continue;
        }
        let (Some(name), Some(folder)) = (&program.name, &program.folder) else {
            found.unread += 1;
            continue;
        };
        if !folder.is_dir() || !seen.insert(uid) {
            continue;
        }
        // Sem o cliente não há como abrir o jogo.
        let Some(client) = &client else {
            found.unread += 1;
            continue;
        };
        found.games.push(Game {
            place: Some(folder.clone()),
            process: main_process(folder),
            size_bytes: program.size_bytes,
            ..Game::new(
                format!("battlenet:{uid}"),
                name.clone(),
                GameSource::BattleNet,
                Launch::Executable {
                    path: client.clone(),
                    // Um produto novo abre só o cliente.
                    args: product(uid)
                        .map(|code| format!("--exec=launch {code}"))
                        .into_iter()
                        .collect(),
                },
            )
        });
    }
    Ok(Some(found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// O formato do comando que o Windows guarda.
    fn command(uid: &str) -> Option<String> {
        Some(format!(
            r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=ptBR --uid={uid} --displayname="Exemplo""#
        ))
    }

    #[test]
    fn opens_each_product_through_the_client() {
        let place = tempfile::tempdir().unwrap();
        let program = |folder: &str, uid: &str, name: &str| {
            let folder = place.path().join(folder);
            fs::create_dir_all(&folder).unwrap();
            Program {
                key: name.into(),
                name: Some(name.into()),
                folder: Some(folder),
                uninstall: command(uid),
                ..Program::default()
            }
        };
        let programs = [
            program("client", "battle.net", "Battle.net"),
            program("w1r", "w1r_ptbr", "Warcraft Remasterizado"),
            program("new", "produto_novo", "Jogo Novo"),
            Program {
                folder: Some(place.path().join("x")),
                ..program("gone", "s2", "Apagado")
            },
            Program {
                name: None,
                ..program("odd", "fen", "x")
            },
            Program {
                uninstall: Some("MsiExec.exe --uid=wow".into()),
                ..program("msi", "wow", "Outro")
            },
        ];
        // Sem o cliente nada pode ser aberto.
        let found = read(&programs).unwrap().unwrap();
        assert_eq!((found.games.len(), found.unread), (0, 3));

        let client = place.path().join("client/Battle.net.exe");
        fs::write(&client, "").unwrap();
        let found = read(&programs).unwrap().unwrap();
        assert_eq!(found.unread, 1);
        let opens: Vec<_> = found
            .games
            .iter()
            .map(|game| match &game.launch {
                Launch::Executable { path, args } if *path == client => (&*game.id, args.clone()),
                _ => panic!("abertura inesperada"),
            })
            .collect();
        assert_eq!(
            opens,
            [
                ("battlenet:w1r_ptbr", vec!["--exec=launch W1R".to_owned()]),
                ("battlenet:produto_novo", vec![]),
            ]
        );
        assert!(read(&programs[5..]).unwrap().is_none());
    }

    #[test]
    fn the_uid_is_taken_only_from_a_blizzard_command() {
        assert_eq!(uid(&command("Fen").unwrap()).as_deref(), Some("fen"));
        assert_eq!(uid("Battle.net --uid=a&b x"), None);
        assert_eq!(uid("Battle.net --uid="), None);
        assert_eq!(product("s2_ptbr"), Some("S2"));
        assert_eq!(product("nada"), None);
    }
}
