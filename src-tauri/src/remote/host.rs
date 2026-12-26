//! O computador controlado. Uma sessão por vez, só depois de permissão, aceite e aviso na tela,
//! e encerrada na hora por quem está aqui, pela revogação ou pela queda da conexão.

use std::{
    collections::VecDeque,
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    desk::{Alarm, Capture, Desk, Hands, Native, Shot, Sink},
    pace::Pace,
    wire::{
        self, Answer, Ask, End, Guest, Link, Message, Notice, Permission, Platform, Quality,
        Standing, MAX_MESSAGE,
    },
};

/// Prazo para aceitar um pedido.
const ASKING: Duration = Duration::from_secs(if cfg!(test) { 6 } else { 60 });
/// Sem notícia de quem vê, a sessão termina e as teclas são soltas.
const SILENCE: Duration = Duration::from_secs(6);
const POLL: Duration = Duration::from_millis(200);
const RECHECK: Duration = Duration::from_millis(500);
/// Uma queda pode ser retomada sem perguntar de novo, por pouco tempo.
const GRACE: Duration = Duration::from_secs(45);
/// Tempo para a segunda conexão, a do vídeo, chegar.
const ATTACH: Duration = Duration::from_secs(10);
/// Gestos por segundo. Um mouse rápido fica em torno de mil.
const GESTURES: u32 = 2_500;
/// Quadros à espera. Mais do que isso só aumenta o atraso.
const QUEUE: usize = 2;
const AUDIO_QUEUE: usize = 25;

/// Guarda quem entrou, quando e como terminou. Se não puder anotar, a sessão não começa.
pub(crate) trait Journal: Send + Sync {
    fn started(
        &self,
        session: &str,
        guest: &Guest,
        used: Permission,
        unattended: bool,
    ) -> io::Result<()>;
    fn ended(&self, session: &str, end: End);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Refuse,
    /// Aceita só mostrar a tela, mesmo que o pedido inclua controle.
    View,
    Accept,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Request {
    id: String,
    fingerprint: String,
    name: String,
    control: bool,
    audio: bool,
    expires_at_utc_ms: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Active {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
    pub(crate) control: bool,
    pub(crate) audio: bool,
    pub(crate) unattended: bool,
    pub(crate) started_at_utc_ms: i64,
}

struct Pending {
    request: Request,
    decision: Option<Decision>,
}

struct Dropped {
    session: String,
    fingerprint: String,
    used: Permission,
    unattended: Option<i64>,
    at: Instant,
}

#[derive(Default)]
struct State {
    /// Um pedido ou uma sessão ocupa o lugar.
    taken: bool,
    pending: Option<Pending>,
    session: Option<Arc<Session>>,
    dropped: Option<Dropped>,
    locked: bool,
    /// Uma sessão atendida pelo serviço do sistema, e como encerrá-la.
    outside: Option<(Active, Stop)>,
}

type Stop = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    /// No serviço do sistema não há quem aceite um pedido.
    password_only: bool,
    desk: Arc<dyn Desk>,
    alarm: Box<dyn Alarm>,
    journal: Box<dyn Journal>,
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    answered: Condvar,
}

#[derive(Clone)]
pub(crate) struct Host(Arc<Shared>);

struct Session {
    id: String,
    guest: Guest,
    control: AtomicBool,
    audio: bool,
    /// Entrou com a senha que vale desde este instante.
    unattended: Option<i64>,
    started_at_utc_ms: i64,
    attached: AtomicBool,
    want: Mutex<Want>,
    outbox: Arc<Outbox>,
}

struct Want {
    display: Option<u32>,
    pace: Pace,
    fps: u8,
    /// Aumenta quando a captura precisa recomeçar com outra tela ou tamanho.
    turn: u64,
}

struct Queue {
    video: VecDeque<Vec<u8>>,
    audio: VecDeque<Vec<u8>>,
    notices: VecDeque<Notice>,
    refresh: bool,
    lost: bool,
    end: Option<End>,
}

/// Entre a captura e a rede. Nunca acumula vídeo.
struct Outbox {
    queue: Mutex<Queue>,
    ready: Condvar,
}

enum Next {
    Packet(Vec<u8>),
    Ended(End),
    Idle,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Outbox {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(Queue {
                video: VecDeque::new(),
                audio: VecDeque::new(),
                notices: VecDeque::new(),
                refresh: false,
                lost: false,
                end: None,
            }),
            ready: Condvar::new(),
        })
    }

    fn notice(&self, notice: Notice) {
        held(&self.queue).notices.push_back(notice);
        self.ready.notify_all();
    }

    /// O primeiro motivo vale. Depois dele, nada mais sai.
    fn finish(&self, end: End) {
        let mut queue = held(&self.queue);
        if queue.end.is_none() {
            queue.end = Some(end);
            queue.video.clear();
            queue.audio.clear();
        }
        drop(queue);
        self.ready.notify_all();
    }

    fn end(&self) -> Option<End> {
        held(&self.queue).end
    }

    fn next(&self, wait: Duration) -> Next {
        let mut queue = held(&self.queue);
        for _ in 0..2 {
            if let Some(end) = queue.end {
                return Next::Ended(end);
            }
            if let Some(notice) = queue.notices.pop_front() {
                return Next::Packet(wire::notice(&notice));
            }
            if let Some(packet) = queue.audio.pop_front().or_else(|| queue.video.pop_front()) {
                return Next::Packet(packet);
            }
            if queue.lost || queue.refresh {
                break;
            }
            queue = self
                .ready
                .wait_timeout(queue, wait)
                .map(|(queue, _)| queue)
                .unwrap_or_else(|poisoned| poisoned.into_inner().0);
        }
        Next::Idle
    }

    /// Esvazia o que é da captura anterior.
    fn restart(&self) {
        let mut queue = held(&self.queue);
        queue.video.clear();
        queue.lost = false;
        queue.refresh = false;
    }
}

