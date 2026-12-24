use super::game_artwork::{self, GameCover};
use crate::core::actions::{commands::from_window, Action, Failure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GameSource {
    Steam,
    Epic,
    Xbox,
    Folder,
    Manual,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomGame {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub process_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamesConfig {
    pub version: u8,
    #[serde(default)]
    pub scan_folders: Vec<String>,
    #[serde(default)]
    pub custom_games: Vec<CustomGame>,
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
}

impl Default for GamesConfig {
    fn default() -> Self {
        Self {
            version: 1,
            scan_folders: Vec::new(),
            custom_games: Vec::new(),
            favorites: Vec::new(),
            hidden: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEntry {
    pub id: String,
    pub name: String,
    pub source: GameSource,
    pub favorite: bool,
    pub process_name: Option<String>,
    pub detail: String,
    cover: Option<GameCover>,
    #[serde(skip_serializing)]
    local_cover: Option<PathBuf>,
    #[serde(skip_serializing)]
    pub launch_kind: LaunchKind,
}

#[derive(Clone, Debug)]
pub enum LaunchKind {
    Uri(String),
    Executable { path: PathBuf, args: Vec<String> },
    ShellPath(PathBuf),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamesCatalog {
    pub games: Vec<GameEntry>,
    pub scan_folders: Vec<String>,
    pub scanned_at: u128,
}

pub struct GamesStore {
    path: PathBuf,
}

impl GamesStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Result<GamesConfig, String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => {
                let config: GamesConfig = serde_json::from_str(&text)
                    .map_err(|_| "Configuração de jogos inválida.".to_owned())?;
                if config.version != 1 {
                    return Err("Versão de configuração de jogos não suportada.".into());
                }
                Ok(config)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(GamesConfig::default()),
            Err(_) => Err("Não foi possível ler a configuração de jogos.".into()),
        }
    }

    pub fn save(&self, config: &GamesConfig) -> Result<(), String> {
        let parent = self
            .path
            .parent()
            .ok_or("Pasta de configuração de jogos inválida.")?;
        fs::create_dir_all(parent)
            .map_err(|_| "Não foi possível criar pasta de configuração.".to_owned())?;
        let bytes = serde_json::to_vec_pretty(config)
            .map_err(|_| "Falha ao serializar jogos.".to_owned())?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)
            .map_err(|_| "Não foi possível preparar arquivo de jogos.".to_owned())?;
        temp.write_all(&bytes)
            .map_err(|_| "Não foi possível gravar arquivo de jogos.".to_owned())?;
        temp.as_file()
            .sync_all()
            .map_err(|_| "Não foi possível sincronizar arquivo de jogos.".to_owned())?;
        temp.persist(&self.path)
            .map_err(|_| "Não foi possível salvar arquivo de jogos.".to_owned())?;
        Ok(())
    }
}

pub fn setup_games_store(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let path = app.path().app_config_dir()?.join("games.json");
    app.manage(GamesStore::new(path));
    Ok(())
}

fn parse_vdf_pairs(input: &str) -> Vec<(String, String)> {
    #[derive(PartialEq)]
    enum Tok {
        Str(String),
        BraceOpen,
        BraceClose,
    }
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' => tokens.push(Tok::BraceOpen),
            '}' => tokens.push(Tok::BraceClose),
            '"' => {
                let mut val = String::new();
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        if let Some(esc) = chars.next() {
                            match esc {
                                'n' => val.push('\n'),
                                't' => val.push('\t'),
                                other => val.push(other),
                            }
                        }
                    } else if c == '"' {
                        break;
                    } else {
                        val.push(c);
                    }
                }
                tokens.push(Tok::Str(val));
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    let mut pairs = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if let (Tok::Str(k), Tok::Str(v)) = (&tokens[i], &tokens[i + 1]) {
            pairs.push((k.clone(), v.clone()));
            i += 2;
        } else {
            i += 1;
        }
    }
    pairs
}

pub fn parse_steam_library_folders(vdf: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for (key, val) in parse_vdf_pairs(vdf) {
        if key.eq_ignore_ascii_case("path") && !val.trim().is_empty() {
            let path = PathBuf::from(val.trim());
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

pub fn parse_steam_manifest(acf: &str) -> Option<(String, String, Option<String>)> {
    let mut appid = None;
    let mut name = None;
    let mut installdir = None;
    for (key, val) in parse_vdf_pairs(acf) {
        match key.to_ascii_lowercase().as_str() {
            "appid" => appid = Some(val.trim().to_owned()),
            "name" => name = Some(val.trim().to_owned()),
            "installdir" => installdir = Some(val.trim().to_owned()),
            _ => {}
        }
    }
    let id = appid?;
    let title = name?;
    if id == "228980" || title.is_empty() {
        return None;
    }
    Some((id, title, installdir))
}

#[cfg(target_os = "windows")]
fn query_registry_value(key: &str, value_name: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("reg")
        .args(["query", key, "/v", value_name])
        .creation_flags(0x08000000)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if line.contains(value_name) {
            if let Some(idx) = line.find("REG_SZ") {
                return Some(line[idx + 6..].trim().to_owned());
            }
        }
    }
    None
}

fn find_steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "windows")]
    {
        for (key, val) in [
            (r"HKCU\Software\Valve\Steam", "SteamPath"),
            (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
            (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
        ] {
            if let Some(p) = query_registry_value(key, val) {
                let pb = PathBuf::from(p.replace('/', "\\"));
                if pb.is_dir() && !roots.contains(&pb) {
                    roots.push(pb);
                }
            }
        }
        for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(base) = std::env::var_os(env_key) {
                let pb = PathBuf::from(base).join("Steam");
                if pb.is_dir() && !roots.contains(&pb) {
                    roots.push(pb);
                }
            }
        }
    }
    roots
}

fn guess_process_in_dir(dir: &Path) -> Option<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|item| item.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                && !is_ignored_exe(p)
        })
        .collect();
    candidates.sort();
    candidates
        .first()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn scan_steam(favorites: &HashSet<String>) -> Vec<GameEntry> {
    let mut libraries = Vec::new();
    let roots = find_steam_roots();
    for root in &roots {
        if !libraries.contains(root) {
            libraries.push(root.clone());
        }
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(vdf_path) {
            for lib in parse_steam_library_folders(&text) {
                if !libraries.contains(&lib) {
                    libraries.push(lib);
                }
            }
        }
    }

    let mut games = Vec::new();
    let mut seen_ids = HashSet::new();
    for lib in libraries {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let Some((appid, name, installdir)) = parse_steam_manifest(&content) else {
                continue;
            };
            let (local_cover, cover) = game_artwork::steam_cover(&appid, &roots);
            let id = format!("steam:{appid}");
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let process_name = installdir
                .as_deref()
                .map(|dir| steamapps.join("common").join(dir))
                .and_then(|p| guess_process_in_dir(&p));
            games.push(GameEntry {
                favorite: favorites.contains(&id),
                id,
                name,
                source: GameSource::Steam,
                cover,
                local_cover,
                process_name,
                detail: format!("Steam · App {appid}"),
                launch_kind: LaunchKind::Uri(format!("steam://rungameid/{appid}")),
            });
        }
    }
    games
}

