//! Entregas entre computadores que conhecem `Feature::Deliveries`: um aceite por envio, com
//! um ou mais arquivos ou pastas, e retomada depois de uma queda.
//!
//! Quem recebe diz qual é o próximo item e os resumos dos blocos que já tem. Quem envia relê
//! a própria origem, aceita só os blocos iguais e continua dali. O SHA-256 do arquivo inteiro
//! é conferido antes de o arquivo receber o nome final.

use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, UNIX_EPOCH},
};

use ring::digest::{digest, Context, SHA256};
use serde::{Deserialize, Serialize};

use super::{
    protocol::{self, Frame},
    transfer::{self, CHUNK},
    transport::Channel,
};

pub(super) mod store;

pub(super) const MAX_ITEMS: usize = 20_000;
pub(super) const MAX_CHOSEN: usize = 100;
const MAX_FILE: u64 = 1 << 40;
const MAX_TOTAL: u64 = 1 << 42;
const MAX_DEPTH: usize = 32;
const MAX_PATH: usize = 1024;
/// Uma entrega sem progresso deste tempo é encerrada e o arquivo parcial é apagado.
pub(super) const KEEP_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Prazo de cada mensagem. Cobre uma gravação lenta no disco do outro lado.
pub(super) const PATIENCE: Duration = Duration::from_secs(30);
/// Sinal de vida enquanto um lado relê o que já existe.
const ALIVE: Duration = Duration::from_secs(1);
const MAX_BLOCKS: u64 = 1024;
const MIB: u64 = 1024 * 1024;
/// Grava no disco aos poucos, para a confirmação final não demorar.
const FLUSH: u64 = 128 * MIB;

const DATA: u8 = 0;
const DIGEST: u8 = 1;
const ABANDONED: u8 = 2;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Answer {
    /// Relendo o que já chegou.
    Checking,
    Ready {
        next: u32,
        blocks: Vec<String>,
    },
    Busy,
    Declined,
    Expired,
    NoSpace,
    Invalid,
    Cancelled,
    /// Tudo o que foi confirmado está salvo no destino.
    Complete {
        skipped: u32,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Part {
    Checking,
    /// Depois dela vêm os dados, a partir de `offset`.
    File {
        path: String,
        size: u64,
        offset: u64,
    },
    Folder {
        path: String,
    },
    /// O item mudou ou sumiu na origem.
    Skipped,
    End,
}

/// Por que uma sessão parou.
#[derive(Debug)]
pub(super) enum Stop {
    /// Queda. A entrega continua guardada.
    Lost,
    /// Fim definitivo, com o resultado do histórico.
    Ended(&'static str),
}
impl From<io::Error> for Stop {
    fn from(_: io::Error) -> Self {
        Self::Lost
    }
}

/// Um problema no disco local não se resolve tentando de novo sozinho.
pub(super) fn disk(error: &io::Error) -> Stop {
    Stop::Ended(match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "insufficientSpace",
        io::ErrorKind::FileTooLarge => "fileTooLarge",
        _ => "invalidFile",
    })
}

impl Answer {
    /// O que uma resposta que encerra a entrega vira no histórico de quem envia.
    pub(super) fn ended(&self) -> Option<&'static str> {
        match self {
            Self::Declined => Some("declined"),
            Self::Expired => Some("expired"),
            Self::NoSpace => Some("insufficientSpace"),
            Self::Invalid => Some("invalidFile"),
            Self::Cancelled => Some("cancelled"),
            Self::Checking | Self::Ready { .. } | Self::Busy | Self::Complete { .. } => None,
        }
    }

    pub(super) fn from_result(result: &str, skipped: u32) -> Self {
        match result {
            "complete" | "partial" | "sourceChanged" => Self::Complete { skipped },
            "declined" => Self::Declined,
            "expired" => Self::Expired,
            "insufficientSpace" => Self::NoSpace,
            "cancelled" => Self::Cancelled,
            _ => Self::Invalid,
        }
    }
}

/// Resultado de uma entrega que chegou ao fim.
pub(super) fn completed(items: u32, skipped: u32) -> &'static str {
    match skipped {
        0 => "complete",
        some if some >= items => "sourceChanged",
        _ => "partial",
    }
}

