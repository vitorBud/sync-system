//! A procura por disco: o que dá para apagar em cada HD ou SSD, sem autorizar pasta por pasta. Usa a
//! mesma leitura e as mesmas conferências da análise. O resultado fica só na memória.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::atomic::{AtomicI64, Ordering},
    thread,
    time::Duration,
};

use serde::Serialize;

use super::{
    disk::{self, Space},
    entry,
    found::{group, safe, Group, Item},
    held, now,
    place::{self, Home, Root},
    scan,
    work::{Cancelled, Work},
    Entry, Problem, Storage, Task,
};

/// Itens mostrados por disco, dos maiores para os menores.
const MOST: usize = 500;
const SYSTEM: &str = "system";
/// Sobras do sistema abaixo disto não valem o desvio.
#[cfg(windows)]
const WORTH: u64 = 100 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Medium {
    Ssd,
    Hdd,
}

/// Um disco fixo conectado agora.
#[derive(Clone, Debug)]
struct Drive {
    id: String,
    root: Root,
    system: bool,
    /// Guarda cópias de segurança do sistema: nada dele é procurado.
    backup: bool,
    /// Onde o disco começa. No do sistema, a leitura fica na pasta da pessoa.
    top: PathBuf,
}

/// O que só o sistema remove, ou só a pessoa esvazia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Outside {
    Trash,
    OldWindows,
    WindowsUpdate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Remainder {
    kind: Outside,
    /// `None` quando o sistema não deixou medir.
    bytes: Option<u64>,
}

struct Swept {
    drive: Drive,
    at_utc_ms: i64,
    /// Falso quando o disco não pôde ser lido.
    readable: bool,
    files: u64,
    items: Vec<Item>,
    outside: Vec<Remainder>,
}

#[derive(Default)]
pub(super) struct Found(Vec<Swept>);