fn scan_epic(favorites: &HashSet<String>) -> Vec<GameEntry> {
    let mut games = Vec::new();
    let Some(program_data) = std::env::var_os("ProgramData") else {
        return games;
    };
    let manifests_dir = PathBuf::from(program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let Ok(entries) = fs::read_dir(manifests_dir) else {
        return games;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("item") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(name) = val.get("DisplayName").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(ns) = val.get("CatalogNamespace").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(item_id) = val.get("CatalogItemId").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(app_name) = val.get("AppName").and_then(|v| v.as_str()) else {
            continue;
        };
        if name.trim().is_empty() || app_name.trim().is_empty() {
            continue;
        }
        let process_name = val
            .get("LaunchExecutable")
            .and_then(|v| v.as_str())
            .and_then(|exe| Path::new(exe).file_name())
            .and_then(|f| f.to_str())
            .map(|s| s.to_ascii_lowercase());
        let id = format!("epic:{app_name}");
        let cover_title = val
            .get("MainGameAppName")
            .and_then(|v| v.as_str())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(name);
        let cover_namespace = val
            .get("MainGameCatalogNamespace")
            .and_then(|v| v.as_str())
            .filter(|namespace| !namespace.trim().is_empty())
            .unwrap_or(ns);
        let cover = val
            .get("VaultThumbnailUrl")
            .and_then(|v| v.as_str())
            .and_then(game_artwork::epic_image_url)
            .map(|url| GameCover::Image { url })
            .unwrap_or_else(|| GameCover::Epic {
                title: cover_title.to_owned(),
                namespace: cover_namespace.to_owned(),
            });
        games.push(GameEntry {
            favorite: favorites.contains(&id),
            id,
            name: name.to_owned(),
            source: GameSource::Epic,
            cover: Some(cover),
            local_cover: None,
            process_name,
            detail: "Epic Games".into(),
            launch_kind: LaunchKind::Uri(format!(
                "com.epicgames.launcher://apps/{ns}%3A{item_id}%3A{app_name}?action=launch&silent=true"
            )),
        });
    }
    games
}

fn extract_xml_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let tag_idx = xml.find(&format!("<{tag}"))?;
    let slice = &xml[tag_idx..];
    let end_idx = slice.find('>')?;
    let header = &slice[..end_idx];
    let needle = format!("{attr}=\"");
    let attr_idx = header.find(&needle)?;
    let rest = &header[attr_idx + needle.len()..];
    let close = rest.find('"')?;
    let value = rest[..close].trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn scan_xbox(favorites: &HashSet<String>) -> Vec<GameEntry> {
    let mut games = Vec::new();
    let mut xbox_roots = Vec::new();
    for letter in b'C'..=b'Z' {
        let drive = format!("{}:\\", letter as char);
        let root = PathBuf::from(&drive);
        if !root.exists() {
            continue;
        }
        let candidate = root.join("XboxGames");
        if candidate.is_dir() {
            xbox_roots.push(candidate);
        }
        if let Ok(gaming_root) = fs::read_to_string(root.join(".GamingRoot")) {
            let trimmed = gaming_root.trim_matches(|c: char| c.is_control() || c == '\0');
            if !trimmed.is_empty() {
                let custom = root.join(trimmed.trim_start_matches('\\'));
                if custom.is_dir() && !xbox_roots.contains(&custom) {
                    xbox_roots.push(custom);
                }
            }
        }
    }

    let mut seen = HashSet::new();
    for root in xbox_roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let content_dir = entry.path().join("Content");
            let cfg_path = content_dir.join("MicrosoftGame.Config");
            if !cfg_path.is_file() {
                continue;
            }
            let Ok(xml) = fs::read_to_string(&cfg_path) else {
                continue;
            };
            let name = extract_xml_attr(&xml, "ShellVisuals", "DefaultDisplayName")
                .or_else(|| {
                    entry
                        .path()
                        .file_name()
                        .and_then(|s| s.to_str())
                        .map(str::to_owned)
                })
                .unwrap_or_default();
            if name.is_empty() || name.starts_with("ms-resource:") {
                continue;
            }
            let exe_name = extract_xml_attr(&xml, "Executable", "Name");
            let helper = content_dir.join("gamelaunchhelper.exe");
            let launch_exe = if helper.is_file() {
                helper
            } else if let Some(ref exe) = exe_name {
                content_dir.join(exe)
            } else {
                continue;
            };
            if !launch_exe.is_file() {
                continue;
            }
            let identity =
                extract_xml_attr(&xml, "Identity", "Name").unwrap_or_else(|| name.clone());
            let id = format!("xbox:{identity}");
            if !seen.insert(id.clone()) {
                continue;
            }
            games.push(GameEntry {
                favorite: favorites.contains(&id),
                id,
                name,
                source: GameSource::Xbox,
                cover: None,
                local_cover: ["Square480x480Logo", "Square150x150Logo", "StoreLogo"]
                    .into_iter()
                    .filter_map(|key| extract_xml_attr(&xml, "ShellVisuals", key))
                    .find_map(|path| game_artwork::package_image(&content_dir, &path)),
                process_name: exe_name.map(|s| s.to_ascii_lowercase()),
                detail: "Xbox / Game Pass".into(),
                launch_kind: LaunchKind::Executable {
                    path: launch_exe,
                    args: Vec::new(),
                },
            });
        }
    }
    games
}