pub(super) fn valid_offer(offer: &str, title: &str, items: u32, size: u64) -> bool {
    protocol::valid_id(offer)
        && transfer::valid_component(title)
        && (1..=MAX_ITEMS as u32).contains(&items)
        && size <= MAX_TOTAL
}

pub(super) fn valid_path(path: &str) -> bool {
    path.len() <= MAX_PATH
        && path.split('/').count() <= MAX_DEPTH
        && path.split('/').all(transfer::valid_component)
}

pub(super) fn block_size(size: u64) -> u64 {
    size.div_ceil(MAX_BLOCKS).next_multiple_of(MIB).max(4 * MIB)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub(super) path: String,
    pub(super) source: PathBuf,
    /// Vazio em uma pasta sem conteúdo.
    pub(super) size: Option<u64>,
    pub(super) modified: Option<i64>,
}

#[derive(Debug, Default)]
pub(super) struct Manifest {
    pub(super) title: String,
    pub(super) items: Vec<Item>,
    pub(super) size: u64,
    /// Atalhos, itens especiais ou nomes que não valem nos dois sistemas.
    pub(super) ignored: u32,
}

pub(super) fn modified(meta: &Metadata) -> Option<i64> {
    meta.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos()
        .try_into()
        .ok()
}

impl Manifest {
    fn add(&mut self, item: Item) -> io::Result<()> {
        self.size = self.size.saturating_add(item.size.unwrap_or(0));
        if self.items.len() >= MAX_ITEMS || self.size > MAX_TOTAL {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.items.push(item);
        Ok(())
    }

    fn file(&mut self, path: String, source: PathBuf, meta: &Metadata) -> io::Result<()> {
        if meta.len() > MAX_FILE {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.add(Item {
            path,
            source,
            size: Some(meta.len()),
            modified: modified(meta),
        })
    }

    /// Lê os nomes e tamanhos do que foi escolhido, sem seguir links.
    pub(super) fn scan(chosen: &[PathBuf]) -> io::Result<Self> {
        if !(1..=MAX_CHOSEN).contains(&chosen.len()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut manifest = Self::default();
        let mut roots = std::collections::HashSet::new();
        for path in chosen {
            let directory = fs::symlink_metadata(path)?.is_dir();
            let path = transfer::scoped(path, directory)?;
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| transfer::valid_component(name))
                .ok_or(io::ErrorKind::InvalidInput)?;
            // Dois itens com o mesmo nome, vindos de pastas diferentes, não podem se misturar.
            let name = transfer::collision_names(name)?
                .find(|name| roots.insert(name.to_lowercase()))
                .ok_or(io::ErrorKind::InvalidInput)?;
            if manifest.title.is_empty() {
                manifest.title.clone_from(&name);
            }
            if directory {
                manifest.walk(name, path)?;
            } else {
                let meta = fs::symlink_metadata(&path)?;
                manifest.file(name, path, &meta)?;
            }
        }
        if manifest.items.is_empty() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(manifest)
    }

    fn walk(&mut self, root: String, path: PathBuf) -> io::Result<()> {
        let mut pending = vec![(root, path)];
        while let Some((name, path)) = pending.pop() {
            let Ok(entries) = fs::read_dir(&path) else {
                self.ignored += 1;
                continue;
            };
            let mut empty = true;
            let mut entries = entries.collect::<Vec<_>>();
            entries.sort_by_key(|entry| entry.as_ref().ok().map(fs::DirEntry::file_name));
            for entry in entries {
                let Some((child, source, meta)) = entry.ok().and_then(|entry| {
                    let child = format!("{name}/{}", entry.file_name().to_str()?);
                    let meta = fs::symlink_metadata(entry.path()).ok()?;
                    (valid_path(&child) && !transfer::redirected(&meta)).then_some((
                        child,
                        entry.path(),
                        meta,
                    ))
                }) else {
                    self.ignored += 1;
                    continue;
                };
                if meta.is_dir() {
                    empty = false;
                    pending.push((child, source));
                } else if !meta.is_file() {
                    self.ignored += 1;
                } else if !matches!(
                    source.file_name().and_then(|name| name.to_str()),
                    Some(".DS_Store" | "Thumbs.db" | "desktop.ini")
                ) {
                    empty = false;
                    self.file(child, source, &meta)?;
                }
            }
            if empty {
                self.add(Item {
                    path: name,
                    source: path,
                    size: None,
                    modified: None,
                })?;
            }
        }
        Ok(())
    }
}

/// Abre um item da origem e confirma que é o mesmo que foi oferecido.
pub(super) fn open_item(path: &Path, size: u64, expected: Option<i64>) -> io::Result<File> {
    let (file, _, meta) = transfer::open_local(path, MAX_FILE)?;
    if unchanged(&meta, size, expected) {
        Ok(file)
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn unchanged(meta: &Metadata, size: u64, expected: Option<i64>) -> bool {
    meta.len() == size && expected.is_some() && modified(meta) == expected
}

fn text(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Mantém a conexão viva durante uma leitura longa.
struct Alive<'a, F: FnMut(&mut Channel) -> io::Result<()>> {
    channel: &'a mut Channel,
    signal: F,
    last: Instant,
}
impl<F: FnMut(&mut Channel) -> io::Result<()>> Alive<'_, F> {
    fn tick(&mut self) -> io::Result<()> {
        if self.last.elapsed() >= ALIVE {
            (self.signal)(self.channel)?;
            self.last = Instant::now();
        }
        Ok(())
    }
}

/// Lê um bloco e soma ao resumo do arquivo. Devolve o resumo só deste bloco.
fn read_block(
    file: &mut File,
    length: u64,
    buffer: &mut [u8],
    whole: &mut Context,
    mut tick: impl FnMut() -> io::Result<()>,
) -> Result<String, BlockError> {
    let mut block = Context::new(&SHA256);
    let mut remaining = length;
    while remaining > 0 {
        let size = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..size])
            .map_err(|_| BlockError::Unreadable)?;
        block.update(&buffer[..size]);
        whole.update(&buffer[..size]);
        remaining -= size as u64;
        tick().map_err(BlockError::Lost)?;
    }
    Ok(text(block.finish().as_ref()))
}

enum BlockError {
    Unreadable,
    Lost(io::Error),
}

/// O que já existe no arquivo parcial, relido do disco.
pub(super) struct Kept {
    pub(super) blocks: Vec<String>,
    /// Resumo do arquivo até o começo de cada bloco.
    states: Vec<Context>,
    size: u64,
}

impl Kept {
    pub(super) fn nothing() -> Self {
        Self {
            blocks: Vec::new(),
            states: vec![Context::new(&SHA256)],
            size: 0,
        }
    }

