//! Um computador simulado: tela sintética, mouse e teclado que só anotam, aviso controlado.

use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use super::{
    desk::{Alarm, Capture, Desk, Hands, Native, Shot, Sink},
    host::{Host, Journal},
    wire::{Display, Gesture},
};

type Stop = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct Lab {
    pub(crate) native: Mutex<Native>,
    pub(crate) done: Mutex<Vec<String>>,
    pub(crate) shots: Mutex<Vec<Shot>>,
    pub(crate) refreshed: AtomicUsize,
    pub(crate) capturing: Arc<AtomicUsize>,
    pub(crate) alarms: Arc<AtomicUsize>,
    pub(crate) alarm_fails: AtomicBool,
    pub(crate) capture_fails: AtomicBool,
    pub(crate) stop: Mutex<Option<Stop>>,
    /// Bytes de cada quadro.
    pub(crate) frame: AtomicUsize,
}

impl Lab {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            native: Mutex::new(Native {
                supported: true,
                screen: true,
                input: true,
            }),
            done: Mutex::default(),
            shots: Mutex::default(),
            refreshed: AtomicUsize::new(0),
            capturing: Arc::default(),
            alarms: Arc::default(),
            alarm_fails: AtomicBool::new(false),
            capture_fails: AtomicBool::new(false),
            stop: Mutex::default(),
            frame: AtomicUsize::new(20_000),
        })
    }

    pub(crate) fn host(self: &Arc<Self>, journal: Box<dyn Journal>) -> Host {
        Host::new(
            Arc::new(Seen(self.clone())),
            Box::new(Seen(self.clone())),
            journal,
            Box::new(|| {}),
        )
    }

    pub(crate) fn desk(self: &Arc<Self>) -> Arc<dyn Desk> {
        Arc::new(Seen(self.clone()))
    }

    pub(crate) fn press_stop(&self) {
        let stop = self.stop.lock().unwrap().clone().unwrap();
        stop();
    }

    pub(crate) fn did(&self, what: &str) -> bool {
        self.done.lock().unwrap().iter().any(|item| item == what)
    }

    /// Nada mais é capturado nem mostrado como ativo.
    pub(crate) fn quiet(&self) -> bool {
        self.capturing.load(Ordering::SeqCst) == 0 && self.alarms.load(Ordering::SeqCst) == 0
    }
}

struct Seen(Arc<Lab>);

struct Count(Arc<AtomicUsize>);
impl Count {
    fn new(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter.clone())
    }
}
impl Drop for Count {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Alarm for Seen {
    fn raise(&self, stop: Stop) -> io::Result<Box<dyn Send>> {
        if self.0.alarm_fails.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Other.into());
        }
        *self.0.stop.lock().unwrap() = Some(stop);
        Ok(Box::new(Count::new(&self.0.alarms)))
    }
    fn asking(&self) {}
}

struct Filming {
    lab: Arc<Lab>,
    over: Arc<AtomicBool>,
    again: Arc<AtomicBool>,
    _count: Count,
}
impl Capture for Filming {
    fn set_rate(&self, _: u32) {}
    fn refresh(&self) {
        self.lab.refreshed.fetch_add(1, Ordering::SeqCst);
        self.again.store(true, Ordering::SeqCst);
    }
}
impl Drop for Filming {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
    }
}

struct Pen(Arc<Lab>, u32);
impl Hands for Pen {
    fn apply(&mut self, gesture: &Gesture) -> io::Result<()> {
        let text = format!("{}:{}", self.1, serde_json::to_string(gesture).unwrap());
        self.0.done.lock().unwrap().push(text);
        Ok(())
    }
    fn aim(&mut self, display: u32) -> io::Result<()> {
        self.1 = display;
        Ok(())
    }
}
impl Drop for Pen {
    fn drop(&mut self) {
        self.0.done.lock().unwrap().push("released".into());
    }
}

impl Desk for Seen {
    fn native(&self) -> Native {
        *self.0.native.lock().unwrap()
    }
    fn displays(&self) -> io::Result<Vec<Display>> {
        let display = |id, primary| Display {
            id,
            width: 1920,
            height: 1080,
            primary,
        };
        Ok(vec![display(7, false), display(1, true)])
    }
    fn capture(&self, shot: Shot, sink: Arc<dyn Sink>) -> io::Result<Box<dyn Capture>> {
        if self.0.capture_fails.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Other.into());
        }
        self.0.shots.lock().unwrap().push(shot);
        let (over, again) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(true)),
        );
        let film = Filming {
            lab: self.0.clone(),
            over: over.clone(),
            again: again.clone(),
            _count: Count::new(&self.0.capturing),
        };
        let size = self.0.frame.load(Ordering::SeqCst);
        thread::spawn(move || {
            let mut at = 0;
            while !over.load(Ordering::SeqCst) {
                if sink.room() {
                    sink.video(again.swap(false, Ordering::SeqCst), at, &vec![5; size]);
                    if shot.audio {
                        sink.audio(at, &[1; 1920]);
                    }
                }
                at += 16_000;
                thread::sleep(Duration::from_millis(16));
            }
        });
        Ok(Box::new(film))
    }
    fn hands(&self, display: u32) -> io::Result<Box<dyn Hands>> {
        Ok(Box::new(Pen(self.0.clone(), display)))
    }
}