fn is_ignored_exe(path: &Path) -> bool {
    let lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    [
        "unins",
        "uninstall",
        "setup",
        "redist",
        "vcredist",
        "dxsetup",
        "crash",
        "unitycrashhandler",
        "updater",
        "update",
        "helper",
        "bootstrap",
        "easyanticheat",
        "battleye",
        "beclient",
    ]
    .iter()
    .any(|bad| lower.contains(bad))
}

fn scan_folder_recursive(
    dir: &Path,
    depth: u8,
    favorites: &HashSet<String>,
    out: &mut Vec<GameEntry>,
    seen_paths: &mut HashSet<String>,
) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if [
                "windows",
                "system32",
                "node_modules",
                ".git",
                "temp",
                "cache",
            ]
            .contains(&name.as_str())
            {
                continue;
            }
            scan_folder_recursive(&path, depth + 1, favorites, out, seen_paths);
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let ext_lower = ext.to_ascii_lowercase();
        if !["exe", "lnk", "url"].contains(&ext_lower.as_str()) {
            continue;
        }
        if ext_lower == "exe" && is_ignored_exe(&path) {
            continue;
        }
        let path_str = path.to_string_lossy().to_string();
        if !seen_paths.insert(path_str.to_ascii_lowercase()) {
            continue;
        }
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Jogo")
            .to_owned();
        let id = format!("folder:{}", path_str.to_ascii_lowercase());
        let process_name = if ext_lower == "exe" {
            path.file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
        } else {
            None
        };
        let launch_kind = if ext_lower == "exe" {
            LaunchKind::Executable {
                path: path.clone(),
                args: Vec::new(),
            }
        } else {
            LaunchKind::ShellPath(path.clone())
        };
        out.push(GameEntry {
            favorite: favorites.contains(&id),
            id,
            name: title,
            source: GameSource::Folder,
            cover: None,
            local_cover: None,
            process_name,
            detail: path_str,
            launch_kind,
        });
    }
}

