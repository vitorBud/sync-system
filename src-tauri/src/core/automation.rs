use crate::core::settings::SettingsStore;
use crate::integrations::{apps, games, games::GamesStore, power, ps5, sunshine};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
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
    SunshineBusy,
    SunshineFree,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomationStep {
    SetLed { on: bool },
    WakePs5,
    OpenRemotePlay,
    WakeGamerPc,
    OpenSunshinePanel,
    LaunchGame { game_id: String },
    SetFocusMode { enabled: bool },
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
            rules: vec![
                AutomationRule {
                    id: "preset-ps5".into(),
                    name: "Modo PS5".into(),
                    enabled: true,
                    trigger: Trigger::Manual,
                    steps: vec![
                        AutomationStep::SetLed { on: true },
                        AutomationStep::WakePs5,
                        AutomationStep::Delay { seconds: 3 },
                        AutomationStep::OpenRemotePlay,
                    ],
                },
                AutomationRule {
                    id: "preset-focus".into(),
                    name: "Modo Foco".into(),
                    enabled: true,
                    trigger: Trigger::Manual,
                    steps: vec![
                        AutomationStep::SetFocusMode { enabled: true },
                        AutomationStep::SetLed { on: false },
                    ],
                },
                AutomationRule {
                    id: "preset-switch".into(),
                    name: "Streaming Switch".into(),
                    enabled: false,
                    trigger: Trigger::SunshineBusy,
                    steps: vec![AutomationStep::SetLed { on: true }],
                },
            ],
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
        for rule in &self.rules {
            if rule.id.trim().is_empty() || rule.name.trim().is_empty() {
                return Err("Toda automação precisa de ID e nome válidos.".into());
            }
            if rule.steps.is_empty() {
                return Err(format!("A automação '{}' precisa de ao menos uma ação.", rule.name));
            }
            match &rule.trigger {
                Trigger::Schedule { hour, minute } if *hour > 23 || *minute > 59 => {
                    return Err(format!("Horário inválido na automação '{}'.", rule.name));
                }
                Trigger::GameStarted { process_name } | Trigger::GameStopped { process_name }
                    if process_name.trim().is_empty() =>
                {
                    return Err(format!(
                        "Informe o executável (ex: eldenring.exe) na automação '{}'.",
                        rule.name
                    ));
                }
                _ => {}
            }
            for step in &rule.steps {
                if let AutomationStep::Delay { seconds } = step {
                    if !(1..=300).contains(seconds) {
                        return Err("A pausa entre ações deve ficar entre 1 e 300 segundos.".into());
                    }
                }
            }
        }
        Ok(())
    }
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
    logs: Mutex<Vec<AutomationLogEntry>>,
}

impl AutomationStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            logs: Mutex::new(Vec::new()),
        }
    }

    pub fn load(&self) -> Result<AutomationConfig, String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => {
                let config: AutomationConfig = serde_json::from_str(&text)
                    .map_err(|_| "Configuração de automações inválida.".to_owned())?;
                config.validate()?;
                Ok(config)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AutomationConfig::default()),
            Err(_) => Err("Não foi possível ler o arquivo de automações.".into()),
        }
    }

    pub fn save(&self, config: &AutomationConfig) -> Result<(), String> {
        config.validate()?;
        let parent = self
            .path
            .parent()
            .ok_or("Pasta de automações inválida.")?;
        fs::create_dir_all(parent)
            .map_err(|_| "Não foi possível criar a pasta de automações.".to_owned())?;
        let bytes = serde_json::to_vec_pretty(config)
            .map_err(|_| "Não foi possível serializar automações.".to_owned())?;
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

#[cfg(target_os = "windows")]
fn sync_windows_autostart(enabled: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let value_name = "SyncSystem";
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|_| "Não foi possível localizar o executável do app.".to_owned())?;
        let cmd_val = format!("\"{}\"", exe.display());
        let out = std::process::Command::new("reg")
            .args(["add", key, "/v", value_name, "/t", "REG_SZ", "/d", &cmd_val, "/f"])
            .creation_flags(0x08000000)
            .output()
            .map_err(|_| "Falha ao configurar inicialização no Windows.".to_owned())?;
        if !out.status.success() {
            return Err("O Windows recusou registrar a inicialização automática.".into());
        }
    } else {
        let _ = std::process::Command::new("reg")
            .args(["delete", key, "/v", value_name, "/f"])
            .creation_flags(0x08000000)
            .output();
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn sync_windows_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}

