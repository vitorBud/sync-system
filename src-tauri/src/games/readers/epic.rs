//! Epic Games: um arquivo JSON `.item` por instalação, em
//! `ProgramData\Epic\EpicGamesLauncher\Data\Manifests`.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use super::{process_of, read_text, token, Found, Game, Launch, Reading};
use crate::games::{
    artwork::{self, GameCover},
    GameSource,
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    display_name: String,
    app_name: String,
    catalog_namespace: String,
    catalog_item_id: String,
    #[serde(default)]
    install_location: String,
    #[serde(default)]
    install_size: u64,
    #[serde(default)]
    launch_executable: String,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
    #[serde(default)]
    app_categories: Vec<String>,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default)]
    main_game_catalog_namespace: String,
    #[serde(default)]
    vault_thumbnail_url: String,
}

impl Item {
    /// Conteúdo adicional, extensões da Unreal e instalações pela metade ficam de fora.
    fn playable(&self) -> bool {
        let has = |name: &str| self.app_categories.iter().any(|category| category == name);
        !(self.incomplete
            || has("addons") && !has("addons/launchable")
            || has("plugins")
            || has("plugins/engine"))
    }
}

fn game(item: Item) -> Option<Game> {
    let (space, id, app) = (
        &item.catalog_namespace,
        &item.catalog_item_id,
        &item.app_name,
    );
    if ![space, id, app].into_iter().all(|part| token(part)) {
        return None;
    }
    let or = |first: &str, second: &str| {
        if first.trim().is_empty() {
            second
        } else {
            first
        }
        .to_owned()
    };
    let cover = artwork::epic_image_url(&item.vault_thumbnail_url)
        .map(|url| GameCover::Image { url })
        .unwrap_or_else(|| GameCover::Epic {
            title: or(&item.main_game_app_name, &item.display_name),
            namespace: or(&item.main_game_catalog_namespace, space),
        });
    let launch =
        format!("com.epicgames.launcher://apps/{space}%3A{id}%3A{app}?action=launch&silent=true");
    Some(Game {
        place: (!item.install_location.is_empty()).then(|| item.install_location.clone().into()),
        process: process_of(Path::new(&item.launch_executable.replace('\\', "/"))),
        size_bytes: Some(item.install_size).filter(|size| *size > 0),
        cover: Some(cover),
        ..Game::new(
            format!("epic:{app}"),
            item.display_name.trim().to_owned(),
            GameSource::Epic,
            Launch::Uri(launch),
        )
    })
}

pub(super) fn read(manifests: Option<&Path>) -> Reading {
    let Some(folder) = manifests else {
        return Ok(None);
    };
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(problem) if problem.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(problem) => return Err(problem),
    };
    let mut found = Found::default();
    let mut seen = HashSet::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|kind| kind != "item") {
            continue;
        }
        let item = read_text(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Item>(&text).ok());
        match item {
            Some(item) if !item.playable() => {}
            Some(item) => match game(item) {
                // O manifesto pode sobrar depois que a pasta foi apagada à mão.
                Some(game) if game.place.as_ref().is_some_and(|place| !place.is_dir()) => {}
                Some(game) => {
                    if seen.insert(game.id.clone()) {
                        found.games.push(game);
                    }
                }
                None => found.unread += 1,
            },
            None => found.unread += 1,
        }
    }
    Ok(Some(found))
}

pub(super) fn manifests() -> Option<PathBuf> {
    cfg!(windows)
        .then(|| std::env::var_os("ProgramData"))
        .flatten()
        .map(|data| PathBuf::from(data).join(r"Epic\EpicGamesLauncher\Data\Manifests"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEM: &str = include_str!("samples/epic.item");

    fn sample(change: impl FnOnce(&mut serde_json::Value)) -> String {
        let mut item: serde_json::Value = serde_json::from_str(ITEM).unwrap();
        change(&mut item);
        item.to_string()
    }

    #[test]
    fn reads_the_installed_games_and_skips_what_is_not_one() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("Manifests");
        let game = place.path().join("ExampleGame");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir(&game).unwrap();
        let here = |item: &mut serde_json::Value| {
            item["InstallLocation"] = game.to_string_lossy().into();
        };
        let mut files = vec![("jogo", sample(here))];
        files.push(("repetido", sample(here)));
        files.push((
            "apagado",
            sample(|item| {
                item["AppName"] = "Apagado".into();
                item["InstallLocation"] = "/não/existe".into();
            }),
        ));
        files.push((
            "extra",
            sample(|item| {
                here(item);
                item["AppName"] = "Extra".into();
                item["AppCategories"] = serde_json::json!(["addons"]);
            }),
        ));
        files.push((
            "extra-jogável",
            sample(|item| {
                here(item);
                item["AppName"] = "Expansao".into();
                item["DisplayName"] = "Expansão Jogável".into();
                item["AppCategories"] = serde_json::json!(["addons", "addons/launchable"]);
            }),
        ));
        files.push((
            "baixando",
            sample(|item| {
                here(item);
                item["AppName"] = "Baixando".into();
                item["bIsIncompleteInstall"] = true.into();
            }),
        ));
        // Um texto que tentaria trocar o endereço de abertura.
        files.push((
            "estranho",
            sample(|item| {
                here(item);
                item["AppName"] = "x?action=uninstall".into();
            }),
        ));
        files.push(("cortado", ITEM[..200].to_owned()));
        for (name, text) in files {
            fs::write(folder.join(name).with_extension("item"), text).unwrap();
        }
        fs::write(folder.join("outro.txt"), "nada").unwrap();

        let mut found = read(Some(&folder)).unwrap().unwrap();
        found.games.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<_> = found.games.iter().map(|game| &*game.id).collect();
        assert_eq!(ids, ["epic:ExampleApp", "epic:Expansao"]);
        assert_eq!(found.unread, 2);
        let read = &found.games[0];
        assert_eq!(read.name, "Jogo de Exemplo");
        assert_eq!(
            read.process.as_deref(),
            Some("examplegame-win64-shipping.exe")
        );
        assert_eq!(read.size_bytes, Some(5_368_709_120));
        assert_eq!(read.place.as_deref(), Some(&*game));
        assert!(matches!(&read.launch, Launch::Uri(uri) if uri ==
            "com.epicgames.launcher://apps/examplenamespace%3Aexampleitem%3AExampleApp?action=launch&silent=true"));
        assert!(
            matches!(&read.cover, Some(GameCover::Epic { namespace, .. }) if namespace == "examplenamespace")
        );
    }

    #[test]
    fn a_computer_without_the_launcher_is_not_an_error() {
        assert!(super::read(None).unwrap().is_none());
        assert!(super::read(Some(Path::new("/não/existe")))
            .unwrap()
            .is_none());
    }
}
