//! Quem filma a tela à mostra e mexe nela. O serviço o abre na sessão de quem está no
//! computador, com a conta do sistema, só enquanto alguém com a senha está vendo.

use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::{
    System::{
        RemoteDesktop::{ProcessIdToSessionId, WTSGetActiveConsoleSessionId},
        Threading::GetCurrentProcessId,
    },
    UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
};

use super::{
    desktop::{current, Banner, Desktop},
    pipe::Pipe,
};
use crate::remote::{
    desk::{Hands, Shot, Sink},
    guard::{receive_bytes, send_bytes},
    win::{
        capture::{sound, Orders, System},
        displays,
        hands::Mouse,
        screen,
    },
    wire::{Display, Gesture},
};

/// Um pedido parado espera o fim do canal.
pub(super) const FOREVER: Duration = Duration::from_secs(24 * 60 * 60);
pub(super) const SEND: Duration = Duration::from_secs(4);
pub(super) const NAMES: &str = r"\\.\pipe\sync-guard-stage-";
const MAX_ORDER: usize = 16 * 1024;
/// Quadros enviados à frente do que o serviço já entregou.
const AHEAD: u32 = 2;
/// Entrar, sair e trocar de resolução podem deixar a tela sem imagem por alguns segundos.
const PATIENCE: Duration = Duration::from_secs(20);
const GLANCE: Duration = Duration::from_millis(120);

/// Do serviço para cá.
#[derive(Deserialize, Serialize)]
pub(super) enum Order {
    Displays,
    Start {
        turn: u32,
        shot: Shot,
        banner: bool,
    },
    Stop,
    Rate(u32),
    Refresh,
    /// O serviço entregou um quadro e cabe outro.
    Room,
    Gesture {
        display: u32,
        gesture: Gesture,
    },
    Release,
}

/// Daqui para o serviço, junto com a imagem e o som.
#[derive(Deserialize, Serialize)]
pub(super) enum Word {
    Displays(Option<Vec<Display>>),
    Lost {
        turn: u32,
    },
    /// Alguém clicou no aviso.
    Stop,
}

pub(super) const WORD: u8 = 0;
pub(super) const VIDEO: u8 = 1;
pub(super) const AUDIO: u8 = 2;
/// Tipo, vez, quadro-chave e instante.
pub(super) const HEAD: usize = 14;

struct Link(Mutex<Pipe>);
impl Link {
    fn send(&self, data: &[u8]) {
        let Ok(mut pipe) = self.0.lock() else { return };
        // Sem o serviço não há para quem filmar.
        if send_bytes(&mut *pipe, data, SEND).is_err() {
            std::process::exit(0);
        }
    }

    fn say(&self, word: &Word) {
        let mut data = vec![WORD];
        data.extend(serde_json::to_vec(word).unwrap_or_default());
        self.send(&data);
    }

    fn show(&self, kind: u8, turn: u32, key: bool, at_us: u64, media: &[u8]) {
        let mut data = Vec::with_capacity(HEAD + media.len());
        data.push(kind);
        data.extend(turn.to_le_bytes());
        data.push(key as u8);
        data.extend(at_us.to_le_bytes());
        data.extend(media);
        self.send(&data);
    }
}

struct Feed {
    link: Arc<Link>,
    turn: u32,
    credit: Arc<AtomicU32>,
    shown: AtomicU64,
}
impl Sink for Feed {
    fn room(&self) -> bool {
        self.credit.load(Ordering::Acquire) > 0
    }
    fn video(&self, key: bool, at_us: u64, data: &[u8]) {
        let _ = self
            .credit
            .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(1)
            });
        self.shown.fetch_add(1, Ordering::AcqRel);
        self.link.show(VIDEO, self.turn, key, at_us, data);
    }
    fn audio(&self, at_us: u64, data: &[u8]) {
        self.link.show(AUDIO, self.turn, false, at_us, data);
    }
    fn lost(&self) {}
}

/// Uma filmagem que segue a tela à mostra. Cada área de trabalho é filmada numa thread nova.
struct Reel {
    orders: Arc<Orders>,
    credit: Arc<AtomicU32>,
    threads: Vec<JoinHandle<()>>,
}

fn shoot(shot: Shot, banner: bool, orders: &Orders, feed: &Feed) -> io::Result<()> {
    let desktop = Desktop::input()?;
    desktop.enter()?;
    let name = desktop.name();
    // No resto do tempo, quem avisa é o SYNC da pessoa, na área dela.
    let _banner = if banner || name != "Default" {
        let link = feed.link.clone();
        Some(Banner::show(move || link.say(&Word::Stop))?)
    } else {
        None
    };
    let _system = System::enter();
    let mut film = screen::film(shot)?;
    orders.key.store(true, Ordering::Release);
    let mut glanced = Instant::now();
    film.run(shot, orders, feed, &mut || {
        if glanced.elapsed() < GLANCE {
            return true;
        }
        glanced = Instant::now();
        current().as_deref() == Some(&name)
    })
}

/// Outra conta tomou a frente do computador. O serviço abre outro processo na sessão dela.
fn leave_if_moved() {
    let mut own = 0;
    let known = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut own) } != 0;
    let front = unsafe { WTSGetActiveConsoleSessionId() };
    if known && front != u32::MAX && front != own {
        std::process::exit(0);
    }
}

