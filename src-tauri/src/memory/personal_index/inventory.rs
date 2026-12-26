use serde_json::{json, Map, Value};
use std::path::Path;
use tauri::{AppHandle, Manager};

use super::{Entry, IndexKind};
use crate::{
    games::Games,
    memory::models::{MemoryError, MemoryResult},
};

mod hardware;

pub(super) fn read(
    app: &AppHandle,
    kind: IndexKind,
    home: Option<&Path>,
) -> MemoryResult<Vec<Entry>> {
    match kind {
        IndexKind::Applications => applications(home),
        IndexKind::Device => {
            let (name, data) = device(home);
            Ok(vec![Entry::inventory(
                "local".into(),
                name,
                Value::Object(data),
            )])
        }
        IndexKind::Games => {
            let games = app
                .try_state::<Games>()
                .ok_or(MemoryError::IndexSourceUnavailable)?
                .list()
                .map_err(|_| MemoryError::IndexSourceUnavailable)?;
            Ok(games
                .into_iter()
                .take(2_000)
                .map(|game| {
                    let source = serde_json::to_value(game.source).unwrap_or(Value::Null);
                    let state = if source.as_str() == Some("manual") {
                        "Cadastrado"
                    } else {
                        "Identificado"
                    };
                    Entry::inventory(
                        game.id,
                        game.name,
                        json!({ "launcher": source, "status": state, "origin": "Biblioteca do SYNC" }),
                    )
                })
                .collect())
        }
        IndexKind::Files => Err(MemoryError::InvalidFolder),
    }
}

fn value(map: &mut Map<String, Value>, name: &str, item: Option<impl Into<Value>>) {
    if let Some(item) = item {
        map.insert(name.into(), item.into());
    }
}

/// Programas que o Windows diz estarem instalados ou registrados.
#[cfg(target_os = "windows")]
fn installed() -> (bool, Vec<Entry>) {
    use crate::core::registry::{Key, UNINSTALL};
    let mut result = Vec::new();
    let mut readable = false;
    for (view, label) in UNINSTALL {
        let Some(group) = Key::open(view, crate::core::registry::UNINSTALL_PATH) else {
            continue;
        };
        readable = true;
        for (key, item) in group.children(2_000) {
            if let Some(name) = item.text("DisplayName") {
                result.push(Entry::inventory(
                    format!("{}:{key}", view.tag()),
                    name,
                    json!({
                        "version": item.text("DisplayVersion"),
                        "publisher": item.text("Publisher"),
                        "origin": label, "platform": "Windows", "status": "Instalado",
                    }),
                ));
            }
        }
    }
    let path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    let mut registrations = std::collections::HashSet::new();
    for (view, _) in [UNINSTALL[2], UNINSTALL[0], UNINSTALL[1]] {
        let Some(group) = Key::open(view, path) else {
            continue;
        };
        readable = true;
        for (executable, entry) in group.children(1_000) {
            let Some(target) = entry.text("") else {
                continue;
            };
            let target = target.trim_matches('"').to_lowercase();
            if !registrations.insert((executable.to_lowercase(), target)) {
                continue;
            }
            let Some(name) = executable
                .strip_suffix(".exe")
                .or_else(|| executable.strip_suffix(".EXE"))
            else {
                continue;
            };
            result.push(Entry::inventory(
                format!("app-path:{}:{}", view.tag(), executable.to_lowercase()),
                name.to_owned(),
                json!({
                    "identifier": executable, "platform": "Windows",
                    "origin":"App Paths do Windows", "status": "Registrado pelo sistema",
                }),
            ));
        }
    }
    (readable, result)
}

#[cfg(target_os = "windows")]
fn applications(_: Option<&Path>) -> MemoryResult<Vec<Entry>> {
    let (readable, entries) = installed();
    if !readable {
        return Err(MemoryError::IndexSourceUnavailable);
    }
    Ok(entries)
}

#[cfg(target_os = "macos")]
fn applications(home: Option<&Path>) -> MemoryResult<Vec<Entry>> {
    use std::collections::HashSet;
    let mut roots = vec![
        "/Applications".into(),
        "/Applications/Utilities".into(),
        "/System/Applications".into(),
        "/System/Applications/Utilities".into(),
    ];
    if let Some(home) = home {
        roots.push(home.join("Applications"));
    }
    let mut entries = Vec::new();
    let mut readable = false;
    let mut seen = HashSet::new();
    for (scope, root) in roots.into_iter().enumerate() {
        if !std::fs::symlink_metadata(&root)
            .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink())
        {
            continue;
        }
        let Ok(items) = std::fs::read_dir(&root) else {
            continue;
        };
        readable = true;
        for item in items.take(2_000).flatten() {
            let path = item.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("app")
                || !item
                    .file_type()
                    .is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())
            {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            let metadata = bundle_metadata(&path);
            let display_name = metadata
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(name)
                .to_owned();
            let mut metadata = metadata;
            metadata.remove("name");
            metadata.insert("origin".into(), json!("Pasta convencional de aplicativos"));
            metadata.insert("platform".into(), json!("macOS"));
            metadata.insert("status".into(), json!("Bundle instalado"));
            if let (Some(identifier), Some(version)) = (
                metadata.get("identifier").and_then(Value::as_str),
                metadata.get("version").and_then(Value::as_str),
            ) {
                if !seen.insert((identifier.to_owned(), version.to_owned())) {
                    continue;
                }
            }
            entries.push(Entry::inventory(
                format!("{scope}:{name}"),
                display_name,
                Value::Object(metadata),
            ));
        }
    }
    if readable {
        Ok(entries)
    } else {
        Err(MemoryError::IndexSourceUnavailable)
    }
}

