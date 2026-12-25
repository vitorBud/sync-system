//! Decide o que sai e o que entra. Um item só passa de quem copiou para quem recebe: o que chega
//! de outro computador nunca é enviado adiante sozinho, e por isso três computadores não formam
//! um círculo.

use std::{
    collections::{HashMap, VecDeque},
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use uuid::Uuid;

use super::{
    content::{Content, Kind, Refusal},
    history::History,
    offer::{Answer, Inbox, Offer},
    secrets,
    settings::{Choices, Settings, Store, FOREVER},
    system::{Access, Application, Bell, Board},
};
use crate::connect::ClipboardPeer;

/// Conferir se houve uma cópia nova não lê o conteúdo. O intervalo cresce quando nada acontece.
const PACE: [(Duration, Duration); 3] = [
    (Duration::from_secs(120), Duration::from_millis(500)),
    (Duration::from_secs(600), Duration::from_secs(1)),
    (Duration::MAX, Duration::from_secs(2)),
];
/// Com o aviso do sistema, isto é só uma garantia.
const LISTENING: Duration = Duration::from_secs(60);
const HOUSEKEEPING: Duration = Duration::from_secs(1800);
const AUTOMATIC_VALID_MS: u32 = 60_000;
const MANUAL_VALID_MS: u32 = 120_000;
const MINUTE: Duration = Duration::from_secs(60);
/// Uma pessoa não copia tanto. Isto só aparece quando dois programas ficam se respondendo.
const MAX_AUTOMATIC_PER_MINUTE: usize = 20;
const MAX_ARRIVALS_PER_MINUTE: usize = 30;
const LOOP_PAUSE_MS: i64 = 5 * 60_000;
const REMEMBERED_ITEMS: usize = 64;
const ACTIVITY: usize = 12;
const BUSY_ATTEMPTS: u8 = 5;

/// O que o motor precisa do Connect.
pub(super) trait Network: Send + Sync {
    fn peers(&self) -> Vec<ClipboardPeer>;
    fn send(
        &self,
        fingerprint: &str,
        offer: &Offer,
        bytes: &[u8],
        cancelled: &Arc<AtomicBool>,
    ) -> io::Result<Answer>;
}

pub(super) enum Signal {
    Changed,
    /// Um item enviado à mão em outro computador chegou aqui.
    Arrived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Outcome {
    /// O destino confirmou que escreveu.
    Applied,
    Duplicate,
    NotAllowed,
    Paused,
    TooLarge,
    Expired,
    Busy,
    Refused,
    Unreachable,
    UpdateRequired,
    /// A conexão caiu no meio. Pode ter chegado.
    Unconfirmed,
    Cancelled,
    /// Chegou de outro computador e foi escrito aqui.
    Received,
    /// Ficou aqui, pelo motivo em `refusal`.
    Kept,
    /// O envio automático parou por repetição.
    Repeating,
}

impl From<Answer> for Outcome {
    fn from(answer: Answer) -> Self {
        match answer {
            Answer::Applied => Self::Applied,
            Answer::Duplicate => Self::Duplicate,
            Answer::NotAllowed => Self::NotAllowed,
            Answer::Paused => Self::Paused,
            Answer::TooLarge => Self::TooLarge,
            Answer::Expired => Self::Expired,
            Answer::Busy => Self::Busy,
            Answer::Refused => Self::Refused,
            Answer::Ready => Self::Unconfirmed,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Delivery {
    pub(super) fingerprint: String,
    pub(super) outcome: Outcome,
}

/// Uma linha do que aconteceu, sem o conteúdo. Fica na memória e some ao fechar o SYNC.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Activity {
    pub(super) at_utc_ms: i64,
    pub(super) kind: Option<Kind>,
    pub(super) peer: Option<String>,
    pub(super) outcome: Outcome,
    pub(super) refusal: Option<Refusal>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Overview {
    #[serde(flatten)]
    choices: Choices,
    blocked: Vec<Application>,
    paused_until_utc_ms: Option<i64>,
    paused: bool,
    issue: Option<String>,
    access: Access,
    history_available: bool,
    peers: Vec<ClipboardPeer>,
    activity: Vec<Activity>,
}

/// Por que um envio pedido pela pessoa não começou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stopped {
    Off,
    Paused,
    NoPeer,
    Kept(Refusal),
}

impl Stopped {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Off => "Ligue o compartilhamento da área de transferência para enviar.",
            Self::Paused => "A área de transferência está pausada. Retome para enviar.",
            Self::NoPeer => "Nenhum computador tem permissão para receber. Escolha um em Computadores.",
            Self::Kept(refusal) => match refusal {
                Refusal::Empty => "A área de transferência está vazia. Copie algo e tente de novo.",
                Refusal::Hidden => "O aplicativo de origem marcou este conteúdo como oculto. Ele não saiu deste computador.",
                Refusal::Received => "Este conteúdo veio de outro computador.",
                Refusal::BlockedApplication => "O aplicativo em uso está bloqueado. Nada saiu deste computador.",
                Refusal::Secret => "O conteúdo parece ser uma senha, chave ou token. Ele não saiu deste computador.",
                Refusal::TooLarge => "O conteúdo passa do limite de 256 KB de texto ou 8 MB de imagem. Envie como arquivo em Dispositivos.",
                Refusal::Unsupported => "Só texto, links e imagens podem ser enviados daqui. Para arquivos, use Enviar em Dispositivos.",
                Refusal::NeedsPermission => "O macOS não deixou o SYNC ler. Em Ajustes do Sistema, abra Privacidade e Segurança, Colar de Outros Apps, e permita o Sync System.",
                Refusal::Busy => "Outro aplicativo estava usando a área de transferência. Tente de novo.",
            },
        }
    }
}

struct State {
    settings: Settings,
    /// As preferências não puderam ser lidas. Nada funciona nem é regravado até reabrir.
    issue: Option<String>,
    watching: bool,
    locked: bool,
    expired_at: Instant,
    /// Última mudança já examinada.
    seen: i64,
    changed_at: Instant,
    busy_attempts: u8,
    /// Conteúdo que saiu ou entrou por último, e a mudança em que ele ainda está aqui.
    current: Option<(i64, String)>,
    items: VecDeque<String>,
    arrivals: HashMap<String, VecDeque<Instant>>,
    automatic: VecDeque<Instant>,
    activity: VecDeque<Activity>,
    cancel: Arc<AtomicBool>,
}

pub(super) struct Engine {
    board: Box<dyn Board>,
    network: Box<dyn Network>,
    signal: Box<dyn Fn(Signal) + Send + Sync>,
    store: Store,
    pub(super) history: History,
    bell: &'static Bell,
    /// Se o sistema avisa a cada cópia. Só é perguntado quando a observação começa.
    listening: OnceLock<bool>,
    state: Mutex<State>,
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// Quantas vezes algo aconteceu no último minuto.
fn within_a_minute(times: &mut VecDeque<Instant>, limit: usize) -> bool {
    while times.front().is_some_and(|time| time.elapsed() >= MINUTE) {
        times.pop_front();
    }
    times.len() < limit
}

fn unavailable() -> String {
    "A área de transferência está indisponível. Reabra o SYNC.".into()
}

impl Engine {
    pub(super) fn new(
        board: Box<dyn Board>,
        network: Box<dyn Network>,
        store: Store,
        history: History,
        signal: Box<dyn Fn(Signal) + Send + Sync>,
    ) -> Self {
        let (settings, issue) = match store.load() {
            Ok(settings) => (settings, None),
            Err(issue) => (Settings::default(), Some(issue)),
        };
        let _ = history.expire(now_ms(), settings.choices.keep_hours);
        Self {
            board,
            network,
            signal,
            store,
            history,
            // Um sino por motor, que vive tanto quanto o aplicativo.
            bell: Box::leak(Box::default()),
            listening: OnceLock::new(),
            state: Mutex::new(State {
                settings,
                issue,
                watching: false,
                locked: false,
                expired_at: Instant::now(),
                seen: 0,
                changed_at: Instant::now(),
                busy_attempts: 0,
                current: None,
                items: VecDeque::new(),
                arrivals: HashMap::new(),
                automatic: VecDeque::new(),
                activity: VecDeque::new(),
                cancel: Arc::default(),
            }),
        }
    }

    fn state(&self) -> Result<MutexGuard<'_, State>, String> {
        self.state.lock().map_err(|_| unavailable())
    }

    fn note(
        state: &mut State,
        kind: Option<Kind>,
        peer: Option<String>,
        outcome: Outcome,
        refusal: Option<Refusal>,
    ) {
        state.activity.push_front(Activity {
            at_utc_ms: now_ms(),
            kind,
            peer,
            outcome,
            refusal,
        });
        state.activity.truncate(ACTIVITY);
    }

    // Observação

    pub(super) fn run(&self) {
        loop {
            let next = self.tick();
            self.bell.wait(Some(next));
        }
    }

    /// Um passo da observação. Devolve quanto dormir. Parado, não consulta nem o contador.
    pub(super) fn tick(&self) -> Duration {
        let now = now_ms();
        self.finish_pause(now);
        let sleep = {
            let Ok(mut state) = self.state() else {
                return HOUSEKEEPING;
            };
            let choices = &state.settings.choices;
            let watching = (choices.automatic || choices.history)
                && !state.locked
                && !state.settings.paused(now);
            if watching && !state.watching {
                // O que foi copiado antes de ligar, durante a pausa ou no bloqueio fica aqui.
                state.seen = self.board.change();
                state.changed_at = Instant::now();
            }
            state.watching = watching;
            (!watching).then(|| {
                state
                    .settings
                    .paused_until_utc_ms
                    .map_or(HOUSEKEEPING, |until| {
                        Duration::from_millis((until - now).max(1) as u64).min(HOUSEKEEPING)
                    })
            })
        };
        self.expire_history(false);
        if let Some(sleep) = sleep {
            return sleep;
        }
        let listening = *self.listening.get_or_init(|| self.board.listen(self.bell));
        if self
            .state()
            .is_ok_and(|state| state.seen != self.board.change())
        {
            self.observe();
        }
        if listening {
            return LISTENING;
        }
        let quiet = self
            .state()
            .map_or(Duration::MAX, |state| state.changed_at.elapsed());
        PACE.iter()
            .find(|(until, _)| quiet < *until)
            .map_or(HOUSEKEEPING, |(_, pace)| *pace)
    }

    /// Uma pausa com prazo termina sozinha.
    fn finish_pause(&self, now: i64) {
        {
            let Ok(mut state) = self.state() else { return };
            if state
                .settings
                .paused_until_utc_ms
                .is_none_or(|until| until > now)
            {
                return;
            }
            state.settings.paused_until_utc_ms = None;
            state.watching = false;
            let _ = self.store.save(&state.settings);
        }
        (self.signal)(Signal::Changed);
    }

    /// Apaga o que venceu. Na observação, basta fazer isso de vez em quando.
    pub(super) fn expire_history(&self, now: bool) {
        let keep = {
            let Ok(mut state) = self.state() else { return };
            if !now && state.expired_at.elapsed() < HOUSEKEEPING {
                return;
            }
            state.expired_at = Instant::now();
            state.settings.choices.keep_hours
        };
        let _ = self.history.expire(now_ms(), keep);
    }

    /// Uma cópia nova aconteceu neste computador.
    fn observe(&self) {
        let (content, share) = {
            let Ok(mut state) = self.state() else { return };
            let change = self.board.change();
            let result = self.examine(&state, None);
            if result.as_ref().err() == Some(&Refusal::Busy) && state.busy_attempts < BUSY_ATTEMPTS
            {
                state.busy_attempts += 1;
                return;
            }
            state.busy_attempts = 0;
            state.seen = change;
            state.changed_at = Instant::now();
            let content = match result {
                Ok(content) => content,
                // Nada de novo para contar: veio do próprio SYNC, ou não há o que enviar.
                Err(Refusal::Received | Refusal::Empty | Refusal::Unsupported) => return,
                Err(refusal) => {
                    state.current = None;
                    Self::note(&mut state, None, None, Outcome::Kept, Some(refusal));
                    drop(state);
                    (self.signal)(Signal::Changed);
                    return;
                }
            };
            let digest = content.digest();
            // Outro programa pode regravar o mesmo conteúdo, como um gerenciador de cópias ou o
            // iCloud. O item já passou por todos.
            let repeated = state
                .current
                .as_ref()
                .is_some_and(|(_, current)| *current == digest);
            state.current = Some((change, digest));
            let mut share = state.settings.choices.automatic && !repeated;
            if share {
                if within_a_minute(&mut state.automatic, MAX_AUTOMATIC_PER_MINUTE) {
                    state.automatic.push_back(Instant::now());
                } else {
                    share = false;
                    state.automatic.clear();
                    state.settings.paused_until_utc_ms = Some(now_ms() + LOOP_PAUSE_MS);
                    let _ = self.store.save(&state.settings);
                    Self::note(&mut state, None, None, Outcome::Repeating, None);
                }
            }
            if state.settings.choices.history {
                let keep = state.settings.choices.keep_hours;
                let _ = self.history.add(&content, None, now_ms(), keep);
            }
            (content, share)
        };
        (self.signal)(Signal::Changed);
        if share {
            self.broadcast(&content, true, None);
        }
    }

    /// Lê e confere o conteúdo atual. `by_person` diz qual aplicativo estava em uso no pedido.
    fn examine(
        &self,
        state: &State,
        by_person: Option<Option<Application>>,
    ) -> Result<Content, Refusal> {
        let manual = by_person.is_some();
        match self.board.access() {
            Access::Allowed => {}
            // Num pedido da pessoa, a pergunta do sistema faz sentido. A cada cópia, não.
            Access::Asks if manual => {}
            Access::Asks | Access::Denied => return Err(Refusal::NeedsPermission),
        }
        let source = by_person.unwrap_or_else(|| self.board.source());
        if source.is_some_and(|app| state.settings.blocks(&app)) {
            return Err(Refusal::BlockedApplication);
        }
        let capture = self.board.read()?;
        if capture.received && !manual {
            return Err(Refusal::Received);
        }
        let content = capture.content;
        if content.kind() == Kind::Image && !state.settings.choices.images {
            return Err(Refusal::Unsupported);
        }
        if content.as_text().is_some_and(secrets::found) {
            return Err(Refusal::Secret);
        }
        Ok(content)
    }

    // Envio

    /// Envia o conteúdo atual a pedido da pessoa, a um computador ou a todos os permitidos.
    pub(super) fn send(&self, only: Option<&str>) -> Result<Vec<Delivery>, Stopped> {
        let content = {
            let mut state = self.state().map_err(|_| Stopped::Off)?;
            if !state.settings.choices.enabled {
                return Err(Stopped::Off);
            }
            if state.settings.paused(now_ms()) {
                return Err(Stopped::Paused);
            }
            let change = self.board.change();
            let content = match self.examine(&state, Some(self.board.source())) {
                Ok(content) => content,
                Err(refusal) => {
                    Self::note(&mut state, None, None, Outcome::Kept, Some(refusal));
                    drop(state);
                    (self.signal)(Signal::Changed);
                    return Err(Stopped::Kept(refusal));
                }
            };
            state.current = Some((change, content.digest()));
            content
        };
        let deliveries = self.broadcast(&content, false, only);
        if deliveries.is_empty() {
            return Err(Stopped::NoPeer);
        }
        Ok(deliveries)
    }

    fn broadcast(&self, content: &Content, automatic: bool, only: Option<&str>) -> Vec<Delivery> {
        let peers = self
            .network
            .peers()
            .into_iter()
            .filter(|peer| peer.permission.send)
            .filter(|peer| only.is_none_or(|only| peer.fingerprint == only))
            // Sozinho, o SYNC só envia a quem responde agora e sabe receber.
            .filter(|peer| !automatic || (peer.responding && peer.supported != Some(false)))
            .collect::<Vec<_>>();
        let Ok(cancel) = self.state().map(|state| state.cancel.clone()) else {
            return Vec::new();
        };
        let offer = Offer {
            item: Uuid::new_v4().to_string(),
            content: content.kind(),
            size: content.bytes().len() as u32,
            digest: content.digest(),
            automatic,
            valid_ms: if automatic {
                AUTOMATIC_VALID_MS
            } else {
                MANUAL_VALID_MS
            },
        };
        let deliveries = thread::scope(|scope| {
            let sending = peers
                .iter()
                .map(|peer| {
                    let (offer, cancel) = (&offer, &cancel);
                    scope.spawn(move || self.deliver(peer, offer, content.bytes(), cancel))
                })
                .collect::<Vec<_>>();
            sending
                .into_iter()
                .zip(&peers)
                .map(|(sending, peer)| Delivery {
                    fingerprint: peer.fingerprint.clone(),
                    outcome: sending.join().unwrap_or(Outcome::Unconfirmed),
                })
                .collect::<Vec<_>>()
        });
        if let Ok(mut state) = self.state() {
            for delivery in &deliveries {
                Self::note(
                    &mut state,
                    Some(content.kind()),
                    Some(delivery.fingerprint.clone()),
                    delivery.outcome,
                    None,
                );
            }
        }
        if !deliveries.is_empty() {
            (self.signal)(Signal::Changed);
        }
        deliveries
    }

    fn deliver(
        &self,
        peer: &ClipboardPeer,
        offer: &Offer,
        bytes: &[u8],
        cancel: &Arc<AtomicBool>,
    ) -> Outcome {
        if cancel.load(Ordering::Acquire) {
            return Outcome::Cancelled;
        }
        match self.network.send(&peer.fingerprint, offer, bytes, cancel) {
            Ok(answer) => answer.into(),
            Err(_) if cancel.load(Ordering::Acquire) => Outcome::Cancelled,
            Err(error) => match error.kind() {
                io::ErrorKind::Unsupported => Outcome::UpdateRequired,
                io::ErrorKind::PermissionDenied => Outcome::NotAllowed,
                io::ErrorKind::NotConnected
                | io::ErrorKind::ConnectionRefused
                | io::ErrorKind::HostUnreachable
                | io::ErrorKind::NetworkUnreachable => Outcome::Unreachable,
                _ => Outcome::Unconfirmed,
            },
        }
    }

    // Escolhas

    pub(super) fn overview(&self) -> Result<Overview, String> {
        // O Connect tem a própria trava. As duas nunca são pedidas nesta ordem.
        let peers = self.network.peers();
        let state = self.state()?;
        Ok(Overview {
            choices: state.settings.choices.clone(),
            blocked: state.settings.blocked.clone(),
            paused_until_utc_ms: state.settings.paused_until_utc_ms,
            paused: state.settings.paused(now_ms()),
            issue: state.issue.clone(),
            access: self.board.access(),
            history_available: self.history.available(),
            peers,
            activity: state.activity.iter().cloned().collect(),
        })
    }

    /// Se o compartilhamento está ligado, se há algo para pausar e se está pausado.
    pub(super) fn summary(&self) -> Option<(bool, bool, bool)> {
        let state = self.state().ok()?;
        let choices = &state.settings.choices;
        Some((
            choices.enabled,
            choices.enabled || choices.history,
            state.settings.paused(now_ms()),
        ))
    }

    pub(super) fn choices(&self) -> Option<Choices> {
        self.state()
            .ok()
            .map(|state| state.settings.choices.clone())
    }

    /// Grava antes de valer. Uma falha deixa tudo como estava.
    fn change(&self, edit: impl FnOnce(&mut Settings) -> Result<(), String>) -> Result<(), String> {
        {
            let mut state = self.state()?;
            if let Some(issue) = &state.issue {
                return Err(issue.clone());
            }
            let mut next = state.settings.clone();
            edit(&mut next)?;
            self.store.save(&next)?;
            // Desligar ou pausar também interrompe o que está saindo.
            let stopped = !next.choices.enabled || next.paused(now_ms());
            state.settings = next;
            if stopped {
                state.cancel.store(true, Ordering::Release);
                state.cancel = Arc::default();
            }
        }
        self.bell.ring();
        (self.signal)(Signal::Changed);
        Ok(())
    }

    pub(super) fn choose(&self, choices: Choices) -> Result<(), String> {
        let choices = choices.checked()?;
        if choices.history && !self.history.available() {
            return Err("O histórico não pôde ser aberto. Reabra o SYNC e tente de novo.".into());
        }
        self.change(|settings| {
            settings.choices = choices;
            Ok(())
        })
    }

    /// Sem minutos, até a pessoa retomar.
    pub(super) fn pause(&self, minutes: Option<u32>) -> Result<(), String> {
        let until = minutes.map_or(FOREVER, |minutes| {
            now_ms() + i64::from(minutes.min(24 * 60)) * 60_000
        });
        self.change(|settings| {
            settings.paused_until_utc_ms = Some(until);
            Ok(())
        })
    }

    pub(super) fn resume(&self) -> Result<(), String> {
        {
            // O que foi copiado durante a pausa não sai agora.
            let mut state = self.state()?;
            state.watching = false;
        }
        self.change(|settings| {
            settings.paused_until_utc_ms = None;
            Ok(())
        })
    }

    pub(super) fn block(&self, app: Application) -> Result<(), String> {
        self.change(|settings| settings.block(app))
    }

    pub(super) fn unblock(&self, id: &str) -> Result<(), String> {
        self.change(|settings| {
            settings.blocked.retain(|app| app.id != id);
            Ok(())
        })
    }

    /// Aplicativos abertos que ainda não estão bloqueados.
    pub(super) fn running(&self) -> Result<Vec<Application>, String> {
        let mut apps = self.board.running();
        let state = self.state()?;
        apps.retain(|app| !state.settings.blocks(app));
        apps.sort_by_key(|app| (app.name.to_lowercase(), app.id.clone()));
        apps.dedup_by(|a, b| a.id == b.id);
        Ok(apps)
    }

    pub(super) fn lock_screen(&self, locked: bool) {
        if let Ok(mut state) = self.state() {
            state.locked = locked;
        }
        self.bell.ring();
    }

    /// Devolve um item do histórico à área de transferência, como se a pessoa o copiasse agora.
    pub(super) fn copy(&self, id: &str) -> Result<(), String> {
        let content = self
            .history
            .read(id)
            .map_err(|_| "Não foi possível ler o histórico.")?
            .ok_or("Este item não está mais no histórico.")?;
        self.board
            .write(&content, false)
            .map_err(|refusal| Stopped::Kept(refusal).message())?;
        self.bell.ring();
        Ok(())
    }
}

impl Inbox for Engine {
    fn offered(&self, from: &str, offer: &Offer) -> Answer {
        let Ok(mut state) = self.state() else {
            return Answer::Paused;
        };
        if !state.settings.choices.enabled || state.settings.paused(now_ms()) {
            return Answer::Paused;
        }
        if offer.content == Kind::Image && !state.settings.choices.images {
            return Answer::Refused;
        }
        if state.items.contains(&offer.item) || self.already_here(&state, &offer.digest) {
            return Answer::Duplicate;
        }
        let arrivals = state.arrivals.entry(from.to_owned()).or_default();
        if !within_a_minute(arrivals, MAX_ARRIVALS_PER_MINUTE) {
            return Answer::Busy;
        }
        arrivals.push_back(Instant::now());
        Answer::Ready
    }

    fn arrived(
        &self,
        from: &str,
        offer: &Offer,
        bytes: Vec<u8>,
        allowed: &dyn Fn() -> bool,
    ) -> Answer {
        let Ok(content) = Content::checked(offer.content, bytes) else {
            return Answer::Refused;
        };
        if content.as_text().is_some_and(secrets::found) {
            return Answer::Refused;
        }
        {
            let Ok(mut state) = self.state() else {
                return Answer::Paused;
            };
            if !state.settings.choices.enabled || state.settings.paused(now_ms()) {
                return Answer::Paused;
            }
            if state.items.contains(&offer.item) || self.already_here(&state, &offer.digest) {
                return Answer::Duplicate;
            }
            // A pessoa acabou de copiar algo aqui. Um envio automático não passa por cima.
            if offer.automatic && state.watching && self.board.change() != state.seen {
                return Answer::Busy;
            }
            if !allowed() {
                return Answer::NotAllowed;
            }
            let change = match self.board.write(&content, true) {
                Ok(change) => change,
                Err(_) => return Answer::Busy,
            };
            state.seen = change;
            state.changed_at = Instant::now();
            state.current = Some((change, offer.digest.clone()));
            state.items.push_back(offer.item.clone());
            if state.items.len() > REMEMBERED_ITEMS {
                state.items.pop_front();
            }
            Self::note(
                &mut state,
                Some(content.kind()),
                Some(from.to_owned()),
                Outcome::Received,
                None,
            );
            if state.settings.choices.history {
                let keep = state.settings.choices.keep_hours;
                let _ = self.history.add(&content, Some(from), now_ms(), keep);
            }
        }
        (self.signal)(Signal::Changed);
        if !offer.automatic {
            (self.signal)(Signal::Arrived);
        }
        Answer::Applied
    }

    fn unpaired(&self, fingerprint: &str) {
        let _ = self.history.forget_origin(fingerprint);
        if let Ok(mut state) = self.state() {
            state.arrivals.remove(fingerprint);
            state
                .activity
                .retain(|item| item.peer.as_deref() != Some(fingerprint));
        }
        (self.signal)(Signal::Changed);
    }
}

impl Engine {
    /// O conteúdo que passou por último ainda está aqui, sem outra cópia depois.
    fn already_here(&self, state: &State, digest: &str) -> bool {
        state
            .current
            .as_ref()
            .is_some_and(|(change, current)| current == digest && *change == self.board.change())
    }
}
