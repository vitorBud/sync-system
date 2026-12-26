//! Quem vê. Abre as duas conexões, repassa a imagem à tela e tenta voltar depois de uma queda.

use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use super::wire::{
    self, Answer, Ask, Display, End, Gesture, Link, Message, Notice, AUDIO, HEADER, MAX_PACKET,
    NOTICE, VIDEO,
};

const POLL: Duration = Duration::from_millis(200);
const PING: Duration = Duration::from_secs(1);
/// O outro lado responde a cada `PING`. Este silêncio já é uma queda.
const SILENCE: Duration = Duration::from_secs(5);
/// Dentro do prazo em que o outro lado aceita a volta.
const RETRY: Duration = Duration::from_secs(35);
const NONE: u32 = u32::MAX;

/// Como chegar ao par. O Connect confere identidade, rota e permissão.
pub(crate) trait Line: Send + Sync {
    fn ask(
        &self,
        fingerprint: &str,
        ask: &Ask,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<(Answer, Box<dyn Link>)>;
    fn attach(
        &self,
        fingerprint: &str,
        session: &str,
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Box<dyn Link>>;
}

/// Entrega um pacote à tela. Falso quando ela não existe mais.
pub(crate) type Output = Arc<dyn Fn(Vec<u8>) -> bool + Send + Sync>;

/// Avisos para a tela daqui. Os do outro computador são lidos e reescritos, nunca repassados.
#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Screen {
    Displays {
        displays: Vec<Display>,
        current: u32,
    },
    Pace {
        height: u16,
        kbps: u32,
    },
    Latency {
        ms: u32,
    },
    ControlOff,
    Reconnecting,
    Resumed {
        control: bool,
        audio: bool,
    },
    Ended {
        end: End,
    },
}

struct Active {
    cancelled: Arc<AtomicBool>,
    messages: Option<mpsc::SyncSender<Message>>,
}

#[derive(Default)]
struct State(Mutex<Option<Active>>);

#[derive(Clone, Default)]
pub(crate) struct Viewer(Arc<State>);

struct Session {
    line: Arc<dyn Line>,
    output: Output,
    cancelled: Arc<AtomicBool>,
    fingerprint: String,
    ask: Ask,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn show(output: &Output, event: &Screen) -> bool {
    let mut packet = vec![0; HEADER];
    packet[0] = NOTICE;
    packet.extend(serde_json::to_vec(event).unwrap_or_default());
    output(packet)
}

impl Viewer {
    pub(crate) fn busy(&self) -> bool {
        held(&self.0 .0).is_some()
    }

    /// Pede a sessão e espera a resposta do outro computador. A imagem chega por `output`.
    pub(crate) fn open(
        &self,
        line: Arc<dyn Line>,
        fingerprint: &str,
        ask: Ask,
        output: Output,
    ) -> io::Result<Answer> {
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut active = held(&self.0 .0);
            if active.is_some() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            *active = Some(Active {
                cancelled: cancelled.clone(),
                messages: None,
            });
        }
        let opened = line.ask(fingerprint, &ask, &cancelled);
        let (answer, link) = match opened {
            Ok((answer @ Answer::Started { .. }, link)) if !cancelled.load(Ordering::Acquire) => {
                (answer, link)
            }
            other => {
                held(&self.0 .0).take();
                return other.map(|(answer, _)| answer);
            }
        };
        let session = Session {
            line,
            output,
            cancelled,
            fingerprint: fingerprint.to_owned(),
            // A volta depois de uma queda usa a sessão que caiu, e nunca a senha: quem foi
            // encerrado lá não pode entrar de novo sozinho.
            ask: Ask {
                password: None,
                ..ask
            },
        };
        let (viewer, first) = (self.clone(), answer.clone());
        thread::Builder::new()
            .name("sync-remote-view".into())
            .spawn(move || {
                let end = viewer.run(&session, first, link);
                held(&viewer.0 .0).take();
                show(&session.output, &Screen::Ended { end });
            })
            .inspect_err(|_| {
                held(&self.0 .0).take();
            })?;
        Ok(answer)
    }

    pub(crate) fn send(&self, messages: Vec<Message>) -> io::Result<()> {
        let sender = held(&self.0 .0)
            .as_ref()
            .and_then(|active| active.messages.clone())
            .ok_or(io::ErrorKind::NotConnected)?;
        for message in messages {
            if !message.valid() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            sender
                .try_send(message)
                .map_err(|_| io::Error::from(io::ErrorKind::WouldBlock))?;
        }
        Ok(())
    }

    pub(crate) fn close(&self) {
        if let Some(active) = &*held(&self.0 .0) {
            active.cancelled.store(true, Ordering::Release);
        }
    }

