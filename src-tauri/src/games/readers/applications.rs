//! macOS: aplicativos cuja categoria declarada, `LSApplicationCategoryType`, é a de um jogo.

use super::{Found, Game, Launch, Reading};
use crate::games::GameSource;

/// As lojas se declaram como jogos, mas não são um.
const STORES: &[&str] = &[
    "com.valvesoftware.steam",
    "com.epicgames.epicgameslauncher",
    "com.gog.galaxy",
    "net.battle.app",
    "com.heroicgameslauncher.hgl",
    "com.codeweavers.crossover",
];

/// `public.app-category.games`, `public.app-category.puzzle-games` e as outras da Apple.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn category(kind: &str) -> bool {
    kind.to_lowercase()
        .strip_prefix("public.app-category.")
        .is_some_and(|kind| kind == "games" || kind.ends_with("-games"))
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn from(
    folders: &[std::path::PathBuf],
    info: impl Fn(&std::path::Path) -> [Option<String>; 4],
) -> Reading {
    let mut found = Found::default();
    let mut seen = std::collections::HashSet::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.take(4_000).flatten() {
            let path = entry.path();
            let bundle = path.extension().is_some_and(|kind| kind == "app")
                && entry.file_type().is_ok_and(|kind| kind.is_dir());
            if !bundle {
                continue;
            }
            let [kind, identifier, shown, name] = info(&path);
            if !kind.as_deref().is_some_and(category) {
                continue;
            }
            let file = path.file_stem().and_then(|name| name.to_str());
            let (Some(identifier), Some(name)) = (
                identifier,
                shown.or(name).or_else(|| file.map(str::to_owned)),
            ) else {
                found.unread += 1;
                continue;
            };
            let identifier = identifier.to_lowercase();
            if STORES.contains(&&*identifier) || !seen.insert(identifier.clone()) {
                continue;
            }
            found.games.push(Game {
                place: Some(path.clone()),
                ..Game::new(
                    format!("app:{identifier}"),
                    name,
                    GameSource::Application,
                    Launch::Open(path),
                )
            });
        }
    }
    Ok(Some(found))
}

#[cfg(target_os = "macos")]
pub(super) fn read() -> Reading {
    let mut folders = vec!["/Applications".into(), "/Applications/Games".into()];
    if let Some(home) = std::env::var_os("HOME") {
        folders.push(std::path::PathBuf::from(home).join("Applications"));
    }
    from(&folders, |bundle| {
        crate::core::bundle::texts(
            bundle,
            [
                c"LSApplicationCategoryType",
                c"CFBundleIdentifier",
                c"CFBundleDisplayName",
                c"CFBundleName",
            ],
        )
    })
}

#[cfg(not(target_os = "macos"))]
pub(super) fn read() -> Reading {
    Ok(None)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_applications_declared_as_games_enter_the_library() {
        let place = tempfile::tempdir().unwrap();
        let bundle = |file: &str, identifier: &str, kind: &str| {
            let contents = place.path().join(file).join("Contents");
            fs::create_dir_all(&contents).unwrap();
            let text = include_str!("samples/Info.plist")
                .replace("com.example.game", identifier)
                .replace("public.app-category.puzzle-games", kind);
            fs::write(contents.join("Info.plist"), text).unwrap();
        };
        bundle(
            "Exemplo.app",
            "com.example.game",
            "public.app-category.puzzle-games",
        );
        bundle(
            "Outro.app",
            "com.example.other",
            "public.app-category.games",
        );
        bundle(
            "Copia.app",
            "com.example.other",
            "public.app-category.games",
        );
        bundle(
            "Editor.app",
            "com.example.editor",
            "public.app-category.developer-tools",
        );
        bundle(
            "Steam.app",
            "com.valvesoftware.steam",
            "public.app-category.games",
        );
        fs::create_dir(place.path().join("Vazio.app")).unwrap();
        let info = |path: &std::path::Path| {
            crate::core::bundle::texts(
                path,
                [
                    c"LSApplicationCategoryType",
                    c"CFBundleIdentifier",
                    c"CFBundleDisplayName",
                    c"CFBundleName",
                ],
            )
        };
        let mut found = from(&[place.path().to_owned(), place.path().join("falta")], info)
            .unwrap()
            .unwrap();
        found.games.sort_by(|a, b| a.id.cmp(&b.id));
        let games: Vec<_> = found
            .games
            .iter()
            .map(|game| (&*game.id, &*game.name))
            .collect();
        assert_eq!(
            games,
            [
                ("app:com.example.game", "Jogo de Exemplo"),
                ("app:com.example.other", "Jogo de Exemplo")
            ]
        );
        assert!(
            matches!(&found.games[0].launch, Launch::Open(path) if path.ends_with("Exemplo.app"))
        );
    }
}
