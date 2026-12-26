//! Steam: `steamapps/libraryfolders.vdf` diz onde ficam as bibliotecas, e cada
//! `appmanifest_<id>.acf` descreve um jogo. O formato é o mesmo no Windows e no macOS.

use std::{collections::HashSet, fs, path::PathBuf};

use super::{read_text, vdf, Found, Game, Launch, Reading};
use crate::games::{artwork, GameSource};

/// Componentes que a Steam instala junto com os jogos.
const NOT_A_GAME: &[u32] = &[228_980];
/// Bit de `StateFlags` de um jogo instalado por inteiro.
const INSTALLED: u32 = 4;

#[derive(Debug, PartialEq)]
struct Manifest {
    app: u32,
    name: String,
    folder: Option<String>,
    size_bytes: Option<u64>,
    last_played_utc_ms: Option<i64>,
}

enum Entry {
    Game(Manifest),
    /// Um componente, ou um jogo que ainda está baixando.
    Other,
}

fn libraries(text: &str) -> Option<Vec<PathBuf>> {
    let root = vdf::parse(text)?;
    Some(
        root.block("libraryfolders")?
            .blocks()
            .filter_map(|library| library.text("path"))
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .collect(),
    )
}

fn manifest(text: &str) -> Option<Entry> {
    let root = vdf::parse(text)?;
    let state = root.block("AppState")?;
    let (app, name) = (state.number("appid")?, state.text("name")?);
    let whole = state
        .number::<u32>("StateFlags")
        .is_none_or(|flags| flags & INSTALLED != 0);
    if NOT_A_GAME.contains(&app) || name.is_empty() || !whole {
        return Some(Entry::Other);
    }
    Some(Entry::Game(Manifest {
        app,
        name: name.to_owned(),
        // Um nome de pasta, nunca um caminho que saia da biblioteca.
        folder: state
            .text("installdir")
            .filter(|folder| !folder.is_empty() && !folder.contains(['/', '\\']) && *folder != "..")
            .map(str::to_owned),
        size_bytes: state.number("SizeOnDisk").filter(|size| *size > 0),
        last_played_utc_ms: state
            .number::<i64>("LastPlayed")
            .filter(|seconds| *seconds > 0)
            .and_then(|seconds| seconds.checked_mul(1000)),
    }))
}

/// Lê as instalações da Steam nas pastas informadas.
pub(super) fn read(roots: &[PathBuf]) -> Reading {
    let roots: Vec<_> = roots.iter().filter(|root| root.is_dir()).cloned().collect();
    if roots.is_empty() {
        return Ok(None);
    }
    let mut found = Found::default();
    let mut places = roots.clone();
    for root in &roots {
        let file = root.join("steamapps").join("libraryfolders.vdf");
        if !file.exists() {
            continue;
        }
        match read_text(&file).ok().as_deref().and_then(libraries) {
            Some(more) => places.extend(more),
            None => found.unread += 1,
        }
    }
    let mut seen = HashSet::new();
    places.retain(|place| seen.insert(place.canonicalize().unwrap_or_else(|_| place.clone())));

    let mut apps = HashSet::new();
    for steamapps in places.iter().map(|place| place.join("steamapps")) {
        // Uma biblioteca num disco desconectado não esconde as outras.
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            match read_text(&entry.path()).ok().as_deref().and_then(manifest) {
                Some(Entry::Game(game)) if apps.insert(game.app) => {
                    let app = game.app;
                    let (local_cover, cover) = artwork::steam_cover(&app.to_string(), &roots);
                    found.games.push(Game {
                        place: game.folder.map(|name| steamapps.join("common").join(name)),
                        size_bytes: game.size_bytes,
                        last_played_utc_ms: game.last_played_utc_ms,
                        steam_app: Some(app),
                        cover,
                        local_cover,
                        ..Game::new(
                            format!("steam:{app}"),
                            game.name,
                            GameSource::Steam,
                            Launch::Uri(format!("steam://rungameid/{app}")),
                        )
                    });
                }
                Some(_) => {}
                None => found.unread += 1,
            }
        }
    }
    Ok(Some(found))
}