pub fn build_catalog(config: &GamesConfig) -> GamesCatalog {
    let favs: HashSet<String> = config.favorites.iter().cloned().collect();
    let hidden: HashSet<String> = config.hidden.iter().cloned().collect();

    let mut games = Vec::new();
    games.extend(scan_steam(&favs));
    games.extend(scan_epic(&favs));
    games.extend(scan_xbox(&favs));

    let mut seen_paths = HashSet::new();
    for folder in &config.scan_folders {
        let p = Path::new(folder);
        if p.is_dir() {
            scan_folder_recursive(p, 0, &favs, &mut games, &mut seen_paths);
        }
    }

    for custom in &config.custom_games {
        let path = PathBuf::from(&custom.path);
        let ext_lower = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let launch_kind = if ext_lower == "exe" {
            let args = custom
                .args
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            LaunchKind::Executable {
                path: path.clone(),
                args,
            }
        } else {
            LaunchKind::ShellPath(path.clone())
        };
        let process_name = custom.process_name.clone().or_else(|| {
            (ext_lower == "exe")
                .then(|| {
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                })
                .flatten()
        });
        games.push(GameEntry {
            id: custom.id.clone(),
            name: custom.name.clone(),
            source: GameSource::Manual,
            cover: None,
            local_cover: None,
            favorite: favs.contains(&custom.id),
            process_name,
            detail: custom.path.clone(),
            launch_kind,
        });
    }

    games.retain(|g| !hidden.contains(&g.id));
    games.sort_by(|a, b| {
        b.favorite.cmp(&a.favorite).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });

    GamesCatalog {
        games,
        scan_folders: config.scan_folders.clone(),
        scanned_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    }
}

