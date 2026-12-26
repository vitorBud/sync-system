//! A tela, o mouse e o teclado do serviço. O serviço não tem tela: ele abre um processo na
//! sessão de quem está no computador e conversa com ele por um canal que só o sistema abre.

use std::{
    ffi::OsString,
    io, mem, ptr,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::HANDLE,
    Security::{
        DuplicateTokenEx, SecurityIdentification, SetTokenInformation, TokenPrimary,
        TokenSessionId, TOKEN_ALL_ACCESS,
    },
    System::{
        RemoteDesktop::WTSGetActiveConsoleSessionId,
        Threading::{
            CreateProcessAsUserW, GetCurrentProcess, OpenProcessToken, TerminateProcess,
            WaitForSingleObject, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
        },
    },
};

use super::{
    pipe::{self, Handle, Pipe},
    stage::{Order, Word, AUDIO, FOREVER, HEAD, NAMES, SEND, VIDEO, WORD},
    wide, STAGE,
};
use crate::remote::{
    desk::{Capture, Desk, Hands, Native, Shot, Sink},
    guard::{receive_bytes, send_bytes, station::Signs, Duct},
    wire::{Display, Gesture, MAX_PACKET},
};

const OPENING: Duration = Duration::from_secs(5);
const ANSWER: Duration = Duration::from_secs(3);
/// Sem filmar nem mexer por este tempo, o processo fecha.
const IDLE: Duration = Duration::from_secs(5);

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Abre o processo na sessão que está à frente, com a conta do próprio serviço.
fn launch(session: u32, name: &str) -> io::Result<(Handle, u32)> {
    let program = std::env::current_exe()?;
    let mut line = OsString::from("\"");
    line.push(&program);
    line.push(format!("\" {STAGE} {name}"));
    let mut line = wide(line);
    let mut desktop = wide(r"winsta0\default");
    let done = |result: i32| {
        if result == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    };
    unsafe {
        let mut own: HANDLE = ptr::null_mut();
        done(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ALL_ACCESS,
            &mut own,
        ))?;
        let own = Handle(own);
        let mut token: HANDLE = ptr::null_mut();
        done(DuplicateTokenEx(
            own.0,
            TOKEN_ALL_ACCESS,
            ptr::null(),
            SecurityIdentification,
            TokenPrimary,
            &mut token,
        ))?;
        let token = Handle(token);
        done(SetTokenInformation(
            token.0,
            TokenSessionId,
            (&raw const session).cast(),
            mem::size_of::<u32>() as u32,
        ))?;
        let mut startup: STARTUPINFOW = mem::zeroed();
        startup.cb = mem::size_of::<STARTUPINFOW>() as u32;
        startup.lpDesktop = desktop.as_mut_ptr();
        let mut about: PROCESS_INFORMATION = mem::zeroed();
        done(CreateProcessAsUserW(
            token.0,
            wide(&program).as_ptr(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_NO_WINDOW,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut about,
        ))?;
        drop(Handle(about.hThread));
        Ok((Handle(about.hProcess), about.dwProcessId))
    }
}

type Watcher = (u32, Arc<dyn Sink>, Arc<Owed>);

/// Quadros entregues que ainda não liberaram o próximo.
#[derive(Default)]
struct Owed(Mutex<u32>, Condvar);

struct Stage {
    session: u32,
    process: Handle,
    pipe: Mutex<Pipe>,
    displays: Mutex<Option<Option<Vec<Display>>>>,
    answered: Condvar,
    watcher: Mutex<Option<Watcher>>,
    gone: AtomicBool,
    turns: AtomicU32,
}

