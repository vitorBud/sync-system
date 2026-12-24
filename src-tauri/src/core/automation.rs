use crate::core::actions::{self, Action, Authority, Cancel};
use crate::core::events::{Event, Events, Received, Subscription, Topic};
use crate::core::processes::ProcessWatch;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    Manual,
    AppStartup,
    Schedule { hour: u8, minute: u8 },
    GameStarted { process_name: String },
    GameStopped { process_name: String },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomationStep {
    WakeGamerPc,
    LaunchGame { game_id: String },
    Delay { seconds: u16 },
    ShutdownLocalPc,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: Trigger,
    pub steps: Vec<AutomationStep>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationConfig {
    pub version: u8,
    pub enabled: bool,
    /// Legado: preservado ao salvar, mas o início com o sistema agora fica em `login_item`.
    #[serde(default)]
    pub launch_on_startup: bool,
    #[serde(default = "default_poll_secs")]
    pub poll_interval_secs: u64,
    #[serde(default = "default_true")]
    pub confirm_destructive: bool,
    #[serde(default)]
    pub rules: Vec<AutomationRule>,
}

fn default_poll_secs() -> u64 {
    15
}

fn default_true() -> bool {
    true
}

impl Default for AutomationConfig {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: true,
            launch_on_startup: false,
            poll_interval_secs: 15,
            confirm_destructive: true,
            rules: Vec::new(),
        }
    }
}

impl AutomationConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("Versão de automação não suportada.".into());
        }
        if !(5..=300).contains(&self.poll_interval_secs) {
            return Err("O intervalo de monitoramento deve ficar entre 5 e 300 segundos.".into());
        }
        let mut ids = HashSet::new();
        for rule in &self.rules {
            rule.validate()?;
            if !ids.insert(&rule.id) {
                return Err("Duas automações têm o mesmo ID.".into());
            }
        }
        Ok(())
    }
}

impl AutomationRule {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.name.trim().is_empty() {
            return Err("Toda automação precisa de ID e nome válidos.".into());
        }
        if self.steps.is_empty() {
            return Err(format!(
                "A automação '{}' precisa de ao menos uma ação.",
                self.name
            ));
        }
        match &self.trigger {
            Trigger::Schedule { hour, minute } if *hour > 23 || *minute > 59 => {
                return Err(format!("Horário inválido na automação '{}'.", self.name));
            }
            Trigger::GameStarted { process_name } | Trigger::GameStopped { process_name }
                if process_name.trim().is_empty() =>
            {
                return Err(format!(
                    "Informe o executável (ex: eldenring.exe) na automação '{}'.",
                    self.name
                ));
            }
            _ => {}
        }
        for step in &self.steps {
            if let AutomationStep::Delay { seconds } = step {
                if !(1..=300).contains(seconds) {
                    return Err("A pausa entre ações deve ficar entre 1 e 300 segundos.".into());
                }
            }
        }
        Ok(())
    }
}

/// Regra escrita por outra versão do SYNC, ou que esta versão não entende por completo.
/// Fica no arquivo como estava, desativada, e nunca é executada em parte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreservedRule {
    pub id: String,
    pub name: String,
}

struct Saved {
    config: AutomationConfig,
    /// Conteúdo original de cada regra preservada.
    preserved: Vec<(PreservedRule, serde_json::Value)>,
    /// Campos do arquivo que esta versão não conhece.
    extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            config: AutomationConfig::default(),
            preserved: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}

/// Só aceita uma regra entendida por inteiro. Um campo desconhecido, como uma condição nova,
/// mudaria o efeito da regra se fosse ignorado.
fn understood(raw: &serde_json::Value) -> Option<AutomationRule> {
    let rule: AutomationRule = serde_json::from_value(raw.clone()).ok()?;
    (serde_json::to_value(&rule).ok()? == *raw && rule.validate().is_ok()).then_some(rule)
}