    fn run(&self, session: &Session, first: Answer, link: Box<dyn Link>) -> End {
        let mut next = Some((first, link));
        let mut deadline = Instant::now() + RETRY;
        let mut last = String::new();
        loop {
            if session.cancelled.load(Ordering::Acquire) {
                return End::Viewer;
            }
            if let Some((Answer::Started { session: id, .. }, link)) = next.take() {
                last.clone_from(&id);
                let began = Instant::now();
                match self.talk(session, &id, link) {
                    End::Dropped => {}
                    end => return end,
                }
                if began.elapsed() > SILENCE {
                    deadline = Instant::now() + RETRY;
                }
                if !show(&session.output, &Screen::Reconnecting) {
                    return End::Viewer;
                }
            }
            if Instant::now() >= deadline {
                return End::Dropped;
            }
            for _ in 0..5 {
                if session.cancelled.load(Ordering::Acquire) {
                    return End::Viewer;
                }
                thread::sleep(POLL);
            }
            let ask = Ask {
                resume: Some(last.clone()),
                ..session.ask.clone()
            };
            match session
                .line
                .ask(&session.fingerprint, &ask, &session.cancelled)
            {
                Ok((answer @ Answer::Started { .. }, link)) => {
                    if let Answer::Started { control, audio, .. } = &answer {
                        show(
                            &session.output,
                            &Screen::Resumed {
                                control: *control,
                                audio: *audio,
                            },
                        );
                    }
                    next = Some((answer, link));
                }
                // O outro lado ainda não percebeu a queda.
                Ok((Answer::Busy, _)) | Err(_) => {}
                Ok((Answer::Locked, _)) => return End::Locked,
                Ok((Answer::NotAllowed, _)) => return End::Revoked,
                Ok(_) => return End::Dropped,
            }
        }
    }

    /// Uma sessão do começo ao fim: esta thread recebe, outra envia.
    fn talk(&self, session: &Session, id: &str, mut link: Box<dyn Link>) -> End {
        let Ok(mut stream) = session
            .line
            .attach(&session.fingerprint, id, &session.cancelled)
        else {
            return End::Dropped;
        };
        let (sender, messages) = mpsc::sync_channel(4096);
        if let Some(active) = &mut *held(&self.0 .0) {
            active.messages = Some(sender);
        }
        let over = AtomicBool::new(false);
        let rtt = AtomicU32::new(NONE);
        let began = Instant::now();
        let end = thread::scope(|scope| {
            let (link, over, rtt) = (&mut *link, &over, &rtt);
            scope.spawn(move || {
                let sent = Self::speak(link, &messages, session, over, rtt, began);
                if sent.is_err() {
                    over.store(true, Ordering::Release);
                }
            });
            let end = Self::listen(&mut *stream, session, over, rtt, began);
            over.store(true, Ordering::Release);
            end
        });
        if let Some(active) = &mut *held(&self.0 .0) {
            active.messages = None;
        }
        end
    }

    fn speak(
        link: &mut dyn Link,
        messages: &mpsc::Receiver<Message>,
        session: &Session,
        over: &AtomicBool,
        rtt: &AtomicU32,
        began: Instant,
    ) -> io::Result<()> {
        let mut due = Instant::now();
        let mut waiting: Option<Message> = None;
        loop {
            if session.cancelled.load(Ordering::Acquire) {
                return link.send(&Message::Bye.encode());
            }
            if over.load(Ordering::Acquire) {
                return Ok(());
            }
            if Instant::now() >= due {
                due = Instant::now() + PING;
                let last = rtt.load(Ordering::Acquire);
                link.send(
                    &Message::Ping {
                        at: began.elapsed().as_millis() as u32,
                        rtt: (last != NONE).then_some(last),
                    }
                    .encode(),
                )?;
            }
            let message = match waiting.take() {
                Some(message) => message,
                None => match messages.recv_timeout(Duration::from_millis(100)) {
                    Ok(message) => message,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                },
            };
            // De vários movimentos seguidos, só o último importa.
            let moving = |message: &Message| {
                matches!(
                    message,
                    Message::Gesture {
                        gesture: Gesture::Move { .. }
                    }
                )
            };
            if moving(&message) {
                if let Ok(next) = messages.try_recv() {
                    let skip = moving(&next);
                    waiting = Some(next);
                    if skip {
                        continue;
                    }
                }
            }
            link.send(&message.encode())?;
        }
    }

    fn listen(
        stream: &mut dyn Link,
        session: &Session,
        over: &AtomicBool,
        rtt: &AtomicU32,
        began: Instant,
    ) -> End {
        let mut heard = Instant::now();
        loop {
            if session.cancelled.load(Ordering::Acquire) {
                return End::Viewer;
            }
            let packet = match stream.receive(POLL, MAX_PACKET) {
                Ok(Some(packet)) => packet,
                Ok(None) if heard.elapsed() < SILENCE && !over.load(Ordering::Acquire) => continue,
                Ok(None) | Err(_) => return End::Dropped,
            };
            heard = Instant::now();
            let delivered = match packet.first() {
                Some(&(VIDEO | AUDIO)) if packet.len() > HEADER => (session.output)(packet),
                Some(&NOTICE) => {
                    let event = match wire::read_notice(&packet) {
                        None => return End::Protocol,
                        Some(Notice::Ended { end }) => return end,
                        Some(Notice::Pong { at }) => {
                            let ms = (began.elapsed().as_millis() as u32).saturating_sub(at);
                            rtt.store(ms.min(NONE - 1), Ordering::Release);
                            Screen::Latency { ms }
                        }
                        Some(Notice::Displays { displays, current }) if displays.len() <= 16 => {
                            Screen::Displays { displays, current }
                        }
                        Some(Notice::Displays { .. }) => return End::Protocol,
                        Some(Notice::Pace { height, kbps }) => Screen::Pace { height, kbps },
                        Some(Notice::ControlOff) => Screen::ControlOff,
                    };
                    show(&session.output, &event)
                }
                _ => return End::Protocol,
            };
            if !delivered {
                session.cancelled.store(true, Ordering::Release);
                return End::Viewer;
            }
        }
    }
}
