use serde_json::{json, Map, Value};
use std::path::Path;
use tauri::{AppHandle, Manager};

use super::{Entry, IndexKind};
use crate::{
    integrations::games::{build_catalog, GamesStore},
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
            let store = app
                .try_state::<GamesStore>()
                .ok_or(MemoryError::IndexSourceUnavailable)?;
            let config = store
                .load()
                .map_err(|_| MemoryError::IndexSourceUnavailable)?;
            Ok(build_catalog(&config)
                .games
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

#[cfg(target_os = "windows")]
mod registry {
    type Key = isize;
    const USER: Key = 0x80000001u32 as i32 as isize;
    const MACHINE: Key = 0x80000002u32 as i32 as isize;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            root: Key,
            name: *const u16,
            options: u32,
            access: u32,
            key: *mut Key,
        ) -> i32;
        fn RegCloseKey(key: Key) -> i32;
        fn RegEnumKeyExW(
            key: Key,
            index: u32,
            name: *mut u16,
            len: *mut u32,
            reserved: *mut u32,
            class: *mut u16,
            class_len: *mut u32,
            time: *mut core::ffi::c_void,
        ) -> i32;
        fn RegQueryValueExW(
            key: Key,
            name: *const u16,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            bytes: *mut u32,
        ) -> i32;
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }
    struct Handle(Key);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
    impl Handle {
        fn open(root: Key, path: &str, view: u32) -> Option<Self> {
            let mut result = 0;
            (unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, 0x0009 | view, &mut result) }
                == 0)
                .then_some(Self(result))
        }
        fn text(&self, name: &str) -> Option<String> {
            let mut output = [0u16; 1024];
            let mut bytes = (output.len() * 2) as u32;
            let mut kind = 0;
            let flags = unsafe {
                RegQueryValueExW(
                    self.0,
                    wide(name).as_ptr(),
                    std::ptr::null_mut(),
                    &mut kind,
                    output.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if flags != 0
                || !matches!(kind, 1 | 2)
                || bytes % 2 != 0
                || bytes as usize > output.len() * 2
            {
                return None;
            }
            let text = String::from_utf16(&output[..bytes as usize / 2]).ok()?;
            let text = text.trim_matches(char::from(0)).trim();
            (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_owned())
        }
        fn child(&self, index: u32) -> Option<String> {
            let mut name = [0u16; 256];
            let mut size = name.len() as u32;
            let result = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut size,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if result != 0 || size as usize >= name.len() {
                return None;
            }
            String::from_utf16(&name[..size as usize]).ok()
        }
    }
    pub(super) fn system(path: &str, key: &str) -> Option<String> {
        Handle::open(MACHINE, path, 0x100)?.text(key)
    }
    pub(super) fn installed() -> (bool, Vec<super::Entry>) {
        let path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        let mut result = Vec::new();
        let mut readable = false;
        for (root, view, label) in [
            (MACHINE, 0x100, "Instalação do sistema (64 bits)"),
            (MACHINE, 0x200, "Instalação do sistema (32 bits)"),
            (USER, 0, "Instalação do usuário"),
        ] {
            let Some(group) = Handle::open(root, path, view) else {
                continue;
            };
            readable = true;
            for index in 0..2_000 {
                let Some(key) = group.child(index) else { break };
                let Some(item) = Handle::open(group.0, &key, view) else {
                    continue;
                };
                if let Some(name) = item.text("DisplayName") {
                    result.push(super::Entry::inventory(
                        format!("{root}:{view}:{key}"),
                        name,
                        super::json!({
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
        for (root, view) in [(USER, 0), (MACHINE, 0x100), (MACHINE, 0x200)] {
            let Some(group) = Handle::open(root, path, view) else {
                continue;
            };
            readable = true;
            for index in 0..1_000 {
                let Some(executable) = group.child(index) else {
                    break;
                };
                let Some(entry) = Handle::open(group.0, &executable, view) else {
                    continue;
                };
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
                result.push(super::Entry::inventory(
                    format!("app-path:{root}:{view}:{}", executable.to_lowercase()),
                    name.to_owned(),
                    super::json!({
                        "identifier": executable, "platform": "Windows",
                        "origin":"App Paths do Windows", "status": "Registrado pelo sistema",
                    }),
                ));
            }
        }
        (readable, result)
    }
}

#[cfg(target_os = "windows")]
fn applications(_: Option<&Path>) -> MemoryResult<Vec<Entry>> {
    let (readable, entries) = registry::installed();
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
    use objc2::{
        class, msg_send,
        runtime::{AnyObject, Bool},
    };
    use std::ffi::{CStr, CString};
    let mut data = Map::new();
    let manifest = path.join("Contents/Info.plist");
    if !std::fs::symlink_metadata(path.join("Contents"))
        .is_ok_and(|meta| meta.is_dir() && !meta.is_symlink())
        || !std::fs::symlink_metadata(&manifest)
            .is_ok_and(|meta| meta.is_file() && !meta.is_symlink() && meta.len() <= 128 * 1024)
    {
        return data;
    }
    let Ok(path) = CString::new(path.to_string_lossy().as_bytes()) else {
        return data;
    };
    // NSBundle reads the static information dictionary. No executable or app data is opened.
    objc2::rc::autoreleasepool(|_| unsafe {
        let text: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
        let bundle: *mut AnyObject = msg_send![class!(NSBundle), bundleWithPath: text];
        let dictionary: *mut AnyObject = msg_send![bundle, infoDictionary];
        for (key, field) in [
            (c"CFBundleName", "name"),
            (c"CFBundleDisplayName", "name"),
            (c"CFBundleIdentifier", "identifier"),
            (c"CFBundleVersion", "version"),
            (c"CFBundleShortVersionString", "version"),
        ] {
            let key: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: key.as_ptr()];
            let item: *mut AnyObject = msg_send![dictionary, objectForKey: key];
            let is_text: Bool = msg_send![item, isKindOfClass: class!(NSString)];
            if !is_text.as_bool() {
                continue;
            }
            let raw: *const std::os::raw::c_char = msg_send![item, UTF8String];
            if !raw.is_null() {
                if let Ok(text) = CStr::from_ptr(raw).to_str() {
                    if !text.is_empty() && text.len() <= 300 && !text.chars().any(char::is_control)
                    {
                        value(&mut data, field, Some(text));
                    }
                }
            }
        }
    });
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
            registry::system(nt, "CurrentBuildNumber").map(|build| format!("Build {build}")),
        );
        value(
            &mut data,
            "processor",
            registry::system(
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
