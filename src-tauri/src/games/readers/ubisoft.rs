//! Ubisoft Connect: `SOFTWARE\Ubisoft\Launcher\Installs\<id>` guarda só a pasta. O nome vem da
//! lista de programas do Windows, na chave `Uplay Install <id>`, ou da pasta.

use std::{collections::HashSet, path::PathBuf};

use super::{main_process, programs::Program, Found, Game, Launch, Reading};
use crate::games::GameSource;

/// O número do jogo e o valor `InstallDir`.
pub(super) type Entry = (String, Option<PathBuf>);

pub(super) fn read(entries: Option<Vec<Entry>>, programs: &[Program]) -> Reading {
    let Some(entries) = entries else {
        return Ok(None);
    };
    let mut found = Found::default();
    let mut seen = HashSet::new();
    for (id, folder) in entries {
        let number = !id.is_empty() && id.len() <= 10 && id.bytes().all(|b| b.is_ascii_digit());
        let Some(folder) = folder.filter(|_| number) else {
            found.unread += 1;
            continue;
        };
        // A chave continua lá depois que a pasta é apagada à mão.
        if !folder.is_dir() || !seen.insert(id.clone()) {
            continue;
        }
        let key = format!("Uplay Install {id}");
        let program = programs.iter().find(|program| program.key == key);
        let name = program
            .and_then(|program| program.name.clone())
            .or_else(|| folder.file_name()?.to_str().map(str::to_owned));
        let Some(name) = name else {
            found.unread += 1;
            continue;
        };
        found.games.push(Game {
            process: main_process(&folder),
            place: Some(folder),
            size_bytes: program.and_then(|program| program.size_bytes),
            ..Game::new(
                format!("ubisoft:{id}"),
                name,
                GameSource::Ubisoft,
                Launch::Uri(format!("uplay://launch/{id}/0")),
            )
        });
    }
    Ok(Some(found))
}

#[cfg(windows)]
pub(super) fn registered() -> Option<Vec<Entry>> {
    use crate::core::registry::{Key, View};
    let groups: Vec<_> = [View::MACHINE_32, View::MACHINE_64]
        .into_iter()
        .filter_map(|view| Key::open(view, r"SOFTWARE\Ubisoft\Launcher\Installs"))
        .collect();
    (!groups.is_empty()).then(|| {
        groups
            .iter()
            .flat_map(|group| group.children(2_000))
            .map(|(id, key)| {
                let folder = key.text("InstallDir");
                (
                    id,
                    folder.map(|path| PathBuf::from(path.replace('/', "\\"))),
                )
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

    #[test]
    fn names_come_from_windows_and_then_from_the_folder() {
        let place = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let path = place.path().join(name);
            fs::create_dir(&path).unwrap();
            path
        };
        let (first, second) = (folder("EXAMPLE"), folder("Outro Jogo"));
        for file in [
            "UbisoftGameLauncherInstaller.exe",
            "example.exe",
            "unins000.exe",
        ] {
            fs::write(first.join(file), "").unwrap();
        }
        let programs = [Program {
            key: "Uplay Install 720".into(),
            name: Some("Jogo de Exemplo".into()),
            size_bytes: Some(2048),
            ..Program::default()
        }];
        let found = read(
            Some(vec![
                ("720".into(), Some(first)),
                ("10".into(), Some(second)),
                ("11".into(), Some(place.path().join("apagado"))),
                ("12".into(), None),
                ("7/../1".into(), Some(place.path().to_owned())),
            ]),
            &programs,
        )
        .unwrap()
        .unwrap();
        assert_eq!(found.unread, 2);
        let games: Vec<_> = found
            .games
            .iter()
            .map(|game| (&*game.id, &*game.name))
            .collect();
        assert_eq!(
            games,
            [
                ("ubisoft:720", "Jogo de Exemplo"),
                ("ubisoft:10", "Outro Jogo")
            ]
        );
        assert_eq!(found.games[0].size_bytes, Some(2048));
        assert_eq!(found.games[0].process.as_deref(), Some("example.exe"));
        assert!(
            matches!(&found.games[0].launch, Launch::Uri(uri) if uri == "uplay://launch/720/0")
        );
        assert!(read(None, &programs).unwrap().is_none());
    }
}
