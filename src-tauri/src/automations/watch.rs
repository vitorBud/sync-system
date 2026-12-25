//! Observa o relógio e os eventos do SYNC e avisa o motor quando o gatilho de uma regra acontece.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use tauri::{AppHandle, Manager};

use super::{
    clock,
    engine::Engine,
    rules::{FileRef, Rule, Trigger},
    store::File,
};
use crate::{
    core::{
        events::{Event, Events, Power, Received, Subscription, Topic, TransferResult},
        processes::ProcessWatch,
    },
    integrations::surroundings::{self, Place},
    memory::service::MemoryService,
};

/// O relógio da espera para durante a suspensão, então ela é curta. Só vale com regra de horário.
const SCHEDULE_CHECK: Duration = Duration::from_secs(20);
const RETRY: Duration = Duration::from_secs(15);

pub(super) fn start(app: AppHandle, engine: Arc<Engine>) {
    let events = app.state::<Events>().inner().clone();
    let subscription = events.subscribe(&[
        Topic::Games,
        Topic::Automations,
        Topic::Power,
        Topic::Presence,
        Topic::Network,
        Topic::Files,
        Topic::Transfers,
    ]);
    let processes = ProcessWatch::default();
    processes.start(events);
    let _ = std::thread::Builder::new()
        .name("sync-automations".into())
        .spawn(move || run(&app, &engine, &subscription, &processes));
}

fn active(file: &File) -> impl Iterator<Item = &Rule> {
    file.rules
        .iter()
        .filter(|rule| file.enabled && rule.enabled)
}

fn watched(file: &File) -> HashSet<String> {
    active(file)
        .filter_map(|rule| match &rule.trigger {
            Trigger::Program { process, .. } => Some(process.trim().to_lowercase()),
            _ => None,
        })
        .collect()
}

fn needs_network(file: &File) -> bool {
    active(file).any(|rule| matches!(rule.trigger, Trigger::Network { .. }))
}

/// Se um evento é o gatilho da regra. Rede e horário são conferidos à parte.
pub(super) fn matches(trigger: &Trigger, event: &Event) -> bool {
    match (trigger, event) {
        (
            Trigger::Program { process, opened },
            Event::Game {
                process: seen,
                running,
            },
        ) => opened == running && process.trim().to_lowercase() == *seen,
        (
            Trigger::Device { device, reachable },
            Event::Presence {
                fingerprint,
                reachable: now,
            },
        ) => device == fingerprint && reachable == now,
        (Trigger::FileAdded { folder }, Event::FileIndexed { source, .. }) => folder == source,
        (
            Trigger::TransferCompleted { incoming },
            Event::Transfer {
                incoming: seen,
                result,
            },
        ) => *result == TransferResult::Completed && incoming.is_none_or(|wanted| wanted == *seen),
        _ => false,
    }
}

/// Regras de rede disparadas pela mudança de um lugar para outro. Uma leitura incerta não conta
/// como saída.
pub(super) fn moved<'a>(file: &'a File, before: &Place, now: &Place) -> Vec<&'a Rule> {
    if *now == Place::Unknown || *before == Place::Unknown {
        return Vec::new();
    }
    let at = |place: &Place, network: &str| {
        let known = file.networks.iter().find(|item| item.id == network);
        known.is_some_and(|item| *place == Place::At(item.key.clone()))
    };
    active(file)
        .filter(|rule| match &rule.trigger {
            Trigger::Network { network, connected } => {
                let (was, is) = (at(before, network), at(now, network));
                was != is && is == *connected
            }
            _ => false,
        })
        .collect()
}

/// Regras de horário vencidas desde a última verificação.
pub(super) fn scheduled<'a>(
    file: &'a File,
    previous: Option<i64>,
    now: i64,
    fired: &mut HashMap<String, i64>,
) -> Vec<&'a Rule> {
    active(file)
        .filter(|rule| match &rule.trigger {
            Trigger::Schedule { hour, minute, days } => {
                let last = fired.get(&rule.id).copied();
                match clock::due(previous, now, (*hour, *minute), days, last) {
                    Some(minute) => {
                        fired.insert(rule.id.clone(), minute);
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        })
        .collect()
}

fn run(
    app: &AppHandle,
    engine: &Arc<Engine>,
    subscription: &Subscription,
    processes: &ProcessWatch,
) {
    // As regras de início rodam pouco depois de a janela abrir.
    std::thread::sleep(Duration::from_secs(2));
    let mut file = engine.store.read().ok();
    for rule in file
        .iter()
        .flat_map(active)
        .filter(|rule| matches!(rule.trigger, Trigger::Startup {}))
    {
        engine.trigger(rule.clone(), None);
    }

    let mut fired = HashMap::new();
    let mut previous = None;
    let mut place = None;
    loop {
        let mut wait = None;
        match &file {
            Some(file) => {
                processes.watch(watched(file), Duration::from_secs(file.poll_secs));
                if active(file).any(|rule| matches!(rule.trigger, Trigger::Schedule { .. })) {
                    wait = Some(SCHEDULE_CHECK);
                    if let Some(now) = clock::local_minute() {
                        for rule in scheduled(file, previous, now, &mut fired) {
                            engine.trigger(rule.clone(), None);
                        }
                        previous = Some(now);
                    }
                } else {
                    previous = None;
                }
                // A primeira leitura só estabelece onde o computador está.
                if !needs_network(file) {
                    place = None;
                } else if place.is_none() {
                    place = Some(surroundings::place());
                }
            }
            None => wait = Some(RETRY),
        }

        match subscription.next(wait) {
            Received::Event(Event::AutomationsChanged) | Received::Missed => {
                file = engine.store.read().ok();
                relocate(engine, file.as_ref(), &mut place);
            }
            Received::Event(Event::Network | Event::Power(Power::Resumed)) => {
                relocate(engine, file.as_ref(), &mut place);
            }
            Received::Event(event) => {
                let Some(file) = &file else { continue };
                let rules: Vec<_> = active(file)
                    .filter(|rule| matches(&rule.trigger, &event))
                    .collect();
                if rules.is_empty() {
                    continue;
                }
                let added = match &event {
                    Event::FileIndexed { path, .. } => {
                        match app.state::<MemoryService>().locate_file(path) {
                            Ok((folder, path)) => Some(FileRef { folder, path }),
                            // O arquivo já saiu de lá, ou a pasta perdeu a autorização.
                            Err(_) => continue,
                        }
                    }
                    _ => None,
                };
                for rule in rules {
                    engine.trigger(rule.clone(), added.clone());
                }
            }
            Received::TimedOut if file.is_none() => file = engine.store.read().ok(),
            Received::TimedOut => {}
            Received::Closed => return,
        }
    }
}

fn relocate(engine: &Arc<Engine>, file: Option<&File>, place: &mut Option<Place>) {
    let (Some(file), Some(before)) = (file, place.as_ref()) else {
        return;
    };
    let now = surroundings::place();
    for rule in moved(file, before, &now) {
        engine.trigger(rule.clone(), None);
    }
    // Uma leitura incerta não apaga o último lugar conhecido.
    if now != Place::Unknown {
        *place = Some(now);
    }
}