/// O destino de uma captura. Uma captura já trocada não escreve mais nada.
struct Feed {
    outbox: Arc<Outbox>,
    open: AtomicBool,
}

impl Sink for Feed {
    fn room(&self) -> bool {
        let queue = held(&self.outbox.queue);
        self.open.load(Ordering::Acquire) && queue.end.is_none() && queue.video.len() < QUEUE
    }

    fn video(&self, key: bool, at_us: u64, data: &[u8]) {
        let mut queue = held(&self.outbox.queue);
        if !self.open.load(Ordering::Acquire) || queue.end.is_some() {
            return;
        }
        if data.len() + wire::HEADER > wire::MAX_PACKET {
            queue.refresh = true;
        } else {
            queue.video.push_back(wire::video(key, at_us, data));
        }
        drop(queue);
        self.outbox.ready.notify_all();
    }

    fn audio(&self, at_us: u64, data: &[u8]) {
        let mut queue = held(&self.outbox.queue);
        if !self.open.load(Ordering::Acquire) || queue.end.is_some() {
            return;
        }
        // Som atrasado é pior do que uma falha curta.
        if queue.audio.len() >= AUDIO_QUEUE {
            queue.audio.clear();
        }
        queue.audio.push_back(wire::audio(at_us, data));
        drop(queue);
        self.outbox.ready.notify_all();
    }

    fn lost(&self) {
        if self.open.load(Ordering::Acquire) {
            held(&self.outbox.queue).lost = true;
            self.outbox.ready.notify_all();
        }
    }
}

/// Devolve o lugar quando o pedido ou a sessão termina, seja como for.
struct Seat<'a>(&'a Host);
impl Drop for Seat<'_> {
    fn drop(&mut self) {
        let mut state = held(&self.0 .0.state);
        state.taken = false;
        state.pending = None;
        state.session = None;
        drop(state);
        (self.0 .0.changed)();
    }
}

/// O aviso de uma sessão do serviço do sistema. Sai da tela ao ser descartado.
pub(crate) struct Outside {
    host: Host,
    alarm: Option<Box<dyn Send>>,
}

impl Outside {
    /// O que o par pode fazer mudou durante a sessão.
    pub(crate) fn update(&self, active: Active) {
        if let Some((shown, _)) = &mut held(&self.host.0.state).outside {
            *shown = active;
        }
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        self.alarm = None;
        let mut state = held(&self.host.0.state);
        state.taken = false;
        state.outside = None;
        drop(state);
        (self.host.0.changed)();
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}

fn granted(standing: Standing, ask: &Ask) -> Permission {
    Permission {
        view: standing.permission.view,
        control: ask.control && standing.permission.control,
        audio: ask.audio && standing.permission.audio,
    }
}

impl Host {
    pub(crate) fn new(
        desk: Arc<dyn Desk>,
        alarm: Box<dyn Alarm>,
        journal: Box<dyn Journal>,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::build(desk, alarm, journal, changed, false)
    }

