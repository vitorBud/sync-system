//! Diagnóstico local de uso. O relatório é feito só de números e nomes fixos do próprio SYNC, por
//! isso pode ser exportado sem revelar pastas, computadores, endereços ou conteúdo.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{actions::ActionCore, metrics};
use crate::{assistant, automations, clipboard, connect, games, memory, storage, workspace};

/// Compactar custa ler e gravar o banco inteiro. Só compensa com bastante espaço vago.
const COMPACT_BYTES: u64 = 16 * 1024 * 1024;
const LARGE_BYTES: u64 = 1024 * 1024 * 1024;
const SAMPLE: Duration = Duration::from_secs(1);
static STARTED: OnceLock<Instant> = OnceLock::new();

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Database {
    name: &'static str,
    bytes: u64,
    free_bytes: u64,
    copies_bytes: u64,
    rows: BTreeMap<&'static str, i64>,
    large: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Measured {
    name: metrics::Timing,
    #[serde(flatten)]
    stat: metrics::Stat,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    version: &'static str,
    system: &'static str,
    architecture: &'static str,
    uptime_secs: u64,
    /// Média do último segundo, em que 100 é um núcleo inteiro.
    cpu_percent: Option<f64>,
    cpu_secs: Option<f64>,
    memory_bytes: Option<u64>,
    paired: usize,
    responding: usize,
    databases: Vec<Database>,
    timings: Vec<Measured>,
}

/// Tamanho, espaço vago e contagens. Uma tabela que falta é um erro, e não zero.
pub(crate) fn measure(
    db: &Connection,
    name: &'static str,
    copies_bytes: u64,
    tables: &[(&'static str, &str)],
) -> rusqlite::Result<Database> {
    let (page, pages, free) = pages(db)?;
    let mut rows = BTreeMap::new();
    for (label, query) in tables {
        rows.insert(*label, db.query_row(query, [], |row| row.get(0))?);
    }
    Ok(Database {
        name,
        bytes: page * pages,
        free_bytes: page * free,
        copies_bytes,
        rows,
        large: page * pages > LARGE_BYTES,
    })
}

fn pages(db: &Connection) -> rusqlite::Result<(u64, u64, u64)> {
    db.query_row(
        "SELECT page_size,page_count,freelist_count
         FROM pragma_page_size,pragma_page_count,pragma_freelist_count",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )
}

/// Devolve ao disco o espaço vago quando ele passa de 16 MB e de um quarto do banco. Uma falha,
/// como disco cheio, deixa o banco como estava.
pub(crate) fn compact_if_worthwhile(db: &Connection) -> bool {
    pages(db).is_ok_and(|(page, pages, free)| {
        page * free >= COMPACT_BYTES && free * 4 >= pages && db.execute_batch("VACUUM").is_ok()
    })
}

pub(crate) fn mark_start() {
    let _ = STARTED.set(Instant::now());
}

#[cfg(unix)]
fn cpu_time() -> Option<Duration> {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
        return None;
    }
    let time = |value: libc::timeval| {
        Duration::from_secs(value.tv_sec as u64) + Duration::from_micros(value.tv_usec as u64)
    };
    Some(time(usage.ru_utime) + time(usage.ru_stime))
}

#[cfg(target_os = "macos")]
fn memory_bytes() -> Option<u64> {
    let mut usage: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    let result = unsafe {
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V4,
            (&raw mut usage).cast(),
        )
    };
    (result == 0).then_some(usage.ri_phys_footprint)
}

#[cfg(windows)]
fn cpu_time() -> Option<Duration> {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let mut times = [FILETIME::default(); 4];
    let [created, ended, kernel, user] = &mut times;
    if unsafe { GetProcessTimes(GetCurrentProcess(), created, ended, kernel, user) } == 0 {
        return None;
    }
    let ticks =
        |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Some(Duration::from_nanos(
        (ticks(&times[2]) + ticks(&times[3])).saturating_mul(100),
    ))
}

#[cfg(windows)]
fn memory_bytes() -> Option<u64> {
    use windows_sys::Win32::System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut usage = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    (unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut usage, usage.cb) } != 0)
        .then_some(usage.PagefileUsage as u64)
}

#[cfg(target_os = "linux")]
fn memory_bytes() -> Option<u64> {
    let pages: u64 = std::fs::read_to_string("/proc/self/statm")
        .ok()?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
    Some(pages * page)
}

