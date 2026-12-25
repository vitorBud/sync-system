//! Barramento de eventos internos. Um módulo avisa o que aconteceu, e quem se interessa recebe
//! numa fila limitada. Os eventos ficam na memória deste processo e nunca vão para o log.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
        Arc, Mutex,
    },
    time::Duration,
};

/// Eventos por assinante antes de descartar. Quem fica para trás recebe `Received::Missed`.
const CAPACITY: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestKind {
    Pairing,
    SharedFile,
    IncomingFile,
    Route,
    /// Um par quer ver a tela daqui.
    RemoteAccess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransferResult {
    Completed,
    Declined,
    Cancelled,
    Failed,
}

/// Resultado de um pedido feito fora da janela do SYNC, ou um item que alguém enviou para cá.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipboardNotice {
    Arrived,
    Sent,
    PartlySent,
    Unsent,
    /// O conteúdo não pôde sair deste computador.
    Stopped,
}

/// Suspensão e bloqueio deste computador, segundo o sistema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Power {
    Suspending,
    Resumed,
    Locked,
    Unlocked,
}

/// Sem `Debug` de propósito: alguns eventos levam caminhos e identificadores.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // As etapas 4 e 10 consomem os campos restantes.
pub(crate) enum Event {
    /// O SYNC de um computador pareado passou a responder, ou parou de responder. A falta de
    /// resposta não quer dizer que ele está desligado.
    Presence {
        fingerprint: String,
        reachable: bool,
    },
    /// Os endereços de rede deste computador mudaram.
    Network,
    Power(Power),
    /// Um arquivo apareceu no Índice pessoal, dentro de uma pasta autorizada.
    FileIndexed {
        source: String,
        path: PathBuf,
    },
    Transfer {
        incoming: bool,
        result: TransferResult,
    },
    /// Algo espera uma decisão na tela.
    Request(RequestKind),
    /// Um programa acompanhado abriu ou fechou. O nome vem em minúsculas.
    Game {
        process: String,
        running: bool,
    },
    /// Um aplicativo ganhou ou perdeu o primeiro plano, segundo o coletor autorizado do Memory.
    Application {
        key: String,
        active: bool,
    },
    AutomationFinished {
        success: bool,
    },
    AutomationsChanged,
    Clipboard(ClipboardNotice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Topic {
    Presence,
    Network,
    Power,
    Files,
    Transfers,
    Requests,
    Games,
    Applications,
    Automations,
    Clipboard,
}

impl Event {
    fn topic(&self) -> Topic {
        match self {
            Self::Presence { .. } => Topic::Presence,
            Self::Network => Topic::Network,
            Self::Power(_) => Topic::Power,
            Self::FileIndexed { .. } => Topic::Files,
            Self::Transfer { .. } => Topic::Transfers,
            Self::Request(_) => Topic::Requests,
            Self::Game { .. } => Topic::Games,
            Self::Application { .. } => Topic::Applications,
            Self::AutomationFinished { .. } | Self::AutomationsChanged => Topic::Automations,
            Self::Clipboard(_) => Topic::Clipboard,
        }
    }
}

struct Subscriber {
    topics: &'static [Topic],
    queue: SyncSender<Event>,
    missed: Arc<AtomicBool>,
}

#[derive(Clone, Default)]
pub(crate) struct Events(Arc<Mutex<Vec<Subscriber>>>);

pub(crate) struct Subscription {
    queue: Receiver<Event>,
    missed: Arc<AtomicBool>,
}

pub(crate) enum Received {
    Event(Event),
    /// A fila encheu e algum evento se perdeu: releia o estado atual.
    Missed,
    TimedOut,
    Closed,
}

impl Events {
    pub(crate) fn subscribe(&self, topics: &'static [Topic]) -> Subscription {
        let (sender, queue) = mpsc::sync_channel(CAPACITY);
        let missed = Arc::new(AtomicBool::new(false));
        if let Ok(mut subscribers) = self.0.lock() {
            subscribers.push(Subscriber {
                topics,
                queue: sender,
                missed: missed.clone(),
            });
        }
        Subscription { queue, missed }
    }

    /// Entrega sem esperar. Um assinante lento ou encerrado nunca atrasa quem publica.
    pub(crate) fn publish(&self, event: Event) {
        let topic = event.topic();
        if let Ok(mut subscribers) = self.0.lock() {
            subscribers.retain(|subscriber| {
                if !subscriber.topics.contains(&topic) {
                    return true;
                }
                match subscriber.queue.try_send(event.clone()) {
                    Ok(()) => true,
                    Err(TrySendError::Full(_)) => {
                        subscriber.missed.store(true, Ordering::Release);
                        true
                    }
                    Err(TrySendError::Disconnected(_)) => false,
                }
            });
        }
    }

    #[cfg(test)]
    fn wanted(&self, topic: Topic) -> bool {
        self.0.lock().is_ok_and(|subscribers| {
            subscribers
                .iter()
                .any(|subscriber| subscriber.topics.contains(&topic))
        })
    }
}

impl Subscription {
    /// Espera o próximo evento. Sem prazo, a linha dorme até algo acontecer.
    pub(crate) fn next(&self, timeout: Option<Duration>) -> Received {
        if self.missed.swap(false, Ordering::AcqRel) {
            return Received::Missed;
        }
        match timeout {
            Some(timeout) => match self.queue.recv_timeout(timeout) {
                Ok(event) => Received::Event(event),
                Err(RecvTimeoutError::Timeout) => Received::TimedOut,
                Err(RecvTimeoutError::Disconnected) => Received::Closed,
            },
            None => self.queue.recv().map_or(Received::Closed, Received::Event),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Option<Duration> = Some(Duration::ZERO);

    #[test]
    fn delivers_only_the_chosen_topics_and_forgets_closed_subscribers() {
        let events = Events::default();
        assert!(!events.wanted(Topic::Network));
        let games = events.subscribe(&[Topic::Games]);
        let network = events.subscribe(&[Topic::Network, Topic::Presence]);
        events.publish(Event::Network);
        assert!(matches!(games.next(NOW), Received::TimedOut));
        assert!(matches!(network.next(NOW), Received::Event(Event::Network)));
        drop(network);
        events.publish(Event::Network);
        assert!(!events.wanted(Topic::Network));
        assert!(events.wanted(Topic::Games));
        drop(events);
        assert!(matches!(games.next(None), Received::Closed));
    }

    #[test]
    fn a_slow_subscriber_is_told_that_it_missed_something() {
        let events = Events::default();
        let slow = events.subscribe(&[Topic::Network]);
        for _ in 0..CAPACITY + 10 {
            events.publish(Event::Network);
        }
        assert!(matches!(slow.next(NOW), Received::Missed));
        let mut received = 0;
        while matches!(slow.next(NOW), Received::Event(_)) {
            received += 1;
        }
        assert_eq!(received, CAPACITY);
    }
}
