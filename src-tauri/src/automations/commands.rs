//! Comandos da tela de Automações. A tela mostra e pede; quem valida e autoriza é este lado.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{
    engine::{Engine, Preview, Question, Running, Skipped},
    history::RunEntry,
    rules::{Condition, Draft, FileRef, Rule, Step, Trigger},
    store::{File, PreservedView},
    Automations,
};
use crate::integrations::surroundings::{self, Place};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RuleView {
    id: String,
    name: String,
    enabled: bool,
    trigger: Trigger,
    conditions: Vec<Vec<Condition>>,
    steps: Vec<Step>,
    per_hour: u16,
    /// Identifica o conteúdo mostrado, para autorizar só o que a pessoa viu.
    digest: String,
    sensitive: Vec<usize>,
    missing: Vec<usize>,
    skipped: Option<Skipped>,
}

/// Nome de algo que a regra usa. O caminho e a chave da rede ficam no backend.
#[derive(Serialize)]
struct Named {
    id: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Overview {
    enabled: bool,
    poll_secs: u64,
    retention_days: u16,
    rules: Vec<RuleView>,
    preserved: Vec<PreservedView>,
    networks: Vec<Named>,
    applications: Vec<Named>,
    running: Vec<Running>,
    can_shut_down: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Live {
    running: Vec<Running>,
    questions: Vec<Question>,
}

#[derive(Serialize)]
pub(crate) struct ChosenFile {
    file: FileRef,
    name: String,
}

fn view(engine: &Engine, file: File) -> Overview {
    let mut skipped = engine.skipped();
    let rule = |rule: Rule| RuleView {
        digest: rule.digest(),
        sensitive: rule.sensitive().into_iter().collect(),
        missing: rule.missing(),
        skipped: skipped.remove(&rule.id),
        id: rule.id,
        name: rule.name,
        enabled: rule.enabled,
        trigger: rule.trigger,
        conditions: rule.conditions,
        steps: rule.steps,
        per_hour: rule.per_hour,
    };
    Overview {
        enabled: file.enabled,
        poll_secs: file.poll_secs,
        retention_days: file.retention_days,
        rules: file.rules.into_iter().map(rule).collect(),
        preserved: file.preserved.iter().map(|item| item.view()).collect(),
        networks: file
            .networks
            .into_iter()
            .map(|item| Named {
                id: item.id,
                name: item.name,
            })
            .collect(),
        applications: file
            .applications
            .into_iter()
            .map(|item| Named {
                id: item.id,
                name: item.name,
            })
            .collect(),
        running: engine.running(),
        can_shut_down: cfg!(windows),
    }
}

async fn call<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Arc<Engine>, &AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app.state::<Automations>().0, &app))
        .await
        .unwrap_or_else(|_| Err("As automações não responderam. Tente de novo.".into()))
}

/// Uma mudança nas regras. `stop` é a regra que precisa parar se estiver rodando.
async fn change(
    window: &WebviewWindow,
    run: impl FnOnce(&Engine) -> Result<(), String> + Send + 'static,
) -> Result<Overview, String> {
    call(window, move |engine, app| {
        run(engine)?;
        super::announce(app);
        Ok(view(engine, engine.store.read()?))
    })
    .await
}

fn confirm(confirmed: bool) -> Result<(), String> {
    confirmed
        .then_some(())
        .ok_or_else(|| "Confirme antes de continuar.".into())
}

#[tauri::command]
pub(crate) async fn automations_overview(window: WebviewWindow) -> Result<Overview, String> {
    call(&window, |engine, _| Ok(view(engine, engine.store.read()?))).await
}

#[tauri::command]
pub(crate) async fn automations_live(window: WebviewWindow) -> Result<Live, String> {
    call(&window, |engine, _| {
        Ok(Live {
            running: engine.running(),
            questions: engine.questions(),
        })
    })
    .await
}