    pub(super) fn read(
        channel: &mut Channel,
        id: &str,
        file: &mut File,
        size: u64,
    ) -> io::Result<Self> {
        let block = block_size(size);
        let mut kept = Self {
            size,
            ..Self::nothing()
        };
        let whole = file.metadata()?.len().min(size) / block;
        file.seek(SeekFrom::Start(0))?;
        let mut alive = Alive {
            channel,
            last: Instant::now(),
            signal: |channel| answer(channel, id, Answer::Checking),
        };
        let mut buffer = vec![0; MIB as usize];
        let mut state = Context::new(&SHA256);
        for _ in 0..whole {
            match read_block(file, block, &mut buffer, &mut state, || alive.tick()) {
                Ok(digest) => kept.blocks.push(digest),
                Err(BlockError::Unreadable) => break,
                Err(BlockError::Lost(error)) => return Err(error),
            }
            kept.states.push(state.clone());
        }
        Ok(kept)
    }

    /// O ponto escolhido por quem envia precisa ser um dos blocos que este lado mostrou.
    fn at(&self, size: u64, offset: u64) -> io::Result<Context> {
        let block = block_size(size);
        if offset > 0 && (size != self.size || offset % block != 0) {
            return Err(invalid());
        }
        self.states
            .get((offset / block) as usize)
            .cloned()
            .ok_or_else(invalid)
    }
}

pub(super) fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid delivery")
}