impl Stage {
    fn open(session: u32, signs: Arc<Signs>) -> io::Result<Arc<Self>> {
        let name = format!("{NAMES}{}", uuid::Uuid::new_v4());
        let mut door = pipe::Desk::open(&name, "D:P(A;;FA;;;SY)")?;
        let (process, id) = launch(session, &name)?;
        let until = Instant::now() + OPENING;
        let pipe = loop {
            if let Some(pipe) = door.next(Duration::from_millis(250))? {
                if pipe.client() == Some(id) {
                    break pipe;
                }
            }
            if Instant::now() >= until {
                unsafe { TerminateProcess(process.0, 1) };
                return Err(io::ErrorKind::TimedOut.into());
            }
        };
        let stage = Arc::new(Self {
            session,
            process,
            pipe: Mutex::new(pipe.clone()),
            displays: Mutex::default(),
            answered: Condvar::new(),
            watcher: Mutex::default(),
            gone: AtomicBool::new(false),
            turns: AtomicU32::new(0),
        });
        let reader = Arc::downgrade(&stage);
        thread::Builder::new()
            .name("sync-guard-stage".into())
            .spawn(move || {
                let mut pipe = pipe;
                while let Ok(data) = receive_bytes(&mut pipe, MAX_PACKET + HEAD, FOREVER) {
                    let Some(stage) = reader.upgrade() else {
                        return;
                    };
                    if !stage.hear(&data, &signs) {
                        break;
                    }
                }
                if let Some(stage) = reader.upgrade() {
                    stage.gone.store(true, Ordering::Release);
                    if let Some((_, sink, _)) = held(&stage.watcher).take() {
                        sink.lost();
                    }
                    stage.answered.notify_all();
                }
            })?;
        Ok(stage)
    }

