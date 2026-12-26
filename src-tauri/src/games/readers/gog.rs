//! GOG: cada jogo tem uma chave em `SOFTWARE\GOG.com\Games`, com ou sem o GOG Galaxy, e um
//! `goggame-<id>.info` em JSON na pasta dele.

use std::{collections::HashSet, path::PathBuf};

use serde::Deserialize;

use super::{inside, process_of, read_text, Found, Game, Launch, Reading};
use crate::games::GameSource;

/// Os valores de uma chave. `parent` é o jogo a que um conteúdo adicional pertence.
#[derive(Clone, Debug, Default)]
pub(super) struct Entry {
    pub(super) id: String,
    pub(super) name: Option<String>,
    pub(super) folder: Option<PathBuf>,
    pub(super) program: Option<PathBuf>,
    pub(super) parent: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    #[serde(default)]
    root_game_id: String,
    #[serde(default)]
    play_tasks: Vec<Task>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    #[serde(default)]
    is_primary: bool,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    arguments: String,
}

enum Outcome {
    Game(Box<Game>),
    Other,
    Unread,
}

fn game(entry: Entry) -> Outcome {
    if entry.id.is_empty() || !entry.id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Outcome::Unread;
    }
    if entry.parent.is_some_and(|parent| !parent.is_empty()) {
        return Outcome::Other;
    }
    let (Some(name), Some(folder)) = (entry.name, entry.folder) else {
        return Outcome::Unread;
    };
    if !folder.is_dir() {
        return Outcome::Other;
    }
    let file = folder.join(format!("goggame-{}.info", entry.id));
    let info = match file.exists().then(|| read_text(&file)) {
        None => None,
        Some(text) => match text
            .ok()
            .and_then(|text| serde_json::from_str::<Info>(&text).ok())
        {
            Some(info) => Some(info),
            None => return Outcome::Unread,
        },
    };
    if info
        .as_ref()
        .is_some_and(|info| !info.root_game_id.is_empty() && info.root_game_id != entry.id)
    {
        return Outcome::Other;
    }
    let task = info.as_ref().and_then(|info| {
        let mut files = info
            .play_tasks
            .iter()
            .filter(|task| task.kind == "FileTask");
        files
            .clone()
            .find(|task| task.is_primary)
            .or_else(|| files.next())
    });
    let (path, args) = match task {
        Some(task) => (inside(&folder, &task.path), arguments(&task.arguments)),
        None => (
            entry.program.filter(|path| path.starts_with(&folder)),
            Vec::new(),
        ),
    };
    let Some(path) = path.filter(|path| path.is_file()) else {
        return Outcome::Unread;
    };
    Outcome::Game(Box::new(Game {
        process: process_of(&path),
        place: Some(folder),
        ..Game::new(
            format!("gog:{}", entry.id),
            name,
            GameSource::Gog,
            Launch::Executable { path, args },
        )
    }))
}

/// Separa por espaços, respeitando aspas.
pub(super) fn arguments(text: &str) -> Vec<String> {
    let (mut args, mut current, mut quoted, mut open) = (Vec::new(), String::new(), false, false);
    for char in text.chars() {
        match char {
            '"' => (quoted, open) = (!quoted, true),
            char if char.is_whitespace() && !quoted => {
                if open {
                    args.push(std::mem::take(&mut current));
                }
                open = false;
            }
            char => {
                current.push(char);
                open = true;
            }
        }
    }
    if open {
        args.push(current);
    }
    args
}

/// `None` em `entries` quer dizer que a GOG nunca instalou nada aqui.
pub(super) fn read(entries: Option<Vec<Entry>>) -> Reading {
    let Some(entries) = entries else {
        return Ok(None);
    };
    let mut found = Found::default();
    let mut seen = HashSet::new();
    for entry in entries {
        if !seen.insert(entry.id.clone()) {
            continue;
        }
        match game(entry) {
            Outcome::Game(game) => found.games.push(*game),
            Outcome::Other => {}
            Outcome::Unread => found.unread += 1,
        }
    }
    Ok(Some(found))
}

#[cfg(windows)]
pub(super) fn registered() -> Option<Vec<Entry>> {
    use crate::core::registry::{Key, View};
    let groups: Vec<_> = [View::MACHINE_32, View::MACHINE_64]
        .into_iter()
        .filter_map(|view| Key::open(view, r"SOFTWARE\GOG.com\Games"))
        .collect();
    (!groups.is_empty()).then(|| {
        groups
            .iter()
            .flat_map(|group| group.children(2_000))
            .map(|(id, key)| Entry {
                id,
                name: key.text("gameName"),
                folder: key.text("path").map(PathBuf::from),
                program: key.text("exe").map(PathBuf::from),
                parent: key.text("dependsOn"),
            })
            .collect()
    })
}

#[cfg(not(windows))]
pub(super) fn registered() -> Option<Vec<Entry>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const INFO: &str = include_str!("samples/goggame.info");

    #[test]
    fn opens_the_main_task_and_leaves_the_extras_out() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("Jogo de Exemplo");
        fs::create_dir_all(folder.join("bin/x64")).unwrap();
        fs::write(folder.join("bin/x64/example.exe"), "").unwrap();
        fs::write(folder.join("launcher.exe"), "").unwrap();
        fs::write(folder.join("goggame-1000000001.info"), INFO).unwrap();
        // Um conteúdo adicional tem o próprio arquivo, com o jogo principal em `rootGameId`.
        fs::write(folder.join("goggame-1000000002.info"), INFO).unwrap();
        fs::write(folder.join("goggame-1000000005.info"), "{").unwrap();
        let entry = |id: &str| Entry {
            id: id.into(),
            name: Some("Jogo de Exemplo".into()),
            folder: Some(folder.clone()),
            ..Entry::default()
        };
        let found = read(Some(vec![
            entry("1000000001"),
            entry("1000000001"),
            entry("1000000002"),
            Entry {
                parent: Some("1000000001".into()),
                ..entry("1000000003")
            },
            // Uma versão antiga, sem o arquivo de informações.
            Entry {
                program: Some(folder.join("launcher.exe")),
                ..entry("1000000004")
            },
            entry("1000000005"),
            Entry {
                program: Some(place.path().join("fora.exe")),
                ..entry("1000000006")
            },
            Entry {
                folder: Some(place.path().join("removido")),
                ..entry("1000000007")
            },
            entry("..\\x"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(found.unread, 3);
        let ids: Vec<_> = found.games.iter().map(|game| &*game.id).collect();
        assert_eq!(ids, ["gog:1000000001", "gog:1000000004"]);
        let Launch::Executable { path, args } = &found.games[0].launch else {
            panic!("abertura inesperada");
        };
        assert_eq!(path, &folder.join("bin/x64/example.exe"));
        assert_eq!(args, &["-lang", "pt BR"]);
        assert_eq!(found.games[0].process.as_deref(), Some("example.exe"));
        assert!(read(None).unwrap().is_none());
    }

    #[test]
    fn quotes_keep_an_argument_together() {
        assert_eq!(
            arguments(r#" -a "b c"  d"e f" "" "#),
            ["-a", "b c", "de f", ""]
        );
        assert!(arguments("  ").is_empty());
    }
}
