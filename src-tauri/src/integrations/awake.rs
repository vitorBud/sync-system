//! Evita a suspensão por inatividade, só com o computador na tomada. Fechar a tampa ou suspender
//! pelo menu continua funcionando.

use std::sync::Mutex;

#[derive(Default)]
pub(crate) struct Awake(Mutex<Option<platform::Hold>>);

impl Awake {
    /// Liga ou desliga. Devolve se o sistema aceitou o pedido.
    pub(crate) fn set(&self, wanted: bool) -> bool {
        let Ok(mut current) = self.0.lock() else {
            return false;
        };
        if !wanted {
            *current = None;
            return true;
        }
        if !current.as_mut().is_some_and(platform::Hold::active) {
            *current = platform::Hold::start();
        }
        current.is_some()
    }
}

/// Enquanto existir, o macOS não desacelera o SYNC minimizado (App Nap), para que o Connect continue
/// respondendo. O computador ainda pode suspender. O Windows não precisa disso.
pub(crate) struct Responsive {
    #[cfg(target_os = "macos")]
    activity:
        objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>,
}

// A documentação de `NSProcessInfo` permite usar e encerrar a atividade em qualquer linha.
#[cfg(target_os = "macos")]
unsafe impl Send for Responsive {}
#[cfg(target_os = "macos")]
unsafe impl Sync for Responsive {}

impl Responsive {
    pub(crate) fn start() -> Self {
        #[cfg(target_os = "macos")]
        {
            use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
            Self {
                activity: NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                    NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                    &NSString::from_str("SYNC Connect"),
                ),
            }
        }
        #[cfg(not(target_os = "macos"))]
        Self {}
    }
}

#[cfg(target_os = "macos")]
impl Drop for Responsive {
    fn drop(&mut self) {
        unsafe {
            objc2_foundation::NSProcessInfo::processInfo().endActivity(&self.activity);
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::process::{Child, Command, Stdio};

    /// `caffeinate -s` só vale na tomada, e `-w` o encerra junto com o SYNC.
    pub(super) struct Hold(Child);

    impl Hold {
        pub(super) fn start() -> Option<Self> {
            Command::new("/usr/bin/caffeinate")
                .args(["-s", "-w", &std::process::id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
                .map(Self)
        }

        pub(super) fn active(&mut self) -> bool {
            matches!(self.0.try_wait(), Ok(None))
        }
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{
        sync::mpsc::{self, RecvTimeoutError, Sender},
        thread::{Builder, JoinHandle},
        time::Duration,
    };
    use windows_sys::Win32::System::Power::{
        GetSystemPowerStatus, SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
        SYSTEM_POWER_STATUS,
    };

    /// O pedido ao Windows pertence à linha que o fez, então uma linha própria o mantém e o
    /// solta quando o computador sai da tomada.
    pub(super) struct Hold {
        stop: Option<Sender<()>>,
        worker: Option<JoinHandle<()>>,
    }

    fn plugged_in() -> bool {
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        unsafe { GetSystemPowerStatus(&mut status) != 0 && status.ACLineStatus == 1 }
    }

    impl Hold {
        pub(super) fn start() -> Option<Self> {
            let (stop, stopped) = mpsc::channel::<()>();
            let worker = Builder::new()
                .name("sync-awake".into())
                .spawn(move || loop {
                    let flags = if plugged_in() {
                        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
                    } else {
                        ES_CONTINUOUS
                    };
                    unsafe { SetThreadExecutionState(flags) };
                    if !matches!(
                        stopped.recv_timeout(Duration::from_secs(30)),
                        Err(RecvTimeoutError::Timeout)
                    ) {
                        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
                        return;
                    }
                })
                .ok()?;
            Some(Self {
                stop: Some(stop),
                worker: Some(worker),
            })
        }

        pub(super) fn active(&mut self) -> bool {
            self.worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
        }
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            drop(self.stop.take());
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    pub(super) struct Hold;
    impl Hold {
        pub(super) fn start() -> Option<Self> {
            None
        }
        pub(super) fn active(&mut self) -> bool {
            false
        }
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn the_request_lasts_only_while_it_is_wanted() {
        let awake = Awake::default();
        assert!(awake.set(true));
        assert!(awake.set(true));
        assert!(awake.0.lock().unwrap().as_mut().unwrap().active());
        assert!(awake.set(false));
        assert!(awake.0.lock().unwrap().is_none());
    }
}
