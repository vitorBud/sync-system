//! O motor inteiro com um computador simulado, histórico e regras em pastas temporárias.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{
    engine::{Engine, Host},
    history::{History, RunEntry},
    rules::{tests::rule, Condition, Draft, FileRef, OnError, Rule, Step, Task, Trigger},
    store::Store,
    watch,
};
use crate::{
    core::{
        actions::{
            runner::{Reason, Stage},
            Action, Cancel, Failure, Outcome,
        },
        events::{Event, TransferResult},
    },
    integrations::surroundings::Place,
};

#[derive(Default)]
struct World {
    now: i64,
    minute: Option<i64>,
    devices: HashMap<String, bool>,
    plugged: Option<bool>,
    programs: Vec<String>,
    /// Ações feitas, com a autorização que receberam.
    done: Vec<(String, bool)>,
    /// Quantas vezes cada ação ainda falha.
    failures: HashMap<String, usize>,
    /// Ações que nunca respondem.
    stuck: Vec<String>,
    ended: Vec<bool>,
    revision: Option<i64>,
}

#[derive(Default)]
struct Fake(Mutex<World>);

impl Host for Fake {
    fn now_ms(&self) -> i64 {
        self.0.lock().unwrap().now
    }
    fn local_minute(&self) -> Option<i64> {
        self.0.lock().unwrap().minute
    }
    fn device(&self, id: &str) -> Option<bool> {
        self.0.lock().unwrap().devices.get(id).copied()
    }
    fn network(&self, _: &str) -> Option<bool> {
        None
    }
    fn plugged(&self) -> Option<bool> {
        self.0.lock().unwrap().plugged
    }
    fn program(&self, process: &str) -> Option<bool> {
        Some(
            self.0
                .lock()
                .unwrap()
                .programs
                .iter()
                .any(|name| name == process),
        )
    }
    fn revision(&self, _: &str, _: &str) -> Option<i64> {
        self.0.lock().unwrap().revision
    }
    fn check(&self, task: &Task, _: Option<&FileRef>) -> Result<(), String> {
        match task {
            Task::LaunchGame { game } if game == "sumiu" => Err("não existe".into()),
            _ => Ok(()),
        }
    }
    fn act(&self, action: &Action, allowed: bool, cancel: &Cancel) -> Result<Outcome, Failure> {
        let id = action.id().to_owned();
        if self.0.lock().unwrap().stuck.contains(&id) {
            cancel.wait(Duration::from_secs(20));
            return Err("tarde demais".into());
        }
        let mut world = self.0.lock().unwrap();
        world.done.push((id.clone(), allowed));
        if let Some(left) = world.failures.get_mut(&id).filter(|left| **left > 0) {
            *left -= 1;
            return Err("falhou".into());
        }
        let data = if id == "request_file" {
            Value::Bool(true)
        } else {
            Value::Null
        };
        Ok(Outcome {
            stage: Stage::Requested,
            message: "feito".into(),
            data,
        })
    }
    fn asked(&self) {}
    fn changed(&self) {}
    fn finished(&self, success: bool) {
        self.0.lock().unwrap().ended.push(success);
    }
}

struct Bench {
    _directory: tempfile::TempDir,
    host: Arc<Fake>,
    engine: Arc<Engine>,
}

