//! Onde a análise pode entrar e o que a limpeza pode tocar. As duas checagens são separadas: a
//! limpeza decide pelo caminho, do zero, sem confiar no que a análise guardou.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};

use serde::Serialize;

use super::found::Reason;
use crate::memory::{
    collectors::{
        filesystem::{self, is_link, path_key, under},
        volume,
    },
    models::MemoryError,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Refusal {
    Unavailable,
    Protected,
    Linked,
    /// Pendrive, rede ou outro disco que não é fixo.
    NotFixed,
    /// No disco do sistema, só a pasta da pessoa.
    OutsideHome,
    AlreadyIncluded,
}

/// Pastas deste computador que importam para as regras.
#[derive(Clone)]
pub(crate) struct Home {
    pub(crate) path: PathBuf,
    pub(crate) downloads: Option<PathBuf>,
    /// Dados do próprio SYNC.
    pub(crate) own: Option<PathBuf>,
}

/// Uma pasta autorizada para a análise.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Root {
    pub(crate) id: String,
    pub(crate) path: PathBuf,
    /// Identidade do disco, quando não é o do sistema.
    pub(crate) volume: Option<String>,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn readable(path: &Path) -> bool {
    path.is_absolute()
        && path.components().all(|part| part != Component::ParentDir)
        && path.to_str().is_some_and(|text| {
            text.len() <= 3_500 && !text.chars().any(|c| c.is_control() || c == '\u{202e}')
        })
}

/// Confere uma pasta escolhida agora e diz a identidade do disco dela.
pub(crate) fn select(path: &Path, home: &Path) -> Result<(PathBuf, Option<String>), Refusal> {
    if !readable(path) {
        return Err(Refusal::Protected);
    }
    let home = home.canonicalize().map_err(|_| Refusal::Unavailable)?;
    let real = path.canonicalize().map_err(|_| Refusal::Unavailable)?;
    if !real.is_dir() {
        return Err(Refusal::Unavailable);
    }
    if path_key(&real) != path_key(path) {
        return Err(Refusal::Linked);
    }
    if let Ok(relative) = real.strip_prefix(&home) {
        if relative.iter().any(|part| closed(&part.to_string_lossy())) {
            return Err(Refusal::Protected);
        }
        return Ok((real, None));
    }
    let disk = volume::fixed(&real, &home).map_err(|problem| match problem {
        MemoryError::FolderNotFixed => Refusal::NotFixed,
        MemoryError::FolderOutsideHome => Refusal::OutsideHome,
        _ => Refusal::Unavailable,
    })?;
    let relative = real
        .strip_prefix(&disk.root)
        .map_err(|_| Refusal::Unavailable)?;
    if !relative.as_os_str().is_empty() && filesystem::system_folder(relative)
        || relative.iter().any(|part| closed(&part.to_string_lossy()))
    {
        return Err(Refusal::Protected);
    }
    Ok((real, Some(disk.id)))
}

impl Root {
    /// A pasta ainda é a mesma, no mesmo disco?
    pub(crate) fn check(&self, home: &Path) -> Result<(), Refusal> {
        match select(&self.path, home)? {
            (path, volume) if path == self.path && volume == self.volume => Ok(()),
            _ => Err(Refusal::Unavailable),
        }
    }
}

/// Pastas em que uma pessoa não guarda arquivos soltos: ocultas, do sistema e de segredos.
fn closed(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "library" | "appdata" | "$recycle.bin" | "system volume information"
        )
        || secret(&name)
        || backup(&name)
        || package(&name).is_some()
}

/// Cópias de segurança. Um arquivo de lá parece sobra, mas é a cópia que a pessoa quis guardar.
pub(super) fn backup(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "backups.backupdb" | "filehistory" | "windowsimagebackup"
    )
}

