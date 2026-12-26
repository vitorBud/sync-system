//! Canais entre os processos do SYNC neste computador. Nenhum aceita outra máquina, e cada um diz
//! quem pode abri-lo.

use std::{
    ffi::c_void,
    io,
    mem::{self, size_of},
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, LocalFree, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA,
        ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE,
        INVALID_HANDLE_VALUE,
    },
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, CheckTokenMembership,
        CreateWellKnownSid, RevertToSelf, WinBuiltinAdministratorsSid, SECURITY_ATTRIBUTES,
        SECURITY_MAX_SID_SIZE,
    },
    Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
        FILE_GENERIC_READ, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId,
            GetNamedPipeServerProcessId, ImpersonateNamedPipeClient, WaitNamedPipeW,
            PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
            PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::CreateEventW,
        IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
    },
};

use super::wide;
use crate::remote::guard::Duct;

const BUFFER: u32 = 256 * 1024;

pub(super) struct Handle(pub(super) HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Shared {
    handle: Handle,
    closed: AtomicBool,
}

/// Uma ponta. As cópias são a mesma ponta em outra thread.
#[derive(Clone)]
pub(crate) struct Pipe(Arc<Shared>);

impl Pipe {
    fn new(handle: HANDLE) -> Self {
        Self(Arc::new(Shared {
            handle: Handle(handle),
            closed: AtomicBool::new(false),
        }))
    }

    /// Começa uma operação e espera por ela no máximo este tempo.
    fn run(
        &self,
        wait: Duration,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        let handle = self.0.handle.0;
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let event = Handle(event);
        let mut about: OVERLAPPED = unsafe { mem::zeroed() };
        about.hEvent = event.0;
        let mut size = 0;
        // O sistema usa `about` e os dados até a operação terminar. Por isso, nada sai daqui antes
        // de ela terminar ou de o cancelamento ser confirmado.
        unsafe {
            if start(handle, &mut about) == 0 {
                let problem = GetLastError();
                if problem != ERROR_IO_PENDING {
                    return Err(io::Error::from_raw_os_error(problem as i32));
                }
            }
            let until = Instant::now() + wait;
            loop {
                let left = until.saturating_duration_since(Instant::now());
                let step = left.min(Duration::from_millis(250)).as_millis() as u32;
                if GetOverlappedResultEx(handle, &about, &mut size, step, 0) != 0 {
                    return Ok(size as usize);
                }
                let problem = GetLastError();
                // 258 é WAIT_TIMEOUT, e 996, uma operação que ainda não terminou.
                if ![258, 996].contains(&problem) {
                    return Err(io::Error::from_raw_os_error(problem as i32));
                }
                let closed = self.0.closed.load(Ordering::Acquire);
                if closed || left.is_zero() {
                    CancelIoEx(handle, &about);
                    // Pode ter terminado um instante antes.
                    if GetOverlappedResult(handle, &about, &mut size, 1) != 0 {
                        return Ok(size as usize);
                    }
                    return Err(if closed {
                        io::ErrorKind::ConnectionAborted.into()
                    } else {
                        io::ErrorKind::TimedOut.into()
                    });
                }
            }
        }
    }

    fn open_still(&self) -> io::Result<()> {
        if self.0.closed.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(())
    }

    /// Abre um canal criado por um processo de serviço. Um programa comum que ocupasse o nome não
    /// passaria por aqui, e nenhum pode agir com a identidade de quem abre.
    pub(super) fn dial(name: &str, from_service: bool) -> io::Result<Self> {
        let path = wide(name);
        let until = Instant::now() + Duration::from_secs(3);
        let handle = loop {
            let handle = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES,
                    0,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                break handle;
            }
            let problem = unsafe { GetLastError() };
            if problem != ERROR_PIPE_BUSY || Instant::now() >= until {
                return Err(io::Error::from_raw_os_error(problem as i32));
            }
            unsafe { WaitNamedPipeW(path.as_ptr(), 250) };
        };
        let pipe = Self::new(handle);
        if from_service {
            let (mut process, mut session) = (0, u32::MAX);
            let known = unsafe {
                GetNamedPipeServerProcessId(handle, &mut process) != 0
                    && ProcessIdToSessionId(process, &mut session) != 0
            };
            // Só serviços vivem na sessão zero.
            if !known || session != 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        Ok(pipe)
    }

    pub(super) fn client(&self) -> Option<u32> {
        let mut process = 0;
        let known = unsafe { GetNamedPipeClientProcessId(self.0.handle.0, &mut process) != 0 };
        known.then_some(process)
    }

    /// Quem abriu o canal é um administrador com a permissão elevada? Uma conta de administrador
    /// que não passou pelo aviso do Windows não conta.
    pub(super) fn from_admin(&self) -> bool {
        let mut group = [0u8; SECURITY_MAX_SID_SIZE as usize];
        let mut size = group.len() as u32;
        let mut member = 0;
        unsafe {
            if CreateWellKnownSid(
                WinBuiltinAdministratorsSid,
                ptr::null_mut(),
                group.as_mut_ptr().cast(),
                &mut size,
            ) == 0
                || ImpersonateNamedPipeClient(self.0.handle.0) == 0
            {
                return false;
            }
            let checked =
                CheckTokenMembership(ptr::null_mut(), group.as_mut_ptr().cast(), &mut member);
            // Continuar com a identidade de outro seria pior do que parar.
            if RevertToSelf() == 0 {
                std::process::abort();
            }
            checked != 0 && member != 0
        }
    }
}

impl Duct for Pipe {
    fn read(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.open_still()?;
        let size = data.len().min(BUFFER as usize) as u32;
        let result = self.run(wait, |handle, about| unsafe {
            ReadFile(handle, data.as_mut_ptr(), size, ptr::null_mut(), about)
        });
        match result {
            Err(problem) if ended(&problem) => Ok(0),
            other => other,
        }
    }

    fn write(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        self.open_still()?;
        let size = data.len().min(BUFFER as usize) as u32;
        self.run(wait, |handle, about| unsafe {
            WriteFile(handle, data.as_ptr(), size, ptr::null_mut(), about)
        })
    }

    fn twin(&self) -> Box<dyn Duct> {
        Box::new(self.clone())
    }

    fn close(&self) {
        self.0.closed.store(true, Ordering::Release);
        unsafe { CancelIoEx(self.0.handle.0, ptr::null()) };
    }
}

fn ended(problem: &io::Error) -> bool {
    [ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_OPERATION_ABORTED]
        .iter()
        .any(|code| problem.raw_os_error() == Some(*code as i32))
}

/// Quem pode usar um objeto, no formato SDDL do Windows.
pub(super) struct Access(*mut c_void);
unsafe impl Send for Access {}
impl Access {
    pub(super) fn new(rules: &str) -> io::Result<Self> {
        let mut access = ptr::null_mut();
        let rules = wide(rules);
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                rules.as_ptr(),
                1,
                &mut access,
                ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(access))
    }

    pub(super) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}