/// Identifica uma regra preservada pelo conteúdo, já que ela pode não ter ID nem posição fixa.
fn content_id(value: &serde_json::Value) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, value.to_string().as_bytes());
    digest.as_ref()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn read_saved_config(text: &str) -> Result<Saved, String> {
    let invalid =
        || "Configuração de automações inválida. O arquivo original foi preservado.".to_owned();
    let mut saved: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(text).map_err(|_| invalid())?;
    let raw = match saved.remove("rules") {
        None => Vec::new(),
        Some(serde_json::Value::Array(rules)) => rules,
        Some(_) => return Err(invalid()),
    };
    let mut config: AutomationConfig =
        serde_json::from_value(saved.clone().into()).map_err(|_| invalid())?;
    let known = serde_json::to_value(&config).map_err(|_| invalid())?;
    saved.retain(|key, _| known.get(key).is_none());
    let mut preserved = Vec::new();
    for value in raw {
        match understood(&value) {
            Some(rule) if !config.rules.iter().any(|item| item.id == rule.id) => {
                config.rules.push(rule);
            }
            _ => {
                let text = |key: &str| {
                    value
                        .get(key)
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                };
                let view = PreservedRule {
                    id: content_id(&value),
                    name: text("name").unwrap_or("Regra sem nome").to_owned(),
                };
                preserved.push((view, value));
            }
        }
    }
    config.validate()?;
    Ok(Saved {
        config,
        preserved,
        extra: saved,
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationLogEntry {
    pub timestamp: u128,
    pub rule_id: String,
    pub rule_name: String,
    pub trigger_label: String,
    pub success: bool,
    pub summary: String,
}

pub struct AutomationStore {
    path: PathBuf,
    writing: Mutex<()>,
    logs: Mutex<Vec<AutomationLogEntry>>,
}

impl AutomationStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            writing: Mutex::new(()),
            logs: Mutex::new(Vec::new()),
        }
    }

    fn read(&self) -> Result<Saved, String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => read_saved_config(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Saved::default()),
            Err(_) => Err("Não foi possível ler o arquivo de automações.".into()),
        }
    }

    pub fn load(&self) -> Result<AutomationConfig, String> {
        self.read().map(|saved| saved.config)
    }

    pub fn preserved(&self) -> Result<Vec<PreservedRule>, String> {
        Ok(self
            .read()?
            .preserved
            .into_iter()
            .map(|(view, _)| view)
            .collect())
    }

    /// Grava a configuração e mantém o que esta versão não entende. Um arquivo ilegível nunca
    /// é substituído.
    pub fn save(&self, config: &AutomationConfig) -> Result<(), String> {
        config.validate()?;
        let _writing = self
            .writing
            .lock()
            .map_err(|_| "Não foi possível salvar as automações.")?;
        let saved = self.read()?;
        self.write(config, &saved.preserved, saved.extra)
    }

    /// Acrescenta uma regra desligada, sem mexer nas outras. Só a pessoa a ativa.
    pub(crate) fn propose(
        &self,
        name: &str,
        trigger: &Trigger,
        steps: &[AutomationStep],
    ) -> Result<(), String> {
        let _writing = self
            .writing
            .lock()
            .map_err(|_| "Não foi possível salvar as automações.")?;
        let mut saved = self.read()?;
        saved.config.rules.push(AutomationRule {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.trim().to_owned(),
            enabled: false,
            trigger: trigger.clone(),
            steps: steps.to_vec(),
        });
        saved.config.validate()?;
        self.write(&saved.config, &saved.preserved, saved.extra)
    }

    /// Exclui uma regra preservada, a pedido do usuário.
    pub fn discard(&self, id: &str) -> Result<(), String> {
        let _writing = self
            .writing
            .lock()
            .map_err(|_| "Não foi possível salvar as automações.")?;
        let mut saved = self.read()?;
        let before = saved.preserved.len();
        saved.preserved.retain(|(view, _)| view.id != id);
        if saved.preserved.len() == before {
            return Err("Esta regra não existe mais.".into());
        }
        self.write(&saved.config, &saved.preserved, saved.extra)
    }

    fn write(
        &self,
        config: &AutomationConfig,
        preserved: &[(PreservedRule, serde_json::Value)],
        extra: serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), String> {
        let failed = || "Não foi possível serializar automações.".to_owned();
        let serde_json::Value::Object(mut file) =
            serde_json::to_value(config).map_err(|_| failed())?
        else {
            return Err(failed());
        };
        if let Some(rules) = file
            .get_mut("rules")
            .and_then(serde_json::Value::as_array_mut)
        {
            rules.extend(preserved.iter().map(|(_, raw)| raw.clone()));
        }
        for (key, value) in extra {
            file.entry(key).or_insert(value);
        }
        let parent = self.path.parent().ok_or("Pasta de automações inválida.")?;
        fs::create_dir_all(parent)
            .map_err(|_| "Não foi possível criar a pasta de automações.".to_owned())?;
        let bytes = serde_json::to_vec_pretty(&file).map_err(|_| failed())?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)
            .map_err(|_| "Não foi possível preparar arquivo de automações.".to_owned())?;
        temp.write_all(&bytes)
            .map_err(|_| "Não foi possível gravar arquivo de automações.".to_owned())?;
        temp.as_file()
            .sync_all()
            .map_err(|_| "Não foi possível sincronizar arquivo de automações.".to_owned())?;
        temp.persist(&self.path)
            .map_err(|_| "Não foi possível salvar arquivo de automações.".to_owned())?;
        Ok(())
    }

    pub fn push_log(&self, entry: AutomationLogEntry) {
        if let Ok(mut guard) = self.logs.lock() {
            guard.insert(0, entry);
            if guard.len() > 30 {
                guard.truncate(30);
            }
        }
    }

    pub fn read_logs(&self) -> Vec<AutomationLogEntry> {
        self.logs
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

pub fn setup_automation_store(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let path = app.path().app_config_dir()?.join("automations.json");
    app.manage(AutomationStore::new(path));
    Ok(())
}

fn execute_step(
    app: &AppHandle,
    step: &AutomationStep,
    authority: Authority<'_>,
    cancel: &Cancel,
) -> Result<String, String> {
    let action = match step {
        AutomationStep::WakeGamerPc => Action::WakeDevice {
            expected_target: None,
        },
        AutomationStep::LaunchGame { game_id } => Action::LaunchGame {
            game: game_id.clone(),
        },
        AutomationStep::ShutdownLocalPc => Action::ShutdownThisComputer {},
        AutomationStep::Delay { seconds } => {
            return if cancel.wait(Duration::from_secs(u64::from((*seconds).min(300)))) {
                Ok(format!("Aguardou {seconds}s"))
            } else {
                Err("Cancelada.".into())
            };
        }
    };
    actions::commands::run(app, &action, authority, cancel)
        .map(|outcome| outcome.message)
        .map_err(|failure| failure.message)
}

pub fn run_rule_blocking(
    app: &AppHandle,
    rule: &AutomationRule,
    trigger_label: &str,
    allow_destructive: bool,
) -> AutomationLogEntry {
    let mut messages = Vec::new();
    let mut ok = true;
    let cancel = Cancel::default();
    let authority = Authority::Automation {
        allows_sensitive: allow_destructive,
    };

    for step in &rule.steps {
        match execute_step(app, step, authority, &cancel) {
            Ok(msg) => messages.push(msg),
            Err(err) => {
                ok = false;
                messages.push(format!("Erro: {err}"));
                break;
            }
        }
    }

    let entry = AutomationLogEntry {
        timestamp: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        rule_id: rule.id.clone(),
        rule_name: rule.name.clone(),
        trigger_label: trigger_label.to_owned(),
        success: ok,
        summary: messages.join(" · "),
    };
    app.state::<AutomationStore>().push_log(entry.clone());
    let _ = app.emit("automation:log", &entry);
    app.state::<Events>()
        .publish(Event::AutomationFinished { success: ok });
    entry
}

/// Minutos desde 1970 no relógio local. Um horário agendado é um resto desta contagem
/// por 1.440, o que permite saber se ele caiu entre duas verificações.
#[cfg(target_os = "windows")]
fn local_minute_stamp() -> Option<i64> {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        dow: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(lp: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        year: 0,
        month: 0,
        dow: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        ms: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    let days = days_from_civil(i64::from(st.year), i64::from(st.month), i64::from(st.day));
    Some(days * 1440 + i64::from(st.hour) * 60 + i64::from(st.minute))
}

/// No macOS a hora local vem de `localtime_r`. Antes os agendamentos nunca disparavam
/// ali, porque a hora era fixa em 1970.
#[cfg(target_os = "macos")]
fn local_minute_stamp() -> Option<i64> {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&now, &mut tm) }.is_null() {
        return None;
    }
    let days = days_from_civil(
        i64::from(tm.tm_year) + 1900,
        i64::from(tm.tm_mon) + 1,
        i64::from(tm.tm_mday),
    );
    Some(days * 1440 + i64::from(tm.tm_hour) * 60 + i64::from(tm.tm_min))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn local_minute_stamp() -> Option<i64> {
    None
}

/// Dias desde 1970-01-01 no calendário gregoriano (algoritmo de Howard Hinnant).
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", test)),
    allow(dead_code)
)]
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Quanto tempo depois um horário perdido ainda dispara. Cobre o intervalo de verificação
/// e uma regra lenta. Fica curto de propósito: um "desligar às 23h" não roda de manhã,
/// quando o computador sai da suspensão.
const SCHEDULE_CATCH_UP_MINUTES: i64 = 10;