/// Chaves, senhas e perfis. O nome não aparece em nenhum resultado.
pub(super) fn secret(name: &str) -> bool {
    let name = name.to_lowercase();
    filesystem::sensitive_name(&name)
        || matches!(
            name.as_str(),
            ".ssh"
                | ".gnupg"
                | ".aws"
                | ".azure"
                | ".kube"
                | "credentials"
                | "secrets"
                | "keychains"
        )
        || name.starts_with("credentials.")
        || name.starts_with("secrets.")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || [
            ".key",
            ".pem",
            ".p12",
            ".pfx",
            ".ppk",
            ".kdbx",
            ".env",
            ".p8",
            ".jks",
            ".keystore",
        ]
        .iter()
        .any(|end| name.ends_with(end))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Package {
    /// Um aplicativo, que o sistema mostra como um arquivo só.
    Application,
    /// Fotos, músicas e vídeos geridos por outro programa.
    Library,
    Bundle,
}

pub(super) fn package(name: &str) -> Option<Package> {
    let name = name.to_lowercase();
    let (stem, end) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    match end {
        "app" => Some(Package::Application),
        "photoslibrary"
        | "photolibrary"
        | "musiclibrary"
        | "tvlibrary"
        | "aplibrary"
        | "migratedphotolibrary" => Some(Package::Library),
        "bundle" | "framework" | "fcpbundle" | "logicx" | "band" | "xcarchive" | "rtfd"
        | "sparsebundle" | "backupbundle" | "pkgf" | "plugin" | "kext" => Some(Package::Bundle),
        _ => None,
    }
}

/// A pasta de um jogo instalado por uma loja.
pub(super) fn game(path: &Path) -> bool {
    let parent = path.parent().map(name_of).unwrap_or_default();
    match parent.as_str() {
        "common" => {
            path.parent().and_then(Path::parent).map(name_of).as_deref() == Some("steamapps")
        }
        "epic games" | "xboxgames" | "gog games" | "riot games" => true,
        _ => false,
    }
}

/// Sombreados que a Steam prepara de novo, em qualquer biblioteca dela.
pub(super) fn shaders(path: &Path) -> Option<&'static str> {
    let parent = path.parent().map(name_of);
    (name_of(path) == "shadercache" && parent.as_deref() == Some("steamapps")).then_some("Steam")
}

/// Uma pasta de dependências ou de compilação, com a prova de que o projeto a cria de novo.
pub(crate) fn generated(path: &Path) -> Option<&'static str> {
    let beside = |file: &str| path.with_file_name(file).is_file();
    match name_of(path).as_str() {
        "node_modules" if beside("package.json") => Some("npm"),
        "target"
            if beside("Cargo.toml")
                && (path.join("CACHEDIR.TAG").is_file()
                    || path.join(".rustc_info.json").is_file()) =>
        {
            Some("Cargo")
        }
        ".venv" | "venv" if path.join("pyvenv.cfg").is_file() => Some("Python"),
        "pods" if beside("Podfile") => Some("CocoaPods"),
        _ => None,
    }
}

