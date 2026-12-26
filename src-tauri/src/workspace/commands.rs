//! Comandos da tela do Workspace. Pastas e aplicativos vêm só do seletor do sistema, e nada que
//! outro computador informou é aberto sem a pessoa escolher aqui.

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use super::{
    held, now, store,
    sync::Pick,
    view::{Details, GitView, Overview},
    wire, Problem, Refusal, Workspace,
};
use crate::{
    automations,
    core::actions::ActionCore,
    memory::{
        self,
        project_git::{self, remote::Route},
    },
};

async fn call<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Workspace, &AppHandle) -> Result<T, Problem> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app.state::<Workspace>(), &app))
        .await
        .map_err(|_| "O Workspace não respondeu. Tente de novo.".to_owned())?
        .map_err(|problem| problem.explain().into())
}

#[tauri::command]
pub(crate) async fn workspace_overview(window: WebviewWindow) -> Result<Overview, String> {
    call(&window, |workspace, _| workspace.overview()).await
}

#[tauri::command]
pub(crate) async fn workspace_details(
    window: WebviewWindow,
    id: String,
) -> Result<Details, String> {
    call(&window, move |workspace, _| workspace.details(&id)).await
}

fn pick(
    window: &WebviewWindow,
    app: &AppHandle,
    title: &str,
) -> Result<Option<std::path::PathBuf>, Problem> {
    let mut picker = app
        .dialog()
        .file()
        .set_title(crate::core::language::tr(title))
        .set_parent(window);
    if let Ok(home) = app.path().home_dir() {
        picker = picker.set_directory(home);
    }
    picker
        .blocking_pick_folder()
        .map(|path| {
            path.into_path()
                .map_err(|_| Problem::Folder(Refusal::Unavailable))
        })
        .transpose()
}