    /// Só entra quem tem a senha, com a tela bloqueada ou não.
    pub(crate) fn with_password_only(
        desk: Arc<dyn Desk>,
        alarm: Box<dyn Alarm>,
        journal: Box<dyn Journal>,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::build(desk, alarm, journal, changed, true)
    }

    fn build(
        desk: Arc<dyn Desk>,
        alarm: Box<dyn Alarm>,
        journal: Box<dyn Journal>,
        changed: Box<dyn Fn() + Send + Sync>,
        password_only: bool,
    ) -> Self {
        Self(Arc::new(Shared {
            password_only,
            desk,
            alarm,
            journal,
            changed,
            state: Mutex::default(),
            answered: Condvar::new(),
        }))
    }

    pub(crate) fn native(&self) -> Native {
        self.0.desk.native()
    }

    pub(crate) fn request(&self) -> Option<Request> {
        held(&self.0.state)
            .pending
            .as_ref()
            .filter(|pending| pending.decision.is_none())
            .map(|pending| pending.request.clone())
    }

    pub(crate) fn active(&self) -> Option<Active> {
        let state = held(&self.0.state);
        let own = state.session.as_ref().map(|session| Active {
            fingerprint: session.guest.fingerprint.clone(),
            name: session.guest.name.clone(),
            control: session.control.load(Ordering::Acquire),
            audio: session.audio,
            unattended: session.unattended.is_some(),
            started_at_utc_ms: session.started_at_utc_ms,
        });
        own.or_else(|| state.outside.as_ref().map(|(active, _)| active.clone()))
    }

    /// A tela está livre para este par? Uma sessão dele no serviço do sistema conta como livre.
    pub(crate) fn open_to(&self, fingerprint: &str) -> bool {
        let state = held(&self.0.state);
        !state.taken
            || state
                .outside
                .as_ref()
                .is_some_and(|(active, _)| active.fingerprint == fingerprint)
    }

    /// Mostra aqui o aviso de uma sessão que o serviço do sistema atende, e ocupa o lugar dela.
    pub(crate) fn outside(&self, active: Active, stop: Stop) -> io::Result<Outside> {
        {
            let mut state = held(&self.0.state);
            if state.taken {
                return Err(io::ErrorKind::ResourceBusy.into());
            }
            state.taken = true;
            state.outside = Some((active, stop.clone()));
        }
        let mut outside = Outside {
            host: self.clone(),
            alarm: None,
        };
        outside.alarm = Some(self.0.alarm.raise(stop)?);
        (self.0.changed)();
        Ok(outside)
    }

    /// Alguém de fora está com o mouse e o teclado? Enquanto isso, um clique nesta tela não
    /// prova que a decisão é de quem está aqui.
    pub(crate) fn controlled(&self) -> bool {
        self.active().is_some_and(|active| active.control)
    }

    pub(crate) fn decide(&self, id: &str, decision: Decision) -> bool {
        let mut state = held(&self.0.state);
        let Some(pending) = state
            .pending
            .as_mut()
            .filter(|pending| pending.request.id == id && pending.decision.is_none())
        else {
            return false;
        };
        pending.decision = Some(decision);
        drop(state);
        self.0.answered.notify_all();
        true
    }

    /// Encerra a sessão e recusa o pedido em aberto. Também esquece a sessão que podia voltar.
    pub(crate) fn stop(&self, end: End) {
        let mut state = held(&self.0.state);
        state.dropped = None;
        if let Some(pending) = &mut state.pending {
            pending.decision = Some(Decision::Refuse);
        }
        if let Some(session) = &state.session {
            session.outbox.finish(end);
        }
        // Bloquear a tela ou fechar o SYNC não encerra o que o serviço do sistema atende.
        let outside = (end == End::Local)
            .then(|| state.outside.as_ref().map(|(_, stop)| stop.clone()))
            .flatten();
        drop(state);
        if let Some(stop) = outside {
            stop();
        }
        self.0.answered.notify_all();
    }

    /// Com a tela bloqueada, ninguém entra e quem estava sai.
    pub(crate) fn lock_screen(&self, locked: bool) {
        held(&self.0.state).locked = locked;
        if locked {
            self.stop(End::Locked);
        }
    }