/// Caches reconhecidos, sempre pelo caminho exato a partir da pasta da pessoa.
#[cfg(target_os = "macos")]
const CACHES: &[(&str, &str)] = &[
    ("Library/Caches/Homebrew", "Homebrew"),
    ("Library/Caches/pip", "pip"),
    ("Library/Caches/Yarn", "Yarn"),
    ("Library/Caches/pnpm", "pnpm"),
    ("Library/Caches/CocoaPods", "CocoaPods"),
    ("Library/Caches/go-build", "Go"),
    ("Library/Caches/node-gyp", "node-gyp"),
    ("Library/Caches/typescript", "TypeScript"),
    ("Library/Caches/electron", "Electron"),
    ("Library/Caches/ms-playwright", "Playwright"),
    ("Library/Caches/Cypress", "Cypress"),
    ("Library/Caches/Google/Chrome", "Google Chrome"),
    ("Library/Caches/Microsoft Edge", "Microsoft Edge"),
    ("Library/Caches/BraveSoftware/Brave-Browser", "Brave"),
    ("Library/Caches/Firefox", "Firefox"),
    ("Library/Caches/com.spotify.client", "Spotify"),
    ("Library/Developer/Xcode/DerivedData", "Xcode"),
    (
        "Library/Developer/CoreSimulator/Caches",
        "Simulador do Xcode",
    ),
    ("Library/Caches/JetBrains", "JetBrains"),
    (
        "Library/Caches/com.microsoft.VSCode.ShipIt",
        "atualizações do VS Code",
    ),
    (".npm/_cacache", "npm"),
    (".cargo/registry/cache", "Cargo"),
    (".gradle/caches", "Gradle"),
];
#[cfg(not(target_os = "macos"))]
const CACHES: &[(&str, &str)] = &[
    ("AppData/Local/npm-cache/_cacache", "npm"),
    ("AppData/Local/pip/cache", "pip"),
    ("AppData/Local/Yarn/Cache", "Yarn"),
    ("AppData/Local/go-build", "Go"),
    ("AppData/Local/node-gyp/Cache", "node-gyp"),
    ("AppData/Local/electron/Cache", "Electron"),
    ("AppData/Local/ms-playwright", "Playwright"),
    ("AppData/Local/Cypress/Cache", "Cypress"),
    ("AppData/Local/NuGet/v3-cache", "NuGet"),
    ("AppData/Local/D3DSCache", "vídeo do DirectX"),
    ("AppData/Local/NVIDIA/DXCache", "vídeo da NVIDIA"),
    ("AppData/Local/NVIDIA/GLCache", "vídeo da NVIDIA"),
    ("AppData/Local/AMD/DxCache", "vídeo da AMD"),
    ("AppData/Local/AMD/DxcCache", "vídeo da AMD"),
    ("AppData/Local/AMD/VkCache", "vídeo da AMD"),
    (
        "AppData/Local/Google/Chrome/User Data/Default/Code Cache",
        "Google Chrome",
    ),
    (
        "AppData/Local/Microsoft/Edge/User Data/Default/Code Cache",
        "Microsoft Edge",
    ),
    ("AppData/Roaming/discord/Cache", "Discord"),
    ("AppData/Roaming/discord/Code Cache", "Discord"),
    ("AppData/Roaming/Code/Cache", "VS Code"),
    ("AppData/Roaming/Code/CachedData", "VS Code"),
    (
        "AppData/Local/Google/Chrome/User Data/Default/Cache",
        "Google Chrome",
    ),
    (
        "AppData/Local/Microsoft/Edge/User Data/Default/Cache",
        "Microsoft Edge",
    ),
    (".cargo/registry/cache", "Cargo"),
    (".gradle/caches", "Gradle"),
];
/// Pastas que juntam sobras. A pasta fica: só sai o que está nela há tempo suficiente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(super) enum Litter {
    Temporary,
    Log,
}

impl Litter {
    /// Dias sem mudança antes de algo daqui poder sair.
    pub(super) fn rest(self) -> u32 {
        match self {
            Self::Temporary => 7,
            Self::Log => 30,
        }
    }

    pub(super) fn reason(self, days: u32) -> Reason {
        match self {
            Self::Temporary => Reason::Temporary { days },
            Self::Log => Reason::Log { days },
        }
    }
}

/// O macOS limpa os próprios temporários, então só os registros entram.
#[cfg(target_os = "macos")]
const LITTER: &[(&str, Litter)] = &[("Library/Logs", Litter::Log)];
#[cfg(not(target_os = "macos"))]
const LITTER: &[(&str, Litter)] = &[
    ("AppData/Local/Temp", Litter::Temporary),
    ("AppData/Local/CrashDumps", Litter::Log),
    (
        "AppData/Local/Microsoft/Windows/WER/ReportArchive",
        Litter::Log,
    ),
    (
        "AppData/Local/Microsoft/Windows/WER/ReportQueue",
        Litter::Log,
    ),
];

/// Fora dos caches, a análise só entra aqui dentro das pastas de programas.
const PASSAGES: &[&str] = &["Library/Application Support/Steam/steamapps/common"];

pub(super) struct Known {
    caches: HashMap<String, &'static str>,
    litter: HashMap<String, Litter>,
    passages: HashSet<String>,
}

impl Known {
    pub(super) fn new(home: &Path) -> Self {
        let mut passages = HashSet::new();
        let mut open = |place: &str, whole: bool| {
            let mut parts: Vec<_> = place.split('/').collect();
            if !whole {
                parts.pop();
            }
            let mut path = home.to_path_buf();
            for part in parts {
                path.push(part);
                passages.insert(path_key(&path));
            }
        };
        for (place, _) in CACHES {
            open(place, false);
        }
        for (place, _) in LITTER {
            open(place, false);
        }
        for place in PASSAGES {
            open(place, true);
        }
        let key = |place: &str| {
            let parts = place.split('/');
            path_key(&parts.fold(home.to_path_buf(), |path, part| path.join(part)))
        };
        Self {
            caches: CACHES
                .iter()
                .map(|(place, tool)| (key(place), *tool))
                .collect(),
            litter: LITTER
                .iter()
                .map(|(place, kind)| (key(place), *kind))
                .collect(),
            passages,
        }
    }