impl Found {
    pub(super) fn roots(&self) -> impl Iterator<Item = Root> + '_ {
        self.0.iter().map(|swept| swept.drive.root.clone())
    }

    pub(super) fn item(&self, id: i64) -> Option<Item> {
        let mut items = self.0.iter().flat_map(|swept| &swept.items);
        items.find(|item| item.id == id).cloned()
    }

    pub(super) fn drop_item(&mut self, id: i64) {
        for swept in &mut self.0 {
            swept.items.retain(|item| item.id != id);
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SweptItem {
    #[serde(flatten)]
    pub(super) entry: Entry,
    /// Nada da pessoa se perde e nada precisa ser refeito à mão.
    pub(super) safe: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SweptView {
    at_utc_ms: i64,
    readable: bool,
    files: u64,
    pub(super) items: Vec<SweptItem>,
    outside: Vec<Remainder>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DriveView {
    pub(super) id: String,
    system: bool,
    /// Letra no Windows, nome do volume no macOS. Vazio no disco do sistema do macOS.
    label: Option<String>,
    /// `None` quando o sistema não informa.
    medium: Option<Medium>,
    backup: bool,
    space: Option<Space>,
    pub(super) result: Option<SweptView>,
}

/// Onde os outros discos estão montados. Imagens abertas e volumes escondidos ficam de fora.
#[cfg(target_os = "macos")]
fn mounts() -> Vec<PathBuf> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let own = |path: &Path| {
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
        let hidden = (libc::MNT_RDONLY | libc::MNT_DONTBROWSE) as u32;
        let read = unsafe { libc::statfs(name.as_ptr(), &mut disk) };
        read == 0 && disk.f_flags & hidden == 0
    };
    std::fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| own(path))
        .collect()
}

#[cfg(windows)]
fn mounts() -> Vec<PathBuf> {
    let letters = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26u8)
        .filter(|index| letters & (1 << index) != 0)
        .map(|index| PathBuf::from(format!(r"\\?\{}:\", char::from(b'A' + index))))
        .collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn mounts() -> Vec<PathBuf> {
    Vec::new()
}

fn connected(home: &Home) -> Vec<Drive> {
    let drive = |id: String, path: PathBuf, volume: Option<String>, top: PathBuf| Drive {
        root: Root {
            id: format!("sweep:{id}"),
            path,
            volume,
        },
        id,
        system: false,
        backup: ["backup_manifest.plist", "Backups.backupdb"]
            .iter()
            .any(|name| top.join(name).exists()),
        top,
    };
    let top = home.path.ancestors().last().unwrap_or(&home.path);
    let own = Drive {
        system: true,
        backup: false,
        ..drive(SYSTEM.into(), home.path.clone(), None, top.to_owned())
    };
    let others = mounts().into_iter().filter_map(|path| {
        // `select` só aceita discos fixos, e diz a identidade de cada um.
        let (path, volume) = place::select(&path, &home.path).ok()?;
        // Dois discos podem responder a mesma identidade. O lugar em que cada um está desempata.
        let mut id = DefaultHasher::new();
        (volume.as_ref()?, &path).hash(&mut id);
        let id = format!("{:016x}", id.finish());
        Some(drive(id, path.clone(), volume, path))
    });
    std::iter::once(own).chain(others).collect()
}

fn label(drive: &Drive) -> Option<String> {
    let text = if cfg!(windows) {
        let text = drive.top.to_string_lossy();
        text.trim_start_matches(r"\\?\")
            .trim_end_matches('\\')
            .to_owned()
    } else if drive.system {
        return None;
    } else {
        drive.top.file_name()?.to_string_lossy().into_owned()
    };
    Some(text)
}

/// O disco tem partes que giram? A pergunta não lê nem abre nenhum arquivo.
#[cfg(windows)]
fn medium(top: &Path) -> Option<Medium> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::{
            Ioctl::{
                PropertyStandardQuery, StorageDeviceSeekPenaltyProperty,
                DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY,
                STORAGE_PROPERTY_QUERY,
            },
            IO::DeviceIoControl,
        },
    };
    let text = top.to_string_lossy();
    let letter = text.trim_start_matches(r"\\?\").chars().next()?;
    let name: Vec<u16> = format!(r"\\.\{letter}:")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
    query.PropertyId = StorageDeviceSeekPenaltyProperty;
    query.QueryType = PropertyStandardQuery;
    let mut reply: DEVICE_SEEK_PENALTY_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let mut length = 0;
    // Acesso zero: só consulta, sem precisar de administrador.
    let done = unsafe {
        let device = CreateFileW(
            name.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if device == INVALID_HANDLE_VALUE {
            return None;
        }
        let done = DeviceIoControl(
            device,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&raw mut reply).cast(),
            size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut length,
            std::ptr::null_mut(),
        );
        CloseHandle(device);
        done
    };
    (done != 0 && length as usize >= size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>()).then_some(
        if reply.IncursSeekPenalty {
            Medium::Hdd
        } else {
            Medium::Ssd
        },
    )
}

#[cfg(not(windows))]
fn medium(_: &Path) -> Option<Medium> {
    None
}

/// Quanto há na Lixeira deste disco. Vazia não aparece.
fn trash(drive: &Drive) -> Option<Remainder> {
    #[cfg(windows)]
    let bytes = {
        use windows::{
            core::HSTRING,
            Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO},
        };
        let text = drive.top.to_string_lossy();
        let mut info = SHQUERYRBINFO {
            cbSize: size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        let name = HSTRING::from(text.trim_start_matches(r"\\?\"));
        unsafe { SHQueryRecycleBinW(&name, &mut info) }
            .ok()
            .map(|()| info.i64Size.max(0) as u64)
    };
    #[cfg(not(windows))]
    let bytes = {
        let folder = if drive.system {
            drive.root.path.join(".Trash")
        } else {
            #[cfg(unix)]
            let person = unsafe { libc::getuid() }.to_string();
            #[cfg(not(unix))]
            let person = String::new();
            drive.top.join(".Trashes").join(person)
        };
        match std::fs::read_dir(&folder) {
            Ok(_) => disk::folder_size(&folder).ok(),
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Some(0),
            // O macOS só mostra a Lixeira a quem tem acesso total ao disco.
            Err(_) => None,
        }
    };
    (bytes != Some(0)).then_some(Remainder {
        kind: Outside::Trash,
        bytes,
    })
}

/// O que ocupa espaço e só o sistema sabe remover.
fn outside(drive: &Drive) -> Vec<Remainder> {
    #[allow(unused_mut)]
    let mut all = Vec::from_iter(trash(drive));
    #[cfg(windows)]
    if drive.system {
        for (kind, place) in [
            (Outside::OldWindows, "Windows.old"),
            (
                Outside::WindowsUpdate,
                r"Windows\SoftwareDistribution\Download",
            ),
        ] {
            let folder = drive.top.join(place);
            if folder.is_dir() {
                // Uma parte pode estar fechada para a conta da pessoa.
                match std::fs::read_dir(&folder).and_then(|_| disk::folder_size(&folder)) {
                    Ok(bytes) if bytes < WORTH => {}
                    bytes => all.push(Remainder {
                        kind,
                        bytes: bytes.ok(),
                    }),
                }
            }
        }
    }
    all
}

fn next_id() -> i64 {
    static LAST: AtomicI64 = AtomicI64::new(0);
    LAST.fetch_sub(1, Ordering::Relaxed) - 1
}

fn run(
    drive: Drive,
    home: &Home,
    started: Duration,
    work: &Work,
) -> Result<Option<Swept>, Cancelled> {
    if drive.backup || drive.root.check(&home.path).is_err() {
        return Ok(None);
    }
    let found = scan::run(&drive.root, home, started.as_nanos() as i64, work)?.ok();
    let readable = found.is_some();
    let (files, mut items) =
        found.map_or_else(Default::default, |found| (found.summary.files, found.items));
    items.retain(|item| group(&item.reasons) == Group::Candidate);
    for item in &mut items {
        work.step()?;
        scan::settle(&drive.root.path, item);
        item.id = next_id();
    }
    // `settle` ainda pode descobrir que uma nuvem acompanha o arquivo.
    items.retain(|item| group(&item.reasons) == Group::Candidate && item.frees > 0);
    items.sort_by_key(|item| std::cmp::Reverse(item.frees));
    items.truncate(MOST);
    Ok(Some(Swept {
        at_utc_ms: started.as_millis() as i64,
        readable,
        files,
        items,
        outside: outside(&drive),
        drive,
    }))
}

impl Storage {
    pub(crate) fn drives(&self) -> Result<Vec<DriveView>, Problem> {
        let home = self.home()?;
        let drives = connected(home);
        let found = held(&self.0.sweep);
        let roots: Vec<_> = found.roots().collect();
        Ok(drives
            .into_iter()
            .map(|drive| {
                let swept = found.0.iter().find(|swept| swept.drive.id == drive.id);
                DriveView {
                    system: drive.system,
                    label: label(&drive),
                    medium: medium(&drive.top),
                    backup: drive.backup,
                    space: disk::space(&drive.root.path, drive.system),
                    result: swept.map(|swept| SweptView {
                        at_utc_ms: swept.at_utc_ms,
                        readable: swept.readable,
                        files: swept.files,
                        outside: swept.outside.clone(),
                        items: swept
                            .items
                            .iter()
                            .map(|item| SweptItem {
                                safe: safe(&item.reasons),
                                entry: entry(item.clone(), &roots, home),
                            })
                            .collect(),
                    }),
                    id: drive.id,
                }
            })
            .collect())
    }

    pub(crate) fn sweep(&self, ids: &[String]) -> Result<(), Problem> {
        let home = self.home()?.clone();
        let mut drives = connected(&home);
        drives.retain(|drive| !drive.backup && ids.contains(&drive.id));
        if drives.is_empty() {
            return Err(Problem::NoDisk);
        }
        let (turn, work) = self.take_turn(Task::Sweep)?;
        let storage = self.clone();
        thread::Builder::new()
            .name("sync-sweep".into())
            .spawn(move || {
                let _turn = turn;
                disk::stay_in_background();
                let _ = storage.search(drives, &home, now(), &work);
            })
            .map_err(|_| Problem::Unavailable)?;
        (self.0.changed)();
        Ok(())
    }

    /// Cada disco troca o próprio resultado quando termina. Cancelar mantém os que já acabaram.
    fn search(
        &self,
        drives: Vec<Drive>,
        home: &Home,
        started: Duration,
        work: &Work,
    ) -> Result<(), Cancelled> {
        for drive in drives {
            let id = drive.id.clone();
            let swept = run(drive, home, started, work)?;
            let mut found = held(&self.0.sweep);
            found.0.retain(|swept| swept.drive.id != id);
            found.0.extend(swept);
            drop(found);
            (self.0.changed)();
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn sweep_home_after(&self, days: u64) {
        let home = self.home().unwrap().clone();
        let mut drives = connected(&home);
        drives.retain(|drive| drive.system);
        let started = now() + Duration::from_secs(days * 86_400);
        self.search(drives, &home, started, &Work::default())
            .unwrap();
    }

    /// O que foi para a Lixeira ainda ocupa espaço. A tela mostra isso logo depois da limpeza.
    pub(super) fn weigh_trash(&self) {
        let drives: Vec<_> = held(&self.0.sweep)
            .0
            .iter()
            .map(|swept| swept.drive.clone())
            .collect();
        for drive in drives {
            let now = trash(&drive);
            let mut found = held(&self.0.sweep);
            if let Some(swept) = found.0.iter_mut().find(|swept| swept.drive.id == drive.id) {
                swept.outside.retain(|item| item.kind != Outside::Trash);
                swept.outside.splice(0..0, now);
            }
        }
    }
}
