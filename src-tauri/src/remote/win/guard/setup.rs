//! Instalar e retirar o serviço. O SYNC da pessoa pede, o Windows pergunta a um administrador, e
//! uma cópia elevada do próprio SYNC faz o trabalho e sai.

use std::{
    fs, io, mem,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr, thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::{
    Foundation::{
        LocalFree, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST,
        ERROR_SERVICE_EXISTS, ERROR_SERVICE_MARKED_FOR_DELETE, ERROR_SERVICE_NOT_ACTIVE, HANDLE,
    },
    Security::{
        Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW},
        GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{
        CreateDirectoryW, MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT, MOVEFILE_REPLACE_EXISTING,
    },
    System::{
        Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        Services::{
            ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
            CreateServiceW, DeleteService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
            StartServiceW, SC_ACTION, SC_ACTION_RESTART, SC_HANDLE, SC_MANAGER_ALL_ACCESS,
            SERVICE_ALL_ACCESS, SERVICE_AUTO_START, SERVICE_CONFIG_DESCRIPTION,
            SERVICE_CONFIG_FAILURE_ACTIONS, SERVICE_CONTROL_STOP, SERVICE_DESCRIPTIONW,
            SERVICE_ERROR_NORMAL, SERVICE_FAILURE_ACTIONSW, SERVICE_STATUS, SERVICE_STOPPED,
            SERVICE_WIN32_OWN_PROCESS,
        },
        SystemInformation::GetSystemDirectoryW,
        Threading::{GetCurrentProcess, GetProcessId, OpenProcessToken},
    },
    UI::{
        Shell::{
            FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOASYNC,
            SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        },
        WindowsAndMessaging::SW_HIDE,
    },
};

use super::{
    folder, knock,
    pipe::{self, Access, Handle, Pipe},
    service::{DATA, OWNER},
    wide, NAME, PROGRAM, SERVICE, SETUP,
};
use crate::remote::guard::{receive, send, Call, Enrollment, Return};

const NAMES: &str = r"\\.\pipe\sync-guard-setup-";
const TITLE: &str = "SYNC - tela de login e avisos do Windows";
const ABOUT: &str = "Mostra a tela de login e os avisos do Windows aos computadores que você autorizou com senha no SYNC.";
/// Só a rede de casa, do trabalho ou uma rede privada como a do Tailscale.
const NEAR: &str = "localsubnet,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10";
const TALK: Duration = Duration::from_secs(10);
/// Parar o serviço antigo, copiar e abrir o novo.
const WORK: Duration = Duration::from_secs(90);
const PATIENCE: Duration = Duration::from_secs(20);

fn done(result: i32) -> io::Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn code(problem: &io::Error) -> u32 {
    problem.raw_os_error().unwrap_or_default() as u32
}

unsafe fn text(from: *const u16) -> String {
    let mut size = 0;
    while *from.add(size) != 0 {
        size += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(from, size))
}

pub(super) fn program_files() -> io::Result<PathBuf> {
    let mut path = ptr::null_mut();
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, ptr::null_mut(), &mut path);
        let found = (result == 0).then(|| PathBuf::from(text(path)));
        CoTaskMemFree(path.cast());
        found.ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

/// O identificador de uma pessoa do Windows, e nunca o de um grupo.
pub(super) fn person(id: &str) -> io::Result<String> {
    let known = ["S-1-5-21-", "S-1-12-1-"]
        .iter()
        .any(|start| id.starts_with(start));
    let plain = id.len() < 200 && id[1..].chars().all(|c| c == '-' || c.is_ascii_digit());
    let mut sid = ptr::null_mut();
    if !known || !plain || unsafe { ConvertStringSidToSidW(wide(id).as_ptr(), &mut sid) } == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    unsafe { LocalFree(sid) };
    Ok(id.to_owned())
}

/// Quem está usando este SYNC.
fn myself() -> io::Result<String> {
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        done(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let token = Handle(token);
        // Alinhado para a estrutura que vem no começo.
        let mut about = [0u64; 32];
        let mut size = 0;
        done(GetTokenInformation(
            token.0,
            TokenUser,
            about.as_mut_ptr().cast(),
            mem::size_of_val(&about) as u32,
            &mut size,
        ))?;
        let user = &*about.as_ptr().cast::<TOKEN_USER>();
        let mut id = ptr::null_mut();
        done(ConvertSidToStringSidW(user.User.Sid, &mut id))?;
        let result = text(id);
        LocalFree(id.cast());
        Ok(result)
    }
}

#[derive(Deserialize, Serialize)]
struct Order {
    owner: String,
    enrollment: Enrollment,
}

/// Onde parou e o código do Windows. Vazio quando deu certo.
#[derive(Deserialize, Serialize)]
struct Outcome(Option<(String, u32)>);

/// Pede a permissão de administrador ao Windows e entrega o cadastro à cópia elevada. O erro
/// `ERROR_CANCELLED` quer dizer que a pessoa respondeu "Não".
pub(crate) fn install(enrollment: Enrollment) -> io::Result<()> {
    // O Shell do Windows espera uma thread própria.
    thread::spawn(move || {
        let owner = person(&myself()?)?;
        let name = format!("{NAMES}{}", uuid::Uuid::new_v4());
        // Quem responde ao aviso do Windows pode ser outra conta, com senha de administrador.
        let mut door = pipe::Desk::open(
            &name,
            &format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{owner})"),
        )?;
        let process = elevate(&format!("{SETUP} {name}"))?;
        let id = unsafe { GetProcessId(process.0) };
        let until = Instant::now() + PATIENCE;
        let mut pipe = loop {
            if let Some(pipe) = door.next(Duration::from_millis(250))? {
                // O cadastro leva a chave deste computador: só a cópia que abrimos a recebe.
                if id != 0 && pipe.client() == Some(id) {
                    break pipe;
                }
            }
            if Instant::now() >= until {
                return Err(io::ErrorKind::TimedOut.into());
            }
        };
        send(&mut pipe, &Order { owner, enrollment }, TALK)?;
        match receive::<Outcome>(&mut pipe, WORK)?.0 {
            None => Ok(()),
            Some((step, code)) => Err(io::Error::other(format!("{step} ({code})"))),
        }
    })
    .join()
    .unwrap_or_else(|_| Err(io::ErrorKind::Other.into()))
}