/// Minuto agendado que venceu desde a última verificação (D7). Antes o horário só disparava
/// se a verificação caísse exatamente naquele minuto, e podia ser pulado com intervalo acima
/// de 60 s ou durante uma regra demorada. Devolve o minuto vencido, para não repetir.
fn due_schedule_minute(
    previous: Option<i64>,
    now: i64,
    hour: u8,
    minute: u8,
    last_fired: Option<i64>,
) -> Option<i64> {
    let target = i64::from(hour) * 60 + i64::from(minute);
    let earliest = match previous {
        // Depois de um intervalo grande, como uma suspensão, vale só o minuto atual.
        Some(previous) if previous < now && now - previous <= SCHEDULE_CATCH_UP_MINUTES => {
            previous + 1
        }
        _ => now,
    };
    let offset = (now - target).rem_euclid(1440);
    let candidate = now - offset;
    (candidate >= earliest && last_fired != Some(candidate)).then_some(candidate)
}

/// Uma regra automática roda numa linha própria: uma regra lenta ou parada não atrasa as
/// outras nem a verificação. A mesma regra não roda duas vezes ao mesmo tempo.
fn spawn_rule(
    app: &AppHandle,
    running: &Arc<Mutex<HashSet<String>>>,
    rule: AutomationRule,
    label: &'static str,
    allow_destructive: bool,
) {
    let Ok(mut guard) = running.lock() else {
        return;
    };
    if !guard.insert(rule.id.clone()) {
        return;
    }
    drop(guard);
    let app = app.clone();
    let active = running.clone();
    let id = rule.id.clone();
    let spawned = std::thread::Builder::new()
        .name("sync-automation-rule".into())
        .spawn(move || {
            run_rule_blocking(&app, &rule, label, allow_destructive);
            if let Ok(mut guard) = active.lock() {
                guard.remove(&rule.id);
            }
        });
    if spawned.is_err() {
        if let Ok(mut guard) = running.lock() {
            guard.remove(&id);
        }
    }
}