    pub(super) fn cache(&self, path: &Path) -> Option<&'static str> {
        self.caches.get(&path_key(path)).copied()
    }

    pub(super) fn litter(&self, path: &Path) -> Option<Litter> {
        self.litter.get(&path_key(path)).copied()
    }

    /// Uma pasta fechada que leva a um cache reconhecido.
    pub(super) fn passage(&self, path: &Path) -> bool {
        self.passages.contains(&path_key(path))
    }
}

/// A limpeza pode tocar neste item? Pastas, só as reconhecidas. Arquivos, só os que estão soltos em
/// pastas comuns da pessoa.
pub(super) fn may_clean(root: &Root, relative: &Path, home: &Home, reasons: &[Reason]) -> bool {
    let normal = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let path = root.path.join(relative);
    if relative.as_os_str().is_empty() || !normal || !readable(&path) {
        return false;
    }
    let inside = |place: &Option<PathBuf>| {
        place.as_ref().is_some_and(|place| {
            under(&path_key(&path), &path_key(place)) || under(&path_key(place), &path_key(&path))
        })
    };
    if inside(&home.own) {
        return false;
    }
    let Ok(metadata) = fs::symlink_metadata(&path) else {
        return false;
    };
    let Ok(person) = home.path.canonicalize() else {
        return false;
    };
    let wanted = |test: fn(&Reason) -> bool| reasons.iter().any(test);
    // Uma sobra é reconhecida pela pasta em que está solta, seja arquivo ou pasta.
    if wanted(|reason| matches!(reason, Reason::Temporary { .. } | Reason::Log { .. })) {
        return !secret(&name_of(&path))
            && !is_link(&metadata)
            && path
                .parent()
                .is_some_and(|folder| Known::new(&person).litter(folder).is_some());
    }
    if metadata.is_dir() {
        return wanted(|reason| matches!(reason, Reason::Cache { .. }))
            && (Known::new(&person).cache(&path).is_some()
                || shaders(&path).is_some() && !stored(relative))
            || wanted(|reason| matches!(reason, Reason::Generated { .. }))
                && generated(&path).is_some()
                && !relative.parent().is_some_and(|parent| {
                    parent.iter().any(|part| closed(&part.to_string_lossy()))
                });
    }
    if !metadata.is_file()
        || relative.iter().any(|part| closed(&part.to_string_lossy()))
        || root.volume.is_some() && filesystem::system_folder(relative)
    {
        return false;
    }
    // Nada dentro de um projeto ou de um jogo instalado.
    loose(root, &path, &person, home)
}

/// O caminho passa por uma cópia de segurança?
fn stored(relative: &Path) -> bool {
    relative.iter().any(|part| backup(&part.to_string_lossy()))
}

/// Nenhuma pasta acima é um projeto ou um jogo, mesmo fora da parte autorizada.
fn loose(root: &Root, path: &Path, person: &Path, home: &Home) -> bool {
    path.ancestors()
        .skip(1)
        .take_while(|folder| root.volume.is_some() || folder.starts_with(person))
        .all(|folder| {
            let common = folder == person || home.downloads.as_deref() == Some(folder);
            (common || !project(folder)) && !game(folder) && generated(folder).is_none()
        })
}

/// A pasta autorizada fica dentro de um projeto?
pub(super) fn within_project(root: &Root, person: &Path, home: &Home) -> bool {
    root.path != person && !loose(root, &root.path, person, home)
}

const MANIFESTS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "Gemfile",
    "pubspec.yaml",
    "Podfile",
    "CMakeLists.txt",
];

pub(super) fn manifest(name: &str) -> bool {
    MANIFESTS.contains(&name)
        || name.ends_with(".sln")
        || name.ends_with(".xcodeproj")
        || name.ends_with(".csproj")
}

fn project(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(entries) => entries
            .flatten()
            .any(|entry| manifest(&entry.file_name().to_string_lossy())),
        // Sem conseguir olhar, não dá para dizer que não é.
        Err(_) => true,
    }
}
