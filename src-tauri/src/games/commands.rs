//! Comandos da Biblioteca. Um caminho vem só do seletor do sistema, e a chave da Steam entra
//! por aqui uma vez e nunca volta para a tela.

use std::{io, time::Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use zeroize::Zeroizing;

use super::{
    account::Web,
    library::View,
    trip::{Refusal, Road, Trip, Via},
    Answer, Games, Problem,
};
use crate::{
    connect::{self, Connect, GamesPeer},
    core::{
        actions::{
            commands::{from_window, run as act},
            Action, Authority, Cancel, Failure,
        },
        settings::SettingsStore,
    },
    remote_computers,
};

const KEY_PAGE: &str = "https://steamcommunity.com/dev/apikey";

async fn call<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Games, &AppHandle) -> Answer<T> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || run(&app.state::<Games>(), &app))
        .await
        .map_err(|_| "A Biblioteca não respondeu. Tente de novo.".to_owned())?
        .map_err(|problem| problem.explain().into())
}

fn view(games: &Games, app: &AppHandle, fresh: bool) -> Answer<View> {
    let paired = connect::service(app)
        .and_then(|connect| connect.games_peers().ok())
        .map(|peers| {
            peers
                .into_iter()
                .map(|peer| peer.fingerprint)
                .collect::<Vec<_>>()
        });
    games.view(fresh, paired.as_deref())
}