pub(super) fn answer(channel: &mut Channel, id: &str, answer: Answer) -> io::Result<()> {
    channel.send(&Frame::new(
        id.to_owned(),
        protocol::Reply::Delivery { answer },
    ))
}

pub(super) fn part(channel: &mut Channel, id: &str, part: Part) -> io::Result<()> {
    channel.send(&Frame::new(id.to_owned(), part))
}

fn stopped(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Acquire) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

/// Envia um arquivo, a partir do último bloco igual nos dois lados. `false` quando ele mudou
/// na origem durante a leitura.
pub(super) fn send_file(
    channel: &mut Channel,
    id: &str,
    item: (&str, u64, Option<i64>),
    file: &mut File,
    blocks: &[String],
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> io::Result<bool> {
    let (path, size, expected) = item;
    let block = block_size(size);
    let mut state = Context::new(&SHA256);
    let mut offset = 0;
    {
        let mut buffer = vec![0; if blocks.is_empty() { 0 } else { MIB as usize }];
        let mut alive = Alive {
            channel,
            last: Instant::now(),
            signal: |channel| part(channel, id, Part::Checking),
        };
        for claimed in blocks {
            if offset + block > size {
                break;
            }
            let before = state.clone();
            match read_block(file, block, &mut buffer, &mut state, || {
                stopped(cancelled)?;
                alive.tick()
            }) {
                Ok(digest) if digest == *claimed => offset += block,
                Ok(_) | Err(BlockError::Unreadable) => {
                    state = before;
                    break;
                }
                Err(BlockError::Lost(error)) => return Err(error),
            }
        }
    }
    let abandon = |channel: &mut Channel| channel.send_bytes(&[ABANDONED]).map(|()| false);
    part(
        channel,
        id,
        Part::File {
            path: path.to_owned(),
            size,
            offset,
        },
    )?;
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return abandon(channel);
    }
    progress(offset);
    let mut buffer = vec![0; CHUNK + 1];
    buffer[0] = DATA;
    while offset < size {
        stopped(cancelled)?;
        let length = (size - offset).min(CHUNK as u64) as usize;
        if file.read_exact(&mut buffer[1..=length]).is_err() {
            return abandon(channel);
        }
        state.update(&buffer[1..=length]);
        channel.send_bytes(&buffer[..=length])?;
        offset += length as u64;
        progress(offset);
    }
    if !file
        .metadata()
        .is_ok_and(|meta| unchanged(&meta, size, expected))
    {
        return abandon(channel);
    }
    let mut last = vec![DIGEST];
    last.extend_from_slice(state.finish().as_ref());
    channel.send_bytes(&last)?;
    Ok(true)
}