impl Drop for Access {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

/// Recebe quem abre um canal com este nome.
pub(super) struct Desk {
    name: Vec<u16>,
    access: Access,
    /// Sempre há uma ponta à espera, para ninguém mais poder criar o mesmo nome.
    waiting: Pipe,
}

impl Desk {
    /// Falha se o nome já existir: outro programa estaria no lugar.
    pub(super) fn open(name: &str, rules: &str) -> io::Result<Self> {
        let name = wide(name);
        let access = Access::new(rules)?;
        let waiting = Self::end(&name, &access, true)?;
        Ok(Self {
            name,
            access,
            waiting,
        })
    }

    fn end(name: &[u16], access: &Access, first: bool) -> io::Result<Pipe> {
        let only = if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            0
        };
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | only,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                &access.attributes(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Pipe::new(handle))
    }

    /// `None` quando ninguém chegou no prazo.
    pub(super) fn next(&mut self, wait: Duration) -> io::Result<Option<Pipe>> {
        let result = self.waiting.run(wait, |handle, about| unsafe {
            ConnectNamedPipe(handle, about)
        });
        match result {
            Ok(_) => {}
            Err(problem) if problem.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => {}
            Err(problem) if problem.kind() == io::ErrorKind::TimedOut => return Ok(None),
            // Alguém abriu e desistiu. A ponta usada sai, e outra entra no lugar.
            Err(_) => {
                self.waiting = Self::end(&self.name, &self.access, false)?;
                return Ok(None);
            }
        }
        let next = Self::end(&self.name, &self.access, false)?;
        Ok(Some(mem::replace(&mut self.waiting, next)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::guard::{receive_bytes, send_bytes};

    fn name() -> String {
        format!(r"\\.\pipe\sync-test-{}", uuid::Uuid::new_v4())
    }

    #[test]
    fn both_ends_talk_at_once_time_out_and_close() {
        let name = name();
        let mut desk = Desk::open(&name, "D:P(A;;FA;;;WD)").unwrap();
        assert!(Desk::open(&name, "D:P(A;;FA;;;WD)").is_err());
        assert!(desk.next(Duration::from_millis(50)).unwrap().is_none());
        let far = name.clone();
        let dialed = std::thread::spawn(move || Pipe::dial(&far, false).unwrap());
        let mut here = loop {
            if let Some(pipe) = desk.next(Duration::from_secs(5)).unwrap() {
                break pipe;
            }
        };
        let mut there = dialed.join().unwrap();
        assert_eq!(here.client(), Some(std::process::id()));
        // Um programa comum no lugar do serviço é recusado.
        assert!(Pipe::dial(&name, true).is_err());

        // Uma leitura parada não segura a escrita na mesma ponta.
        let mut reader = here.twin();
        let reading = std::thread::spawn(move || {
            receive_bytes(&mut *reader, 1 << 20, Duration::from_secs(10)).unwrap()
        });
        let wait = Duration::from_secs(5);
        send_bytes(&mut here, b"daqui", wait).unwrap();
        assert_eq!(*receive_bytes(&mut there, 64, wait).unwrap(), b"daqui");
        let large = vec![7; 700_000];
        send_bytes(&mut there, &large, wait).unwrap();
        assert_eq!(*reading.join().unwrap(), large);

        let mut data = [0; 8];
        let late = here.read(&mut data, Duration::from_millis(30));
        assert_eq!(late.unwrap_err().kind(), io::ErrorKind::TimedOut);
        // O que foi escrito antes de fechar ainda chega.
        send_bytes(&mut here, b"fim", wait).unwrap();
        drop(here);
        assert_eq!(*receive_bytes(&mut there, 64, wait).unwrap(), b"fim");
        assert_eq!(there.read(&mut data, wait).unwrap(), 0);
    }
}