    /// A primeira conexão: pedido, aceite e depois os gestos de quem vê.
    pub(crate) fn control(&self, guest: Guest, ask: Ask, link: &mut dyn Link) -> io::Result<()> {
        let Some(standing) = link.standing()?.filter(|standing| standing.permission.view) else {
            return link.answer(Answer::NotAllowed);
        };
        let native = self.native();
        if !native.supported {
            return link.answer(Answer::Unsupported);
        }
        let resumed = {
            let mut state = held(&self.0.state);
            if state.taken {
                drop(state);
                return link.answer(Answer::Busy);
            }
            if state.locked {
                drop(state);
                return link.answer(Answer::Locked);
            }
            state.taken = true;
            state.dropped.take().filter(|dropped| {
                dropped.at.elapsed() < GRACE
                    && dropped.fingerprint == guest.fingerprint
                    && ask.resume.as_deref() == Some(&dropped.session)
            })
        };
        let seat = Seat(self);
        if self.0.password_only && ask.password.is_none() && resumed.is_none() {
            return link.answer(Answer::Locked);
        }
        if !native.screen {
            return link.answer(Answer::NeedsScreenPermission);
        }
        let mut used = granted(standing, &ask);
        // Quem entrou com senha só volta sem ela enquanto a mesma senha ainda valer.
        let resumed = resumed.filter(|before| {
            before.unattended.is_none() || before.unattended == standing.unattended
        });
        let unattended = match (resumed, &ask.password) {
            // Volta com o que já tinha, e nunca com mais.
            (Some(before), _) => {
                used.control &= before.used.control;
                used.audio &= before.used.audio;
                before.unattended
            }
            // Uma senha errada termina aqui. Ela nunca vira um pedido para alguém aceitar.
            (None, Some(secret)) => match link.password(secret)? {
                Ok(since) => Some(since),
                Err(answer) => return link.answer(answer),
            },
            (None, None) if self.0.password_only => return link.answer(Answer::PasswordOff),
            (None, None) => {
                match self.ask(&guest, used, link)? {
                    Ok(Decision::Accept) => {}
                    Ok(Decision::View) => used.control = false,
                    Ok(Decision::Refuse) => return link.answer(Answer::Declined),
                    Err(answer) => return link.answer(answer),
                }
                None
            }
        };
        // Entre o pedido e o aceite, a permissão pode ter saído.
        let Some(standing) = link.standing()?.filter(|standing| standing.permission.view) else {
            return link.answer(Answer::NotAllowed);
        };
        if unattended.is_some() && unattended != standing.unattended {
            return link.answer(Answer::PasswordOff);
        }
        used.control &= standing.permission.control;
        used.audio &= standing.permission.audio;
        let input_blocked = used.control && !self.native().input;
        used.control &= !input_blocked;

        let session = Arc::new(Session {
            id: Uuid::new_v4().to_string(),
            guest: guest.clone(),
            control: AtomicBool::new(used.control),
            audio: used.audio,
            unattended,
            started_at_utc_ms: now_ms(),
            attached: AtomicBool::new(false),
            want: Mutex::new(Want {
                display: None,
                pace: Pace::new(Quality::default()),
                fps: Quality::default().fps,
                turn: 0,
            }),
            outbox: Outbox::new(),
        });
        {
            let mut state = held(&self.0.state);
            if state.locked {
                drop(state);
                return link.answer(Answer::Locked);
            }
            state.pending = None;
            state.session = Some(session.clone());
        }
        let stop = {
            let host = Arc::downgrade(&self.0);
            Arc::new(move || {
                if let Some(host) = host.upgrade() {
                    Host(host).stop(End::Local);
                }
            })
        };
        let Ok(alarm) = self.0.alarm.raise(stop) else {
            return link.answer(Answer::Unsafe);
        };
        if self
            .0
            .journal
            .started(&session.id, &guest, used, unattended.is_some())
            .is_err()
        {
            return link.answer(Answer::Unsafe);
        }
        (self.0.changed)();

        let end = match link.answer(Answer::Started {
            session: session.id.clone(),
            control: used.control,
            audio: used.audio,
            input_blocked,
            platform: Platform::here(),
        }) {
            Ok(()) => self.serve(&session, link),
            Err(_) => End::Dropped,
        };
        session.outbox.finish(end);
        // Um motivo daqui, como o botão, vence a queda que ele mesmo provoca.
        let end = session.outbox.end().unwrap_or(end);
        self.0.journal.ended(&session.id, end);
        if end == End::Dropped {
            held(&self.0.state).dropped = Some(Dropped {
                session: session.id.clone(),
                fingerprint: guest.fingerprint,
                used,
                unattended,
                at: Instant::now(),
            });
        }
        drop(alarm);
        drop(seat);
        Ok(())
    }