/// Devolve o ID, para a tela pedir a autorização da regra que acabou de guardar.
#[tauri::command]
pub(crate) async fn automation_save(window: WebviewWindow, draft: Draft) -> Result<String, String> {
    call(&window, move |engine, app| {
        let rule = engine.store.save(draft)?;
        engine.stop(Some(&rule.id));
        super::announce(app);
        Ok(rule.id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn automation_enable(
    window: WebviewWindow,
    id: String,
    enabled: bool,
) -> Result<Overview, String> {
    change(&window, move |engine| {
        engine.store.enable(&id, enabled)?;
        if !enabled {
            engine.stop(Some(&id));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn automation_authorize(
    window: WebviewWindow,
    id: String,
    digest: String,
    confirmed: bool,
) -> Result<Overview, String> {
    confirm(confirmed)?;
    change(&window, move |engine| engine.store.authorize(&id, &digest)).await
}

#[tauri::command]
pub(crate) async fn automation_remove(
    window: WebviewWindow,
    id: String,
    confirmed: bool,
) -> Result<Overview, String> {
    confirm(confirmed)?;
    change(&window, move |engine| {
        engine.store.remove(&id)?;
        engine.stop(Some(&id));
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn automation_discard(
    window: WebviewWindow,
    id: String,
    confirmed: bool,
) -> Result<Overview, String> {
    confirm(confirmed)?;
    change(&window, move |engine| engine.store.discard(&id)).await
}

#[tauri::command]
pub(crate) async fn automation_preferences(
    window: WebviewWindow,
    enabled: bool,
    poll_secs: u64,
    retention_days: u16,
) -> Result<Overview, String> {
    change(&window, move |engine| {
        engine
            .store
            .preferences(enabled, poll_secs, retention_days)?;
        if !enabled {
            engine.stop(None);
        }
        Ok(())
    })
    .await
}

/// Mostra o que aconteceria, sem executar nem guardar nada.
#[tauri::command]
pub(crate) async fn automation_preview(
    window: WebviewWindow,
    draft: Draft,
) -> Result<Preview, String> {
    call(&window, move |engine, _| {
        Ok(engine.preview(&draft.into_rule("previa".into())?))
    })
    .await
}

#[tauri::command]
pub(crate) async fn automation_run(
    window: WebviewWindow,
    id: String,
    confirmed: bool,
) -> Result<(), String> {
    call(&window, move |engine, _| engine.run_now(&id, confirmed)).await
}

#[tauri::command]
pub(crate) async fn automation_cancel(window: WebviewWindow, run: String) -> Result<(), String> {
    call(&window, move |engine, _| engine.cancel(&run)).await
}

#[tauri::command]
pub(crate) async fn automation_answer(
    window: WebviewWindow,
    id: String,
    accept: bool,
) -> Result<(), String> {
    call(&window, move |engine, _| engine.answer(&id, accept)).await
}

#[tauri::command]
pub(crate) async fn automation_history(window: WebviewWindow) -> Result<Vec<RunEntry>, String> {
    call(&window, |engine, _| {
        engine
            .history
            .recent(50)
            .map_err(|_| "O histórico das automações está indisponível.".into())
    })
    .await
}

#[tauri::command]
pub(crate) async fn clear_automation_history(
    window: WebviewWindow,
    confirmed: bool,
) -> Result<(), String> {
    confirm(confirmed)?;
    call(&window, |engine, _| {
        engine
            .history
            .clear()
            .map_err(|_| "O histórico não pôde ser apagado. Tente de novo.".into())
    })
    .await
}

/// Guarda a rede em uso agora, pelo roteador dela.
#[tauri::command]
pub(crate) async fn automation_add_network(
    window: WebviewWindow,
    name: String,
) -> Result<Overview, String> {
    change(&window, move |engine| match surroundings::place() {
        Place::At(key) => engine.store.add_network(&name, key),
        Place::Nowhere => Err("Este computador não está conectado a uma rede agora.".into()),
        Place::Unknown => {
            Err("O roteador desta rede não pôde ser reconhecido. Desligue a VPN, se houver, e tente de novo.".into())
        }
    })
    .await
}

#[tauri::command]
pub(crate) async fn automation_remove_network(
    window: WebviewWindow,
    id: String,
) -> Result<Overview, String> {
    change(&window, move |engine| engine.store.remove_network(&id)).await
}

/// Abre o seletor do sistema. O caminho escolhido fica no backend, e a tela recebe só o ID.
#[tauri::command]
pub(crate) async fn automation_pick_application(
    window: WebviewWindow,
) -> Result<Option<String>, String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        use tauri_plugin_dialog::DialogExt;
        let parent = window.clone();
        call(&window, move |engine, app| {
            let mut picker = app
                .dialog()
                .file()
                .set_title(crate::core::language::tr("Escolher um aplicativo"))
                .add_filter(crate::core::language::tr("Aplicativos"), super::PROGRAMS)
                .set_parent(&parent);
            if cfg!(target_os = "macos") {
                picker = picker.set_directory("/Applications");
            }
            let Some(path) = picker.blocking_pick_file() else { return Ok(None) };
            let path = path.into_path().map_err(|_| "Este aplicativo não pode ser usado.")?;
            let name = path.file_stem().and_then(|name| name.to_str()).map(str::to_owned);
            match name.filter(|_| super::program(&path)) {
                Some(name) => {
                    let id = engine.store.add_application(name, path)?;
                    super::announce(app);
                    Ok(Some(id))
                }
                None => Err("Escolha um aplicativo instalado neste computador. Roteiros e comandos não são aceitos.".into()),
            }
        })
        .await
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = window;
        Err("Indisponível neste sistema.".into())
    }
}

/// Escolhe um arquivo para enviar, dentro de uma pasta com busca autorizada.
#[tauri::command]
pub(crate) async fn automation_pick_file(
    window: WebviewWindow,
) -> Result<Option<ChosenFile>, String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        use crate::memory::service::MemoryService;
        use tauri_plugin_dialog::DialogExt;
        let parent = window.clone();
        call(&window, move |_, app| {
            let picker = app
                .dialog()
                .file()
                .set_title(crate::core::language::tr("Escolher o arquivo a enviar"))
                .set_parent(&parent);
            let Some(path) = picker.blocking_pick_file() else {
                return Ok(None);
            };
            let path = path
                .into_path()
                .map_err(|_| "Este arquivo não pode ser usado.")?;
            let (folder, relative) = app.state::<MemoryService>().locate_file(&path).map_err(|_| {
                "Escolha um arquivo de uma pasta com busca autorizada. As pastas ficam em Memória."
            })?;
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            Ok(Some(ChosenFile {
                file: FileRef {
                    folder,
                    path: relative,
                },
                name,
            }))
        })
        .await
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = window;
        Err("Indisponível neste sistema.".into())
    }
}
