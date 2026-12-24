//! Suspensão, retomada, bloqueio e troca de rede avisados pelo próprio sistema. Se um aviso nativo
//! não puder ser registrado, uma verificação periódica cobre rede e retomada.

use std::{
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        OnceLock,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tauri::{AppHandle, Emitter};

use crate::{
    core::events::{Event, Events, Power},
    integrations::network,
};

/// Uma troca de rede gera vários avisos seguidos. Espera o último antes de conferir.
const SETTLE: Duration = Duration::from_millis(800);
const WITH_NATIVE: Duration = Duration::from_secs(60);
const WITHOUT_NATIVE: Duration = Duration::from_secs(3);
/// Relógio adiantado além da espera: o computador dormiu ou a hora foi alterada.
const JUMP: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Signal {
    Suspending,
    Resumed,
    Locked,
    Unlocked,
    /// Algo na rede mudou. Só vira evento se os endereços forem outros.
    Network,
}

static SIGNALS: OnceLock<SyncSender<Signal>> = OnceLock::new();

/// Chamado pelo sistema, em qualquer linha. Nunca espera.
fn signal(value: Signal) {
    if let Some(sender) = SIGNALS.get() {
        let _ = sender.try_send(value);
    }
}

pub(crate) fn start(app: AppHandle, events: Events) {
    let (sender, receiver) = mpsc::sync_channel(64);
    if SIGNALS.set(sender).is_err() {
        return;
    }
    let native = platform::listen();
    let _ = thread::Builder::new()
        .name("sync-system-events".into())
        .spawn(move || {
            let wait = if native { WITH_NATIVE } else { WITHOUT_NATIVE };
            watch(&receiver, wait, addresses, now, &mut |event| {
                if matches!(event, Event::Power(Power::Locked | Power::Suspending)) {
                    let _ = app.emit("system:away", ());
                }
                events.publish(event);
            });
        });
}

type Addresses = Option<Vec<(std::net::Ipv4Addr, u8)>>;

fn addresses() -> Addresses {
    let mut links = network::active_ipv4()?;
    links.sort_unstable();
    Some(links)
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn watch(
    signals: &Receiver<Signal>,
    wait: Duration,
    read: impl Fn() -> Addresses,
    clock: impl Fn() -> Duration,
    publish: &mut dyn FnMut(Event),
) {
    let mut links = read();
    let mut asleep = false;
    let mut settling = false;
    loop {
        let before = clock();
        let limit = if settling { SETTLE } else { wait };
        let mut check = false;
        let mut resumed = false;
        match signals.recv_timeout(limit) {
            Ok(Signal::Network) => settling = true,
            Ok(Signal::Suspending) => {
                asleep = true;
                publish(Event::Power(Power::Suspending));
            }
            Ok(Signal::Resumed) => resumed = true,
            Ok(Signal::Locked) => publish(Event::Power(Power::Locked)),
            Ok(Signal::Unlocked) => publish(Event::Power(Power::Unlocked)),
            Err(RecvTimeoutError::Timeout) => {
                check = true;
                // Sem o aviso nativo de retomada, o salto do relógio é o único indício.
                resumed = asleep || clock().saturating_sub(before) > limit + JUMP;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if resumed {
            asleep = false;
            check = true;
            publish(Event::Power(Power::Resumed));
        }
        if check {
            settling = false;
            let current = read();
            // Uma leitura que falhou não prova que a rede mudou.
            if current.is_some() && current != links {
                links = current;
                publish(Event::Network);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::{
        ffi::{c_char, c_void, CStr},
        ptr, thread,
    };

    use super::{signal, Signal};

    type Ref = *const c_void;
    type PowerCallback = extern "C" fn(*mut c_void, u32, u32, *mut c_void);
    type StoreCallback = extern "C" fn(Ref, Ref, *mut c_void);
    type NoticeCallback = extern "C" fn(Ref, *mut c_void, Ref, Ref, Ref);

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IORegisterForSystemPower(
            context: *mut c_void,
            port: *mut *mut c_void,
            callback: PowerCallback,
            notifier: *mut u32,
        ) -> u32;
        fn IONotificationPortGetRunLoopSource(port: *mut c_void) -> Ref;
        fn IOAllowPowerChange(root: u32, id: isize) -> i32;
    }

    #[link(name = "SystemConfiguration", kind = "framework")]
    extern "C" {
        fn SCDynamicStoreCreate(
            allocator: Ref,
            name: Ref,
            callback: StoreCallback,
            context: *const c_void,
        ) -> Ref;
        fn SCDynamicStoreSetNotificationKeys(store: Ref, keys: Ref, patterns: Ref) -> u8;
        fn SCDynamicStoreCreateRunLoopSource(allocator: Ref, store: Ref, order: isize) -> Ref;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: Ref;
        static kCFTypeArrayCallBacks: c_void;
        fn CFRunLoopGetCurrent() -> Ref;
        fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
        fn CFRunLoopRun();
        fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
        fn CFArrayCreate(
            allocator: Ref,
            values: *const Ref,
            count: isize,
            callbacks: *const c_void,
        ) -> Ref;
        fn CFNotificationCenterGetDistributedCenter() -> Ref;
        fn CFNotificationCenterAddObserver(
            center: Ref,
            observer: *const c_void,
            callback: NoticeCallback,
            name: Ref,
            object: Ref,
            behavior: isize,
        );
    }

    const CAN_SLEEP: u32 = 0xE000_0270;
    const WILL_SLEEP: u32 = 0xE000_0280;
    const POWERED_ON: u32 = 0xE000_0300;
    const DELIVER_IMMEDIATELY: isize = 4;
    static ROOT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    extern "C" fn power(_: *mut c_void, _: u32, message: u32, id: *mut c_void) {
        match message {
            WILL_SLEEP => signal(Signal::Suspending),
            POWERED_ON => signal(Signal::Resumed),
            _ => {}
        }
        // Sem esta resposta, o macOS espera 30 segundos antes de suspender.
        if matches!(message, CAN_SLEEP | WILL_SLEEP) {
            let root = ROOT.load(std::sync::atomic::Ordering::Acquire);
            unsafe { IOAllowPowerChange(root, id as isize) };
        }
    }

    extern "C" fn network(_: Ref, _: Ref, _: *mut c_void) {
        signal(Signal::Network);
    }

    extern "C" fn locked(_: Ref, _: *mut c_void, _: Ref, _: Ref, _: Ref) {
        signal(Signal::Locked);
    }

    extern "C" fn unlocked(_: Ref, _: *mut c_void, _: Ref, _: Ref, _: Ref) {
        signal(Signal::Unlocked);
    }

    fn text(value: &CStr) -> Ref {
        unsafe { CFStringCreateWithCString(ptr::null(), value.as_ptr(), 0x0800_0100) }
    }

    /// Os registros valem até o processo terminar, por isso nada aqui é liberado.
    pub(super) fn listen() -> bool {
        // O macOS só avisa o bloqueio da tela por estas notificações, sem API documentada.
        unsafe {
            let center = CFNotificationCenterGetDistributedCenter();
            if !center.is_null() {
                for (name, callback) in [
                    (c"com.apple.screenIsLocked", locked as NoticeCallback),
                    (c"com.apple.screenIsUnlocked", unlocked),
                ] {
                    CFNotificationCenterAddObserver(
                        center,
                        ptr::null(),
                        callback,
                        text(name),
                        ptr::null(),
                        DELIVER_IMMEDIATELY,
                    );
                }
            }
        }
        let (ready, wait) = std::sync::mpsc::sync_channel(1);
        let started = thread::Builder::new()
            .name("sync-system-native".into())
            .spawn(move || unsafe {
                let run_loop = CFRunLoopGetCurrent();
                let mut port = ptr::null_mut();
                let mut notifier = 0;
                let root =
                    IORegisterForSystemPower(ptr::null_mut(), &mut port, power, &mut notifier);
                ROOT.store(root, std::sync::atomic::Ordering::Release);
                if root != 0 && !port.is_null() {
                    let source = IONotificationPortGetRunLoopSource(port);
                    CFRunLoopAddSource(run_loop, source, kCFRunLoopDefaultMode);
                }
                let store = SCDynamicStoreCreate(ptr::null(), text(c"SYNC"), network, ptr::null());
                let mut watching = false;
                if !store.is_null() {
                    let patterns = [
                        text(c"State:/Network/Interface/.*/IPv4"),
                        text(c"State:/Network/Global/IPv4"),
                    ];
                    let patterns = CFArrayCreate(
                        ptr::null(),
                        patterns.as_ptr(),
                        patterns.len() as isize,
                        &raw const kCFTypeArrayCallBacks,
                    );
                    watching = SCDynamicStoreSetNotificationKeys(store, ptr::null(), patterns) != 0;
                    let source = SCDynamicStoreCreateRunLoopSource(ptr::null(), store, 0);
                    watching &= !source.is_null();
                    if watching {
                        CFRunLoopAddSource(run_loop, source, kCFRunLoopDefaultMode);
                    }
                }
                let _ = ready.send(root != 0 && watching);
                CFRunLoopRun();
            })
            .is_ok();
        started && wait.recv().unwrap_or(false)
    }
}

#[cfg(windows)]
mod platform {
    use std::{ffi::c_void, ptr, thread};

    use super::{signal, Signal};
    use windows_sys::Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        NetworkManagement::IpHelper::{NotifyUnicastIpAddressChange, MIB_UNICASTIPADDRESS_ROW},
        System::{
            Power::{PowerRegisterSuspendResumeNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS},
            RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, SetWindowLongPtrW,
            DEVICE_NOTIFY_CALLBACK, GWLP_WNDPROC, HWND_MESSAGE, MSG, PBT_APMRESUMEAUTOMATIC,
            PBT_APMSUSPEND, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        },
    };

    unsafe extern "system" fn power(_: *const c_void, kind: u32, _: *const c_void) -> u32 {
        match kind {
            PBT_APMSUSPEND => signal(Signal::Suspending),
            PBT_APMRESUMEAUTOMATIC => signal(Signal::Resumed),
            _ => {}
        }
        0
    }

    unsafe extern "system" fn network(
        _: *const c_void,
        _: *const MIB_UNICASTIPADDRESS_ROW,
        _: i32,
    ) {
        signal(Signal::Network);
    }

    unsafe extern "system" fn session(
        window: HWND,
        message: u32,
        kind: WPARAM,
        detail: LPARAM,
    ) -> LRESULT {
        if message == WM_WTSSESSION_CHANGE {
            match kind as u32 {
                WTS_SESSION_LOCK => signal(Signal::Locked),
                WTS_SESSION_UNLOCK => signal(Signal::Unlocked),
                _ => {}
            }
        }
        unsafe { DefWindowProcW(window, message, kind, detail) }
    }

    /// Os registros valem até o processo terminar, por isso nada aqui é liberado.
    pub(super) fn listen() -> bool {
        let _ = thread::Builder::new()
            .name("sync-system-session".into())
            .spawn(session_window);
        // O Windows guarda o endereço dos parâmetros.
        let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(power),
            Context: ptr::null_mut(),
        }));
        let mut suspend = ptr::null_mut();
        let mut addresses: HANDLE = ptr::null_mut();
        unsafe {
            let power = PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                (&raw mut *parameters).cast(),
                &mut suspend,
            );
            let network =
                NotifyUnicastIpAddressChange(0, Some(network), ptr::null(), false, &mut addresses);
            power == 0 && network == 0
        }
    }

    /// O bloqueio da sessão só é avisado a uma janela. Esta não aparece e existe só para isso.
    fn session_window() {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        unsafe {
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            if window.is_null() {
                return;
            }
            let handler: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = session;
            SetWindowLongPtrW(window, GWLP_WNDPROC, handler as usize as isize);
            WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    pub(super) fn listen() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, net::Ipv4Addr};

    use super::*;

    fn link(last: u8) -> Addresses {
        Some(vec![(Ipv4Addr::new(192, 168, 0, last), 24)])
    }

    /// Roda o observador com sinais preparados. Cada leitura da rede consome um item de `reads`.
    fn observe(signals: &[Signal], reads: &[Addresses], clock_step: Duration) -> Vec<Event> {
        let (sender, receiver) = mpsc::sync_channel(16);
        for signal in signals {
            sender.send(*signal).unwrap();
        }
        let position = Cell::new(0);
        let time = Cell::new(Duration::ZERO);
        let sender = Cell::new(Some(sender));
        let mut seen = Vec::new();
        watch(
            &receiver,
            Duration::from_millis(20),
            || {
                let index = position.get();
                position.set(index + 1);
                if index + 1 >= reads.len() {
                    sender.take();
                }
                reads[index.min(reads.len() - 1)].clone()
            },
            || {
                time.set(time.get() + clock_step);
                time.get()
            },
            &mut |event| seen.push(event),
        );
        seen
    }

    #[test]
    fn a_burst_of_network_signals_becomes_one_event_and_only_when_addresses_change() {
        let burst = [Signal::Network; 5];
        let same = observe(&burst, &[link(2), link(2)], Duration::ZERO);
        assert!(same.is_empty());
        let moved = observe(&burst, &[link(2), link(9)], Duration::ZERO);
        assert!(moved == [Event::Network]);
        // Falha de leitura não é troca de rede.
        assert!(observe(&burst, &[link(2), None], Duration::ZERO).is_empty());
    }

    #[test]
    fn suspend_and_resume_are_announced_once_and_the_network_is_checked_again() {
        let seen = observe(
            &[Signal::Locked, Signal::Suspending, Signal::Resumed],
            &[link(2), link(9)],
            Duration::ZERO,
        );
        assert!(
            seen == [
                Event::Power(Power::Locked),
                Event::Power(Power::Suspending),
                Event::Power(Power::Resumed),
                Event::Network
            ]
        );
    }

    #[test]
    fn a_clock_jump_counts_as_resuming_when_the_system_said_nothing() {
        let seen = observe(&[], &[link(2), link(2)], Duration::from_secs(300));
        assert!(seen == [Event::Power(Power::Resumed)]);
        assert!(observe(&[], &[link(2), link(2)], Duration::from_secs(5)).is_empty());
    }
}