impl Bench {
    /// Um "segundo" do motor dura 20 ms aqui.
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let host = Arc::new(Fake::default());
        host.0.lock().unwrap().now = 1_000_000_000;
        let engine = Arc::new(Engine::new(
            Store::new(directory.path()),
            History::open(Some(directory.path())),
            host.clone(),
            Duration::from_millis(20),
        ));
        Self {
            _directory: directory,
            host,
            engine,
        }
    }

    fn world<T>(&self, change: impl FnOnce(&mut World) -> T) -> T {
        change(&mut self.host.0.lock().unwrap())
    }

    fn done(&self) -> Vec<String> {
        self.world(|world| world.done.iter().map(|(id, _)| id.clone()).collect())
    }

    fn save(&self, rule: &Rule) -> Rule {
        let saved = self
            .engine
            .store
            .save(Draft {
                id: None,
                name: rule.name.clone(),
                trigger: rule.trigger.clone(),
                conditions: rule.conditions.clone(),
                steps: rule.steps.clone(),
                per_hour: rule.per_hour,
            })
            .unwrap();
        if saved.missing().is_empty() {
            self.engine.store.enable(&saved.id, true).unwrap();
        } else {
            self.engine
                .store
                .authorize(&saved.id, &saved.digest())
                .unwrap();
        }
        self.engine
            .store
            .read()
            .unwrap()
            .rule(&saved.id)
            .unwrap()
            .clone()
    }

    fn fire(&self, rule: &Rule) {
        self.engine.trigger(rule.clone(), None);
        self.idle();
    }

    fn idle(&self) {
        self.until(|| self.engine.running().is_empty());
    }

    fn until(&self, ready: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !ready() {
            assert!(
                Instant::now() < end,
                "a automação não chegou ao estado esperado"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn history(&self) -> Vec<RunEntry> {
        self.engine.history.recent(100).unwrap()
    }

    fn last(&self) -> (String, Vec<String>) {
        let entry = self.history().remove(0);
        (
            entry.state,
            entry.steps.into_iter().map(|step| step.state).collect(),
        )
    }
}

fn program(name: &str) -> Trigger {
    Trigger::Program {
        process: name.into(),
        opened: true,
    }
}

fn open(name: &str) -> Task {
    Task::OpenApplication {
        application: name.into(),
    }
}

#[test]
fn a_sensitive_step_never_runs_without_authorization_not_even_the_ones_before_it() {
    let bench = Bench::new();
    let loose = rule(program("a"), vec![open("x"), Task::Shutdown {}]);
    bench.fire(&loose);
    assert!(bench.done().is_empty());
    assert_eq!(bench.last().0, "unauthorized");
    // O mesmo gatilho repetido não enche o histórico.
    bench.fire(&loose);
    assert_eq!(bench.history().len(), 1);

    let saved = bench.save(&loose);
    assert!(bench.engine.run_now(&saved.id, false).is_err());
    assert!(bench.done().is_empty());
    bench.fire(&saved);
    let done = bench.world(|world| std::mem::take(&mut world.done));
    assert_eq!(
        done,
        [
            ("open_application".into(), false),
            ("shutdown_this_computer".into(), true)
        ]
    );

    // A regra editada perde a autorização, mesmo que ainda chegue um gatilho dela.
    let mut edited = saved;
    edited.steps.push(Step::new(Task::Suspend {}));
    bench.fire(&edited);
    assert!(bench.done().is_empty());
}

#[test]
fn a_rule_that_triggers_itself_is_interrupted() {
    let bench = Bench::new();
    let first = rule(program("a"), vec![open("b")]);
    let mut second = rule(program("b"), vec![open("a")]);
    second.id = "outra".into();
    // Cada aplicativo aberto dispara a outra regra, como aconteceria de verdade.
    for _ in 0..10 {
        bench.fire(&first);
        bench.fire(&second);
        bench.world(|world| world.now += 1_000);
    }
    assert_eq!(bench.done().len(), 4);
    let loops = bench
        .history()
        .iter()
        .filter(|entry| entry.state == "loop")
        .count();
    assert_eq!(loops, 2);
    assert!(bench.world(|world| world.ended.contains(&false)));

    // Passado um tempo sem efeito da própria regra, um gesto novo da pessoa volta a valer.
    bench.world(|world| world.now += 5 * 60_000);
    bench.fire(&first);
    assert_eq!(bench.done().len(), 5);
}

#[test]
fn a_repeated_event_the_rule_did_not_cause_is_not_a_loop() {
    let bench = Bench::new();
    let notice = rule(program("a"), vec![Task::Notify { text: "oi".into() }]);
    for _ in 0..6 {
        bench.fire(&notice);
    }
    assert_eq!(bench.done().len(), 6);
}

#[test]
fn the_hourly_limit_holds_and_then_frees() {
    let bench = Bench::new();
    let mut limited = rule(program("a"), vec![Task::Notify { text: "oi".into() }]);
    limited.per_hour = 2;
    for _ in 0..5 {
        bench.fire(&limited);
    }
    assert_eq!(bench.done().len(), 2);
    assert_eq!(bench.last().0, "limited");
    bench.world(|world| world.now += 61 * 60_000);
    bench.fire(&limited);
    assert_eq!(bench.done().len(), 3);

    // O relógio estava um ano adiantado e foi corrigido: a regra não espera um ano.
    bench.fire(&limited);
    bench.world(|world| world.now -= 365 * 24 * 60 * 60_000);
    bench.fire(&limited);
    assert_eq!(bench.done().len(), 5);
}

#[test]
fn each_step_follows_its_own_retry_and_error_choice() {
    let bench = Bench::new();
    let mut flow = rule(
        program("a"),
        vec![open("x"), Task::Notify { text: "oi".into() }, Task::Wake {}],
    );
    flow.steps[0].retries = 2;
    flow.steps[1].on_error = OnError::Continue;
    bench.world(|world| {
        world.failures.insert("open_application".into(), 2);
        world.failures.insert("notify".into(), 1);
    });
    bench.fire(&flow);
    assert_eq!(
        bench.last(),
        (
            "partial".into(),
            vec!["requested".into(), "failed".into(), "requested".into()]
        )
    );
    assert_eq!(bench.history()[0].steps[0].attempts, 3);

    bench.world(|world| world.failures.insert("open_application".into(), 9));
    bench.world(|world| world.now += 5 * 60_000);
    bench.fire(&flow);
    assert_eq!(
        bench.last(),
        (
            "failed".into(),
            vec!["failed".into(), "skipped".into(), "skipped".into()]
        )
    );
}

#[test]
fn a_step_past_its_time_is_not_repeated_and_never_counts_as_done() {
    let bench = Bench::new();
    let mut slow = rule(program("a"), vec![open("x"), Task::Wake {}]);
    slow.steps[0].timeout = 5;
    slow.steps[0].retries = 3;
    bench.world(|world| world.stuck.push("open_application".into()));
    bench.fire(&slow);
    assert_eq!(
        bench.last(),
        ("failed".into(), vec!["timedOut".into(), "skipped".into()])
    );
    assert_eq!(bench.history()[0].steps[0].attempts, 1);
}

#[test]
fn cancelling_stops_a_wait_and_what_comes_after() {
    let bench = Bench::new();
    let waiting = bench.save(&rule(
        program("a"),
        vec![Task::Wait { seconds: 3600 }, Task::Wake {}],
    ));
    bench.engine.trigger(waiting.clone(), None);
    let running = bench.engine.running();
    assert_eq!(running.len(), 1);
    // Uma execução por regra, também a pedido.
    assert!(bench.engine.run_now(&waiting.id, false).is_err());
    bench.engine.trigger(waiting.clone(), None);
    assert_eq!(bench.engine.running().len(), 1);
    bench.engine.cancel(&running[0].run).unwrap();
    bench.idle();
    assert_eq!(
        bench.last(),
        (
            "cancelled".into(),
            vec!["cancelled".into(), "skipped".into()]
        )
    );
    assert!(bench.engine.cancel(&running[0].run).is_err());

    // Desligar ou excluir a regra também interrompe.
    bench.engine.trigger(waiting.clone(), None);
    bench.engine.stop(Some(&waiting.id));
    bench.idle();
    assert!(bench.done().is_empty());
}

#[test]
fn a_question_waits_for_a_person_and_silence_means_no() {
    let bench = Bench::new();
    let asking = rule(
        program("a"),
        vec![
            Task::Confirm {
                text: "Pode?".into(),
                seconds: 15,
            },
            Task::Wake {},
        ],
    );
    let answer = |accept| {
        bench.engine.trigger(asking.clone(), None);
        bench.until(|| !bench.engine.questions().is_empty());
        let question = bench.engine.questions().remove(0);
        bench.engine.answer(&question.id, accept).unwrap();
        assert!(bench.engine.answer(&question.id, true).is_err());
        bench.idle();
        bench.last().0
    };
    assert_eq!(answer(false), "declined");
    assert!(bench.done().is_empty());
    assert_eq!(answer(true), "completed");
    assert_eq!(bench.done(), ["wake_device"]);
    bench.fire(&asking);
    assert_eq!(bench.last().0, "unanswered");
    assert_eq!(bench.done().len(), 1);
    assert!(bench.engine.questions().is_empty());
}

#[test]
fn groups_combine_with_and_or_and_the_unknown_never_passes() {
    let bench = Bench::new();
    let device = |id: &str| Condition::Device {
        device: id.into(),
        reachable: true,
    };
    let running = |name: &str| Condition::Program {
        process: name.into(),
        running: true,
    };
    let mut guarded = rule(program("a"), vec![Task::Wake {}]);
    guarded.conditions = vec![
        vec![device("pc"), Condition::Power { plugged: true }],
        vec![running("jogo")],
    ];

    // Sem pareamento e sem leitura da tomada, não há como saber.
    bench.fire(&guarded);
    assert!(bench.done().is_empty());
    assert_eq!(
        bench.engine.preview(&guarded),
        preview(vec![vec![None, None], vec![Some(false)]], None)
    );
    assert!(bench.history().is_empty());
    assert_eq!(bench.engine.skipped().len(), 1);

    bench.world(|world| {
        world.devices.insert("pc".into(), true);
        world.plugged = Some(false);
    });
    bench.fire(&guarded);
    assert!(bench.done().is_empty());

    bench.world(|world| world.programs.push("jogo".into()));
    bench.fire(&guarded);
    assert_eq!(bench.done().len(), 1);
    bench.world(|world| {
        world.programs.clear();
        world.plugged = Some(true);
    });
    bench.fire(&guarded);
    assert_eq!(bench.done().len(), 2);
    assert!(bench.engine.skipped().is_empty());
}

fn preview(conditions: Vec<Vec<Option<bool>>>, would_run: Option<bool>) -> super::engine::Preview {
    super::engine::Preview {
        conditions,
        would_run,
        steps: vec![super::engine::StepPreview {
            sensitive: false,
            problem: None,
        }],
    }
}

#[test]
fn the_test_mode_shows_problems_and_does_nothing() {
    let bench = Bench::new();
    let flow = rule(
        Trigger::Manual {},
        vec![
            Task::LaunchGame {
                game: "sumiu".into(),
            },
            Task::Shutdown {},
        ],
    );
    let shown = serde_json::to_value(bench.engine.preview(&flow)).unwrap();
    assert_eq!(shown["wouldRun"], true);
    assert_eq!(shown["steps"][0]["problem"], "não existe");
    assert_eq!(shown["steps"][1]["sensitive"], true);
    assert!(
        bench.done().is_empty() && bench.history().is_empty() && bench.engine.running().is_empty()
    );
}

#[test]
fn several_new_files_wait_their_turn_and_stop_with_the_rule() {
    let bench = Bench::new();
    let send = |file| Task::SendFile {
        device: "pc".into(),
        file,
    };
    let sending = bench.save(&rule(
        Trigger::FileAdded { folder: "f".into() },
        vec![Task::Wait { seconds: 1 }, send(None)],
    ));
    let file = |name: &str| {
        Some(FileRef {
            folder: "f".into(),
            path: name.into(),
        })
    };
    for name in ["a", "b", "c"] {
        bench.engine.trigger(sending.clone(), file(name));
    }
    bench.until(|| bench.done().len() == 3);
    bench.idle();
    assert!(bench.world(|world| world
        .done
        .iter()
        .all(|(id, allowed)| id == "send_file" && *allowed)));

    // A pergunta diz de qual arquivo se trata, só pelo nome.
    let asking = rule(
        Trigger::FileAdded { folder: "f".into() },
        vec![Task::Confirm {
            text: "Enviar?".into(),
            seconds: 600,
        }],
    );
    bench.engine.trigger(asking, file("sub/novo.zip"));
    bench.until(|| !bench.engine.questions().is_empty());
    let question = bench.engine.questions().remove(0);
    assert_eq!(question.file.as_deref(), Some("novo.zip"));
    bench.engine.answer(&question.id, false).unwrap();
    bench.idle();

    // A pedido não há arquivo, e isso é dito em vez de adivinhado.
    bench.engine.run_now(&sending.id, true).unwrap();
    bench.idle();
    assert_eq!(bench.last().0, "failed");
    assert_eq!(bench.done().len(), 3);

    // A espera é longa para a regra ainda estar em andamento quando for desligada, por mais que
    // o disco demore para gravar.
    let slow = bench.save(&rule(
        Trigger::FileAdded { folder: "f".into() },
        vec![Task::Wait { seconds: 3600 }, send(None)],
    ));
    for name in ["d", "e"] {
        bench.engine.trigger(slow.clone(), file(name));
    }
    bench.until(|| bench.engine.running().len() == 1);
    bench.engine.store.enable(&slow.id, false).unwrap();
    bench.engine.stop(Some(&slow.id));
    bench.idle();
    assert_eq!(bench.done().len(), 3);
}

#[test]
fn a_requested_file_uses_the_current_version_or_says_it_is_gone() {
    let bench = Bench::new();
    let asking = rule(
        program("a"),
        vec![Task::RequestFile {
            device: "pc".into(),
            entity: "e".into(),
            title: "x".into(),
        }],
    );
    bench.fire(&asking);
    assert_eq!(bench.last().0, "failed");
    bench.world(|world| world.revision = Some(7));
    bench.fire(&asking);
    assert_eq!(bench.last().0, "completed");
    assert_eq!(bench.done(), ["request_file"]);
}

#[test]
fn a_refusal_from_the_action_core_is_not_retried() {
    struct Refusing(Fake);
    impl Host for Refusing {
        fn now_ms(&self) -> i64 {
            1
        }
        fn local_minute(&self) -> Option<i64> {
            None
        }
        fn device(&self, _: &str) -> Option<bool> {
            None
        }
        fn network(&self, _: &str) -> Option<bool> {
            None
        }
        fn plugged(&self) -> Option<bool> {
            None
        }
        fn program(&self, _: &str) -> Option<bool> {
            None
        }
        fn revision(&self, _: &str, _: &str) -> Option<i64> {
            None
        }
        fn check(&self, _: &Task, _: Option<&FileRef>) -> Result<(), String> {
            Ok(())
        }
        fn act(&self, _: &Action, _: bool, _: &Cancel) -> Result<Outcome, Failure> {
            Err(Failure::new(Reason::Unauthorized, "sem autorização"))
        }
        fn asked(&self) {}
        fn changed(&self) {}
        fn finished(&self, success: bool) {
            self.0.finished(success)
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let engine = Arc::new(Engine::new(
        Store::new(directory.path()),
        History::open(Some(directory.path())),
        Arc::new(Refusing(Fake::default())),
        Duration::from_millis(1),
    ));
    let mut flow = rule(program("a"), vec![open("x")]);
    flow.steps[0].retries = 3;
    engine.trigger(flow, None);
    let end = Instant::now() + Duration::from_secs(10);
    while !engine.running().is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(engine.history.recent(1).unwrap()[0].steps[0].attempts, 1);
}

#[test]
fn events_match_only_the_rules_that_name_them() {
    let game = |running| Event::Game {
        process: "elden.exe".into(),
        running,
    };
    let device = |reachable| Event::Presence {
        fingerprint: "pc".into(),
        reachable,
    };
    let transfer = |incoming, result| Event::Transfer { incoming, result };
    let opened = program(" Elden.exe ");
    assert!(watch::matches(&opened, &game(true)));
    assert!(!watch::matches(&opened, &game(false)));
    assert!(!watch::matches(&program("outro.exe"), &game(true)));
    let left = Trigger::Device {
        device: "pc".into(),
        reachable: false,
    };
    assert!(watch::matches(&left, &device(false)) && !watch::matches(&left, &device(true)));
    let received = Trigger::TransferCompleted {
        incoming: Some(true),
    };
    assert!(watch::matches(
        &received,
        &transfer(true, TransferResult::Completed)
    ));
    assert!(!watch::matches(
        &received,
        &transfer(false, TransferResult::Completed)
    ));
    assert!(!watch::matches(
        &received,
        &transfer(true, TransferResult::Failed)
    ));
    let any = Trigger::TransferCompleted { incoming: None };
    assert!(watch::matches(
        &any,
        &transfer(false, TransferResult::Completed)
    ));
    let added = Trigger::FileAdded { folder: "f".into() };
    let file = |source: &str| Event::FileIndexed {
        source: source.into(),
        path: "/x/y".into(),
    };
    assert!(watch::matches(&added, &file("f")) && !watch::matches(&added, &file("g")));
    assert!(!watch::matches(&Trigger::Manual {}, &game(true)));
}

#[test]
fn arriving_and_leaving_need_a_certain_reading_and_an_active_rule() {
    let bench = Bench::new();
    let store = &bench.engine.store;
    store.add_network("Casa", "k1".into()).unwrap();
    let home = store.read().unwrap().networks[0].id.clone();
    let network = |connected| {
        rule(
            Trigger::Network {
                network: home.clone(),
                connected,
            },
            vec![Task::Wake {}],
        )
    };
    let arriving = bench.save(&network(true));
    let leaving = bench.save(&network(false));
    let at = |key: &str| Place::At(key.into());
    let moved = |before: Place, now: Place| -> Vec<String> {
        let file = store.read().unwrap();
        watch::moved(&file, &before, &now)
            .into_iter()
            .map(|rule| rule.id.clone())
            .collect()
    };
    assert_eq!(moved(Place::Nowhere, at("k1")), [arriving.id.clone()]);
    assert_eq!(moved(at("k2"), at("k1")), [arriving.id.clone()]);
    assert_eq!(moved(at("k1"), Place::Nowhere), [leaving.id]);
    assert!(moved(at("k1"), at("k1")).is_empty());
    assert!(moved(at("k1"), Place::Unknown).is_empty());
    assert!(moved(Place::Unknown, at("k1")).is_empty());
    store.enable(&arriving.id, false).unwrap();
    assert!(moved(Place::Nowhere, at("k1")).is_empty());
}

#[test]
fn a_schedule_fires_once_and_respects_the_pause() {
    let bench = Bench::new();
    let daily = Trigger::Schedule {
        hour: 8,
        minute: 0,
        days: (0..7).collect(),
    };
    bench.save(&rule(daily, vec![Task::Wake {}]));
    let store = &bench.engine.store;
    let now = 20_812 * 1440 + 480;
    let mut fired = HashMap::new();
    let file = store.read().unwrap();
    assert_eq!(watch::scheduled(&file, None, now, &mut fired).len(), 1);
    assert!(watch::scheduled(&file, None, now, &mut fired).is_empty());
    store.preferences(false, 15, 30).unwrap();
    assert!(watch::scheduled(&store.read().unwrap(), None, now + 1440, &mut fired).is_empty());
}
