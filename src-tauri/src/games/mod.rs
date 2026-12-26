//! Biblioteca de jogos: o que está instalado aqui e nos computadores pareados, o tempo medido
//! pelo SYNC e o informado pela Steam. Cada número diz de onde veio, e o que ninguém informou
//! fica vazio.

mod account;
pub(crate) mod artwork;
pub(crate) mod commands;
mod ledger;
mod library;
mod readers;
mod shelf;
#[cfg(test)]
mod tests;
mod tracker;
mod trip;
pub(crate) mod wire;

use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, RwLock},
    time::{Duration, Instant},
};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{App, AppHandle, Emitter, Manager};

use crate::core::diagnostics;
use readers::{Game, Shelf};
pub(crate) use shelf::CustomGame;
use shelf::Store;

/// Uma lista lida há menos tempo do que isto serve para o tempo medido.
const FRESH: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GameSource {
    Steam,
    Epic,
    Xbox,
    Gog,
    Ubisoft,
    Ea,
    BattleNet,
    /// Um aplicativo do macOS que se declara como jogo.
    Application,
    Folder,
    Manual,
    /// Uma plataforma que só a versão de outro computador conhece.
    #[serde(other)]
    Other,
}

/// Um problema que a pessoa pode entender. Nunca leva caminho, chave ou conta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    Config,
    Storage,
    NotFound,
    NoFile,
    Launch,
    Folder,
    Kind,
    Name,
    Taken,
    TooMany,
    /// Não há como medir: a pasta do jogo não é conhecida.
    Unmeasurable,
    Steam(account::Refusal),
}

impl Problem {
    pub(crate) fn explain(self) -> &'static str {
        match self {
            Self::Config => "Não foi possível ler ou guardar a configuração dos jogos.",
            Self::Storage => {
                "O registro de jogos deste computador não abriu. A lista continua funcionando."
            }
            Self::NotFound => "Jogo não encontrado na Biblioteca deste computador.",
            Self::NoFile => "O arquivo do jogo não está mais no lugar em que estava.",
            Self::Launch => "O sistema não conseguiu abrir o jogo.",
            Self::Folder => "Escolha uma pasta que exista neste computador.",
            Self::Kind if cfg!(target_os = "macos") => "Escolha um aplicativo.",
            Self::Kind => "Escolha um programa ou um atalho.",
            Self::Name => "Escolha um nome com até 200 caracteres.",
            Self::Taken => "Já existe uma coleção com esse nome.",
            Self::TooMany => "O limite de coleções foi atingido. Remova uma para criar outra.",
            Self::Unmeasurable => "Este atalho não diz em que pasta o jogo está.",
            Self::Steam(refusal) => refusal.explain(),
        }
    }
}

impl From<rusqlite::Error> for Problem {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}

type Answer<T> = Result<T, Problem>;

struct Catalog {
    games: Vec<Game>,
    shelves: Vec<Shelf>,
    read_at: Instant,
    read_at_utc_ms: i64,
}

struct Inner {
    store: Store,
    directory: PathBuf,
    ledger: Mutex<Option<Connection>>,
    catalog: RwLock<Option<Arc<Catalog>>>,
    /// Uma leitura por vez. Quem espera aproveita a que acabou de terminar.
    reading: Mutex<()>,
    vault: Box<dyn account::Vault>,
    tracker: tracker::Tracker,
    trip: trip::Slot,
    changed: Box<dyn Fn() + Send + Sync>,
}

#[derive(Clone)]
pub(crate) struct Games(Arc<Inner>);

/// Um jogo deste computador, para os outros módulos do SYNC.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) source: GameSource,
    pub(crate) process: Option<String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

impl Games {
    fn open(
        config: PathBuf,
        directory: PathBuf,
        vault: Box<dyn account::Vault>,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        let ledger = ledger::open(&directory).ok();
        if let Some(db) = &ledger {
            let _ = ledger::drop_empty(db);
        }
        Self(Arc::new(Inner {
            store: Store::new(config),
            directory,
            ledger: Mutex::new(ledger),
            catalog: RwLock::default(),
            reading: Mutex::default(),
            vault,
            tracker: tracker::Tracker::default(),
            trip: trip::Slot::default(),
            changed,
        }))
    }