fn collect(app: &AppHandle) -> Report {
    let before = cpu_time();
    let sampled = Instant::now();
    thread::sleep(SAMPLE);
    let after = cpu_time();
    let elapsed = sampled.elapsed().as_secs_f64();
    let (paired, responding) = connect::presence(app);
    Report {
        version: env!("CARGO_PKG_VERSION"),
        system: std::env::consts::OS,
        architecture: std::env::consts::ARCH,
        uptime_secs: STARTED.get().map_or(0, |start| start.elapsed().as_secs()),
        cpu_percent: before
            .zip(after)
            .map(|(before, after)| after.saturating_sub(before).as_secs_f64() / elapsed * 100.0),
        cpu_secs: after.map(|time| time.as_secs_f64()),
        memory_bytes: memory_bytes(),
        paired,
        responding,
        databases: [
            memory::measure(app),
            connect::measure(app),
            assistant::measure(app),
            automations::measure(app),
            clipboard::measure(app),
            storage::measure(app),
            workspace::measure(app),
            games::measure(app),
            app.state::<ActionCore>().audit.measure(),
        ]
        .into_iter()
        .flatten()
        .collect(),
        timings: metrics::read()
            .into_iter()
            .filter(|(_, stat)| stat.count > 0)
            .map(|(name, stat)| Measured { name, stat })
            .collect(),
    }
}

async fn run<T: Send + 'static>(
    window: WebviewWindow,
    operation: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Janela não autorizada.".into());
    }
    tauri::async_runtime::spawn_blocking(move || operation(window.app_handle()))
        .await
        .map_err(|_| "Não foi possível medir o uso agora.")?
}

#[tauri::command]
pub(crate) async fn diagnostics_read(window: WebviewWindow) -> Result<Report, String> {
    run(window, |app| Ok(collect(app))).await
}

/// Compacta agora, a pedido. Devolve quantos bytes voltaram para o disco.
#[tauri::command]
pub(crate) async fn diagnostics_compact(window: WebviewWindow) -> Result<u64, String> {
    run(window, |app| {
        let size = |app: &AppHandle| {
            [
                memory::measure(app),
                connect::measure(app),
                assistant::measure(app),
            ]
            .into_iter()
            .flatten()
            .map(|database| database.bytes)
            .sum::<u64>()
        };
        let before = size(app);
        assistant::compact(app);
        if !(memory::compact(app) && connect::compact(app)) {
            return Err(
                "Não foi possível compactar agora. Confira o espaço livre no disco e tente de novo."
                    .into(),
            );
        }
        Ok(before.saturating_sub(size(app)))
    })
    .await
}

/// Salva o relatório onde a pessoa escolher. `false` quando ela fecha o seletor.
#[tauri::command]
pub(crate) async fn diagnostics_export(window: WebviewWindow) -> Result<bool, String> {
    let parent = window.clone();
    run(window, move |app| {
        #[cfg(any(windows, target_os = "macos"))]
        {
            use tauri_plugin_dialog::DialogExt;
            let text = serde_json::to_string_pretty(&collect(app))
                .map_err(|_| "Não foi possível preparar o relatório.")?;
            let Some(path) = app
                .dialog()
                .file()
                .set_parent(&parent)
                .set_title(crate::core::language::tr("Salvar diagnóstico do SYNC"))
                .set_file_name("sync-diagnostico.json")
                .add_filter("JSON", &["json"])
                .blocking_save_file()
            else {
                return Ok(false);
            };
            let path = path
                .into_path()
                .map_err(|_| "Este local não pode ser usado.")?;
            write(&path, &text).map_err(|_| "Não foi possível salvar o arquivo nesse local.")?;
            Ok(true)
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = (app, parent);
            Err("Indisponível neste sistema.".into())
        }
    })
    .await
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_this_process() {
        let mut work = 0u64;
        for value in 0..2_000_000u64 {
            work = work.wrapping_add(value * value);
        }
        assert_ne!(work, 1);
        assert!(cpu_time().unwrap() > Duration::ZERO);
        assert!(memory_bytes().unwrap() > 1024 * 1024);
    }

    #[test]
    fn compacts_only_when_there_is_a_lot_of_free_space() {
        let directory = tempfile::tempdir().unwrap();
        let db = Connection::open(directory.path().join("x.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE notes (body BLOB)").unwrap();
        let fill = |count: i64| {
            db.execute_batch(&format!(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<{count})
                 INSERT INTO notes SELECT zeroblob(1048576) FROM n"
            ))
            .unwrap();
        };
        fill(8);
        db.execute("DELETE FROM notes", []).unwrap();
        assert!(!compact_if_worthwhile(&db));
        fill(24);
        db.execute("DELETE FROM notes WHERE rowid % 6 <> 0", [])
            .unwrap();
        let before = measure(&db, "x", 0, &[("notes", "SELECT count(*) FROM notes")]).unwrap();
        assert!(before.free_bytes > COMPACT_BYTES);
        assert!(compact_if_worthwhile(&db));
        let after = measure(&db, "x", 0, &[("notes", "SELECT count(*) FROM notes")]).unwrap();
        assert!(after.free_bytes < 1024 * 1024 && after.bytes < before.bytes);
        assert_eq!(after.rows, before.rows);
    }
}