/// Vazio quando a pessoa fecha o seletor sem escolher.
#[tauri::command]
pub(crate) async fn workspace_add(window: WebviewWindow) -> Result<Option<String>, String> {
    let parent = window.clone();
    call(&window, move |workspace, app| {
        pick(&parent, app, "Escolher a pasta do projeto")?
            .map(|path| workspace.add(&path, None))
            .transpose()
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_join(
    window: WebviewWindow,
    peer: String,
    id: String,
) -> Result<bool, String> {
    let parent = window.clone();
    call(&window, move |workspace, app| {
        let title = "Escolher onde este projeto fica neste computador";
        let Some(path) = pick(&parent, app, title)? else {
            return Ok(false);
        };
        workspace.join(&peer, &id, &path).map(|()| true)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_remove(window: WebviewWindow, id: String) -> Result<(), String> {
    call(&window, move |workspace, _| workspace.remove(&id)).await
}

#[tauri::command]
pub(crate) async fn workspace_save(
    window: WebviewWindow,
    id: String,
    name: String,
    note: Option<String>,
    editor: bool,
    largest: u64,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.change(&id, |space| {
            space.name = name.trim().to_owned();
            space.note = note
                .map(|note| note.trim().to_owned())
                .filter(|note| !note.is_empty());
            space.editor = editor;
            space.largest = largest;
            Ok(())
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_pause(
    window: WebviewWindow,
    id: String,
    paused: bool,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.change(&id, |space| {
            space.paused = paused;
            Ok(())
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_share(
    window: WebviewWindow,
    id: String,
    peer: String,
    sends: bool,
    receives: bool,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.share(&id, &peer, sends, receives)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_unshare(
    window: WebviewWindow,
    id: String,
    peer: String,
) -> Result<(), String> {
    call(&window, move |workspace, _| workspace.unshare(&id, &peer)).await
}

#[tauri::command]
pub(crate) async fn workspace_begin(
    window: WebviewWindow,
    id: String,
    peer: String,
) -> Result<(), String> {
    call(&window, move |workspace, _| workspace.begin(&id, &peer)).await
}

#[tauri::command]
pub(crate) async fn workspace_sync_now(window: WebviewWindow, id: String) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.space(&id)?;
        workspace.hurry(&id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_exclude(
    window: WebviewWindow,
    id: String,
    path: String,
    excluded: bool,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.exclude(&id, &path, excluded)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_allow(
    window: WebviewWindow,
    id: String,
    path: String,
    allowed: bool,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.allow(&id, &path, allowed)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_resolve(
    window: WebviewWindow,
    conflict: String,
    pick: Pick,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.resolve(&conflict, pick)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_settle_missing(
    window: WebviewWindow,
    id: String,
    delete: bool,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.settle_missing(&id, delete)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_settle_deletions(
    window: WebviewWindow,
    id: String,
    peer: String,
    set: String,
    delete: bool,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        workspace.settle_deletions(&id, &peer, &set, delete)
    })
    .await
}

/// O caminho, dentro do workspace, em que o arquivo voltou.
#[tauri::command]
pub(crate) async fn workspace_restore(
    window: WebviewWindow,
    kept: String,
) -> Result<String, String> {
    call(&window, move |workspace, _| workspace.restore(&kept)).await
}

#[tauri::command]
pub(crate) async fn workspace_forget_kept(
    window: WebviewWindow,
    kept: String,
) -> Result<(), String> {
    call(&window, move |workspace, _| workspace.forget_kept(&kept)).await
}

/// Mostra a versão guardada de um conflito no Finder ou no Explorador, sem abrir.
#[tauri::command]
pub(crate) async fn workspace_reveal(
    window: WebviewWindow,
    conflict: String,
) -> Result<(), String> {
    call(&window, move |workspace, app| {
        let clash = store::conflict(&*workspace.db()?, &conflict)?.ok_or(Problem::NotFound)?;
        let ground = workspace.ground(&workspace.space(&clash.space)?)?;
        if !ground.has_kept(&clash.id, &clash.theirs.path) {
            return Err(Problem::NotFound);
        }
        app.opener()
            .reveal_item_in_dir(ground.kept(&clash.id, &clash.theirs.path))
            .map_err(|_| Problem::NotFound)
    })
    .await
}

fn open_folder(
    workspace: &Workspace,
    app: &AppHandle,
    id: &str,
    editor: bool,
) -> Result<(), Problem> {
    let space = workspace.space(id)?;
    workspace.ground(&space)?;
    if editor {
        return memory::commands::vscode(app, &space.root.path).map_err(|_| Problem::NoEditor);
    }
    app.opener()
        .open_path(project_git::display_path(&space.root.path), None::<&str>)
        .map_err(|_| Problem::Folder(Refusal::Unavailable))
}

fn open_item(app: &AppHandle, item: &store::Shelved) -> Result<(), Problem> {
    let opened = match item.kind.as_str() {
        "application" if automations::program(item.value.as_ref()) => {
            app.opener().open_path(&item.value, None::<&str>)
        }
        "link" if wire::valid_url(&item.value) => app.opener().open_url(&item.value, None::<&str>),
        _ => return Err(Problem::NotFound),
    };
    opened.map_err(|_| Problem::NotFound)
}

/// O que foi pedido ao sistema. Nada disso confirma que o programa abriu.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reopened {
    asked: u32,
    failed: Vec<String>,
}

/// Reabre a sessão: a pasta ou o editor, e os aplicativos e páginas escolhidos neste computador.
#[tauri::command]
pub(crate) async fn workspace_reopen(
    window: WebviewWindow,
    id: String,
) -> Result<Reopened, String> {
    call(&window, move |workspace, app| {
        let space = workspace.space(&id)?;
        open_folder(workspace, app, &id, space.editor)?;
        let mut done = Reopened {
            asked: 1,
            failed: Vec::new(),
        };
        let shelf = store::shelf(&*workspace.db()?, &id)?;
        for item in shelf {
            match open_item(app, &item) {
                Ok(()) => done.asked += 1,
                Err(_) => done.failed.push(item.label),
            }
        }
        Ok(done)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_open(
    window: WebviewWindow,
    id: String,
    editor: bool,
    item: Option<String>,
) -> Result<(), String> {
    call(&window, move |workspace, app| {
        let Some(item) = item else {
            return open_folder(workspace, app, &id, editor);
        };
        let shelf = store::shelf(&*workspace.db()?, &id)?;
        let item = shelf
            .iter()
            .find(|known| known.id == item)
            .ok_or(Problem::NotFound)?;
        open_item(app, item)
    })
    .await
}

fn add_link(workspace: &Workspace, id: &str, link: &wire::Link) -> Result<(), Problem> {
    workspace.space(id)?;
    let db = workspace.db()?;
    if !link.valid() || store::page_links(&db, id)?.len() >= wire::LINKS {
        return Err(Problem::Invalid);
    }
    store::shelve(&db, id, "link", &link.label, &link.url)?;
    drop(db);
    held(&workspace.0.contexts).remove(id);
    (workspace.0.changed)();
    Ok(())
}

#[tauri::command]
pub(crate) async fn workspace_add_link(
    window: WebviewWindow,
    id: String,
    label: String,
    url: String,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        let link = wire::Link {
            label: label.trim().to_owned(),
            url: url.trim().to_owned(),
        };
        add_link(workspace, &id, &link)
    })
    .await
}

/// Traz para cá uma página que outro computador mostrou. A tela diz qual, e o endereço vem do
/// que foi guardado aqui.
#[tauri::command]
pub(crate) async fn workspace_adopt_link(
    window: WebviewWindow,
    id: String,
    peer: String,
    url: String,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        let offer = workspace.offered(&peer, &id)?;
        let link = offer
            .context
            .links
            .iter()
            .find(|link| link.url == url)
            .ok_or(Problem::NotFound)?;
        add_link(workspace, &id, link)
    })
    .await
}

/// Falso quando a pessoa fecha o seletor sem escolher.
#[tauri::command]
pub(crate) async fn workspace_add_application(
    window: WebviewWindow,
    id: String,
) -> Result<bool, String> {
    let parent = window.clone();
    call(&window, move |workspace, app| {
        workspace.space(&id)?;
        let mut picker = app
            .dialog()
            .file()
            .set_title(crate::core::language::tr("Escolher um aplicativo"))
            .add_filter(
                crate::core::language::tr("Aplicativos"),
                automations::PROGRAMS,
            )
            .set_parent(&parent);
        if cfg!(target_os = "macos") {
            picker = picker.set_directory("/Applications");
        }
        let Some(path) = picker.blocking_pick_file() else {
            return Ok(false);
        };
        let path = path.into_path().map_err(|_| Problem::Invalid)?;
        let label = path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|name| wire::valid_name(name) && automations::program(&path))
            .ok_or(Problem::Invalid)?;
        let db = workspace.db()?;
        let used = store::shelf(&db, &id)?;
        if used
            .iter()
            .filter(|item| item.kind == "application")
            .count()
            >= wire::LINKS
        {
            return Err(Problem::Invalid);
        }
        store::shelve(&db, &id, "application", label, &path.to_string_lossy())?;
        drop(db);
        (workspace.0.changed)();
        Ok(true)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_unshelve(
    window: WebviewWindow,
    id: String,
    item: String,
) -> Result<(), String> {
    call(&window, move |workspace, _| {
        let removed = store::unshelve(&*workspace.db()?, &id, &item)?;
        held(&workspace.0.contexts).remove(&id);
        (workspace.0.changed)();
        removed.then_some(()).ok_or(Problem::NotFound)
    })
    .await
}

#[tauri::command]
pub(crate) async fn workspace_git(
    window: WebviewWindow,
    id: String,
) -> Result<Option<GitView>, String> {
    call(&window, move |workspace, _| workspace.git(&id)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RouteView {
    branch: String,
    host: String,
    /// Muda se o destino mudar, e aí a confirmação não vale mais.
    token: String,
}

fn token(route: &Route) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, format!("{route:?}").as_bytes());
    digest.as_ref()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Para onde o Git enviaria, para a pessoa conferir antes.
#[tauri::command]
pub(crate) async fn workspace_git_route(
    window: WebviewWindow,
    id: String,
) -> Result<RouteView, String> {
    call(&window, move |workspace, _| {
        let route = workspace.route(&id)?;
        Ok(RouteView {
            token: token(&route),
            branch: route.branch,
            host: route.host,
        })
    })
    .await
}

/// Busca ou envia, com a confirmação do destino que a pessoa viu.
#[tauri::command]
pub(crate) async fn workspace_git_run(
    window: WebviewWindow,
    id: String,
    token: String,
    push: bool,
) -> Result<(), String> {
    call(&window, move |workspace, app| {
        let route = workspace.route(&id)?;
        if self::token(&route) != token {
            return Err(Problem::Undecided);
        }
        let audit = &app.state::<ActionCore>().audit;
        let name = if push { "git_push" } else { "git_fetch" };
        let record = audit
            .begin(name, "interface", now())
            .map_err(|_| Problem::Audit)?;
        let result = workspace.exchange_git(&id, &route, push);
        let _ = audit.finish(
            record,
            if result.is_ok() {
                "completed"
            } else {
                "failed"
            },
        );
        result
    })
    .await
}
