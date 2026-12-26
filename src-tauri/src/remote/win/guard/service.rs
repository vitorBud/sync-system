//! O serviço do Windows em si: abre com o sistema, atende o SYNC da pessoa e confere a cada
//! segundo se há alguém usando o computador.

use std::{
    ffi::c_void,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicIsize, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows_sys::Win32::System::{
    RemoteDesktop::{WTSGetActiveConsoleSessionId, WTSQueryUserToken},
    Services::{
        RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
        SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_INTERROGATE,
        SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_START_PENDING,
        SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STOPPED, SERVICE_STOP_PENDING,
        SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS,
    },
};

use super::{booth::Booth, folder, pipe::Desk, pipe::Handle, setup::person, wide, NAME, PIPE};
use crate::remote::guard::station::{Account, Station};

pub(super) const DATA: &str = "data";
pub(super) const OWNER: &str = "owner";
const LOG: &str = "guard.log";
const LOG_LIMIT: u64 = 64 * 1024;
/// Canais ao mesmo tempo. O SYNC da pessoa usa um ou dois.
const CHANNELS: usize = 16;

static OVER: OnceLock<Mutex<mpsc::Sender<()>>> = OnceLock::new();
static STATUS: AtomicIsize = AtomicIsize::new(0);

fn tell(state: SERVICE_STATUS_CURRENT_STATE, code: u32) {
    let running = state == SERVICE_RUNNING;
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if running {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWin32ExitCode: code,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: if running { 0 } else { 15_000 },
    };
    unsafe { SetServiceStatus(STATUS.load(Ordering::Acquire) as *mut c_void, &status) };
}

unsafe extern "system" fn control(order: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match order {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            tell(SERVICE_STOP_PENDING, 0);
            if let Some(Ok(over)) = OVER.get().map(Mutex::lock) {
                let _ = over.send(());
            }
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        // ERROR_CALL_NOT_IMPLEMENTED
        _ => 120,
    }
}

/// Um registro curto do que falhou, só para administradores. Leva o lugar e o código do erro.
pub(super) fn note(place: &str, problem: &io::Error) {
    let Ok(path) = folder().map(|folder| folder.join(DATA).join(LOG)) else {
        return;
    };
    if fs::metadata(&path).is_ok_and(|about| about.len() > LOG_LIMIT) {
        let _ = fs::remove_file(&path);
    }
    let code = problem
        .raw_os_error()
        .map_or_else(|| format!("{:?}", problem.kind()), |code| code.to_string());
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let _ = writeln!(file, "{now} {place}: {code}");
    }
}

/// Alguém entrou no Windows por este teclado, mesmo que a tela esteja bloqueada.
fn occupied() -> bool {
    let mut token = ptr::null_mut();
    let known = unsafe { WTSQueryUserToken(WTSGetActiveConsoleSessionId(), &mut token) } != 0;
    if known {
        drop(Handle(token));
    }
    known
}

/// O sistema e administradores fazem tudo. A pessoa que ligou o recurso só conversa.
fn rules(owner: &str) -> String {
    format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x12019b;;;{owner})")
}

fn listen(mut desk: Desk, station: Arc<Station>) {
    let busy = Arc::new(AtomicUsize::new(0));
    loop {
        let pipe = match desk.next(Duration::from_secs(60)) {
            Ok(Some(pipe)) => pipe,
            Ok(None) => continue,
            Err(problem) => {
                note("esperar o SYNC", &problem);
                // O Windows abre o serviço de novo.
                std::process::exit(1);
            }
        };
        if busy.fetch_add(1, Ordering::AcqRel) >= CHANNELS {
            busy.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let (station, count) = (station.clone(), busy.clone());
        let started = thread::Builder::new()
            .name("sync-guard-channel".into())
            .spawn(move || {
                let asker = pipe.clone();
                let _ = station.serve(Box::new(pipe), || asker.from_admin());
                count.fetch_sub(1, Ordering::AcqRel);
            });
        if started.is_err() {
            busy.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn open(data: &Path) -> io::Result<Arc<Station>> {
    let owner = person(fs::read_to_string(data.join(OWNER))?.trim())?;
    let desk = Desk::open(PIPE, &rules(&owner))?;
    let station = Arc::new(Station::open(
        PathBuf::from(data),
        Box::new(Account),
        |signs| Arc::new(Booth::new(signs)),
    )?);
    let listening = station.clone();
    thread::Builder::new()
        .name("sync-guard-door".into())
        .spawn(move || listen(desk, listening))?;
    Ok(station)
}

unsafe extern "system" fn main(_: u32, _: *mut windows_sys::core::PWSTR) {
    let (sender, over) = mpsc::channel();
    let _ = OVER.set(Mutex::new(sender));
    let handle = RegisterServiceCtrlHandlerExW(wide(NAME).as_ptr(), Some(control), ptr::null());
    if handle.is_null() {
        return;
    }
    STATUS.store(handle as isize, Ordering::Release);
    tell(SERVICE_START_PENDING, 0);
    let station = match folder().and_then(|folder| open(&folder.join(DATA))) {
        Ok(station) => station,
        Err(problem) => {
            note("abrir", &problem);
            // Sair sem avisar conta como falha, e o Windows tenta de novo.
            std::process::exit(1);
        }
    };
    tell(SERVICE_RUNNING, 0);
    while let Err(mpsc::RecvTimeoutError::Timeout) = over.recv_timeout(Duration::from_secs(1)) {
        station.tick(occupied());
    }
    station.stop();
    tell(SERVICE_STOPPED, 0);
}

pub(super) fn run() -> io::Result<()> {
    let mut name = wide(NAME);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_mut_ptr(),
            lpServiceProc: Some(main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: ptr::null_mut(),
            lpServiceProc: None,
        },
    ];
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