/// Nomes de programas que alguma regra ativa acompanha.
fn watched_processes(config: &AutomationConfig) -> HashSet<String> {
    config
        .rules
        .iter()
        .filter(|rule| config.enabled && rule.enabled)
        .filter_map(|rule| match &rule.trigger {
            Trigger::GameStarted { process_name } | Trigger::GameStopped { process_name } => {
                Some(process_name.trim().to_lowercase())
            }
            _ => None,
        })
        .collect()
}

/// Regras disparadas quando um programa acompanhado abre ou fecha.
fn rules_for_process<'a>(
    config: &'a AutomationConfig,
    process: &'a str,
    running: bool,
) -> impl Iterator<Item = &'a AutomationRule> {
    config
        .rules
        .iter()
        .filter(|rule| config.enabled && rule.enabled)
        .filter(move |rule| match &rule.trigger {
            Trigger::GameStarted { process_name } if running => {
                process_name.trim().to_lowercase() == process
            }
            Trigger::GameStopped { process_name } if !running => {
                process_name.trim().to_lowercase() == process
            }
            _ => false,
        })
}

/// Horários: o relógio da espera para durante a suspensão, então ela é curta mesmo longe do
/// próximo minuto. Isso só acontece enquanto existe uma regra com horário.
const SCHEDULE_CHECK: Duration = Duration::from_secs(20);
const RETRY: Duration = Duration::from_secs(15);

pub fn start_automation_loop(app: AppHandle) {
    let events = app.state::<Events>().inner().clone();
    let subscription = events.subscribe(&[Topic::Games, Topic::Automations, Topic::Power]);
    let processes = ProcessWatch::default();
    processes.start(events);
    let _ = std::thread::Builder::new()
        .name("sync-automations".into())
        .spawn(move || run_automations(&app, &subscription, &processes));
}