#[cfg(target_os = "macos")]
fn bundle_metadata(path: &Path) -> Map<String, Value> {
    let [name, shown, identifier, version, short] = crate::core::bundle::texts(
        path,
        [
            c"CFBundleName",
            c"CFBundleDisplayName",
            c"CFBundleIdentifier",
            c"CFBundleVersion",
            c"CFBundleShortVersionString",
        ],
    );
    let mut data = Map::new();
    value(&mut data, "name", shown.or(name));
    value(&mut data, "identifier", identifier);
    value(&mut data, "version", short.or(version));
    data
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn applications(_: Option<&Path>) -> MemoryResult<Vec<Entry>> {
    Err(MemoryError::CollectorUnavailable)
}

fn device(home: Option<&Path>) -> (String, Map<String, Value>) {
    let mut data = Map::new();
    value(&mut data, "architecture", Some(std::env::consts::ARCH));
    value(
        &mut data,
        "logicalCoresAvailable",
        std::thread::available_parallelism()
            .ok()
            .map(|n| n.get() as u64),
    );
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Storage::FileSystem::GetDiskFreeSpaceExW,
            System::SystemInformation::{
                GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX,
            },
        };
        let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        let mut installed_kib = 0u64;
        memory.dwLength = std::mem::size_of_val(&memory) as u32;
        if unsafe { GlobalMemoryStatusEx(&mut memory) } != 0 {
            value(&mut data, "usableRamBytes", Some(memory.ullTotalPhys));
            value(&mut data, "availableRamBytes", Some(memory.ullAvailPhys));
        }
        if unsafe { GetPhysicallyInstalledSystemMemory(&mut installed_kib) } != 0 {
            value(
                &mut data,
                "installedRamBytes",
                installed_kib.checked_mul(1024),
            );
        }
        value(&mut data, "physicalCores", hardware::physical_cores());
        let volumes = hardware::volumes();
        if !volumes.is_empty() {
            data.insert("volumes".into(), json!(volumes));
        }
        let adapters = hardware::adapters();
        if !adapters.is_empty() {
            data.insert("adapters".into(), json!(adapters));
        }
        if let Some(path) = home {
            let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let (mut available, mut capacity) = (0, 0);
            if unsafe {
                GetDiskFreeSpaceExW(
                    path.as_ptr(),
                    &mut available,
                    &mut capacity,
                    std::ptr::null_mut(),
                )
            } != 0
            {
                value(&mut data, "volumeBytes", Some(capacity));
                value(&mut data, "freeVolumeBytes", Some(available));
            }
        }
        value(&mut data, "system", Some("Windows"));
        value(
            &mut data,
            "systemVersion",
            crate::core::registry::system(nt, "CurrentBuildNumber")
                .map(|build| format!("Build {build}")),
        );
        value(
            &mut data,
            "processor",
            crate::core::registry::system(
                r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
                "ProcessorNameString",
            ),
        );
        let name = std::env::var("COMPUTERNAME")
            .ok()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Este computador".into());
        (name, data)
    }
    #[cfg(target_os = "macos")]
    {
        fn native(path: &str, args: &[&str]) -> Option<String> {
            let result = std::process::Command::new(path)
                .args(args)
                .env_clear()
                .output()
                .ok()?;
            if !result.status.success() || result.stdout.len() > 4_096 {
                return None;
            }
            let result = String::from_utf8(result.stdout).ok()?.trim().to_owned();
            (!result.is_empty()).then_some(result)
        }
        value(&mut data, "system", Some("macOS"));
        value(
            &mut data,
            "systemVersion",
            native("/usr/bin/sw_vers", &["-productVersion"]),
        );
        value(
            &mut data,
            "processor",
            native("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"]),
        );
        value(
            &mut data,
            "installedRamBytes",
            native("/usr/sbin/sysctl", &["-n", "hw.memsize"])
                .and_then(|size| size.parse::<u64>().ok()),
        );
        value(
            &mut data,
            "physicalCores",
            native("/usr/sbin/sysctl", &["-n", "hw.physicalcpu"])
                .and_then(|count| count.parse::<u32>().ok()),
        );
        let adapters = hardware::adapters();
        if !adapters.is_empty() {
            data.insert("adapters".into(), json!(adapters));
        }
        if let Some(path) = home.and_then(Path::to_str) {
            if let Some(df) = native("/bin/df", &["-kP", path]) {
                let fields = df
                    .lines()
                    .nth(1)
                    .unwrap_or_default()
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>();
                let bytes = |column| {
                    fields
                        .get(column)
                        .and_then(|text: &&str| text.parse::<u64>().ok())
                        .and_then(|n| n.checked_mul(1024))
                };
                value(&mut data, "volumeBytes", bytes(1));
                value(&mut data, "freeVolumeBytes", bytes(3));
                value(&mut data, "usedVolumeBytes", bytes(2));
            }
        }
        (
            native("/usr/sbin/scutil", &["--get", "ComputerName"])
                .unwrap_or_else(|| "Este computador".into()),
            data,
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = home;
        value(&mut data, "system", Some(std::env::consts::OS));
        ("Este computador".into(), data)
    }
}
