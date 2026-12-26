//! Um leitor por plataforma. Cada um roda isolado: um arquivo que não dá para ler conta como
//! não lido, e a falha de uma plataforma não esconde as outras.

mod applications;
mod battle_net;
mod ea;
mod epic;
mod folder;
mod gog;
mod programs;
mod steam;
mod ubisoft;
mod vdf;
mod xbox;

use std::{
    fs::File,
    io::{self, Read},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Component, Path, PathBuf},
};

use serde::Serialize;

use super::{artwork::GameCover, GameSource};
pub(super) use folder::{ignored, manual, playable};

/// Um manifesto de verdade tem poucos kilobytes.
const LARGEST_FILE: u64 = 4 * 1024 * 1024;

/// Um jogo instalado neste computador.
#[derive(Clone, Debug)]
pub(crate) struct Game {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) source: GameSource,
    pub(super) launch: Launch,
    /// Pasta da instalação, ou o próprio programa quando só ele é conhecido.
    pub(super) place: Option<PathBuf>,
    pub(super) process: Option<String>,
    /// Tamanho e última vez, segundo a plataforma. `None` quando ela não informa.
    pub(super) size_bytes: Option<u64>,
    pub(super) last_played_utc_ms: Option<i64>,
    pub(super) steam_app: Option<u32>,
    pub(super) cover: Option<GameCover>,
    pub(super) local_cover: Option<PathBuf>,
}

impl Game {
    fn new(id: String, name: String, source: GameSource, launch: Launch) -> Self {
        Self {
            id,
            name,
            source,
            launch,
            place: None,
            process: None,
            size_bytes: None,
            last_played_utc_ms: None,
            steam_app: None,
            cover: None,
            local_cover: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Launch {
    Uri(String),
    Executable { path: PathBuf, args: Vec<String> },
    Open(PathBuf),
}

#[derive(Debug, Default)]
struct Found {
    games: Vec<Game>,
    /// Itens que existem, mas não puderam ser entendidos.
    unread: u32,
}

/// `None` quando a plataforma não está neste computador.
type Reading = io::Result<Option<Found>>;

/// O que aconteceu com cada plataforma, para a tela não confundir falha com ausência.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shelf {
    pub(super) source: GameSource,
    pub(super) games: u32,
    pub(super) unread: u32,
    pub(super) failed: bool,
}

fn isolated(source: GameSource, read: impl FnOnce() -> Reading) -> Option<(Vec<Game>, Shelf)> {
    let shelf = |games: usize, unread, failed| Shelf {
        source,
        games: games as u32,
        unread,
        failed,
    };
    match catch_unwind(AssertUnwindSafe(read)) {
        Ok(Ok(None)) => None,
        Ok(Ok(Some(mut found))) => {
            found.games.retain(|game| clean(&game.name));
            let report = shelf(found.games.len(), found.unread, false);
            Some((found.games, report))
        }
        Ok(Err(_)) | Err(_) => Some((Vec::new(), shelf(0, 0, true))),
    }
}

/// Lê tudo o que está neste computador.
pub(super) fn all(folders: &[PathBuf]) -> (Vec<Game>, Vec<Shelf>) {
    let programs = programs::installed();
    let mut readings = vec![
        isolated(GameSource::Steam, || steam::read(&steam::roots())),
        isolated(GameSource::Epic, || {
            epic::read(epic::manifests().as_deref())
        }),
        isolated(GameSource::Xbox, || xbox::read(&xbox::drives())),
        isolated(GameSource::Gog, || gog::read(gog::registered())),
        isolated(GameSource::Ubisoft, || {
            ubisoft::read(ubisoft::registered(), &programs)
        }),
        isolated(GameSource::Ea, || ea::read(&programs)),
        isolated(GameSource::BattleNet, || battle_net::read(&programs)),
        isolated(GameSource::Application, applications::read),
    ];
    if !folders.is_empty() {
        readings.push(isolated(GameSource::Folder, || folder::read(folders)));
    }
    let mut games = Vec::new();
    let mut shelves = Vec::new();
    for (found, shelf) in readings.into_iter().flatten() {
        games.extend(found);
        shelves.push(shelf);
    }
    (games, shelves)
}

/// Um nome que cabe na tela e não esconde nem inverte texto.
pub(super) fn clean(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 200
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(LARGEST_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

/// UTF-8, ou UTF-16 com a marca no começo.
fn decode(bytes: &[u8]) -> Option<String> {
    let units = |rest: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<_> = rest
            .chunks_exact(2)
            .map(|pair| read([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => units(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => units(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => std::str::from_utf8(rest).ok().map(str::to_owned),
        _ => std::str::from_utf8(bytes).ok().map(str::to_owned),
    }
}

fn read_text(path: &Path) -> io::Result<String> {
    decode(&read_bytes(path)?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// Junta um caminho de manifesto à pasta do jogo. Os manifestos usam `\` e nunca podem sair dela.
fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative: PathBuf = relative
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let plain = relative.components().all(
        |part| matches!(part, Component::Normal(name) if !name.to_string_lossy().contains(':')),
    );
    (plain && !relative.as_os_str().is_empty()).then(|| root.join(relative))
}

/// Identificador que entra num endereço de abertura sem precisar de escape.
fn token(text: &str) -> bool {
    (1..=128).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// O nome do programa, em minúsculas, como a lista de processos o mostra.
fn process_of(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_str()?.to_lowercase())
}

/// O primeiro programa da pasta que não é instalador nem auxiliar.
fn main_process(folder: &Path) -> Option<String> {
    let mut programs: Vec<_> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| folder::extension(path) == "exe" && !ignored(path) && path.is_file())
        .collect();
    programs.sort();
    process_of(programs.first()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_platform_failing_never_hides_the_others() {
        let fine = isolated(GameSource::Steam, || {
            let game = |name: &str| {
                Game::new(
                    name.into(),
                    name.into(),
                    GameSource::Steam,
                    Launch::Uri(String::new()),
                )
            };
            Ok(Some(Found {
                games: vec![game("Jogo"), game("ruim\u{202e}"), game(" ")],
                unread: 2,
            }))
        })
        .unwrap();
        assert_eq!((fine.0.len(), fine.1.unread, fine.1.failed), (1, 2, false));
        let broken = isolated(GameSource::Epic, || {
            Err(io::ErrorKind::PermissionDenied.into())
        });
        assert!(broken.unwrap().1.failed);
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let crashed = isolated(GameSource::Gog, || panic!("leitor com defeito"));
        std::panic::set_hook(hook);
        assert!(crashed.unwrap().1.failed);
        assert!(isolated(GameSource::Ea, || Ok(None)).is_none());
    }

    #[test]
    fn a_manifest_path_stays_inside_the_game() {
        let root = Path::new("jogo");
        assert_eq!(
            inside(root, r"bin\x64\a.exe"),
            Some(root.join("bin/x64/a.exe"))
        );
        assert_eq!(inside(root, "./a.exe"), Some(root.join("a.exe")));
        for path in [r"..\a.exe", "bin/../../a.exe", r"C:\a.exe", "", "/"] {
            assert_eq!(inside(root, path), None, "{path}");
        }
    }

    #[test]
    fn text_in_utf_16_is_read_too() {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend("olá".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&bytes).as_deref(), Some("olá"));
        assert_eq!(decode(b"\xef\xbb\xbfoi").as_deref(), Some("oi"));
        assert_eq!(decode(&[0xff, 0x00, 0x01]), None);
    }
}
