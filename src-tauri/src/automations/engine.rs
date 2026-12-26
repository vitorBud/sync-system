//! Decide se uma regra roda e executa os passos dela. Cada regra roda uma vez por vez, com limite
//! por hora, prazo por passo e cancelamento. Uma regra que dispara a si mesma é interrompida.

use std::{
    collections::{HashMap, VecDeque},
    sync::{mpsc, Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use uuid::Uuid;

use super::{
    clock,
    history::{History, NewRun, NewStep, RunState, StepState},
    rules::{Condition, FileRef, OnError, Rule, Step, Task, Trigger},
    store::Store,
};
use crate::core::actions::{
    runner::{Reason, Stage},
    Action, Cancel, Failure, Outcome,
};

const HOUR_MS: i64 = 3_600_000;
/// Por quanto tempo um evento ainda pode ser efeito de uma execução que terminou.
const TRACE_MS: i64 = 2 * 60_000;

/// Um horário no futuro ficou de um relógio que estava adiantado e não conta: senão a regra ficaria
/// bloqueada até aquela data chegar.
fn recent(at: i64, now: i64, window: i64) -> bool {
    at > now - window && at <= now
}
/// Uma regra pode reaparecer na própria cadeia uma vez, já que a pessoa pode ter repetido o gesto.
const MAX_REPEATS: usize = 2;
const MAX_CHAIN: usize = 8;
/// Arquivos que esperam a vez da mesma regra.
const MAX_WAITING: usize = 20;
/// Intervalo entre registros iguais de uma regra recusada.
const QUIET_MS: i64 = 10 * 60_000;
const TICK: Duration = Duration::from_millis(50);

/// O computador, visto pelas automações. Os testes usam um substituto, sem tocar em nada.
pub(super) trait Host: Send + Sync + 'static {
    fn now_ms(&self) -> i64;
    fn local_minute(&self) -> Option<i64>;
    /// As leituras devolvem `None` quando não há como saber.
    fn device(&self, id: &str) -> Option<bool>;
    fn network(&self, id: &str) -> Option<bool>;
    fn plugged(&self) -> Option<bool>;
    fn program(&self, process: &str) -> Option<bool>;
    /// Versão atual de um arquivo compartilhado por outro computador.
    fn revision(&self, device: &str, entity: &str) -> Option<i64>;
    /// Por que um passo não funcionaria agora. Só consulta.
    fn check(&self, task: &Task, added: Option<&FileRef>) -> Result<(), String>;
    fn act(&self, action: &Action, allowed: bool, cancel: &Cancel) -> Result<Outcome, Failure>;
    /// Uma automação espera uma resposta na tela.
    fn asked(&self);
    fn changed(&self);
    fn finished(&self, success: bool);
}

/// Tipo de acontecimento, usado para ligar um gatilho ao que outra regra provocou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Manual,
    Startup,
    Schedule,
    Program,
    Device,
    Network,
    File,
    Transfer,
}

impl Kind {
    pub(super) fn of(trigger: &Trigger) -> Self {
        match trigger {
            Trigger::Manual {} => Self::Manual,
            Trigger::Startup {} => Self::Startup,
            Trigger::Schedule { .. } => Self::Schedule,
            Trigger::Program { .. } => Self::Program,
            Trigger::Device { .. } => Self::Device,
            Trigger::Network { .. } => Self::Network,
            Trigger::FileAdded { .. } => Self::File,
            Trigger::TransferCompleted { .. } => Self::Transfer,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Startup => "startup",
            Self::Schedule => "schedule",
            Self::Program => "program",
            Self::Device => "device",
            Self::Network => "network",
            Self::File => "fileAdded",
            Self::Transfer => "transferCompleted",
        }
    }
}

/// O que um passo pode provocar.
fn effects(task: &Task) -> &'static [Kind] {
    match task {
        Task::Wake {} | Task::WakeThrough { .. } => &[Kind::Device],
        Task::OpenApplication { .. } | Task::LaunchGame { .. } | Task::OpenProject { .. } => {
            &[Kind::Program]
        }
        Task::SendFile { .. } => &[Kind::Transfer],
        Task::RequestFile { .. } => &[Kind::Transfer, Kind::File],
        Task::Suspend {} => &[Kind::Device, Kind::Network],
        Task::Notify { .. }
        | Task::DailySummary {}
        | Task::Shutdown {}
        | Task::Wait { .. }
        | Task::Confirm { .. } => &[],
    }
}