/// Jogos cujo nome contém o termo, sem diferenciar acentos nem maiúsculas.
pub(crate) fn search(config: &GamesConfig, term: &str) -> Vec<GameEntry> {
    let term = crate::memory::connect_fold(term.trim());
    let mut games = build_catalog(config).games;
    games.retain(|game| crate::memory::connect_fold(&game.name).contains(&term));
    games.truncate(20);
    games
}

pub fn launch_game_by_id(
    app: &AppHandle,
    store: &GamesStore,
    game_id: &str,
) -> Result<String, String> {
    let config = store.load()?;
    let catalog = build_catalog(&config);
    let game = catalog
        .games
        .into_iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Jogo não encontrado no catálogo deste computador.".to_owned())?;

    match game.launch_kind {
        LaunchKind::Uri(uri) => app
            .opener()
            .open_url(&uri, None::<&str>)
            .map_err(|_| format!("Não foi possível iniciar {}.", game.name))?,
        LaunchKind::ShellPath(path) => {
            if !path.is_file() {
                return Err(format!(
                    "Arquivo de atalho não encontrado: {}",
                    path.display()
                ));
            }
            app.opener()
                .open_path(path.to_string_lossy().as_ref(), None::<&str>)
                .map_err(|_| format!("Não foi possível abrir {}.", game.name))?;
        }
        LaunchKind::Executable { path, args } => {
            if !path.is_file() {
                return Err("Executável não encontrado.".into());
            }
            let mut cmd = std::process::Command::new(&path);
            if !args.is_empty() {
                cmd.args(&args);
            }
            if let Some(parent) = path.parent() {
                cmd.current_dir(parent);
            }
            cmd.spawn()
                .map_err(|_| format!("Falha ao executar {}.", game.name))?;
        }
    }
    Ok(format!("Iniciando {}…", game.name))
}

#[cfg(target_os = "windows")]
pub fn running_process_names() -> HashSet<String> {
    use std::os::windows::process::CommandExt;
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(0x08000000)
        .output()
    else {
        return HashSet::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut set = HashSet::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                set.insert(rest[..end].to_ascii_lowercase());
            }
        }
    }
    set
}

#[cfg(not(target_os = "windows"))]
pub fn running_process_names() -> HashSet<String> {
    HashSet::new()
}

#[tauri::command]
pub async fn games_catalog(store: State<'_, GamesStore>) -> Result<GamesCatalog, String> {
    let config = store.load()?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = build_catalog(&config);
        for game in &mut catalog.games {
            if let Some(cover) = game
                .local_cover
                .as_deref()
                .and_then(game_artwork::local_image)
            {
                game.cover = Some(cover);
            }
        }
        catalog
    })
    .await
    .map_err(|_| "Não foi possível listar os jogos deste PC.".into())
}

#[tauri::command]
pub async fn launch_game(window: WebviewWindow, game_id: String) -> Result<String, Failure> {
    from_window(&window, Action::LaunchGame { game: game_id }, false)
        .await
        .map(|outcome| outcome.message)
}

#[tauri::command]
pub fn toggle_game_favorite(store: State<'_, GamesStore>, game_id: String) -> Result<bool, String> {
    let mut config = store.load()?;
    let now_fav = if let Some(idx) = config.favorites.iter().position(|id| id == &game_id) {
        config.favorites.remove(idx);
        false
    } else {
        config.favorites.push(game_id);
        true
    };
    store.save(&config)?;
    Ok(now_fav)
}

#[tauri::command]
pub fn add_scan_folder(store: State<'_, GamesStore>, folder: String) -> Result<(), String> {
    let trimmed = folder.trim().to_owned();
    let path = Path::new(&trimmed);
    if !path.is_dir() {
        return Err("Selecione uma pasta existente no computador.".into());
    }
    let mut config = store.load()?;
    if !config
        .scan_folders
        .iter()
        .any(|f| f.eq_ignore_ascii_case(&trimmed))
    {
        config.scan_folders.push(trimmed);
        store.save(&config)?;
    }
    Ok(())
}

#[tauri::command]
pub fn remove_scan_folder(store: State<'_, GamesStore>, folder: String) -> Result<(), String> {
    let mut config = store.load()?;
    config
        .scan_folders
        .retain(|f| !f.eq_ignore_ascii_case(&folder));
    store.save(&config)?;
    Ok(())
}