fn execute_step(
    app: &AppHandle,
    step: &AutomationStep,
    allow_destructive: bool,
) -> Result<String, String> {
    let settings_store = app.state::<SettingsStore>();
    let games_store = app.state::<GamesStore>();

    match step {
        AutomationStep::SetLed { on } => {
            #[cfg(feature = "lighting-tuya")]
            {
                let status = crate::tuya::set_power_blocking(*on)?;
                Ok(if status.on == Some(*on) {
                    format!("LED {}", if *on { "ligado" } else { "desligado" })
                } else {
                    format!("LED acionado ({})", if *on { "ligar" } else { "desligar" })
                })
            }
            #[cfg(not(feature = "lighting-tuya"))]
            {
                let _ = on;
                Err("Módulo LED Tuya desativado nesta compilação.".into())
            }
        }
        AutomationStep::WakePs5 => {
            let settings = settings_store.load()?;
            let target = settings
                .ps5_target
                .ok_or("PS5 não configurado em Dispositivos.")?;
            ps5::wake(&target.ip)?;
            Ok("Sinal enviado ao PS5".into())
        }
        AutomationStep::OpenRemotePlay => {
            apps::launch_remote_play()?;
            Ok("Remote Play aberto".into())
        }
        AutomationStep::WakeGamerPc => {
            let settings = settings_store.load()?;
            let target = settings
                .wake_target
                .ok_or("Destino Wake-on-LAN não configurado.")?;
            power::wake(&target.mac, &target.broadcast)?;
            Ok("Wake-on-LAN enviado".into())
        }
        AutomationStep::OpenSunshinePanel => {
            let settings = settings_store.load()?;
            sunshine::open_panel(app, settings.sunshine_port)?;
            Ok("Painel Sunshine aberto".into())
        }
        AutomationStep::LaunchGame { game_id } => {
            games::launch_game_by_id(app, &games_store, game_id)
        }
        AutomationStep::SetFocusMode { enabled } => {
            let _ = app.emit("automation:focus", *enabled);
            Ok(format!(
                "Modo foco {}",
                if *enabled { "ativado" } else { "desativado" }
            ))
        }
        AutomationStep::Delay { seconds } => {
            std::thread::sleep(Duration::from_secs((*seconds).min(300) as u64));
            Ok(format!("Aguardou {seconds}s"))
        }
        AutomationStep::ShutdownLocalPc => {
            if !allow_destructive {
                return Err("Desligamento bloqueado em disparo automático sem confirmação.".into());
            }
            power::shutdown_local(true)?;
            Ok("Desligamento solicitado".into())
        }
    }
}