fn elevate(words: &str) -> io::Result<Handle> {
    let program = wide(std::env::current_exe()?);
    let (verb, words) = (wide("runas"), wide(words));
    unsafe {
        let ready = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let mut about: SHELLEXECUTEINFOW = mem::zeroed();
        about.cbSize = mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        about.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        about.lpVerb = verb.as_ptr();
        about.lpFile = program.as_ptr();
        about.lpParameters = words.as_ptr();
        about.nShow = SW_HIDE;
        let result = done(ShellExecuteExW(&mut about));
        if ready {
            CoUninitialize();
        }
        result?;
        if about.hProcess.is_null() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Handle(about.hProcess))
    }
}

struct Link(SC_HANDLE);
impl Link {
    fn new(handle: SC_HANDLE) -> io::Result<Self> {
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn manager() -> io::Result<Link> {
    Link::new(unsafe { OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_ALL_ACCESS) })
}

fn find(manager: &Link) -> io::Result<Option<Link>> {
    let name = wide(NAME);
    match Link::new(unsafe { OpenServiceW(manager.0, name.as_ptr(), SERVICE_ALL_ACCESS) }) {
        Ok(service) => Ok(Some(service)),
        Err(problem) if code(&problem) == ERROR_SERVICE_DOES_NOT_EXIST => Ok(None),
        Err(problem) => Err(problem),
    }
}

/// Só volta com o serviço parado.
fn halt(service: &Link) -> io::Result<()> {
    let mut status: SERVICE_STATUS = unsafe { mem::zeroed() };
    if let Err(problem) =
        done(unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) })
    {
        if code(&problem) == ERROR_SERVICE_NOT_ACTIVE {
            return Ok(());
        }
    }
    let until = Instant::now() + PATIENCE;
    loop {
        done(unsafe { QueryServiceStatus(service.0, &mut status) })?;
        if status.dwCurrentState == SERVICE_STOPPED {
            return Ok(());
        }
        if Instant::now() >= until {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// O programa antigo pode levar um instante para sair do disco.
fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let until = Instant::now() + PATIENCE;
    loop {
        match attempt() {
            Err(_) if Instant::now() < until => thread::sleep(Duration::from_millis(250)),
            result => return result,
        }
    }
}

fn copy(program: &Path, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let data = folder.join(DATA);
    if !data.is_dir() {
        // Aqui ficam a chave, a senha protegida e a lista de quem entra.
        let access = Access::new("D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")?;
        done(unsafe { CreateDirectoryW(wide(&data).as_ptr(), &access.attributes()) })?;
    }
    let (fresh, installed) = (folder.join("sync-guard.new"), folder.join(PROGRAM));
    fs::copy(program, &fresh)?;
    patiently(|| {
        done(unsafe {
            MoveFileExW(
                wide(&fresh).as_ptr(),
                wide(&installed).as_ptr(),
                MOVEFILE_REPLACE_EXISTING,
            )
        })
    })
}

fn register(manager: &Link, folder: &Path) -> io::Result<Link> {
    // As aspas importam: o caminho tem espaços, e sem elas outro programa poderia ser aberto.
    let line = wide(format!("\"{}\" {SERVICE}", folder.join(PROGRAM).display()));
    let (name, title) = (wide(NAME), wide(TITLE));
    let create = || {
        Link::new(unsafe {
            CreateServiceW(
                manager.0,
                name.as_ptr(),
                title.as_ptr(),
                SERVICE_ALL_ACCESS,
                SERVICE_WIN32_OWN_PROCESS,
                SERVICE_AUTO_START,
                SERVICE_ERROR_NORMAL,
                line.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
            )
        })
    };
    let until = Instant::now() + PATIENCE;
    let service = loop {
        match create() {
            Ok(service) => break service,
            Err(problem) if code(&problem) == ERROR_SERVICE_EXISTS => {
                let service = find(manager)?.ok_or(problem)?;
                done(unsafe {
                    ChangeServiceConfigW(
                        service.0,
                        SERVICE_WIN32_OWN_PROCESS,
                        SERVICE_AUTO_START,
                        SERVICE_ERROR_NORMAL,
                        line.as_ptr(),
                        ptr::null(),
                        ptr::null_mut(),
                        ptr::null(),
                        ptr::null(),
                        ptr::null(),
                        title.as_ptr(),
                    )
                })?;
                break service;
            }
            // Uma retirada recente ainda está terminando.
            Err(problem)
                if code(&problem) == ERROR_SERVICE_MARKED_FOR_DELETE && Instant::now() < until =>
            {
                thread::sleep(Duration::from_millis(500));
            }
            Err(problem) => return Err(problem),
        }
    };
    let mut about = wide(ABOUT);
    let about = SERVICE_DESCRIPTIONW {
        lpDescription: about.as_mut_ptr(),
    };
    let mut again = [SC_ACTION {
        Type: SC_ACTION_RESTART,
        Delay: 5_000,
    }; 3];
    again[2].Delay = 60_000;
    let failure = SERVICE_FAILURE_ACTIONSW {
        dwResetPeriod: 24 * 60 * 60,
        lpRebootMsg: ptr::null_mut(),
        lpCommand: ptr::null_mut(),
        cActions: again.len() as u32,
        lpsaActions: again.as_mut_ptr(),
    };
    unsafe {
        done(ChangeServiceConfig2W(
            service.0,
            SERVICE_CONFIG_DESCRIPTION,
            (&raw const about).cast(),
        ))?;
        done(ChangeServiceConfig2W(
            service.0,
            SERVICE_CONFIG_FAILURE_ACTIONS,
            (&raw const failure).cast(),
        ))?;
    }
    Ok(service)
}

/// O `netsh` do próprio Windows, pelo caminho completo.
fn firewall(words: &[&str]) -> io::Result<bool> {
    let mut system = [0u16; 260];
    let size = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if size == 0 || size >= system.len() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let program = PathBuf::from(String::from_utf16_lossy(&system[..size])).join("netsh.exe");
    let status = Command::new(program)
        .args(["advfirewall", "firewall"])
        .args(words)
        // CREATE_NO_WINDOW
        .creation_flags(0x0800_0000)
        .status()?;
    Ok(status.success())
}

fn close_firewall() -> io::Result<bool> {
    firewall(&["delete", "rule", &format!("name={NAME}")])
}

fn open_firewall(folder: &Path) -> io::Result<()> {
    close_firewall()?;
    let opened = firewall(&[
        "add",
        "rule",
        &format!("name={NAME}"),
        "dir=in",
        "action=allow",
        "protocol=TCP",
        &format!("program={}", folder.join(PROGRAM).display()),
        &format!("remoteip={NEAR}"),
    ])?;
    if !opened {
        return Err(io::ErrorKind::Other.into());
    }
    Ok(())
}

fn work(order: Order, program: &Path) -> Result<(), (&'static str, io::Error)> {
    let at = |step: &'static str| move |problem: io::Error| (step, problem);
    let owner = person(&order.owner).map_err(at("pessoa"))?;
    let folder = folder().map_err(at("pasta"))?;
    let manager = manager().map_err(at("serviços"))?;
    if let Some(service) = find(&manager).map_err(at("serviço anterior"))? {
        halt(&service).map_err(at("parar"))?;
    }
    copy(program, &folder).map_err(at("copiar"))?;
    fs::write(folder.join(DATA).join(OWNER), owner).map_err(at("dados"))?;
    let service = register(&manager, &folder).map_err(at("registrar"))?;
    open_firewall(&folder).map_err(at("firewall"))?;
    if let Err(problem) = done(unsafe { StartServiceW(service.0, 0, ptr::null()) }) {
        if code(&problem) != ERROR_SERVICE_ALREADY_RUNNING {
            return Err(("iniciar", problem));
        }
    }
    let mut duct = patiently(knock).map_err(at("conversar"))?;
    enroll(&mut *duct, order.enrollment).map_err(at("cadastrar"))
}

fn enroll(duct: &mut dyn crate::remote::guard::Duct, enrollment: Enrollment) -> io::Result<()> {
    // O serviço confere que o pedido vem de um administrador.
    let call = Call::Enroll {
        enrollment: Box::new(enrollment),
    };
    send(duct, &call, TALK)?;
    match receive(duct, PATIENCE)? {
        Return::Done => Ok(()),
        _ => Err(io::ErrorKind::PermissionDenied.into()),
    }
}

/// O papel da cópia elevada.
pub(super) fn run(name: &str) -> io::Result<()> {
    if !name.starts_with(NAMES) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut pipe = Pipe::dial(name, false)?;
    let order: Order = receive(&mut pipe, TALK)?;
    let problem = work(order, &std::env::current_exe()?)
        .err()
        .map(|(step, problem)| (step.to_owned(), code(&problem)));
    let failed = problem.is_some();
    send(&mut pipe, &Outcome(problem), TALK)?;
    if failed {
        return Err(io::ErrorKind::Other.into());
    }
    Ok(())
}

/// Só para o teste num Windows descartável, que já roda como administrador.
#[cfg(test)]
pub(crate) fn trial(enrollment: Enrollment, program: &Path) -> io::Result<()> {
    let owner = myself()?;
    work(Order { owner, enrollment }, program)
        .map_err(|(step, problem)| io::Error::other(format!("{step}: {problem}")))
}

/// Retira tudo. O desinstalador do SYNC chama, com a permissão de administrador.
pub(crate) fn remove() -> io::Result<()> {
    let manager = manager()?;
    if let Some(service) = find(&manager)? {
        halt(&service)?;
        done(unsafe { DeleteService(service.0) })?;
    }
    let _ = close_firewall();
    let folder = folder()?;
    if folder.is_dir() {
        // Os dados saem primeiro: eles incluem a chave guardada para o serviço.
        let data = folder.join(DATA);
        if data.is_dir() {
            patiently(|| fs::remove_dir_all(&data))?;
        }
        if patiently(|| fs::remove_dir_all(&folder)).is_err() {
            let program = wide(folder.join(PROGRAM));
            unsafe { MoveFileExW(program.as_ptr(), ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
        }
    }
    Ok(())
}