    /// Mostra o pedido e espera por alguém daqui.
    fn ask(
        &self,
        guest: &Guest,
        used: Permission,
        link: &mut dyn Link,
    ) -> io::Result<Result<Decision, Answer>> {
        let deadline = Instant::now() + ASKING;
        held(&self.0.state).pending = Some(Pending {
            request: Request {
                id: Uuid::new_v4().to_string(),
                fingerprint: guest.fingerprint.clone(),
                name: guest.name.clone(),
                control: used.control,
                audio: used.audio,
                expires_at_utc_ms: now_ms() + ASKING.as_millis() as i64,
            },
            decision: None,
        });
        self.0.alarm.asking();
        (self.0.changed)();
        loop {
            {
                let state = held(&self.0.state);
                let decision = |state: &State| state.pending.as_ref().and_then(|p| p.decision);
                let state = if decision(&state).is_none() {
                    self.0
                        .answered
                        .wait_timeout(state, POLL)
                        .map(|(state, _)| state)
                        .unwrap_or_else(|poisoned| poisoned.into_inner().0)
                } else {
                    state
                };
                if state.locked {
                    return Ok(Err(Answer::Locked));
                }
                if let Some(decision) = decision(&state) {
                    return Ok(Ok(decision));
                }
            }
            if Instant::now() >= deadline {
                return Ok(Err(Answer::Expired));
            }
            link.waiting()?;
            if !link
                .standing()?
                .is_some_and(|standing| standing.permission.view)
            {
                return Ok(Err(Answer::NotAllowed));
            }
        }
    }

    fn serve(&self, session: &Session, link: &mut dyn Link) -> End {
        let began = Instant::now();
        let (mut heard, mut checked) = (began, began);
        let mut window = (began, 0u32);
        let mut hands: Option<Box<dyn Hands>> = None;
        let mut aimed = None;
        loop {
            if let Some(end) = session.outbox.end() {
                return end;
            }
            if !session.attached.load(Ordering::Acquire) && began.elapsed() > ATTACH {
                return End::Dropped;
            }
            let received = link.receive(POLL, MAX_MESSAGE);
            // Antes de obedecer a um gesto, a permissão precisa ser recente.
            if checked.elapsed() >= RECHECK || received.is_err() {
                checked = Instant::now();
                match link.standing() {
                    Err(_) => return End::Closed,
                    Ok(None) => return End::Revoked,
                    Ok(Some(standing)) => {
                        if !standing.permission.view
                            || (session.audio && !standing.permission.audio)
                            || (session.unattended.is_some()
                                && session.unattended != standing.unattended)
                        {
                            return End::Revoked;
                        }
                        if !standing.permission.control
                            && session.control.swap(false, Ordering::AcqRel)
                        {
                            hands = None;
                            session.outbox.notice(Notice::ControlOff);
                            (self.0.changed)();
                        }
                    }
                }
            }
            let data = match received {
                Err(_) => return End::Dropped,
                Ok(None) if heard.elapsed() > SILENCE => return End::Dropped,
                Ok(None) => continue,
                Ok(Some(data)) => data,
            };
            if session.outbox.end().is_some() {
                continue;
            }
            heard = Instant::now();
            if window.0.elapsed() >= Duration::from_secs(1) {
                window = (heard, 0);
            }
            window.1 += 1;
            let Some(message) = Message::parse(&data).filter(|_| window.1 <= GESTURES) else {
                return End::Protocol;
            };
            match message {
                Message::Bye => return End::Viewer,
                Message::Ping { at, rtt } => {
                    session.outbox.notice(Notice::Pong { at });
                    if let Some(rtt) = rtt {
                        let mut want = held(&session.want);
                        let height = want.pace.height();
                        if want.pace.measured(rtt.min(60_000), heard)
                            && height != want.pace.height()
                        {
                            want.turn += 1;
                        }
                    }
                }
                Message::Refresh => {
                    held(&session.outbox.queue).refresh = true;
                    session.outbox.ready.notify_all();
                }
                Message::Quality { quality } => {
                    let mut want = held(&session.want);
                    want.pace.choose(quality);
                    want.fps = quality.fps;
                    want.turn += 1;
                }
                Message::Display { id } => {
                    let mut want = held(&session.want);
                    if want.display != Some(id) {
                        want.display = Some(id);
                        want.turn += 1;
                    }
                }
                Message::Gesture { gesture } => {
                    if !session.control.load(Ordering::Acquire) {
                        continue;
                    }
                    let display = held(&session.want).display;
                    if hands.is_none() {
                        hands = display.and_then(|display| self.0.desk.hands(display).ok());
                        aimed = display;
                    } else if let (Some(hands), Some(display)) = (&mut hands, display) {
                        if aimed != Some(display) && hands.aim(display).is_ok() {
                            aimed = Some(display);
                        }
                    }
                    if let Some(hands) = &mut hands {
                        // Uma janela protegida pode recusar um gesto. A sessão continua.
                        let _ = hands.apply(&gesture);
                    }
                }
            }
        }
    }