fn task_key(task: &Task) -> &'static str {
    match task {
        Task::Wake {} => "wake",
        Task::WakeThrough { .. } => "wakeThrough",
        Task::OpenApplication { .. } => "openApplication",
        Task::LaunchGame { .. } => "launchGame",
        Task::OpenProject { .. } => "openProject",
        Task::Notify { .. } => "notify",
        Task::SendFile { .. } => "sendFile",
        Task::RequestFile { .. } => "requestFile",
        Task::DailySummary {} => "dailySummary",
        Task::Suspend {} => "suspend",
        Task::Shutdown {} => "shutdown",
        Task::Wait { .. } => "wait",
        Task::Confirm { .. } => "confirm",
    }
}

struct Active {
    run: String,
    cancel: Cancel,
    step: usize,
    total: usize,
}

/// Uma execução e tudo o que levou até ela.
struct Trace {
    run: String,
    chain: Vec<String>,
    effects: Vec<Kind>,
    until: Option<i64>,
}

struct Prompt {
    run: String,
    name: String,
    text: String,
    /// Nome do arquivo que disparou a regra, para a pessoa saber do que se trata.
    file: Option<String>,
    seconds: u16,
    expires: i64,
    answer: Option<bool>,
}

struct Waiting {
    file: Option<FileRef>,
    chain: Vec<String>,
}

