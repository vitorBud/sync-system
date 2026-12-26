//! Xbox e Game Pass: cada disco pode ter `XboxGames` ou um `.GamingRoot` que aponta outra
//! pasta, e cada jogo traz `Content\MicrosoftGame.Config`.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use quick_xml::{
    events::{BytesStart, Event},
    Reader,
};

use super::{inside, process_of, read_bytes, read_text, Found, Game, Launch, Reading};
use crate::games::{artwork, GameSource};

/// `RGBX`, a quantidade de pastas e cada uma em UTF-16, terminada por zero.
fn gaming_root(bytes: &[u8]) -> Option<Vec<String>> {
    let rest = bytes.strip_prefix(b"RGBX")?;
    let (count, rest) = rest.split_first_chunk::<4>()?;
    let count = u32::from_le_bytes(*count);
    if count > 64 {
        return None;
    }
    let units: Vec<_> = rest
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let folders: Vec<_> = units
        .split(|unit| *unit == 0)
        .take(count as usize)
        .map(|name| String::from_utf16(name).ok())
        .collect::<Option<_>>()?;
    (folders.len() == count as usize).then_some(folders)
}

#[derive(Default)]
struct Config {
    identity: Option<String>,
    name: Option<String>,
    program: Option<String>,
    logos: Vec<String>,
}

fn config(xml: &str) -> Option<Config> {
    let mut config = Config::default();
    let mut reader = Reader::from_str(xml);
    let attribute = |tag: &BytesStart<'_>, name: &str| -> Option<String> {
        let value = tag.try_get_attribute(name).ok()??;
        let value = value
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .ok()?
            .trim()
            .to_owned();
        (!value.is_empty()).then_some(value)
    };
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) => match tag.local_name().as_ref() {
                "Identity" => config.identity = attribute(&tag, "Name"),
                // O primeiro programa é o jogo.
                "Executable" if config.program.is_none() => {
                    config.program = attribute(&tag, "Name");
                }
                "ShellVisuals" => {
                    config.name = attribute(&tag, "DefaultDisplayName");
                    config.logos = ["Square480x480Logo", "Square150x150Logo", "StoreLogo"]
                        .into_iter()
                        .filter_map(|key| attribute(&tag, key))
                        .collect();
                }
                _ => {}
            },
            Event::Eof => return Some(config),
            _ => {}
        }
    }
}

fn game(folder: &Path) -> Option<Game> {
    let content = folder.join("Content");
    let config = config(&read_text(&content.join("MicrosoftGame.Config")).ok()?)?;
    let name = config
        .name
        // Um texto que só o Windows sabe traduzir. A pasta tem o nome do jogo.
        .filter(|name| !name.starts_with("ms-resource:"))
        .or_else(|| folder.file_name()?.to_str().map(str::to_owned))?;
    let program = config.program.as_deref();
    let helper = content.join("gamelaunchhelper.exe");
    let path = if helper.is_file() {
        helper
    } else {
        inside(&content, program?).filter(|path| path.is_file())?
    };
    Some(Game {
        place: Some(content.clone()),
        process: program.and_then(|name| process_of(Path::new(&name.replace('\\', "/")))),
        local_cover: config
            .logos
            .iter()
            .find_map(|logo| artwork::package_image(&content, &logo.replace('\\', "/"))),
        ..Game::new(
            format!("xbox:{}", config.identity.as_deref().unwrap_or(&name)),
            name,
            GameSource::Xbox,
            Launch::Executable {
                path,
                args: Vec::new(),
            },
        )
    })
}

pub(super) fn read(drives: &[PathBuf]) -> Reading {
    let mut found = Found::default();
    let mut folders = Vec::new();
    for drive in drives {
        folders.push(drive.join("XboxGames"));
        let file = drive.join(".GamingRoot");
        if file.is_file() {
            match read_bytes(&file).ok().as_deref().and_then(gaming_root) {
                Some(more) => folders.extend(more.iter().filter_map(|name| inside(drive, name))),
                None => found.unread += 1,
            }
        }
    }
    folders.retain(|folder| folder.is_dir());
    if folders.is_empty() && found.unread == 0 {
        return Ok(None);
    }
    let mut seen = HashSet::new();
    for folder in folders {
        let Ok(entries) = fs::read_dir(&folder) else {
            found.unread += 1;
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if !path.join("Content").join("MicrosoftGame.Config").is_file() {
                continue;
            }
            match game(&path) {
                Some(game) => {
                    if seen.insert(game.id.clone()) {
                        found.games.push(game);
                    }
                }
                None => found.unread += 1,
            }
        }
    }
    Ok(Some(found))
}

pub(super) fn drives() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    (b'C'..=b'Z')
        .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
        .filter(|drive| drive.exists())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!("samples/MicrosoftGame.Config");

    fn root(folders: &[&str]) -> Vec<u8> {
        let mut bytes = b"RGBX".to_vec();
        bytes.extend((folders.len() as u32).to_le_bytes());
        for folder in folders {
            bytes.extend(folder.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        bytes
    }

    #[test]
    fn finds_the_games_in_the_default_and_in_the_chosen_folder() {
        let drive = tempfile::tempdir().unwrap();
        let install = |folder: &str, name: &str, text: &str| {
            let content = drive.path().join(folder).join(name).join("Content");
            fs::create_dir_all(&content).unwrap();
            fs::write(content.join("MicrosoftGame.Config"), text).unwrap();
            fs::write(content.join("ExampleGame.exe"), "").unwrap();
            content
        };
        let content = install("XboxGames", "Jogo de Exemplo", CONFIG);
        fs::write(content.join("GraphicsLogo.png"), "").unwrap();
        let translated = CONFIG
            .replace("Example.Game", "Example.Other")
            .replace("Jogo &amp; Exemplo", "ms-resource:AppName");
        install("Outros/Jogos", "Pasta Escolhida", &translated);
        install("XboxGames", "Cortado", &CONFIG[..CONFIG.len() / 2]);
        fs::write(drive.path().join(".GamingRoot"), root(&[r"Outros\Jogos"])).unwrap();

        let mut found = read(&[drive.path().to_owned()]).unwrap().unwrap();
        found.games.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(found.unread, 1);
        let games: Vec<_> = found
            .games
            .iter()
            .map(|game| (&*game.id, &*game.name))
            .collect();
        assert_eq!(
            games,
            [
                ("xbox:Example.Game", "Jogo & Exemplo"),
                ("xbox:Example.Other", "Pasta Escolhida")
            ]
        );
        assert_eq!(found.games[0].process.as_deref(), Some("examplegame.exe"));
        assert!(found.games[0].local_cover.is_some());
    }

    #[test]
    fn a_gaming_root_that_lies_is_refused() {
        assert_eq!(
            gaming_root(&root(&["A", "B"])),
            Some(vec!["A".into(), "B".into()])
        );
        assert_eq!(gaming_root(b"RGBX\x05\0\0\0A\0\0\0"), None);
        assert_eq!(gaming_root(b"RGBX\xff\xff\xff\xff"), None);
        assert_eq!(gaming_root(b"XboxGames"), None);
        assert!(read(&[]).unwrap().is_none());
    }
}
