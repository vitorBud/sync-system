//! Observação única dos programas em execução. Só verifica enquanto alguém pede algum nome, e
//! só avisa sobre os nomes pedidos. Nenhuma lista de processos é guardada ou enviada.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

use super::events::{Event, Events};

#[derive(Default)]
struct Wanted {
    names: HashSet<String>,
    interval: Duration,
    revision: u64,
}

#[derive(Clone, Default)]
pub(crate) struct ProcessWatch(Arc<(Mutex<Wanted>, Condvar)>);

impl ProcessWatch {
    /// Troca os nomes acompanhados. Sem nomes, a observação dorme por completo.
    pub(crate) fn watch(&self, names: HashSet<String>, interval: Duration) {
        if let Ok(mut wanted) = self.0 .0.lock() {
            if wanted.names != names || wanted.interval != interval {
                wanted.names = names;
                wanted.interval = interval;
                wanted.revision += 1;
                self.0 .1.notify_all();
            }
        }
    }

    pub(crate) fn start(&self, events: Events) {
        let watch = self.clone();
        let _ = std::thread::Builder::new()
            .name("sync-processes".into())
            .spawn(move || watch.run(&events));
    }

    fn run(&self, events: &Events) {
        let mut known = HashMap::new();
        let Ok(mut wanted) = self.0 .0.lock() else {
            return;
        };
        loop {
            if wanted.names.is_empty() {
                known.clear();
                match self.0 .1.wait(wanted) {
                    Ok(guard) => wanted = guard,
                    Err(_) => return,
                }
                continue;
            }
            let (names, interval, revision) =
                (wanted.names.clone(), wanted.interval, wanted.revision);
            drop(wanted);
            // Uma leitura que falhou não quer dizer que tudo fechou.
            if let Some(running) = running() {
                for event in changes(&mut known, &names, &running) {
                    events.publish(event);
                }
            }
            let Ok(guard) = self.0 .0.lock() else {
                return;
            };
            match self
                .0
                 .1
                .wait_timeout_while(guard, interval, |wanted| wanted.revision == revision)
            {
                Ok((guard, _)) => wanted = guard,
                Err(_) => return,
            }
        }
    }
}

/// Compara com a leitura anterior. A primeira leitura de cada nome só estabelece o estado.
fn changes(
    known: &mut HashMap<String, bool>,
    names: &HashSet<String>,
    running: &HashSet<String>,
) -> Vec<Event> {
    known.retain(|name, _| names.contains(name));
    names
        .iter()
        .filter_map(|name| {
            let now = running.contains(name);
            let before = known.insert(name.clone(), now)?;
            (before != now).then(|| Event::Game {
                process: name.clone(),
                running: now,
            })
        })
        .collect()
}

/// Nomes dos executáveis em execução, em minúsculas. `None` quando a leitura falha.
#[cfg(windows)]
pub(crate) fn running() -> Option<HashSet<String>> {
    let names: HashSet<_> = entries()?.into_iter().map(|(_, name)| name).collect();
    (!names.is_empty()).then_some(names)
}

/// Número e nome, em minúsculas, de cada processo.
#[cfg(windows)]
fn entries() -> Option<Vec<(u32, String)>> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut entries = Vec::new();
    let mut found = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while found {
        let length = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..length]).to_lowercase();
        entries.push((entry.th32ProcessID, name));
        found = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };
    Some(entries)
}

#[cfg(unix)]
pub(crate) fn running() -> Option<HashSet<String>> {
    let names: HashSet<_> = paths()?
        .iter()
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_lowercase()))
        .collect();
    (!names.is_empty()).then_some(names)
}

/// Caminhos dos programas em execução que este usuário pode ver. `None` quando a leitura falha.
#[cfg(target_os = "macos")]
pub(crate) fn paths() -> Option<HashSet<PathBuf>> {
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    // Folga para processos abertos entre as duas chamadas.
    let mut pids = vec![0 as libc::pid_t; usize::try_from(count).ok()? + 64];
    let bytes = i32::try_from(std::mem::size_of_val(pids.as_slice())).ok()?;
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(usize::try_from(count).ok()?);
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let paths: HashSet<_> = pids
        .into_iter()
        .filter_map(|pid| {
            let length =
                unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
            let path = std::str::from_utf8(path.get(..usize::try_from(length).ok()?)?).ok()?;
            (!path.is_empty()).then(|| path.into())
        })
        .collect();
    (!paths.is_empty()).then_some(paths)
}

/// Um programa protegido pode recusar a consulta e ficar de fora.
#[cfg(windows)]
pub(crate) fn paths() -> Option<HashSet<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    };
    let mut path = vec![0u16; 32_768];
    let paths: HashSet<_> = entries()?
        .into_iter()
        .filter_map(|(pid, _)| {
            let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if process.is_null() {
                return None;
            }
            let mut length = path.len() as u32;
            let read =
                unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) };
            unsafe { CloseHandle(process) };
            (read != 0).then(|| std::ffi::OsString::from_wide(&path[..length as usize]).into())
        })
        .collect();
    (!paths.is_empty()).then_some(paths)
}

/// O sistema só mostra o caminho dos programas deste usuário.
#[cfg(target_os = "linux")]
pub(crate) fn paths() -> Option<HashSet<PathBuf>> {
    let paths: HashSet<_> = std::fs::read_dir("/proc")
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .as_encoded_bytes()
                .iter()
                .all(u8::is_ascii_digit)
        })
        .filter_map(|entry| std::fs::read_link(entry.path().join("exe")).ok())
        .collect();
    (!paths.is_empty()).then_some(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_first_reading_is_not_a_change() {
        let mut known = HashMap::new();
        let names = set(&["a.exe", "b.exe"]);
        assert!(changes(&mut known, &names, &set(&["a.exe"])).is_empty());
        assert!(changes(&mut known, &names, &set(&["a.exe", "outro.exe"])).is_empty());
        let changed = changes(&mut known, &names, &set(&["b.exe"]));
        assert_eq!(changed.len(), 2);
        assert!(changed.contains(&Event::Game {
            process: "a.exe".into(),
            running: false
        }));
        // Um nome que voltou a ser acompanhado recomeça do estado atual.
        assert!(changes(&mut known, &set(&["b.exe"]), &set(&["b.exe"])).is_empty());
        assert!(changes(&mut known, &names, &set(&["a.exe", "b.exe"])).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_real_program_opening_and_closing_becomes_events() {
        use crate::core::events::{Received, Topic};
        // Uma cópia com nome próprio, para não confundir com outro programa em execução.
        let directory = tempfile::tempdir().unwrap();
        let program = directory.path().join("sync-fixture-game");
        std::fs::copy("/bin/sleep", &program).unwrap();
        let events = Events::default();
        let games = events.subscribe(&[Topic::Games]);
        let watch = ProcessWatch::default();
        watch.start(events.clone());
        watch.watch(set(&["sync-fixture-game"]), Duration::from_millis(30));
        std::thread::sleep(Duration::from_millis(200));
        let mut child = std::process::Command::new(&program)
            .arg("20")
            .spawn()
            .unwrap();
        let expect = |running| matches!(games.next(Some(Duration::from_secs(5))), Received::Event(Event::Game { running: now, .. }) if now == running);
        let opened = expect(true);
        let _ = child.kill();
        let _ = child.wait();
        assert!(opened);
        assert!(expect(false));
    }
}