fn run_automations(app: &AppHandle, subscription: &Subscription, processes: &ProcessWatch) {
    let running: Arc<Mutex<HashSet<String>>> = Arc::default();
    let store = app.state::<AutomationStore>();
    // As regras de início rodam pouco depois de a janela abrir.
    std::thread::sleep(Duration::from_secs(2));
    let mut config = store.load().ok();
    if let Some(config) = config.as_ref().filter(|config| config.enabled) {
        for rule in config
            .rules
            .iter()
            .filter(|rule| rule.enabled && rule.trigger == Trigger::AppStartup)
        {
            let allow = !config.confirm_destructive;
            spawn_rule(app, &running, rule.clone(), "Ao iniciar", allow);
        }
    }

    let mut last_fired: HashMap<String, i64> = HashMap::new();
    let mut previous_minute: Option<i64> = None;
    loop {
        let mut wait = None;
        match &config {
            Some(config) => {
                processes.watch(
                    watched_processes(config),
                    Duration::from_secs(config.poll_interval_secs.clamp(5, 300)),
                );
                let scheduled: Vec<_> = config
                    .rules
                    .iter()
                    .filter(|rule| config.enabled && rule.enabled)
                    .filter_map(|rule| match rule.trigger {
                        Trigger::Schedule { hour, minute } => Some((rule, hour, minute)),
                        _ => None,
                    })
                    .collect();
                if scheduled.is_empty() {
                    previous_minute = None;
                } else {
                    wait = Some(SCHEDULE_CHECK);
                    if let Some(now) = local_minute_stamp() {
                        for (rule, hour, minute) in scheduled {
                            let last = last_fired.get(&rule.id).copied();
                            if let Some(fired) =
                                due_schedule_minute(previous_minute, now, hour, minute, last)
                            {
                                last_fired.insert(rule.id.clone(), fired);
                                let allow = !config.confirm_destructive;
                                spawn_rule(app, &running, rule.clone(), "Horário agendado", allow);
                            }
                        }
                        previous_minute = Some(now);
                    }
                }
            }
            None => wait = Some(RETRY),
        }

        match subscription.next(wait) {
            Received::Event(Event::Game {
                process,
                running: opened,
            }) => {
                if let Some(config) = &config {
                    let label = if opened {
                        "Jogo iniciado"
                    } else {
                        "Jogo encerrado"
                    };
                    for rule in rules_for_process(config, &process, opened) {
                        let allow = !config.confirm_destructive;
                        spawn_rule(app, &running, rule.clone(), label, allow);
                    }
                }
            }
            Received::Event(Event::AutomationsChanged) | Received::Missed => {
                config = store.load().ok();
            }
            Received::TimedOut if config.is_none() => config = store.load().ok(),
            Received::Event(_) | Received::TimedOut => {}
            Received::Closed => return,
        }
    }
}

#[tauri::command]
pub fn automation_config(store: State<'_, AutomationStore>) -> Result<AutomationConfig, String> {
    store.load()
}

#[tauri::command]
pub fn preserved_automation_rules(
    store: State<'_, AutomationStore>,
) -> Result<Vec<PreservedRule>, String> {
    store.preserved()
}

#[tauri::command]
pub fn discard_preserved_rule(
    store: State<'_, AutomationStore>,
    id: String,
    confirmed: bool,
) -> Result<Vec<PreservedRule>, String> {
    if !confirmed {
        return Err("Confirme a exclusão antes de continuar.".into());
    }
    store.discard(&id)?;
    store.preserved()
}

#[tauri::command]
pub fn save_automation_config(
    store: State<'_, AutomationStore>,
    events: State<'_, Events>,
    config: AutomationConfig,
) -> Result<(), String> {
    config.validate()?;
    // O início com o sistema saiu daqui: fica em Configurações e lê o estado do próprio
    // sistema (core::login_item). Salvar uma automação não regrava mais o registro.
    store.save(&config)?;
    events.publish(Event::AutomationsChanged);
    Ok(())
}

#[tauri::command]
pub fn automation_logs(store: State<'_, AutomationStore>) -> Vec<AutomationLogEntry> {
    store.read_logs()
}