impl Reel {
    fn start(link: &Arc<Link>, turn: u32, shot: Shot, banner: bool) -> io::Result<Self> {
        let orders = Arc::new(Orders {
            over: AtomicBool::new(false),
            key: AtomicBool::new(true),
            kbps: AtomicU32::new(shot.kbps),
        });
        let credit = Arc::new(AtomicU32::new(AHEAD));
        let feed = Arc::new(Feed {
            link: link.clone(),
            turn,
            credit: credit.clone(),
            shown: AtomicU64::new(0),
        });
        let mut reel = Self {
            orders: orders.clone(),
            credit,
            threads: Vec::new(),
        };
        if shot.audio {
            reel.threads.push(sound(orders.clone(), feed.clone())?);
        }
        reel.threads.push(
            thread::Builder::new()
                .name("sync-guard-reel".into())
                .spawn(move || {
                    let mut good = Instant::now();
                    while !orders.over.load(Ordering::Acquire) {
                        let before = feed.shown.load(Ordering::Acquire);
                        let (orders, scene) = (orders.clone(), feed.clone());
                        let mut shot = shot;
                        shot.kbps = orders.kbps.load(Ordering::Acquire);
                        let _ = thread::spawn(move || shoot(shot, banner, &orders, &scene)).join();
                        leave_if_moved();
                        if feed.shown.load(Ordering::Acquire) > before {
                            good = Instant::now();
                        }
                        if good.elapsed() > PATIENCE {
                            feed.link.say(&Word::Lost { turn });
                            return;
                        }
                        thread::sleep(Duration::from_millis(60));
                    }
                })?,
        );
        Ok(reel)
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.orders.over.store(true, Ordering::Release);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// O mouse e o teclado na área à mostra. Ao trocar de área, solta o que ficou apertado.
struct Hand {
    area: String,
    gestures: Option<mpsc::Sender<(u32, Gesture)>>,
    thread: Option<JoinHandle<()>>,
}

impl Hand {
    fn open(area: String) -> io::Result<Self> {
        let (sender, gestures) = mpsc::channel::<(u32, Gesture)>();
        let thread = thread::Builder::new()
            .name("sync-guard-hand".into())
            .spawn(move || {
                let Ok(desktop) = Desktop::input() else {
                    return;
                };
                if desktop.enter().is_err() {
                    return;
                }
                let mut mouse: Option<(u32, Mouse)> = None;
                for (display, gesture) in gestures {
                    match &mut mouse {
                        Some((aimed, mouse)) if *aimed != display => {
                            if mouse.aim(display).is_ok() {
                                *aimed = display;
                            }
                        }
                        None => mouse = Mouse::new(display).ok().map(|mouse| (display, mouse)),
                        _ => {}
                    }
                    if let Some((_, mouse)) = &mut mouse {
                        let _ = mouse.apply(&gesture);
                    }
                }
            })?;
        Ok(Self {
            area,
            gestures: Some(sender),
            thread: Some(thread),
        })
    }

    fn apply(&self, display: u32, gesture: Gesture) {
        if let Some(gestures) = &self.gestures {
            let _ = gestures.send((display, gesture));
        }
    }
}

impl Drop for Hand {
    fn drop(&mut self) {
        self.gestures = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn run(name: &str) -> io::Result<()> {
    if !name.starts_with(NAMES) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Sem isto, as posições e o tamanho da tela viriam divididos pela escala.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut pipe = Pipe::dial(name, true)?;
    let link = Arc::new(Link(Mutex::new(pipe.clone())));
    let mut reel: Option<Reel> = None;
    let mut hand: Option<Hand> = None;
    let mut glanced: Option<Instant> = None;
    while let Ok(data) = receive_bytes(&mut pipe, MAX_ORDER, FOREVER) {
        let Ok(order) = serde_json::from_slice(&data) else {
            break;
        };
        match order {
            Order::Displays => link.say(&Word::Displays(displays().ok())),
            Order::Start { turn, shot, banner } => {
                drop(reel.take());
                reel = Reel::start(&link, turn, shot, banner).ok();
                if reel.is_none() {
                    link.say(&Word::Lost { turn });
                }
            }
            Order::Stop => drop(reel.take()),
            Order::Rate(kbps) => {
                if let Some(reel) = &reel {
                    reel.orders.kbps.store(kbps, Ordering::Release);
                }
            }
            Order::Refresh => {
                if let Some(reel) = &reel {
                    reel.orders.key.store(true, Ordering::Release);
                }
            }
            Order::Room => {
                if let Some(reel) = &reel {
                    let _ = reel
                        .credit
                        .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                            (left < AHEAD).then_some(left + 1)
                        });
                }
            }
            Order::Gesture { display, gesture } => {
                if glanced.is_none_or(|at| at.elapsed() > GLANCE) {
                    glanced = Some(Instant::now());
                    let front = current();
                    if hand.as_ref().map(|hand| &hand.area) != front.as_ref() {
                        drop(hand.take());
                        hand = front.and_then(|area| Hand::open(area).ok());
                    }
                }
                if let Some(hand) = &hand {
                    hand.apply(display, gesture);
                }
            }
            Order::Release => {
                hand = None;
                glanced = None;
            }
        }
    }
    drop(hand);
    drop(reel);
    Ok(())
}