/// Recebe um arquivo no parcial. `false` quando a origem desistiu dele no meio.
pub(super) fn receive_file(
    channel: &mut Channel,
    file: &mut File,
    (size, offset): (u64, u64),
    kept: &Kept,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<bool, Stop> {
    let mut state = kept.at(size, offset)?;
    let ready = file
        .set_len(offset)
        .and_then(|()| file.seek(SeekFrom::Start(offset)));
    ready.map_err(|error| disk(&error))?;
    let mut received = offset;
    let mut flushed = offset;
    progress(received);
    loop {
        stopped(cancelled)?;
        let frame = channel.receive_bytes(None, CHUNK + 1)?;
        let (tag, data) = frame.split_first().ok_or_else(invalid)?;
        match *tag {
            DATA if !data.is_empty() && data.len() as u64 <= size - received => {
                file.write_all(data).map_err(|error| disk(&error))?;
                state.update(data);
                received += data.len() as u64;
                if received - flushed >= FLUSH {
                    file.sync_data().map_err(|error| disk(&error))?;
                    flushed = received;
                }
                progress(received);
            }
            DIGEST if received == size => {
                if state.finish().as_ref() != data {
                    return Err(Stop::Ended("invalidFile"));
                }
                settle(file, size).map_err(|error| disk(&error))?;
                return Ok(true);
            }
            ABANDONED if data.is_empty() => {
                file.set_len(0).map_err(|error| disk(&error))?;
                return Ok(false);
            }
            _ => return Err(invalid().into()),
        }
    }
}

/// Confirma a gravação. No macOS, forçar o cache do disco a cada arquivo pequeno deixaria uma
/// pasta grande muito lenta; ali o sistema recebe os dados e o disco os grava em seguida.
fn settle(file: &File, size: u64) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    if size < MIB {
        use std::os::fd::AsRawFd;
        return if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        };
    }
    let _ = size;
    file.sync_all()
}

pub(super) fn valid_blocks(blocks: &[String]) -> bool {
    blocks.len() as u64 <= MAX_BLOCKS
        && blocks
            .iter()
            .all(|block| protocol::valid_fingerprint(block))
}

/// Nome do parcial, criado neste computador e sem nada que venha do outro.
pub(super) fn partial_name(id: &str) -> String {
    format!(
        ".sync-partial-{}",
        &text(digest(&SHA256, id.as_bytes()).as_ref())[..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_from_the_network_stay_relative_and_portable() {
        for path in [
            "",
            "/a",
            "a//b",
            "a/",
            "../a",
            "a/../b",
            "a\\b",
            "C:/a",
            "a/NUL.txt",
            "a/b.",
        ] {
            assert!(!valid_path(path), "{path:?}");
        }
        assert!(!valid_path(&vec!["a"; MAX_DEPTH + 1].join("/")));
        assert!(!valid_path(&"a".repeat(256)));
        assert!(valid_path("Fotos/2026/praia (1).jpg"));
        assert!(valid_path("projeto/.git/config"));
    }

    #[test]
    fn blocks_never_exceed_the_limit_of_one_message() {
        for size in [0, 1, 4 * MIB, 5 * 1024 * MIB, MAX_FILE] {
            let block = block_size(size);
            assert!(block >= 4 * MIB && block % MIB == 0);
            assert!(size / block <= MAX_BLOCKS);
        }
    }

    #[test]
    fn a_result_only_says_complete_when_nothing_was_left_out() {
        assert_eq!(completed(3, 0), "complete");
        assert_eq!(completed(3, 1), "partial");
        assert_eq!(completed(1, 1), "sourceChanged");
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_folder_is_listed_without_following_links_and_keeps_empty_folders() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let folder = root.join("Projeto");
        fs::create_dir_all(folder.join("vazia")).unwrap();
        fs::create_dir(folder.join("src")).unwrap();
        fs::write(folder.join("src/main.rs"), b"fn main() {}").unwrap();
        fs::write(folder.join(".DS_Store"), b"x").unwrap();
        fs::create_dir(root.join("outra")).unwrap();
        fs::write(root.join("outra/projeto"), b"abc").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", folder.join("atalho")).unwrap();

        let manifest = Manifest::scan(&[folder, root.join("outra/projeto")]).unwrap();
        let mut found = manifest
            .items
            .iter()
            .map(|item| (item.path.as_str(), item.size))
            .collect::<Vec<_>>();
        found.sort_unstable();
        assert_eq!(
            found,
            [
                ("Projeto/src/main.rs", Some(12)),
                ("Projeto/vazia", None),
                ("projeto (1)", Some(3)),
            ]
        );
        assert_eq!((manifest.title.as_str(), manifest.size), ("Projeto", 15));
        #[cfg(unix)]
        assert_eq!(manifest.ignored, 1);
        assert!(Manifest::scan(&[]).is_err());
    }
}