#[tauri::command]
pub async fn run_automation_rule(
    app: AppHandle,
    store: State<'_, AutomationStore>,
    rule_id: String,
    confirmed: Option<bool>,
) -> Result<AutomationLogEntry, String> {
    let config = store.load()?;
    let rule = config
        .rules
        .into_iter()
        .find(|r| r.id == rule_id)
        .ok_or("Automação não encontrada.")?;
    let has_shutdown = rule
        .steps
        .iter()
        .any(|s| matches!(s, AutomationStep::ShutdownLocalPc));
    if has_shutdown && config.confirm_destructive && confirmed != Some(true) {
        return Err("Esta rotina inclui desligar o PC e exige confirmação.".into());
    }
    let allow_destructive = !has_shutdown || confirmed == Some(true) || !config.confirm_destructive;
    tauri::async_runtime::spawn_blocking(move || {
        run_rule_blocking(&app, &rule, "Execução manual", allow_destructive)
    })
    .await
    .map_err(|_| "Falha ao executar a automação.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_event_runs_only_the_active_rules_that_name_it() {
        let rule = |id: &str, enabled, trigger| AutomationRule {
            id: id.into(),
            name: id.into(),
            enabled,
            trigger,
            steps: vec![AutomationStep::WakeGamerPc],
        };
        let started = |name: &str| Trigger::GameStarted {
            process_name: name.into(),
        };
        let mut config = AutomationConfig {
            rules: vec![
                rule("abre", true, started(" EldenRing.exe ")),
                rule("desativada", false, started("eldenring.exe")),
                rule("outro", true, started("outro.exe")),
                rule(
                    "fecha",
                    true,
                    Trigger::GameStopped {
                        process_name: "eldenring.exe".into(),
                    },
                ),
            ],
            ..AutomationConfig::default()
        };
        let ids = |config: &AutomationConfig, running| -> Vec<String> {
            rules_for_process(config, "eldenring.exe", running)
                .map(|rule| rule.id.clone())
                .collect()
        };
        assert_eq!(watched_processes(&config).len(), 2);
        assert_eq!(ids(&config, true), ["abre"]);
        assert_eq!(ids(&config, false), ["fecha"]);
        config.enabled = false;
        assert!(watched_processes(&config).is_empty());
        assert!(ids(&config, true).is_empty());
    }

    fn at(day: i64, hour: i64, minute: i64) -> i64 {
        day * 1440 + hour * 60 + minute
    }

    #[test]
    fn civil_days_match_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 21), 20_808);
        assert_eq!(
            days_from_civil(2024, 3, 1) - days_from_civil(2024, 2, 28),
            2
        );
    }

    #[test]
    fn schedule_fires_when_the_minute_falls_between_two_checks() {
        // Verificação às 21:58 e às 22:02, com a regra marcada para 22:00.
        let fired = due_schedule_minute(Some(at(10, 21, 58)), at(10, 22, 2), 22, 0, None);
        assert_eq!(fired, Some(at(10, 22, 0)));
        // A mesma regra não repete na verificação seguinte.
        assert_eq!(
            due_schedule_minute(Some(at(10, 22, 2)), at(10, 22, 3), 22, 0, fired),
            None
        );
        // No dia seguinte dispara de novo.
        assert_eq!(
            due_schedule_minute(Some(at(11, 21, 59)), at(11, 22, 0), 22, 0, fired),
            Some(at(11, 22, 0))
        );
    }

    #[test]
    fn schedule_fires_exactly_on_the_minute_and_across_midnight() {
        assert_eq!(
            due_schedule_minute(None, at(3, 7, 30), 7, 30, None),
            Some(at(3, 7, 30))
        );
        assert_eq!(
            due_schedule_minute(Some(at(3, 23, 57)), at(4, 0, 2), 0, 0, None),
            Some(at(4, 0, 0))
        );
    }

    #[test]
    fn schedule_does_not_fire_late_after_sleep_or_at_startup() {
        // Saída da suspensão horas depois: o "desligar às 23h" não roda de manhã.
        assert_eq!(
            due_schedule_minute(Some(at(5, 22, 50)), at(6, 8, 0), 23, 0, None),
            None
        );
        // Ao abrir o app depois do horário, o agendamento de hoje já passou.
        assert_eq!(due_schedule_minute(None, at(5, 23, 4), 23, 0, None), None);
        // Uma regra lenta atrasa a verificação em até 10 minutos sem perder o horário.
        assert_eq!(
            due_schedule_minute(Some(at(5, 22, 55)), at(5, 23, 5), 23, 0, None),
            Some(at(5, 23, 0))
        );
        assert_eq!(
            due_schedule_minute(Some(at(5, 22, 54)), at(5, 23, 5), 23, 0, None),
            None
        );
    }

    #[test]
    fn validates_schedule_and_delay_bounds() {
        let mut cfg = AutomationConfig::default();
        assert!(cfg.validate().is_ok());

        cfg.poll_interval_secs = 2;
        assert!(cfg.validate().is_err());

        cfg.poll_interval_secs = 15;
        cfg.rules.push(AutomationRule {
            id: "bad-time".into(),
            name: "Horário inválido".into(),
            enabled: true,
            trigger: Trigger::Schedule {
                hour: 25,
                minute: 0,
            },
            steps: vec![AutomationStep::WakeGamerPc],
        });
        assert!(cfg.validate().is_err());
    }

    const FROM_ANOTHER_VERSION: &str = r#"{
        "version":1, "enabled":true, "launchOnStartup":false, "pollIntervalSecs":20,
        "confirmDestructive":true, "futureSetting":{"keep":[1,2]},
        "rules":[
            {"id":"new-action","name":"Ação nova","enabled":true,"trigger":{"type":"manual"},
             "steps":[{"type":"send_clipboard","mode":"auto"},{"type":"shutdown_local_pc"}]},
            {"id":"valid","name":"Acordar PC","enabled":true,"trigger":{"type":"manual"},
             "steps":[{"type":"wake_gamer_pc"}]},
            {"id":"new-trigger","name":"Gatilho novo","enabled":true,
             "trigger":{"type":"network_changed"},"steps":[{"type":"wake_gamer_pc"}]},
            {"id":"new-condition","name":"Só na tomada","enabled":true,
             "trigger":{"type":"schedule","hour":23,"minute":0},
             "conditions":[{"type":"on_battery","value":false}],
             "steps":[{"type":"shutdown_local_pc"}]},
            {"unexpected":true}
        ]
    }"#;

    #[test]
    fn rules_from_another_version_survive_saving_and_never_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("automations.json");
        fs::write(&path, FROM_ANOTHER_VERSION).unwrap();
        let store = AutomationStore::new(path.clone());
        let mut config = store.load().unwrap();
        // Só a regra entendida por inteiro pode rodar. A condição desconhecida não é ignorada.
        assert_eq!(
            config.rules.iter().map(|r| &r.id[..]).collect::<Vec<_>>(),
            ["valid"]
        );
        assert_eq!(store.preserved().unwrap().len(), 4);

        config.rules[0].name = "Acordar o PC".into();
        config.enabled = false;
        for _ in 0..3 {
            store.save(&config).unwrap();
        }
        let original: serde_json::Value = serde_json::from_str(FROM_ANOTHER_VERSION).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let rules = saved["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 5);
        for index in [0, 2, 3, 4] {
            assert!(rules.contains(&original["rules"][index]));
        }
        assert_eq!(saved["futureSetting"], original["futureSetting"]);
        assert_eq!(saved["enabled"], false);
        assert_eq!(store.load().unwrap().rules[0].name, "Acordar o PC");

        // Só uma exclusão explícita remove, e remove apenas a escolhida.
        let chosen = store
            .preserved()
            .unwrap()
            .into_iter()
            .find(|rule| rule.name == "Só na tomada")
            .unwrap();
        store.save(&config).unwrap();
        store.discard(&chosen.id).unwrap();
        assert!(store.discard("missing").is_err());
        let left = store.preserved().unwrap();
        assert_eq!(left.len(), 3);
        assert!(left.iter().all(|rule| rule.name != "Só na tomada"));
    }

    #[test]
    fn an_unreadable_or_newer_file_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("automations.json");
        for content in ["broken", r#"{"version":2,"enabled":true,"rules":[]}"#] {
            fs::write(&path, content).unwrap();
            let store = AutomationStore::new(path.clone());
            assert!(store.load().is_err());
            assert!(store.save(&AutomationConfig::default()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
    }

    #[test]
    fn default_config_roundtrips_json() {
        let dir = tempfile::tempdir().unwrap();
        let store = AutomationStore::new(dir.path().join("automations.json"));
        let loaded = store.load().unwrap();
        assert!(loaded.rules.is_empty());
        store.save(&loaded).unwrap();
        let reloaded = store.load().unwrap();
        assert!(reloaded.rules.is_empty());
    }
}
