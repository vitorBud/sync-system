//! EA app: o Windows lista o programa e a pasta, e cada pasta traz
//! `__Installer\installerdata.xml` com os identificadores e os títulos.
//!
//! A lista própria do EA app fica criptografada em `ProgramData`. O SYNC não a abre: contornar
//! essa proteção não faz parte do que ele faz.

use std::collections::HashSet;

use quick_xml::{events::Event, Reader};

use super::{main_process, programs::Program, read_text, Found, Game, Launch, Reading};
use crate::games::GameSource;

#[derive(Debug, Default, PartialEq)]
struct Data {
    contents: Vec<String>,
    /// Idioma e título.
    titles: Vec<(String, String)>,
}

/// Lê as duas famílias do arquivo: `DiPManifest`, com `gameTitle`, e `game`, com `title` dentro
/// de `localeInfo`.
fn data(xml: &str) -> Option<Data> {
    let mut reader = Reader::from_str(xml);
    let mut data = Data::default();
    let (mut root, mut depth, mut text) = (false, 0u32, String::new());
    let (mut locale, mut listed) = (String::new(), false);
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                let name = tag.local_name();
                if depth == 0 {
                    root = matches!(name.as_ref(), b"DiPManifest" | b"game");
                }
                match name.as_ref() {
                    b"contentIDs" => listed = true,
                    b"gameTitle" | b"localeInfo" => {
                        locale = tag
                            .try_get_attribute("locale")
                            .ok()?
                            .and_then(|value| value.unescape_value().ok())
                            .unwrap_or_default()
                            .into_owned();
                    }
                    _ => {}
                }
                depth += 1;
                text.clear();
            }
            Event::Text(part) => text.push_str(&part.decode().ok()?),
            Event::GeneralRef(part) => {
                let name = part.decode().ok()?;
                let char = part
                    .resolve_char_ref()
                    .ok()?
                    .map(String::from)
                    .or_else(|| {
                        quick_xml::escape::resolve_predefined_entity(&name).map(str::to_owned)
                    })?;
                text.push_str(&char);
            }
            Event::CData(part) => text.push_str(&String::from_utf8_lossy(&part)),
            Event::End(tag) => {
                depth = depth.checked_sub(1)?;
                let value = text.trim().to_owned();
                match tag.local_name().as_ref() {
                    b"contentIDs" => listed = false,
                    b"contentID" if listed && !value.is_empty() => data.contents.push(value),
                    b"gameTitle" | b"title" if !value.is_empty() => {
                        data.titles.push((locale.clone(), value));
                    }
                    _ => {}
                }
                text.clear();
            }
            Event::Eof => return (root && depth == 0).then_some(data),
            _ => {}
        }
    }
}

/// O título em português do Brasil, em inglês ou o primeiro que houver.
fn title(data: &Data) -> Option<String> {
    ["pt_BR", "en_US"]
        .into_iter()
        .find_map(|wanted| data.titles.iter().find(|(locale, _)| locale == wanted))
        .or_else(|| data.titles.first())
        .map(|(_, title)| title.clone())
}

pub(super) fn read(programs: &[Program]) -> Reading {
    let mut found = Found::default();
    let mut seen = HashSet::new();
    let mut present = false;
    for program in programs {
        // Os jogos da EA comprados na Steam trazem o mesmo arquivo e já aparecem por ela.
        if program.key.starts_with("Steam App ") {
            continue;
        }
        let Some(folder) = &program.folder else {
            continue;
        };
        let file = folder.join("__Installer").join("installerdata.xml");
        if !file.is_file() {
            continue;
        }
        present = true;
        let data = read_text(&file).ok().and_then(|text| data(&text));
        let content = data
            .as_ref()
            .and_then(|data| data.contents.first())
            .filter(|id| {
                id.len() <= 64
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
            });
        let name = data
            .as_ref()
            .and_then(title)
            .or_else(|| program.name.clone());
        let (Some(content), Some(name)) = (content, name) else {
            found.unread += 1;
            continue;
        };
        if !seen.insert(content.clone()) {
            continue;
        }
        found.games.push(Game {
            place: Some(folder.clone()),
            process: main_process(folder),
            size_bytes: program.size_bytes,
            ..Game::new(
                format!("ea:{content}"),
                name,
                GameSource::Ea,
                Launch::Uri(format!("origin2://game/launch?offerIds={content}")),
            )
        });
    }
    Ok((present).then_some(found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    const CURRENT: &str = include_str!("samples/ea_installerdata.xml");
    const OLD: &str = include_str!("samples/ea_installerdata_old.xml");

    fn install(root: &Path, key: &str, bytes: &[u8]) -> Program {
        let folder = root.join(key);
        fs::create_dir_all(folder.join("__Installer")).unwrap();
        fs::write(folder.join("__Installer/installerdata.xml"), bytes).unwrap();
        fs::write(folder.join("Example.exe"), "").unwrap();
        Program {
            key: key.into(),
            name: Some("Nome do Windows".into()),
            folder: Some(folder),
            ..Program::default()
        }
    }

    #[test]
    fn reads_both_families_of_the_file_and_ignores_the_steam_copies() {
        let place = tempfile::tempdir().unwrap();
        let mut old = vec![0xff, 0xfe];
        old.extend(OLD.encode_utf16().flat_map(u16::to_le_bytes));
        let programs = [
            install(place.path(), "{current}", CURRENT.as_bytes()),
            install(place.path(), "{old}", &old),
            install(
                place.path(),
                "Steam App 1",
                CURRENT.replace("1000001", "9").as_bytes(),
            ),
            install(place.path(), "{cut}", &CURRENT.as_bytes()[..120]),
            install(
                place.path(),
                "{strange}",
                CURRENT
                    .replace("1000001", "1&amp;autoDownload=1")
                    .as_bytes(),
            ),
            Program {
                key: "outro".into(),
                ..Program::default()
            },
        ];
        let found = read(&programs).unwrap().unwrap();
        assert_eq!(found.unread, 2);
        let games: Vec<_> = found
            .games
            .iter()
            .map(|game| (&*game.id, &*game.name))
            .collect();
        assert_eq!(
            games,
            [
                ("ea:1000001", "Jogo & Exemplo"),
                ("ea:2000001", "Jogo Antigo")
            ]
        );
        assert_eq!(found.games[0].process.as_deref(), Some("example.exe"));
        assert!(matches!(&found.games[0].launch, Launch::Uri(uri)
            if uri == "origin2://game/launch?offerIds=1000001"));
        assert!(read(&programs[5..]).unwrap().is_none());
    }
}