pub fn run_rule_blocking(
    app: &AppHandle,
    rule: &AutomationRule,
    trigger_label: &str,
    allow_destructive: bool,
) -> AutomationLogEntry {
    let mut notes = Vec::new();
    let mut ok = true;

    for step in &rule.steps {
        match execute_step(app, step, allow_destructive) {
            Ok(msg) => notes.push(msg),
            Err(err) => {
                ok = false;
                notes.push(format!("Erro: {err}"));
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
        summary: notes.join(" · "),
    };
    app.state::<AutomationStore>().push_log(entry.clone());
    let _ = app.emit("automation:log", &entry);
    entry
}

#[cfg(target_os = "windows")]
fn local_date_time() -> (u16, u16, u16, u8, u8) {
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
    (st.year, st.month, st.day, st.hour as u8, st.minute as u8)
}

#[cfg(not(target_os = "windows"))]
fn local_date_time() -> (u16, u16, u16, u8, u8) {
    (1970, 1, 1, 0, 0)
}

pub fn start_automation_loop(app: AppHandle) {
    std::thread::spawn(move || {
        // Run startup rules shortly after window setup.
        std::thread::sleep(Duration::from_secs(2));
        if let Ok(cfg) = app.state::<AutomationStore>().load() {
            if cfg.enabled {
                let allow = !cfg.confirm_destructive;
                for rule in cfg
                    .rules
                    .iter()
                    .filter(|r| r.enabled && r.trigger == Trigger::AppStartup)
                {
                    run_rule_blocking(&app, rule, "Ao iniciar", allow);
                }
            }
        }

        let mut prev_processes: Option<HashSet<String>> = None;
        let mut prev_sunshine_busy: Option<bool> = None;
        let mut last_schedule_key: HashMap<String, String> = HashMap::new();

        loop {
            let cfg = match app.state::<AutomationStore>().load() {
                Ok(c) => c,
                Err(_) => {
                    std::thread::sleep(Duration::from_secs(15));
                    continue;
                }
            };
            let sleep_secs = cfg.poll_interval_secs.clamp(5, 300);

            let has_auto = cfg.enabled
                && cfg.rules.iter().any(|r| {
                    r.enabled && !matches!(r.trigger, Trigger::Manual | Trigger::AppStartup)
                });
            if !has_auto {
                std::thread::sleep(Duration::from_secs(sleep_secs));
                continue;
            }

            let needs_proc = cfg.rules.iter().any(|r| {
                r.enabled
                    && matches!(
                        r.trigger,
                        Trigger::GameStarted { .. } | Trigger::GameStopped { .. }
                    )
            });
            let needs_sunshine = cfg.rules.iter().any(|r| {
                r.enabled && matches!(r.trigger, Trigger::SunshineBusy | Trigger::SunshineFree)
            });
            let needs_schedule = cfg
                .rules
                .iter()
                .any(|r| r.enabled && matches!(r.trigger, Trigger::Schedule { .. }));

            let mut to_run: Vec<(AutomationRule, &'static str)> = Vec::new();

            if needs_proc {
                let current = games::running_process_names();
                if let Some(prev) = &prev_processes {
                    for rule in cfg.rules.iter().filter(|r| r.enabled) {
                        match &rule.trigger {
                            Trigger::GameStarted { process_name } => {
                                let needle = process_name.trim().to_ascii_lowercase();
                                if !prev.contains(&needle) && current.contains(&needle) {
                                    to_run.push((rule.clone(), "Jogo iniciado"));
                                }
                            }
                            Trigger::GameStopped { process_name } => {
                                let needle = process_name.trim().to_ascii_lowercase();
                                if prev.contains(&needle) && !current.contains(&needle) {
                                    to_run.push((rule.clone(), "Jogo encerrado"));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                prev_processes = Some(current);
            } else {
                prev_processes = None;
            }

            if needs_sunshine {
                let port = app
                    .state::<SettingsStore>()
                    .load()
                    .map(|s| s.sunshine_port)
                    .unwrap_or(47989);
                let busy = sunshine::probe_busy(port);
                if let (Some(was), Some(now)) = (prev_sunshine_busy, busy) {
                    if !was && now {
                        for rule in cfg
                            .rules
                            .iter()
                            .filter(|r| r.enabled && r.trigger == Trigger::SunshineBusy)
                        {
                            to_run.push((rule.clone(), "Sunshine conectado"));
                        }
                    } else if was && !now {
                        for rule in cfg
                            .rules
                            .iter()
                            .filter(|r| r.enabled && r.trigger == Trigger::SunshineFree)
                        {
                            to_run.push((rule.clone(), "Sunshine livre"));
                        }
                    }
                }
                if busy.is_some() {
                    prev_sunshine_busy = busy;
                }
            } else {
                prev_sunshine_busy = None;
            }

            if needs_schedule {
                let (y, m, d, hour, minute) = local_date_time();
                let key = format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}");
                for rule in cfg.rules.iter().filter(|r| r.enabled) {
                    if let Trigger::Schedule {
                        hour: target_h,
                        minute: target_m,
                    } = rule.trigger
                    {
                        if hour == target_h
                            && minute == target_m
                            && last_schedule_key.get(&rule.id).map(String::as_str) != Some(&key)
                        {
                            last_schedule_key.insert(rule.id.clone(), key.clone());
                            to_run.push((rule.clone(), "Horário agendado"));
                        }
                    }
                }
            }

            let allow_destructive = !cfg.confirm_destructive;
            for (rule, label) in to_run {
                run_rule_blocking(&app, &rule, label, allow_destructive);
            }

            std::thread::sleep(Duration::from_secs(sleep_secs));
        }
    });
}

#[tauri::command]
pub fn automation_config(store: State<'_, AutomationStore>) -> Result<AutomationConfig, String> {
    store.load()
}

#[tauri::command]
pub fn save_automation_config(
    store: State<'_, AutomationStore>,
    config: AutomationConfig,
) -> Result<(), String> {
    config.validate()?;
    sync_windows_autostart(config.launch_on_startup)?;
    store.save(&config)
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
            steps: vec![AutomationStep::SetLed { on: true }],
        });
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn default_config_roundtrips_json() {
        let dir = tempfile::tempdir().unwrap();
        let store = AutomationStore::new(dir.path().join("automations.json"));
        let loaded = store.load().unwrap();
        assert_eq!(loaded.rules.len(), 3);
        store.save(&loaded).unwrap();
        let reloaded = store.load().unwrap();
        assert_eq!(reloaded.rules[0].name, "Modo PS5");
    }
}
