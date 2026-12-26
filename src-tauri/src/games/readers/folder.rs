//! Pastas que a pessoa escolheu e jogos que ela cadastrou à mão.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use super::{gog::arguments, process_of, Found, Game, Launch, Reading};
use crate::games::{CustomGame, GameSource};

const DEPTH: u8 = 2;
/// Uma pasta escolhida por engano não pode virar uma varredura do disco.
const MAX_ENTRIES: usize = 50_000;

pub(super) fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|kind| kind.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

/// Um arquivo que este sistema abre como jogo.
pub(crate) fn playable(path: &Path) -> bool {
    match &*extension(path) {
        "app" => cfg!(target_os = "macos") && path.is_dir(),
        "exe" | "lnk" | "url" => cfg!(not(target_os = "macos")) && path.is_file(),
        _ => false,
    }
}

/// Instaladores e auxiliares que ficam ao lado do jogo.
pub(crate) fn ignored(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    [
        "unins",
        "setup",
        "redist",
        "crash",
        "update",
        "helper",
        "bootstrap",
        "easyanticheat",
        "battleye",
        "beclient",
        "install",
    ]
    .iter()
    .any(|part| name.contains(part))
}

fn launch(path: &Path, args: &str) -> Launch {
    if extension(path) == "exe" {
        Launch::Executable {
            path: path.to_owned(),
            args: arguments(args),
        }
    } else {
        Launch::Open(path.to_owned())
    }
}

fn game(id: String, name: String, source: GameSource, path: &Path, args: &str) -> Game {
    // Um atalho não diz qual programa ele abre.
    let known = matches!(&*extension(path), "exe" | "app");
    Game {
        place: known.then(|| path.to_owned()),
        process: (extension(path) == "exe")
            .then(|| process_of(path))
            .flatten(),
        ..Game::new(id, name, source, launch(path, args))
    }
}

fn scan(folder: &Path, depth: u8, left: &mut usize, found: &mut Found, seen: &mut HashSet<String>) {
    let Ok(entries) = fs::read_dir(folder) else {
        found.unread += 1;
        return;
    };
    for entry in entries.flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let path = entry.path();
        // Um link pode levar para fora da pasta escolhida.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if playable(&path) {
            let text = path.to_string_lossy();
            let id = format!("folder:{}", text.to_ascii_lowercase());
            let name = path.file_stem().and_then(|name| name.to_str());
            if let Some(name) = name.filter(|_| !ignored(&path)) {
                if seen.insert(id.clone()) {
                    let name = name.to_owned();
                    found
                        .games
                        .push(game(id, name, GameSource::Folder, &path, ""));
                }
            }
        } else if kind.is_dir() && depth < DEPTH {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let skip = ["windows", "system32", "node_modules", "temp", "cache"];
            if !name.starts_with('.') && !skip.contains(&&*name) && extension(&path) != "app" {
                scan(&path, depth + 1, left, found, seen);
            }
        }
    }
}

pub(super) fn read(folders: &[PathBuf]) -> Reading {
    let mut found = Found::default();
    let (mut seen, mut left) = (HashSet::new(), MAX_ENTRIES);
    for folder in folders {
        scan(folder, 0, &mut left, &mut found, &mut seen);
    }
    Ok(Some(found))
}

/// Um jogo cadastrado continua na lista mesmo quando o arquivo some, para poder ser removido.
pub(crate) fn manual(custom: &CustomGame) -> Game {
    let path = Path::new(&custom.path);
    let mut game = game(
        custom.id.clone(),
        custom.name.clone(),
        GameSource::Manual,
        path,
        &custom.args,
    );
    if let Some(process) = &custom.process_name {
        game.process = Some(process.to_lowercase());
    }
    game
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_folder_is_read_without_leaving_it() {
        let place = tempfile::tempdir().unwrap();
        let root = place.path().join("Jogos");
        let kind = if cfg!(target_os = "macos") {
            "app"
        } else {
            "exe"
        };
        let put = |relative: &str| {
            let path = root.join(format!("{relative}.{kind}"));
            if kind == "app" {
                fs::create_dir_all(path).unwrap();
            } else {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "").unwrap();
            }
        };
        for name in [
            "Um",
            "a/Dois",
            "a/b/Tres",
            "a/b/c/Fundo",
            "setup",
            "cache/Nada",
            ".x/Nada",
        ] {
            put(name);
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(place.path(), root.join("volta")).unwrap();
        let found = read(&[root.clone(), root.join("a"), place.path().join("falta")])
            .unwrap()
            .unwrap();
        let mut names: Vec<_> = found.games.iter().map(|game| &*game.name).collect();
        names.sort_unstable();
        // A segunda pasta já estava dentro da primeira e não repete nada.
        assert_eq!(names, ["Dois", "Fundo", "Tres", "Um"]);
        assert_eq!(found.unread, 1);
    }

    #[test]
    fn a_registered_game_keeps_its_arguments_and_survives_a_missing_file() {
        let game = manual(&CustomGame {
            id: "manual:1".into(),
            name: "Meu jogo".into(),
            path: "/falta/Jogo.exe".into(),
            args: r#"-a "b c""#.into(),
            process_name: None,
        });
        assert!(matches!(&game.launch, Launch::Executable { args, .. } if args == &["-a", "b c"]));
        assert_eq!(game.process.as_deref(), Some("jogo.exe"));
        assert!(!playable(Path::new("/falta/Jogo.exe")));
    }
}