/// `fresh` lê as plataformas de novo.
#[tauri::command]
pub(crate) async fn games_library(window: WebviewWindow, fresh: bool) -> Result<View, String> {
    call(&window, move |games, app| view(games, app, fresh)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    id: String,
    name: String,
    process_name: Option<String>,
}

/// Só o que as automações precisam para escolher um jogo.
#[tauri::command]
pub(crate) async fn games_catalog(window: WebviewWindow) -> Result<Vec<Entry>, String> {
    call(&window, |games, _| {
        Ok(games
            .list()?
            .into_iter()
            .map(|game| Entry {
                id: game.id,
                name: game.name,
                process_name: game.process,
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub(crate) async fn launch_game(window: WebviewWindow, game_id: String) -> Result<String, Failure> {
    from_window(&window, Action::LaunchGame { game: game_id }, false)
        .await
        .map(|outcome| outcome.message)
}

#[tauri::command]
pub(crate) async fn games_favorite(
    window: WebviewWindow,
    title: String,
    on: bool,
) -> Result<(), String> {
    call(&window, move |games, _| games.favorite(&title, on)).await
}

/// Falso quando a pessoa fecha o seletor sem escolher.
#[tauri::command]
pub(crate) async fn games_add_folder(window: WebviewWindow) -> Result<bool, String> {
    let parent = window.clone();
    call(&window, move |games, app| {
        let picked = app
            .dialog()
            .file()
            .set_title(crate::core::language::tr("Escolher uma pasta de jogos"))
            .set_parent(&parent)
            .blocking_pick_folder();
        let Some(path) = picked else {
            return Ok(false);
        };
        let path = path.into_path().map_err(|_| Problem::Folder)?;
        games.add_folder(&path).map(|()| true)
    })
    .await
}

#[tauri::command]
pub(crate) async fn games_remove_folder(
    window: WebviewWindow,
    folder: String,
) -> Result<(), String> {
    call(&window, move |games, _| games.remove_folder(&folder)).await
}

/// Escolhe o arquivo e cadastra o jogo com o nome dado, ou com o do arquivo.
#[tauri::command]
pub(crate) async fn games_add_game(
    window: WebviewWindow,
    name: String,
    args: String,
) -> Result<bool, String> {
    let parent = window.clone();
    call(&window, move |games, app| {
        let dialog = app
            .dialog()
            .file()
            .set_title(crate::core::language::tr("Escolher um jogo"))
            .set_parent(&parent);
        let dialog = if cfg!(target_os = "macos") {
            dialog
                .add_filter(crate::core::language::tr("Aplicativos"), &["app"])
                .set_directory("/Applications")
        } else {
            dialog.add_filter(
                crate::core::language::tr("Jogos e atalhos"),
                &["exe", "lnk", "url"],
            )
        };
        let Some(path) = dialog.blocking_pick_file() else {
            return Ok(false);
        };
        let path = path.into_path().map_err(|_| Problem::Kind)?;
        let file = path.file_stem().and_then(|name| name.to_str());
        let name = if name.trim().is_empty() {
            file.unwrap_or_default()
        } else {
            &name
        };
        games.add_game(name, &path, &args).map(|()| true)
    })
    .await
}

#[tauri::command]
pub(crate) async fn games_remove_game(window: WebviewWindow, id: String) -> Result<(), String> {
    call(&window, move |games, _| games.remove_game(&id)).await
}

#[tauri::command]
pub(crate) async fn games_set_apart(
    window: WebviewWindow,
    id: String,
    apart: bool,
) -> Result<(), String> {
    call(&window, move |games, _| games.set_apart(&id, apart)).await
}

#[tauri::command]
pub(crate) async fn games_measure_size(window: WebviewWindow, id: String) -> Result<u64, String> {
    call(&window, move |games, _| games.measure_size(&id)).await
}

#[tauri::command]
pub(crate) async fn games_save_collection(
    window: WebviewWindow,
    id: Option<String>,
    name: String,
) -> Result<String, String> {
    call(&window, move |games, _| {
        games.save_collection(id.as_deref(), &name)
    })
    .await
}

#[tauri::command]
pub(crate) async fn games_remove_collection(
    window: WebviewWindow,
    id: String,
) -> Result<(), String> {
    call(&window, move |games, _| games.remove_collection(&id)).await
}

#[tauri::command]
pub(crate) async fn games_collect(
    window: WebviewWindow,
    collection: String,
    title: String,
    on: bool,
) -> Result<(), String> {
    call(&window, move |games, _| {
        games.collect(&collection, &title, on)
    })
    .await
}

#[tauri::command]
pub(crate) async fn games_set_measuring(window: WebviewWindow, on: bool) -> Result<(), String> {
    call(&window, move |games, _| games.set_measuring(on)).await
}

#[tauri::command]
pub(crate) async fn games_clear_measured(window: WebviewWindow) -> Result<(), String> {
    call(&window, |games, _| games.clear_measured()).await
}

#[tauri::command]
pub(crate) async fn games_steam_connect(
    window: WebviewWindow,
    key: String,
    account: String,
    consent: bool,
) -> Result<(), String> {
    let key = Zeroizing::new(key);
    if !consent {
        return Err("Confirme que o SYNC pode consultar a sua conta Steam.".into());
    }
    call(&window, move |games, _| {
        games.connect_steam(&Web::new()?, &key, &account)
    })
    .await
}

/// Quantos jogos ainda faltam para as conquistas.
#[tauri::command]
pub(crate) async fn games_steam_refresh(window: WebviewWindow) -> Result<usize, String> {
    call(&window, |games, _| games.refresh_steam(&Web::new()?)).await
}

#[tauri::command]
pub(crate) async fn games_steam_disconnect(window: WebviewWindow) -> Result<(), String> {
    call(&window, |games, _| games.disconnect_steam()).await
}

/// Abre no navegador a página em que a Steam entrega a chave.
#[tauri::command]
pub(crate) async fn games_steam_key_page(window: WebviewWindow) -> Result<(), String> {
    call(&window, |_, app| {
        app.opener()
            .open_url(KEY_PAGE, None::<&str>)
            .map_err(|_| Problem::Launch)
    })
    .await
}

fn talking(problem: &io::Error) -> String {
    match problem.kind() {
        io::ErrorKind::NotConnected => {
            "O outro computador não respondeu. Abra o SYNC nele e tente de novo."
        }
        io::ErrorKind::Unsupported => {
            "O SYNC do outro computador ainda não mostra os jogos. Atualize-o e tente de novo."
        }
        io::ErrorKind::PermissionDenied => {
            "Os dois computadores precisam estar pareados. Confira na tela do Connect."
        }
        _ => "Não foi possível falar com o outro computador. Tente de novo.",
    }
    .into()
}

async fn peers<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&Games, &Connect) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if window.label() != "main" {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let connect = connect::service(&app)
            .ok_or("O SYNC Connect não abriu. Veja a tela do Connect para tentar de novo.")?;
        run(&app.state::<Games>(), &connect)
    })
    .await
    .map_err(|_| "O SYNC Connect não respondeu. Tente de novo.".to_owned())?
}

/// Os computadores pareados e quais podem ver os jogos daqui.
#[tauri::command]
pub(crate) async fn games_peers(window: WebviewWindow) -> Result<Vec<GamesPeer>, String> {
    peers(&window, |_, connect| {
        connect.games_peers().map_err(|problem| talking(&problem))
    })
    .await
}

#[tauri::command]
pub(crate) async fn games_allow(
    window: WebviewWindow,
    fingerprint: String,
    allowed: bool,
) -> Result<(), String> {
    peers(&window, move |_, connect| {
        connect
            .allow_games(&fingerprint, allowed)
            .map_err(|problem| talking(&problem))
    })
    .await
}

/// Pede a lista de outro computador. Falso quando ele não permite, e a cópia antiga sai daqui.
#[tauri::command]
pub(crate) async fn games_ask_peer(
    window: WebviewWindow,
    fingerprint: String,
) -> Result<bool, String> {
    peers(&window, move |games, connect| {
        let library = connect
            .games_of(&fingerprint)
            .map_err(|problem| talking(&problem))?;
        games
            .received(&fingerprint, library.as_ref())
            .map_err(|problem| problem.explain().to_owned())?;
        Ok(library.is_some())
    })
    .await
}

/// O caminho até o outro computador, com o despertar que a pessoa já configurou.
struct Way {
    app: AppHandle,
    connect: Connect,
    fingerprint: String,
}

impl Way {
    fn wake_locally(&self) -> Option<Result<Via, String>> {
        let target = self
            .app
            .state::<SettingsStore>()
            .load()
            .ok()?
            .wake_target?
            .device_id?;
        let registered = remote_computers::registered(&self.app).ok()?;
        let same = registered
            .entries()
            .any(|(id, _, fingerprint, _)| id == target && fingerprint == Some(&*self.fingerprint));
        same.then(|| {
            self.act(&Action::WakeDevice {
                expected_target: Some(target.clone()),
            })
            .map(|()| Via::Local)
        })
    }

    /// Passa pelo registro de ações, como um despertar pedido na tela de Dispositivos.
    fn act(&self, action: &Action) -> Result<(), String> {
        // A pessoa confirmou o percurso inteiro, com o despertar descrito na tela.
        let authority = Authority::Interface { confirmed: true };
        let outcome = act(&self.app, action, authority, &Cancel::default())
            .map_err(|failure| failure.explain())?;
        let (fine, message) = outcome.verdict(action);
        fine.then_some(()).ok_or(message)
    }
}

impl Road for Way {
    fn answered(&self, since: Instant) -> bool {
        self.connect.answered_since(&self.fingerprint, since)
    }

    fn ask(&self) {
        self.connect.look_for(&self.fingerprint);
    }

    fn wake(&self) -> Result<Via, String> {
        let local = self.wake_locally();
        if let Some(Ok(via)) = local {
            return Ok(via);
        }
        for relay in self.connect.wake_relays(&self.fingerprint) {
            let action = Action::RequestWake {
                relay,
                target: self.fingerprint.clone(),
            };
            if self.act(&action).is_ok() {
                return Ok(Via::Bridge);
            }
        }
        Err(match local {
            Some(Err(message)) => message,
            _ => "Este computador não tem como despertar o outro. Ligue-o à mão, ou configure o despertar em Dispositivos.".into(),
        })
    }
}

/// Começa "Jogar no outro computador". A tela mostra cada fase por `games_trip`.
#[tauri::command]
pub(crate) async fn games_play_there(
    window: WebviewWindow,
    fingerprint: String,
) -> Result<Trip, String> {
    let app = window.app_handle().clone();
    peers(&window, move |games, connect| {
        let paired = connect
            .games_peers()
            .map_err(|problem| talking(&problem))?
            .iter()
            .any(|peer| peer.fingerprint == fingerprint);
        if !paired {
            return Err(Refusal::NotPaired.explain().into());
        }
        let (trip, cancel) = games
            .begin_trip(&fingerprint)
            .map_err(|refusal| refusal.explain().to_owned())?;
        let way = Way {
            app,
            connect: connect.clone(),
            fingerprint,
        };
        let (games, started) = (games.clone(), trip.clone());
        std::thread::Builder::new()
            .name("sync-play-there".into())
            .spawn(move || games.travel(&way, started, &cancel))
            .map_err(|_| "Não foi possível começar agora. Tente de novo.".to_owned())?;
        Ok(trip)
    })
    .await
}

#[tauri::command]
pub(crate) async fn games_trip(window: WebviewWindow) -> Result<Option<Trip>, String> {
    call(&window, |games, _| Ok(games.trip())).await
}

/// Cancela o que está em andamento, ou tira da tela o que já terminou.
#[tauri::command]
pub(crate) async fn games_end_trip(window: WebviewWindow) -> Result<(), String> {
    call(&window, |games, _| {
        games.cancel_trip();
        games.dismiss_trip();
        Ok(())
    })
    .await
}