    /// Falso quando o que chegou não faz sentido.
    fn hear(&self, data: &[u8], signs: &Signs) -> bool {
        match data.first() {
            Some(&WORD) => match serde_json::from_slice(&data[1..]) {
                Ok(Word::Displays(displays)) => {
                    *held(&self.displays) = Some(displays);
                    self.answered.notify_all();
                }
                Ok(Word::Lost { turn }) => {
                    let watcher = held(&self.watcher).clone();
                    if let Some((_, sink, _)) = watcher.filter(|item| item.0 == turn) {
                        sink.lost();
                    }
                }
                Ok(Word::Stop) => signs.stop(),
                Err(_) => return false,
            },
            Some(&kind @ (VIDEO | AUDIO)) if data.len() > HEAD => {
                let number = |range: std::ops::Range<usize>| {
                    data[range]
                        .iter()
                        .rev()
                        .fold(0u64, |sum, byte| sum << 8 | u64::from(*byte))
                };
                let (turn, at) = (number(1..5) as u32, number(6..14));
                let watcher = held(&self.watcher).clone();
                if let Some((_, sink, owed)) = watcher.filter(|item| item.0 == turn) {
                    if kind == AUDIO {
                        sink.audio(at, &data[HEAD..]);
                    } else {
                        sink.video(data[5] != 0, at, &data[HEAD..]);
                        *held(&owed.0) += 1;
                        owed.1.notify_all();
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn send(&self, order: &Order) -> io::Result<()> {
        if self.gone.load(Ordering::Acquire) {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let data = serde_json::to_vec(order)?;
        send_bytes(&mut *held(&self.pipe), &data, SEND)
    }

    fn alive(&self) -> bool {
        !self.gone.load(Ordering::Acquire)
            && self.session == unsafe { WTSGetActiveConsoleSessionId() }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        held(&self.pipe).close();
        // Ele fecha sozinho quando o canal termina, e solta as teclas antes disso.
        let process = mem::replace(&mut self.process, Handle(ptr::null_mut()));
        thread::spawn(move || unsafe {
            let process = process;
            if WaitForSingleObject(process.0, 3_000) != 0 {
                TerminateProcess(process.0, 1);
            }
        });
    }
}

#[derive(Default)]
struct Place {
    stage: Option<Arc<Stage>>,
    used: Option<Instant>,
}

#[derive(Clone)]
pub(super) struct Booth {
    signs: Arc<Signs>,
    place: Arc<Mutex<Place>>,
}

impl Booth {
    pub(super) fn new(signs: Arc<Signs>) -> Self {
        let booth = Self {
            signs,
            place: Arc::default(),
        };
        let place = Arc::downgrade(&booth.place);
        // Sem esta thread, o processo que filma só fica aberto por mais tempo.
        let _ = thread::Builder::new()
            .name("sync-guard-idle".into())
            .spawn(move || {
                while let Some(place) = place.upgrade() {
                    let mut place = held(&place);
                    let used = place
                        .stage
                        .as_ref()
                        .is_some_and(|stage| Arc::strong_count(stage) > 1);
                    if used {
                        place.used = Some(Instant::now());
                    } else if place.used.is_none_or(|used| used.elapsed() > IDLE) {
                        place.stage = None;
                    }
                    drop(place);
                    thread::sleep(Duration::from_secs(1));
                }
            });
        booth
    }

    /// O processo que filma a tela à mostra, aberto na hora se for preciso.
    fn stage(&self) -> io::Result<Arc<Stage>> {
        let mut place = held(&self.place);
        place.used = Some(Instant::now());
        if let Some(stage) = place.stage.as_ref().filter(|stage| stage.alive()) {
            return Ok(stage.clone());
        }
        place.stage = None;
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        if session == u32::MAX {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let stage = Stage::open(session, self.signs.clone())
            .inspect_err(|problem| super::service::note("abrir quem filma", problem))?;
        place.stage = Some(stage.clone());
        Ok(stage)
    }
}

struct Film {
    stage: Arc<Stage>,
    turn: u32,
    over: Arc<AtomicBool>,
    owed: Arc<Owed>,
    thread: Option<JoinHandle<()>>,
}

impl Capture for Film {
    fn set_rate(&self, kbps: u32) {
        let _ = self.stage.send(&Order::Rate(kbps));
    }
    fn refresh(&self) {
        let _ = self.stage.send(&Order::Refresh);
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Release);
        self.owed.1.notify_all();
        held(&self.stage.watcher).take_if(|item| item.0 == self.turn);
        let _ = self.stage.send(&Order::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Touch {
    booth: Booth,
    stage: Option<Arc<Stage>>,
    display: u32,
}

impl Hands for Touch {
    fn apply(&mut self, gesture: &Gesture) -> io::Result<()> {
        let stage = match self.stage.take().filter(|stage| stage.alive()) {
            Some(stage) => stage,
            None => self.booth.stage()?,
        };
        let sent = stage.send(&Order::Gesture {
            display: self.display,
            gesture: gesture.clone(),
        });
        self.stage = Some(stage);
        sent
    }
    fn aim(&mut self, display: u32) -> io::Result<()> {
        self.display = display;
        Ok(())
    }
}

impl Drop for Touch {
    fn drop(&mut self) {
        if let Some(stage) = &self.stage {
            let _ = stage.send(&Order::Release);
        }
    }
}

impl Desk for Booth {
    fn native(&self) -> Native {
        Native {
            supported: true,
            screen: true,
            input: true,
        }
    }

    fn displays(&self) -> io::Result<Vec<Display>> {
        let stage = self.stage()?;
        *held(&stage.displays) = None;
        stage.send(&Order::Displays)?;
        let (mut displays, _) = stage
            .answered
            .wait_timeout_while(held(&stage.displays), ANSWER, |displays| {
                displays.is_none() && !stage.gone.load(Ordering::Acquire)
            })
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        displays
            .take()
            .flatten()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn capture(&self, shot: Shot, sink: Arc<dyn Sink>) -> io::Result<Box<dyn Capture>> {
        let stage = self.stage()?;
        let turn = stage.turns.fetch_add(1, Ordering::AcqRel) + 1;
        let owed = Arc::<Owed>::default();
        *held(&stage.watcher) = Some((turn, sink.clone(), owed.clone()));
        let over = Arc::new(AtomicBool::new(false));
        let mut film = Film {
            stage: stage.clone(),
            turn,
            over: over.clone(),
            owed: owed.clone(),
            thread: None,
        };
        stage.send(&Order::Start {
            turn,
            shot,
            banner: self.signs.outdoors(),
        })?;
        film.thread = Some(
            thread::Builder::new()
                .name("sync-guard-room".into())
                .spawn(move || loop {
                    let (mut waiting, _) = owed
                        .1
                        .wait_timeout_while(held(&owed.0), Duration::from_millis(200), |owed| {
                            *owed == 0 && !over.load(Ordering::Acquire)
                        })
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if over.load(Ordering::Acquire) {
                        return;
                    }
                    if *waiting == 0 {
                        continue;
                    }
                    if sink.room() {
                        *waiting -= 1;
                        drop(waiting);
                        if stage.send(&Order::Room).is_err() {
                            return;
                        }
                    } else {
                        drop(waiting);
                        thread::sleep(Duration::from_millis(2));
                    }
                })?,
        );
        Ok(Box::new(film))
    }

    fn hands(&self, display: u32) -> io::Result<Box<dyn Hands>> {
        Ok(Box::new(Touch {
            booth: self.clone(),
            stage: None,
            display,
        }))
    }
}