#[cfg(windows)]
pub(super) fn roots() -> Vec<PathBuf> {
    use crate::core::registry::{Key, View};
    let registered = [
        (View::USER, r"Software\Valve\Steam", "SteamPath"),
        (View::MACHINE_32, r"SOFTWARE\Valve\Steam", "InstallPath"),
        (View::MACHINE_64, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ]
    .into_iter()
    .filter_map(|(view, key, value)| Key::open(view, key)?.text(value))
    .map(|path| PathBuf::from(path.replace('/', "\\")));
    let usual = ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join("Steam"));
    let mut roots = Vec::new();
    for root in registered.chain(usual) {
        if root.is_dir() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

#[cfg(target_os = "macos")]
pub(super) fn roots() -> Vec<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support/Steam"))
        .into_iter()
        .collect()
}

/// A instalação comum, a do SteamOS e a do Flatpak. As duas primeiras podem ser a mesma pasta.
#[cfg(target_os = "linux")]
pub(super) fn roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut roots = Vec::new();
    for place in [
        ".local/share/Steam",
        ".steam/steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ] {
        if let Ok(root) = home.join(place).canonicalize() {
            if root.is_dir() && !roots.contains(&root) {
                roots.push(root);
            }
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As chaves e a ordem de um arquivo real, lido num Mac. Os valores são inventados.
    pub(super) const MANIFEST: &str = include_str!("samples/steam_appmanifest.acf");
    const LIBRARIES: &str = include_str!("samples/steam_libraryfolders.vdf");

    #[test]
    fn reads_the_libraries_and_the_games_installed_in_them() {
        let place = tempfile::tempdir().unwrap();
        let (main, other) = (
            place.path().join("Steam"),
            place.path().join("Biblioteca 2"),
        );
        for root in [&main, &other] {
            fs::create_dir_all(root.join("steamapps/common")).unwrap();
        }
        let text = LIBRARIES.replace(
            "/Volumes/Jogos/SteamLibrary",
            &other.to_string_lossy().replace('\\', "\\\\"),
        );
        fs::write(main.join("steamapps/libraryfolders.vdf"), text).unwrap();
        fs::write(main.join("steamapps/appmanifest_1000010.acf"), MANIFEST).unwrap();
        fs::write(
            other.join("steamapps/appmanifest_1000020.acf"),
            MANIFEST
                .replace("1000010", "1000020")
                .replace("Jogo de Exemplo", "Outro Jogo"),
        )
        .unwrap();
        // Baixando pela primeira vez: ainda não dá para jogar.
        fs::write(
            other.join("steamapps/appmanifest_1000030.acf"),
            MANIFEST
                .replace("1000010", "1000030")
                .replace("\"StateFlags\"\t\t\"4\"", "\"StateFlags\"\t\t\"1026\""),
        )
        .unwrap();
        fs::write(
            other.join("steamapps/appmanifest_1000040.acf"),
            "\"AppState\" {",
        )
        .unwrap();

        let found = read(&[main.clone(), place.path().join("não existe")])
            .unwrap()
            .unwrap();
        assert_eq!(found.unread, 1);
        let mut games = found.games;
        games.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<_> = games.iter().map(|game| &*game.id).collect();
        assert_eq!(ids, ["steam:1000010", "steam:1000020"]);
        let game = &games[0];
        // `name` aparece de novo dentro de um bloco e não pode trocar o nome do jogo.
        assert_eq!(game.name, "Jogo de Exemplo");
        assert_eq!(game.size_bytes, Some(7_340_032));
        assert_eq!(game.last_played_utc_ms, Some(1_700_000_000_000));
        assert_eq!(game.steam_app, Some(1_000_010));
        assert_eq!(game.place, Some(main.join("steamapps/common/ExampleGame")));
        assert!(matches!(&game.launch, Launch::Uri(uri) if uri == "steam://rungameid/1000010"));
    }

    #[test]
    fn a_folder_name_cannot_leave_the_library() {
        for folder in ["../../fora", "..", "a\\\\b"] {
            let text = MANIFEST.replace("\"ExampleGame\"", &format!("\"{folder}\""));
            let Some(Entry::Game(game)) = manifest(&text) else {
                panic!("{folder}");
            };
            assert_eq!(game.folder, None);
        }
        let shared = MANIFEST.replace("1000010", "228980");
        assert!(matches!(manifest(&shared), Some(Entry::Other)));
        assert!(manifest("não é um manifesto").is_none());
    }

    #[test]
    fn a_computer_without_steam_is_not_an_error() {
        assert!(read(&[]).unwrap().is_none());
    }
}