#[derive(Default)]
struct State {
    active: HashMap<String, Active>,
    traces: Vec<Trace>,
    prompts: HashMap<String, Prompt>,
    waiting: HashMap<String, VecDeque<Waiting>>,
    starts: HashMap<String, VecDeque<i64>>,
    /// Última vez que o gatilho veio e as condições não deixaram a regra rodar.
    skipped: HashMap<String, Skipped>,
    refusals: HashMap<String, (&'static str, i64)>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Skipped {
    at_utc_ms: i64,
    /// Alguma condição não pôde ser conferida.
    unknown: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Running {
    pub(super) run: String,
    rule: String,
    step: usize,
    total: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Question {
    pub(super) id: String,
    name: String,
    text: String,
    pub(super) file: Option<String>,
    /// Prazo inteiro, para a barra de tempo.
    seconds: u16,
    expires_at_utc_ms: i64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StepPreview {
    /// O passo pede autorização própria.
    pub(super) sensitive: bool,
    /// O que impediria o passo agora.
    pub(super) problem: Option<String>,
}

/// O que aconteceria agora. Nada é executado.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    /// Cada condição, ou vazio quando não há como saber.
    pub(super) conditions: Vec<Vec<Option<bool>>>,
    /// Vazio quando depende de algo que não pôde ser conferido.
    pub(super) would_run: Option<bool>,
    pub(super) steps: Vec<StepPreview>,
}

pub(super) struct Engine {
    pub(super) store: Store,
    pub(super) history: History,
    host: Arc<dyn Host>,
    state: Mutex<State>,
    /// Um segundo. Os testes encurtam.
    second: Duration,
}

/// Um grupo vale com todas as condições; a regra vale com qualquer grupo. O que não pôde ser
/// conferido nunca conta como verdadeiro.
fn combine(groups: &[Vec<Option<bool>>]) -> Option<bool> {
    if groups.is_empty() {
        return Some(true);
    }
    let group = |items: &Vec<Option<bool>>| {
        if items.contains(&Some(false)) {
            Some(false)
        } else if items.contains(&None) {
            None
        } else {
            Some(true)
        }
    };
    let results: Vec<_> = groups.iter().map(group).collect();
    if results.contains(&Some(true)) {
        Some(true)
    } else if results.contains(&None) {
        None
    } else {
        Some(false)
    }
}

impl Engine {
    pub(super) fn new(
        store: Store,
        history: History,
        host: Arc<dyn Host>,
        second: Duration,
    ) -> Self {
        Self {
            store,
            history,
            host,
            state: Mutex::default(),
            second,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn holds(&self, condition: &Condition) -> Option<bool> {
        match condition {
            Condition::Time { from, to, days } => {
                Some(clock::within(self.host.local_minute()?, *from, *to, days))
            }
            Condition::Device { device, reachable } => {
                self.host.device(device).map(|now| now == *reachable)
            }
            Condition::Network { network, connected } => {
                self.host.network(network).map(|now| now == *connected)
            }
            Condition::Power { plugged } => self.host.plugged().map(|now| now == *plugged),
            Condition::Program { process, running } => {
                self.host.program(process).map(|now| now == *running)
            }
        }
    }

    fn conditions(&self, rule: &Rule) -> Vec<Vec<Option<bool>>> {
        rule.conditions
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|condition| self.holds(condition))
                    .collect()
            })
            .collect()
    }

    pub(super) fn preview(&self, rule: &Rule) -> Preview {
        let conditions = self.conditions(rule);
        // Com gatilho de arquivo, o envio depende de um arquivo que ainda não existe.
        let waits_file = matches!(rule.trigger, Trigger::FileAdded { .. });
        let steps = rule
            .steps
            .iter()
            .map(|step| StepPreview {
                sensitive: step.task.sensitive(),
                problem: match (&step.task, self.host.check(&step.task, None)) {
                    (Task::SendFile { file: None, device }, _) if waits_file => {
                        (self.host.device(device) != Some(true))
                            .then(|| "O computador de destino não está respondendo agora. O envio esperaria na fila.".into())
                    }
                    (_, result) => result.err(),
                },
            })
            .collect();
        Preview {
            would_run: combine(&conditions),
            conditions,
            steps,
        }
    }

    /// O gatilho de uma regra ligada aconteceu.
    pub(super) fn trigger(self: &Arc<Self>, rule: Rule, file: Option<FileRef>) {
        let kind = Kind::of(&rule.trigger);
        let now = self.host.now_ms();
        let chain = {
            let mut state = self.state();
            state.traces.retain(|trace| {
                trace
                    .until
                    .is_none_or(|until| recent(until - TRACE_MS, now, TRACE_MS))
            });
            state
                .traces
                .iter()
                .filter(|trace| trace.effects.contains(&kind))
                .map(|trace| &trace.chain)
                .max_by_key(|chain| chain.len())
                .cloned()
                .unwrap_or_default()
        };
        self.automatic(rule, Waiting { file, chain });
    }

    fn automatic(self: &Arc<Self>, rule: Rule, waiting: Waiting) {
        let now = self.host.now_ms();
        let repeats = waiting.chain.iter().filter(|id| **id == rule.id).count();
        if repeats >= MAX_REPEATS || waiting.chain.len() >= MAX_CHAIN {
            return self.refuse(&rule, RunState::Loop, now);
        }
        if !rule.missing().is_empty() {
            return self.refuse(&rule, RunState::Unauthorized, now);
        }
        let allowed = combine(&self.conditions(&rule));
        if allowed != Some(true) {
            let skipped = Skipped {
                at_utc_ms: now,
                unknown: allowed.is_none(),
            };
            self.state().skipped.insert(rule.id.clone(), skipped);
            return self.host.changed();
        }
        let recorded = self
            .history
            .started_between(&rule.id, now - HOUR_MS, now)
            .unwrap_or(0) as usize;
        let mut state = self.state();
        if state.active.contains_key(&rule.id) {
            // Só arquivos esperam: cada um é um trabalho diferente. O resto já está sendo feito.
            if waiting.file.is_some() {
                let queue = state.waiting.entry(rule.id.clone()).or_default();
                if queue.len() < MAX_WAITING {
                    queue.push_back(waiting);
                }
            }
            return;
        }
        let starts = state.starts.entry(rule.id.clone()).or_default();
        starts.retain(|at| recent(*at, now, HOUR_MS));
        if starts.len().max(recorded) >= usize::from(rule.per_hour) {
            drop(state);
            return self.refuse(&rule, RunState::Limited, now);
        }
        starts.push_back(now);
        let kind = Kind::of(&rule.trigger);
        self.launch(state, rule, waiting, kind, false);
    }

    /// Roda agora, a pedido da pessoa. O gatilho e as condições não contam.
    pub(super) fn run_now(self: &Arc<Self>, id: &str, confirmed: bool) -> Result<(), String> {
        let rule = self.store.read()?.rule(id)?.clone();
        if !rule.sensitive().is_empty() && !confirmed {
            return Err("Esta automação tem ações sensíveis. Confirme antes de executar.".into());
        }
        let state = self.state();
        if state.active.contains_key(id) {
            return Err("Esta automação já está em execução.".into());
        }
        let waiting = Waiting {
            file: None,
            chain: Vec::new(),
        };
        self.launch(state, rule, waiting, Kind::Manual, confirmed);
        Ok(())
    }

    /// Registra uma regra que não pôde rodar, sem repetir o mesmo registro a cada evento.
    fn refuse(&self, rule: &Rule, state: RunState, now: i64) {
        {
            let mut current = self.state();
            let key = state.key();
            if current
                .refusals
                .get(&rule.id)
                .is_some_and(|(last, at)| *last == key && now - at < QUIET_MS)
            {
                return;
            }
            current.refusals.insert(rule.id.clone(), (key, now));
        }
        let _ = self.history.begin(&NewRun {
            id: &Uuid::new_v4().to_string(),
            rule: &rule.id,
            name: &rule.name,
            cause: Kind::of(&rule.trigger).key(),
            at: now,
            state,
        });
        self.host.finished(false);
        self.host.changed();
    }

    fn launch(
        self: &Arc<Self>,
        mut state: MutexGuard<'_, State>,
        rule: Rule,
        waiting: Waiting,
        kind: Kind,
        confirmed: bool,
    ) {
        let run = Uuid::new_v4().to_string();
        let cancel = Cancel::default();
        let mut chain = waiting.chain;
        chain.push(rule.id.clone());
        state.skipped.remove(&rule.id);
        state.active.insert(
            rule.id.clone(),
            Active {
                run: run.clone(),
                cancel: cancel.clone(),
                step: 0,
                total: rule.steps.len(),
            },
        );
        state.traces.push(Trace {
            run: run.clone(),
            chain,
            effects: rule
                .steps
                .iter()
                .flat_map(|step| effects(&step.task))
                .copied()
                .collect(),
            until: None,
        });
        drop(state);
        let _ = self.history.begin(&NewRun {
            id: &run,
            rule: &rule.id,
            name: &rule.name,
            cause: kind.key(),
            at: self.host.now_ms(),
            state: RunState::Running,
        });
        self.host.changed();
        let engine = self.clone();
        let (id, started) = (rule.id.clone(), run.clone());
        let spawned = thread::Builder::new()
            .name("sync-automation-rule".into())
            .spawn(move || {
                let end = engine.execute(&rule, waiting.file.as_ref(), &run, &cancel, confirmed);
                engine.finish(&rule.id, &run, end);
            });
        if spawned.is_err() {
            self.finish(&id, &started, RunState::Failed);
        }
    }

    fn execute(
        &self,
        rule: &Rule,
        file: Option<&FileRef>,
        run: &str,
        cancel: &Cancel,
        confirmed: bool,
    ) -> RunState {
        let mut end = RunState::Completed;
        let mut stopped = false;
        for (position, step) in rule.steps.iter().enumerate() {
            let (state, message, attempts) = if stopped {
                (StepState::Skipped, String::new(), 0)
            } else {
                if let Some(active) = self.state().active.get_mut(&rule.id) {
                    active.step = position;
                }
                self.host.changed();
                self.perform(
                    rule,
                    step,
                    file,
                    run,
                    cancel,
                    confirmed || rule.allows(position),
                )
            };
            let task = task_key(&step.task);
            let _ = self.history.step(
                run,
                &NewStep {
                    position,
                    task,
                    state,
                    message: &message,
                    attempts,
                },
            );
            let failure = match state {
                StepState::Completed | StepState::Requested | StepState::Skipped => continue,
                StepState::Cancelled => RunState::Cancelled,
                StepState::Declined => RunState::Declined,
                StepState::Unanswered => RunState::Unanswered,
                StepState::Failed | StepState::TimedOut if step.on_error == OnError::Continue => {
                    end = RunState::Partial;
                    continue;
                }
                StepState::Failed | StepState::TimedOut => RunState::Failed,
            };
            end = failure;
            stopped = true;
        }
        end
    }

    fn finish(self: &Arc<Self>, rule: &str, run: &str, end: RunState) {
        let now = self.host.now_ms();
        let _ = self.history.finish(run, end, now);
        let file = self.store.read().ok();
        if let Some(file) = &file {
            let _ = self.history.expire(file.retention_days, now);
        }
        let next = {
            let mut state = self.state();
            state.active.remove(rule);
            state.prompts.retain(|_, prompt| prompt.run != run);
            if let Some(trace) = state.traces.iter_mut().find(|trace| trace.run == run) {
                trace.until = Some(now + TRACE_MS);
            }
            let next = state.waiting.get_mut(rule).and_then(VecDeque::pop_front);
            state.waiting.retain(|_, queue| !queue.is_empty());
            next
        };
        match end {
            RunState::Completed => self.host.finished(true),
            // Foi uma escolha da pessoa.
            RunState::Cancelled | RunState::Declined => {}
            _ => self.host.finished(false),
        }
        self.host.changed();
        // A regra pode ter mudado enquanto o arquivo esperava.
        if let (Some(next), Some(file)) = (next, file) {
            if let Some(rule) = file.rules.into_iter().find(|item| item.id == rule) {
                if file.enabled && rule.enabled && matches!(rule.trigger, Trigger::FileAdded { .. })
                {
                    self.automatic(rule, next);
                }
            }
        }
    }

    fn perform(
        &self,
        rule: &Rule,
        step: &Step,
        added: Option<&FileRef>,
        run: &str,
        cancel: &Cancel,
        allowed: bool,
    ) -> (StepState, String, u8) {
        let cancelled = || (StepState::Cancelled, "Cancelada.".to_owned());
        match &step.task {
            Task::Wait { seconds } => {
                let (state, message) = if cancel.wait(self.second * u32::from(*seconds)) {
                    (StepState::Completed, format!("Esperou {seconds} s."))
                } else {
                    cancelled()
                };
                return (state, message, 1);
            }
            Task::Confirm { text, seconds } => {
                let (state, message) = self.ask(rule, text, *seconds, added, run, cancel);
                return (state, message.into(), 1);
            }
            _ => {}
        }
        let mut attempts = 0;
        loop {
            attempts += 1;
            let revision = match &step.task {
                Task::RequestFile { device, entity, .. } => self.host.revision(device, entity),
                _ => None,
            };
            let Some(action) = step.task.action(added, revision) else {
                let message = if matches!(step.task, Task::RequestFile { .. }) {
                    "O arquivo não está mais na lista recebida do outro computador. Escolha de novo."
                } else {
                    "Nenhum arquivo disparou esta execução, então não há o que enviar."
                };
                return (StepState::Failed, message.into(), attempts);
            };
            let (state, message, again) = self.attempt(action, allowed, step.timeout, cancel);
            if !again || attempts > step.retries {
                return (state, message, attempts);
            }
            if !cancel.wait(self.second * 2) {
                let (state, message) = cancelled();
                return (state, message, attempts);
            }
        }
    }

    /// Uma tentativa com prazo. O terceiro valor diz se vale tentar de novo: depois de um prazo
    /// vencido não vale, porque o pedido pode ter sido feito.
    fn attempt(
        &self,
        action: Action,
        allowed: bool,
        timeout: u16,
        cancel: &Cancel,
    ) -> (StepState, String, bool) {
        let (sender, result) = mpsc::channel();
        let (host, inner) = (self.host.clone(), Cancel::default());
        let (work, stop) = (action.clone(), inner.clone());
        let started = thread::Builder::new()
            .name("sync-automation-step".into())
            .spawn(move || {
                let _ = sender.send(host.act(&work, allowed, &stop));
            });
        if started.is_err() {
            return (
                StepState::Failed,
                "O SYNC não conseguiu iniciar esta ação.".into(),
                true,
            );
        }
        let deadline = Instant::now() + self.second * u32::from(timeout);
        let result = loop {
            match result.recv_timeout(TICK) {
                Ok(result) => break result,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return (
                        StepState::Failed,
                        "A ação terminou sem resposta.".into(),
                        false,
                    )
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if cancel.is_cancelled() {
                inner.cancel();
                let message = "Cancelada. Um pedido que já tinha saído ainda pode ter efeito.";
                return (StepState::Cancelled, message.into(), false);
            }
            if Instant::now() >= deadline {
                inner.cancel();
                let message =
                    "O prazo terminou sem resposta. O pedido pode ter sido feito mesmo assim.";
                return (StepState::TimedOut, message.into(), false);
            }
        };
        match result {
            Ok(outcome) => {
                let (done, message) = outcome.verdict(&action);
                let state = match (done, outcome.stage) {
                    (false, _) => StepState::Failed,
                    (true, Stage::Completed) => StepState::Completed,
                    (true, Stage::Requested) => StepState::Requested,
                };
                (state, message, !done)
            }
            Err(failure) if failure.reason == Reason::Cancelled => {
                (StepState::Cancelled, failure.message, false)
            }
            Err(failure) => (
                StepState::Failed,
                failure.message,
                failure.reason == Reason::Failed,
            ),
        }
    }

    fn ask(
        &self,
        rule: &Rule,
        text: &str,
        seconds: u16,
        added: Option<&FileRef>,
        run: &str,
        cancel: &Cancel,
    ) -> (StepState, &'static str) {
        let id = Uuid::new_v4().to_string();
        let patience = self.second * u32::from(seconds);
        self.state().prompts.insert(
            id.clone(),
            Prompt {
                run: run.into(),
                name: rule.name.clone(),
                text: text.into(),
                file: added
                    .and_then(|file| file.path.rsplit(['/', '\\']).next())
                    .map(str::to_owned),
                seconds,
                expires: self.host.now_ms() + patience.as_millis() as i64,
                answer: None,
            },
        );
        self.host.asked();
        self.host.changed();
        let deadline = Instant::now() + patience;
        let result = loop {
            match self
                .state()
                .prompts
                .get(&id)
                .and_then(|prompt| prompt.answer)
            {
                Some(true) => break (StepState::Completed, "Você confirmou."),
                Some(false) => break (StepState::Declined, "Você escolheu não continuar."),
                None if Instant::now() >= deadline => {
                    break (StepState::Unanswered, "Ninguém respondeu a tempo.")
                }
                None => {}
            }
            if !cancel.wait(TICK) {
                break (StepState::Cancelled, "Cancelada.");
            }
        };
        self.state().prompts.remove(&id);
        self.host.changed();
        result
    }

    pub(super) fn answer(&self, id: &str, accept: bool) -> Result<(), String> {
        match self.state().prompts.get_mut(id) {
            Some(prompt) if prompt.answer.is_none() => {
                prompt.answer = Some(accept);
                Ok(())
            }
            _ => Err("O prazo desta pergunta terminou.".into()),
        }
    }

    pub(super) fn cancel(&self, run: &str) -> Result<(), String> {
        let state = self.state();
        let active = state.active.values().find(|active| active.run == run);
        active.ok_or("Esta execução já terminou.")?.cancel.cancel();
        Ok(())
    }

    /// Uma regra alterada, desligada ou excluída para na hora, com o que esperava a vez.
    pub(super) fn stop(&self, rule: Option<&str>) {
        let mut state = self.state();
        let chosen = |id: &String| rule.is_none_or(|rule| rule == id);
        state
            .active
            .iter()
            .filter(|(id, _)| chosen(id))
            .for_each(|(_, active)| active.cancel.cancel());
        state.waiting.retain(|id, _| !chosen(id));
        state.skipped.retain(|id, _| !chosen(id));
        state.refusals.retain(|id, _| !chosen(id));
    }

    pub(super) fn running(&self) -> Vec<Running> {
        let state = self.state();
        let view = |(rule, active): (&String, &Active)| Running {
            run: active.run.clone(),
            rule: rule.clone(),
            step: active.step,
            total: active.total,
        };
        state.active.iter().map(view).collect()
    }

    pub(super) fn questions(&self) -> Vec<Question> {
        let state = self.state();
        let mut questions: Vec<_> = state
            .prompts
            .iter()
            .filter(|(_, prompt)| prompt.answer.is_none())
            .map(|(id, prompt)| Question {
                id: id.clone(),
                name: prompt.name.clone(),
                text: prompt.text.clone(),
                file: prompt.file.clone(),
                seconds: prompt.seconds,
                expires_at_utc_ms: prompt.expires,
            })
            .collect();
        questions.sort_by_key(|question| question.expires_at_utc_ms);
        questions
    }

    pub(super) fn skipped(&self) -> HashMap<String, Skipped> {
        self.state().skipped.clone()
    }
}