    /// A segunda conexão: leva a tela até quem vê.
    pub(crate) fn watch(&self, guest: &Guest, id: &str, link: &mut dyn Link) -> io::Result<()> {
        let session = held(&self.0.state)
            .session
            .clone()
            .filter(|session| session.id == id && session.guest.fingerprint == guest.fingerprint)
            .ok_or(io::ErrorKind::PermissionDenied)?;
        if session.attached.swap(true, Ordering::AcqRel) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let result = self.stream(&session, link);
        if result.is_err() {
            // As duas conexões caem juntas. A outra pode trazer o motivo.
            let deadline = Instant::now() + POLL;
            while session.outbox.end().is_none() && Instant::now() < deadline {
                std::thread::sleep(POLL / 10);
            }
            session.outbox.finish(End::Dropped);
        }
        result
    }

    fn stream(&self, session: &Session, link: &mut dyn Link) -> io::Result<()> {
        let mut running: Option<(Box<dyn Capture>, Arc<Feed>)> = None;
        let (mut turn, mut kbps, mut failures) = (u64::MAX, 0, 0u32);
        let close = |running: &mut Option<(Box<dyn Capture>, Arc<Feed>)>| {
            if let Some((capture, feed)) = running.take() {
                feed.open.store(false, Ordering::Release);
                drop(capture);
            }
        };
        loop {
            let wanted = {
                let want = held(&session.want);
                (
                    want.turn,
                    want.pace.kbps(),
                    want.pace.height(),
                    want.fps,
                    want.display,
                )
            };
            let lost = held(&session.outbox.queue).lost;
            if lost || wanted.0 != turn || running.is_none() {
                close(&mut running);
                session.outbox.restart();
                if lost {
                    failures += 1;
                }
                if session.outbox.end().is_none() {
                    match self.open(session, wanted) {
                        Ok(open) => running = Some(open),
                        Err(_) => failures += 1,
                    }
                }
                if failures > 5 {
                    session.outbox.finish(End::CaptureFailed);
                }
                (turn, kbps) = (wanted.0, wanted.1);
            }
            if let Some((capture, _)) = &running {
                if wanted.1 != kbps {
                    kbps = wanted.1;
                    capture.set_rate(kbps);
                    session.outbox.notice(Notice::Pace {
                        height: wanted.2,
                        kbps,
                    });
                }
                let refresh = std::mem::take(&mut held(&session.outbox.queue).refresh);
                if refresh {
                    capture.refresh();
                }
            }
            match session.outbox.next(POLL) {
                Next::Packet(packet) => {
                    if packet.first() == Some(&wire::VIDEO) {
                        failures = 0;
                    }
                    link.send(&packet)?;
                }
                Next::Ended(end) => {
                    close(&mut running);
                    return link.send(&wire::notice(&Notice::Ended { end }));
                }
                Next::Idle if running.is_none() => std::thread::sleep(POLL),
                Next::Idle => {}
            }
        }
    }

    fn open(
        &self,
        session: &Session,
        (_, kbps, height, fps, display): (u64, u32, u16, u8, Option<u32>),
    ) -> io::Result<(Box<dyn Capture>, Arc<Feed>)> {
        let displays = self.0.desk.displays()?;
        let current = displays
            .iter()
            .find(|item| Some(item.id) == display)
            .or_else(|| displays.iter().find(|item| item.primary))
            .or(displays.first())
            .ok_or(io::ErrorKind::NotFound)?
            .id;
        held(&session.want).display = Some(current);
        let feed = Arc::new(Feed {
            outbox: session.outbox.clone(),
            open: AtomicBool::new(true),
        });
        let capture = self.0.desk.capture(
            Shot {
                display: current,
                height,
                fps,
                kbps,
                audio: session.audio,
            },
            feed.clone(),
        )?;
        session
            .outbox
            .notice(Notice::Displays { displays, current });
        session.outbox.notice(Notice::Pace { height, kbps });
        Ok((capture, feed))
    }
}
