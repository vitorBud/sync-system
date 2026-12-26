//! "Jogar no outro computador": confere se ele responde, desperta se for preciso, espera a
//! comunicação e avisa que o acesso remoto já pode ser aberto. Uma fase só avança com a
//! evidência dela: um pacote enviado não quer dizer que o computador ligou.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;

use super::{now_ms, Games};
use crate::core::actions::Cancel;

/// Quanto um computador ligado tem para responder antes de receber um despertar.
const ANSWER: Duration = Duration::from_secs(8);
/// Ligar, entrar na conta e abrir o SYNC.
const BOOT: Duration = Duration::from_secs(5 * 60);
const PACE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Busy,
    NotPaired,
}

impl Refusal {
    pub(super) fn explain(self) -> &'static str {
        match self {
            Self::Busy => "Já existe um pedido em andamento. Cancele-o para começar outro.",
            Self::NotPaired => "O computador escolhido não está pareado com este.",
        }
    }
}

/// Por onde o despertar saiu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Via {
    Local,
    Bridge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Phase {
    /// Vendo se ele já responde.
    Checking,
    Waking,
    /// O despertar saiu daqui. Falta o computador responder.
    Waiting,
    /// Ele respondeu depois do pedido.
    Ready,
    /// Não respondeu a tempo. Isso não prova que está desligado.
    Silent,
    /// Não há como despertar, ou o envio falhou.
    Unwakeable,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Trip {
    pub(super) id: String,
    pub(super) fingerprint: String,
    pub(super) phase: Phase,
    pub(super) via: Option<Via>,
    pub(super) woken_at_utc_ms: Option<i64>,
    pub(super) answered_at_utc_ms: Option<i64>,
    pub(super) deadline_utc_ms: Option<i64>,
    pub(super) message: Option<String>,
}

/// O que o percurso precisa do resto do SYNC.
pub(super) trait Road: Send {
    /// O computador respondeu com a chave dele depois de `since`?
    fn answered(&self, since: Instant) -> bool;
    /// Pede uma verificação de presença agora.
    fn ask(&self);
    fn wake(&self) -> Result<Via, String>;
}

#[derive(Default)]
pub(super) struct Slot(Mutex<Option<(Trip, Cancel)>>);

impl Slot {
    pub(super) fn cancel(&self) {
        if let Ok(slot) = self.0.lock() {
            if let Some((_, cancel)) = &*slot {
                cancel.cancel();
            }
        }
    }
}

impl Phase {
    fn over(self) -> bool {
        !matches!(self, Self::Checking | Self::Waking | Self::Waiting)
    }
}

impl Games {
    pub(super) fn trip(&self) -> Option<Trip> {
        self.0
            .trip
            .0
            .lock()
            .ok()?
            .as_ref()
            .map(|(trip, _)| trip.clone())
    }

    pub(super) fn cancel_trip(&self) {
        self.0.trip.cancel();
    }

    /// Esquece um percurso terminado, para a tela não o mostrar de novo.
    pub(super) fn dismiss_trip(&self) {
        if let Ok(mut slot) = self.0.trip.0.lock() {
            if slot.as_ref().is_some_and(|(trip, _)| trip.phase.over()) {
                *slot = None;
            }
        }
    }

    pub(super) fn begin_trip(&self, fingerprint: &str) -> Result<(Trip, Cancel), Refusal> {
        let mut slot = self.0.trip.0.lock().map_err(|_| Refusal::Busy)?;
        if slot.as_ref().is_some_and(|(trip, _)| !trip.phase.over()) {
            return Err(Refusal::Busy);
        }
        let trip = Trip {
            id: uuid::Uuid::new_v4().to_string(),
            fingerprint: fingerprint.to_owned(),
            phase: Phase::Checking,
            via: None,
            woken_at_utc_ms: None,
            answered_at_utc_ms: None,
            deadline_utc_ms: None,
            message: None,
        };
        let cancel = Cancel::default();
        *slot = Some((trip.clone(), cancel.clone()));
        Ok((trip, cancel))
    }

    /// Percorre as fases. Roda na própria thread.
    pub(super) fn travel(&self, road: &dyn Road, mut trip: Trip, cancel: &Cancel) {
        self.go(road, &mut trip, cancel, (ANSWER, BOOT, PACE));
    }

    pub(super) fn go(
        &self,
        road: &dyn Road,
        trip: &mut Trip,
        cancel: &Cancel,
        (answer, boot, pace): (Duration, Duration, Duration),
    ) {
        let started = Instant::now();
        // Verdadeiro quando o computador respondeu dentro do prazo.
        let respond = |limit: Duration| {
            let deadline = Instant::now() + limit;
            loop {
                if road.answered(started) {
                    return true;
                }
                if Instant::now() >= deadline || cancel.is_cancelled() {
                    return false;
                }
                road.ask();
                cancel.wait(pace);
            }
        };
        let set = |trip: &mut Trip, phase: Phase| {
            trip.phase = phase;
            if let Ok(mut slot) = self.0.trip.0.lock() {
                if let Some((current, _)) = slot.as_mut().filter(|(now, _)| now.id == trip.id) {
                    *current = trip.clone();
                }
            }
            self.changed();
        };
        set(trip, Phase::Checking);
        let mut here = respond(answer);
        if !here && !cancel.is_cancelled() {
            set(trip, Phase::Waking);
            match road.wake() {
                Ok(via) => {
                    trip.via = Some(via);
                    trip.woken_at_utc_ms = Some(now_ms());
                    trip.deadline_utc_ms = Some(now_ms() + boot.as_millis() as i64);
                    set(trip, Phase::Waiting);
                    here = respond(boot);
                }
                Err(message) => {
                    trip.message = Some(message);
                    set(trip, Phase::Unwakeable);
                    return;
                }
            }
        }
        if here {
            trip.answered_at_utc_ms = Some(now_ms());
        }
        let end = match (here, cancel.is_cancelled()) {
            (_, true) => Phase::Cancelled,
            (true, false) => Phase::Ready,
            (false, false) => Phase::Silent,
        };
        set(trip, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Um computador que passa a responder depois de tantas perguntas.
    struct Fake {
        asks: AtomicU32,
        answers_after: u32,
        only_awake: bool,
        woken: AtomicU32,
        wake: Result<Via, String>,
    }

    impl Road for Fake {
        fn answered(&self, _: Instant) -> bool {
            (!self.only_awake || self.woken.load(Ordering::Relaxed) > 0)
                && self.asks.load(Ordering::Relaxed) >= self.answers_after
        }
        fn ask(&self) {
            self.asks.fetch_add(1, Ordering::Relaxed);
        }
        fn wake(&self) -> Result<Via, String> {
            self.woken.fetch_add(1, Ordering::Relaxed);
            self.wake.clone()
        }
    }

    fn road(answers_after: u32, only_awake: bool) -> Fake {
        Fake {
            asks: AtomicU32::new(0),
            answers_after,
            only_awake,
            woken: AtomicU32::new(0),
            wake: Ok(Via::Bridge),
        }
    }

    const SHORT: (Duration, Duration, Duration) = (
        Duration::from_millis(20),
        Duration::from_millis(60),
        Duration::from_millis(2),
    );

    fn run(road: &Fake) -> Trip {
        let (_folder, games) = super::super::tests::games();
        let (mut trip, cancel) = games.begin_trip("par").unwrap();
        games.go(road, &mut trip, &cancel, SHORT);
        assert_eq!(games.trip(), Some(trip.clone()));
        games.dismiss_trip();
        assert_eq!(games.trip(), None);
        trip
    }

    #[test]
    fn a_computer_that_answers_is_never_woken() {
        let road = road(2, false);
        let trip = run(&road);
        assert_eq!((trip.phase, trip.via), (Phase::Ready, None));
        assert!(trip.answered_at_utc_ms.is_some());
        assert_eq!(road.woken.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn sending_the_wake_is_not_a_confirmation() {
        let silent = run(&road(u32::MAX, true));
        assert_eq!(
            (silent.phase, silent.via),
            (Phase::Silent, Some(Via::Bridge))
        );
        assert!(silent.woken_at_utc_ms.is_some() && silent.answered_at_utc_ms.is_none());

        let sleeping = road(0, true);
        let trip = run(&sleeping);
        assert_eq!((trip.phase, trip.via), (Phase::Ready, Some(Via::Bridge)));
        // Um pedido só, sem insistir.
        assert_eq!(sleeping.woken.load(Ordering::Relaxed), 1);

        let without = Fake {
            wake: Err("sem caminho".into()),
            ..road(u32::MAX, true)
        };
        let trip = run(&without);
        assert_eq!(trip.phase, Phase::Unwakeable);
        assert_eq!(trip.message.as_deref(), Some("sem caminho"));
    }

    #[test]
    fn one_trip_at_a_time_and_cancelling_stops_before_the_wake() {
        let (_folder, games) = super::super::tests::games();
        let (mut trip, cancel) = games.begin_trip("par").unwrap();
        assert_eq!(games.begin_trip("outro").err(), Some(Refusal::Busy));
        // Um percurso em andamento não some da tela.
        games.dismiss_trip();
        assert!(games.trip().is_some());
        games.cancel_trip();
        let road = road(u32::MAX, true);
        games.go(&road, &mut trip, &cancel, SHORT);
        assert_eq!(trip.phase, Phase::Cancelled);
        assert_eq!(road.woken.load(Ordering::Relaxed), 0);
        assert!(games.begin_trip("outro").is_ok());
    }
}
