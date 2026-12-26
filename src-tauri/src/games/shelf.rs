//! O que a pessoa escolheu: pastas, jogos cadastrados e favoritos. E a abertura de um jogo.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use super::{
    ledger, now_ms,
    readers::{clean, playable, Launch},
    Answer, Games, Problem,
};
use crate::core::settings::replace_file;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CustomGame {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) args: String,
    #[serde(default)]
    pub(crate) process_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Config {
    version: u8,
    #[serde(default)]
    pub(super) scan_folders: Vec<String>,
    #[serde(default)]
    pub(super) custom_games: Vec<CustomGame>,
    /// Identificadores de cópias, como até a 0.7.1, ou `title:` e a chave do jogo.
    #[serde(default)]
    pub(super) favorites: BTreeSet<String>,
    #[serde(default)]
    pub(super) hidden: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            scan_folders: Vec::new(),
            custom_games: Vec::new(),
            favorites: BTreeSet::new(),
            hidden: Vec::new(),
        }
    }
}

pub(super) struct Store {
    path: PathBuf,
    editing: Mutex<()>,
}

impl Store {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            editing: Mutex::default(),
        }
    }

    pub(super) fn load(&self) -> Answer<Config> {
        match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice::<Config>(&bytes)
                .ok()
                .filter(|config| config.version == 1)
                .ok_or(Problem::Config),
            Err(problem) if problem.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
            Err(_) => Err(Problem::Config),
        }
    }

    fn edit<T>(&self, change: impl FnOnce(&mut Config) -> T) -> Answer<T> {
        let _one = self.editing.lock().map_err(|_| Problem::Config)?;
        let mut config = self.load()?;
        let result = change(&mut config);
        let bytes = serde_json::to_vec_pretty(&config).map_err(|_| Problem::Config)?;
        replace_file(&self.path, &bytes).map_err(|_| Problem::Config)?;
        Ok(result)
    }
}

pub(super) fn favorite_key(title: &str) -> String {
    format!("title:{title}")
}

impl Games {
    /// Uma mudança no que a Biblioteca procura.
    fn change(&self, change: impl FnOnce(&mut Config)) -> Answer<()> {
        self.0.store.edit(change)?;
        self.outdated();
        Ok(())
    }

    pub(super) fn favorite(&self, title: &str, on: bool) -> Answer<()> {
        let copies = self.copies(title)?;
        self.0.store.edit(|config| {
            for id in &copies {
                config.favorites.remove(id);
            }
            let key = favorite_key(title);
            if on {
                config.favorites.insert(key);
            } else {
                config.favorites.remove(&key);
            }
        })
    }

    pub(super) fn add_folder(&self, folder: &Path) -> Answer<()> {
        let folder = folder.canonicalize().map_err(|_| Problem::Folder)?;
        let text = folder.to_str().filter(|_| folder.is_dir());
        // O prefixo longo do Windows não combina com o que as lojas registram.
        let text = text
            .ok_or(Problem::Folder)?
            .trim_start_matches(r"\\?\")
            .to_owned();
        self.change(|config| {
            if !config
                .scan_folders
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&text))
            {
                config.scan_folders.push(text);
            }
        })
    }

    pub(super) fn remove_folder(&self, folder: &str) -> Answer<()> {
        self.change(|config| config.scan_folders.retain(|known| known != folder))
    }

    pub(super) fn add_game(&self, name: &str, path: &Path, args: &str) -> Answer<()> {
        let name = name.trim();
        if !clean(name) {
            return Err(Problem::Name);
        }
        if !playable(path) {
            return Err(if path.exists() {
                Problem::Kind
            } else {
                Problem::NoFile
            });
        }
        let path = path.to_str().ok_or(Problem::Kind)?.to_owned();
        self.change(|config| {
            config.custom_games.push(CustomGame {
                id: format!("manual:{}", uuid::Uuid::new_v4()),
                name: name.to_owned(),
                path,
                args: args.trim().to_owned(),
                process_name: None,
            });
        })
    }

    pub(super) fn remove_game(&self, id: &str) -> Answer<()> {
        self.change(|config| {
            config.custom_games.retain(|game| game.id != id);
            config.favorites.remove(id);
        })
    }

    /// Entrega o pedido de abertura ao sistema. O jogo aberto só é confirmado pela medição.
    pub(crate) fn launch(&self, app: &AppHandle, id: &str) -> Answer<String> {
        let catalog = self.read()?;
        let game = catalog
            .games
            .iter()
            .find(|game| game.id == id)
            .ok_or(Problem::NotFound)?;
        match &game.launch {
            Launch::Uri(uri) => app
                .opener()
                .open_url(uri, None::<&str>)
                .map_err(|_| Problem::Launch)?,
            Launch::Open(path) => {
                if !playable(path) {
                    return Err(Problem::NoFile);
                }
                app.opener()
                    .open_path(path.to_string_lossy(), None::<&str>)
                    .map_err(|_| Problem::Launch)?;
            }
            Launch::Executable { path, args } => {
                if !path.is_file() {
                    return Err(Problem::NoFile);
                }
                let mut command = Command::new(path);
                command.args(args);
                if let Some(folder) = path.parent() {
                    command.current_dir(folder);
                }
                command.spawn().map_err(|_| Problem::Launch)?;
            }
        }
        // O jogo já abriu. Um registro que falhou não muda isso.
        if let Ok(db) = self.db() {
            if let Ok(title) = self.title_of(&db, game) {
                let _ = ledger::launched(&db, &title, now_ms());
            }
        }
        self.changed();
        Ok(format!("Iniciando {}…", game.name))
    }
}