    /// O banco, aberto agora se não abriu antes.
    fn db(&self) -> Answer<Ledger<'_>> {
        let mut guard = self.0.ledger.lock().map_err(|_| Problem::Storage)?;
        if guard.is_none() {
            *guard = Some(ledger::open(&self.0.directory).map_err(|_| Problem::Storage)?);
        }
        Ok(Ledger(guard))
    }

    fn changed(&self) {
        (self.0.changed)();
    }

    /// Lê o que está instalado agora.
    fn read(&self) -> Answer<Arc<Catalog>> {
        let asked = Instant::now();
        let _one = self.0.reading.lock().map_err(|_| Problem::Config)?;
        if let Some(known) = self.known().filter(|known| known.read_at >= asked) {
            return Ok(known);
        }
        let read_at = Instant::now();
        let config = self.0.store.load()?;
        let folders: Vec<_> = config.scan_folders.iter().map(PathBuf::from).collect();
        let (mut games, shelves) = readers::all(&folders);
        games.extend(config.custom_games.iter().map(readers::manual));
        games.retain(|game| !config.hidden.contains(&game.id));
        let catalog = Arc::new(Catalog {
            games,
            shelves,
            read_at,
            read_at_utc_ms: now_ms(),
        });
        if let Ok(mut current) = self.0.catalog.write() {
            *current = Some(catalog.clone());
        }
        Ok(catalog)
    }

    fn known(&self) -> Option<Arc<Catalog>> {
        self.0.catalog.read().ok()?.clone()
    }

    /// O que a pessoa cadastrou mudou: a próxima consulta lê de novo.
    fn outdated(&self) {
        if let Ok(mut current) = self.0.catalog.write() {
            *current = None;
        }
    }

    /// A última lista, se for recente. Senão, lê de novo.
    fn recent(&self) -> Answer<Arc<Catalog>> {
        match self.known().filter(|known| known.read_at.elapsed() < FRESH) {
            Some(known) => Ok(known),
            None => self.read(),
        }
    }

    pub(crate) fn list(&self) -> Answer<Vec<Listed>> {
        let catalog = self.read()?;
        let mut games: Vec<_> = catalog
            .games
            .iter()
            .map(|game| Listed {
                id: game.id.clone(),
                name: game.name.clone(),
                source: game.source,
                process: game.process.clone(),
            })
            .collect();
        games.sort_by_cached_key(|game| game.name.to_lowercase());
        Ok(games)
    }

    /// Jogos cujo nome contém o termo, sem diferenciar acentos nem maiúsculas.
    pub(crate) fn search(&self, term: &str) -> Answer<Vec<Listed>> {
        let term = crate::memory::connect_fold(term.trim());
        let mut games = self.list()?;
        games.retain(|game| crate::memory::connect_fold(&game.name).contains(&term));
        games.truncate(20);
        Ok(games)
    }

    fn stop(&self) {
        self.0.tracker.stop();
        self.0.trip.cancel();
    }
}

struct Ledger<'a>(MutexGuard<'a, Option<Connection>>);

impl std::ops::Deref for Ledger<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.0.as_ref().expect("o banco foi aberto antes")
    }
}

impl std::ops::DerefMut for Ledger<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.0.as_mut().expect("o banco foi aberto antes")
    }
}

pub(crate) fn setup(app: &App) -> io::Result<()> {
    let handle = app.handle().clone();
    let paths = app.path();
    let config = paths.app_config_dir().map_err(io::Error::other)?;
    let data = paths.app_local_data_dir().map_err(io::Error::other)?;
    let games = Games::open(
        config.join("games.json"),
        data.join("games"),
        Box::new(account::SystemVault(data.join("games"))),
        Box::new(move || {
            let _ = handle.emit_to("main", "games:changed", ());
        }),
    );
    games.track();
    app.manage(games);
    Ok(())
}

pub(crate) fn stop(app: &AppHandle) {
    app.state::<Games>().stop();
}

/// A lista que o Connect entrega a quem a pessoa permitiu.
pub(crate) fn source(app: &AppHandle) -> Arc<dyn Fn() -> Option<wire::Library> + Send + Sync> {
    let games = app.state::<Games>().inner().clone();
    Arc::new(move || games.shared().ok())
}

pub(crate) fn measure(app: &AppHandle) -> Option<diagnostics::Database> {
    let games = app.state::<Games>();
    let db = games.db().ok()?;
    diagnostics::measure(
        &db,
        ledger::SOURCE.name,
        ledger::SOURCE.bytes(&games.0.directory),
        &[
            ("plays", "SELECT count(*) FROM plays"),
            ("received", "SELECT count(*) FROM peer_games"),
        ],
    )
    .ok()
}