#[tauri::command]
pub fn add_custom_game(
    store: State<'_, GamesStore>,
    name: String,
    path: String,
    args: Option<String>,
) -> Result<(), String> {
    let clean_name = name.trim().to_owned();
    let clean_path = path.trim().to_owned();
    if clean_name.is_empty() {
        return Err("Informe o nome do jogo.".into());
    }
    let p = Path::new(&clean_path);
    if !p.is_file() {
        return Err("O arquivo do jogo não foi encontrado.".into());
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["exe", "lnk", "url"].contains(&ext.as_str()) {
        return Err("Use um arquivo .exe, .lnk ou .url.".into());
    }
    let mut config = store.load()?;
    let id = format!(
        "manual:{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    );
    config.custom_games.push(CustomGame {
        id,
        name: clean_name,
        path: clean_path,
        args: args.unwrap_or_default().trim().to_owned(),
        process_name: None,
    });
    store.save(&config)?;
    Ok(())
}

#[tauri::command]
pub fn remove_custom_game(store: State<'_, GamesStore>, game_id: String) -> Result<(), String> {
    let mut config = store.load()?;
    config.custom_games.retain(|g| g.id != game_id);
    config.favorites.retain(|id| id != &game_id);
    store.save(&config)?;
    Ok(())
}

#[tauri::command]
pub async fn pick_game_file() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| {
            use std::os::windows::process::CommandExt;
            let script = r#"Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'Jogos e atalhos (*.exe;*.lnk;*.url)|*.exe;*.lnk;*.url'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }"#;
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", script])
                .creation_flags(0x08000000)
                .output()
                .map_err(|_| "Não foi possível abrir o seletor de arquivos.".to_owned())?;
            let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            Ok((!path.is_empty()).then_some(path))
        })
        .await
        .map_err(|_| "Erro ao abrir seletor de arquivo.".to_owned())?
    }
    #[cfg(not(target_os = "windows"))]
    Ok(None)
}

#[tauri::command]
pub async fn pick_game_folder() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| {
            use std::os::windows::process::CommandExt;
            let script = r#"Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.SelectedPath }"#;
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", script])
                .creation_flags(0x08000000)
                .output()
                .map_err(|_| "Não foi possível abrir o seletor de pastas.".to_owned())?;
            let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            Ok((!path.is_empty()).then_some(path))
        })
        .await
        .map_err(|_| "Erro ao abrir seletor de pasta.".to_owned())?
    }
    #[cfg(not(target_os = "windows"))]
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_vdf_and_acf() {
        let vdf = r#"
        "libraryfolders"
        {
            "0" { "path" "C:\\Program Files (x86)\\Steam" }
            "1" { "path" "D:\\SteamLibrary" }
        }"#;
        let libs = parse_steam_library_folders(vdf);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));

        let acf = r#"
        "AppState"
        {
            "appid" "1245620"
            "name" "ELDEN RING"
            "installdir" "ELDEN RING"
        }"#;
        let (id, name, dir) = parse_steam_manifest(acf).unwrap();
        assert_eq!(id, "1245620");
        assert_eq!(name, "ELDEN RING");
        assert_eq!(dir.as_deref(), Some("ELDEN RING"));
    }

    #[test]
    fn skips_steam_common_redistributables() {
        let acf = r#"
        "AppState"
        {
            "appid" "228980"
            "name" "Steamworks Common Redistributables"
        }"#;
        assert!(parse_steam_manifest(acf).is_none());
    }

    #[test]
    fn extracts_xbox_microsoft_game_config_fields() {
        let xml = r#"<Game configVersion="1"><Identity Name="1234.HaloInfinite"/><Executable Name="HaloInfinite.exe" Id="Game"/><ShellVisuals DefaultDisplayName="Halo Infinite"/></Game>"#;
        assert_eq!(
            extract_xml_attr(xml, "ShellVisuals", "DefaultDisplayName").as_deref(),
            Some("Halo Infinite")
        );
        assert_eq!(
            extract_xml_attr(xml, "Executable", "Name").as_deref(),
            Some("HaloInfinite.exe")
        );
    }
}
