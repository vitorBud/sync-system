//! Comandos da tela de acesso remoto. A imagem segue por um canal binário, fora do JSON.

use std::{
    io,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, Manager, WebviewWindow,
};

use super::{
    desk::Native,
    host::{Active, Decision, Request},
    indicator::{Letter, LABEL},
    password::Secret,
    wire::{Answer, Ask, End, Message, Permission},
    Flow, Remote,
};
use crate::connect::{self, RemotePeer, RemoteRecord};

/// Mensagens de uma vez só. Um quadro da tela junta bem menos do que isto.
const BATCH: usize = 256;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Overview {
    native: Native,
    /// Neste sistema, a função ainda não foi conferida num computador real.
    experimental: bool,
    request: Option<Request>,
    active: Option<Active>,
    stop_letter: Option<char>,
    viewing: bool,
    peers: Vec<RemotePeer>,
    sessions: Vec<RemoteRecord>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Unattended {
    Off,
    For { hours: u32, password: Secret },
    Always { password: Secret },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Choice {
    Refuse,
    View,
    Accept,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SystemPermission {
    Screen,
    Input,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Notice {
    active: Option<Active>,
    /// Nome que a pessoa deu ao computador. O anunciado por ele não aparece aqui.
    label: Option<String>,
    stop_letter: Option<char>,
}

fn main_only(window: &WebviewWindow) -> Result<AppHandle, String> {
    if window.label() == "main" {
        Ok(window.app_handle().clone())
    } else {
        Err("Comando indisponível nesta janela.".into())
    }
}

async fn call<T: Send + 'static>(
    window: &WebviewWindow,
    run: impl FnOnce(&AppHandle, &Remote) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let app = main_only(window)?;
    tauri::async_runtime::spawn_blocking(move || run(&app, &app.state::<Remote>()))
        .await
        .unwrap_or_else(|_| Err("O acesso remoto não respondeu. Tente de novo.".into()))
}

fn letter(app: &AppHandle) -> Option<char> {
    app.try_state::<Letter>().and_then(|letter| letter.get())
}

fn overview(app: &AppHandle, remote: &Remote) -> Result<Overview, String> {
    let (peers, sessions) = connect::service(app)
        .map(|connect| Ok((connect.remote_peers()?, connect.remote_sessions()?)))
        .transpose()
        .map_err(|_: io::Error| "Não foi possível ler as permissões. Abra a tela de novo.")?
        .unwrap_or_default();
    Ok(Overview {
        native: remote.host.native(),
        experimental: cfg!(target_os = "windows"),
        request: remote.host.request(),
        active: remote.host.active(),
        stop_letter: letter(app),
        viewing: remote.viewer.busy(),
        peers,
        sessions,
    })
}

/// Uma escolha que alarga o acesso não pode vir de quem está controlando de longe.
fn refused(problem: io::Error) -> String {
    match problem.kind() {
        io::ErrorKind::ResourceBusy => {
            "Alguém está controlando este computador. Encerre a sessão antes de dar mais acesso."
        }
        io::ErrorKind::PermissionDenied => {
            "Este computador não está mais pareado, ou ainda não pode ver a tela."
        }
        io::ErrorKind::InvalidInput => "Escolha um prazo de até 30 dias.",
        io::ErrorKind::InvalidData => {
            "Esta senha é fácil de adivinhar. Use pelo menos 10 caracteres variados, sem \
             sequências como 12345 nem a palavra senha."
        }
        _ => "Não foi possível salvar a escolha. Tente de novo.",
    }
    .into()
}

fn service(app: &AppHandle) -> Result<connect::Connect, String> {
    connect::service(app).ok_or_else(|| "O Connect está indisponível. Reabra o SYNC.".into())
}

#[tauri::command]
pub(crate) async fn remote_overview(window: WebviewWindow) -> Result<Overview, String> {
    call(&window, overview).await
}

#[tauri::command]
pub(crate) async fn remote_allow(
    window: WebviewWindow,
    fingerprint: String,
    permission: Permission,
) -> Result<Overview, String> {
    call(&window, move |app, remote| {
        service(app)?
            .allow_remote(&fingerprint, permission)
            .map_err(refused)?;
        overview(app, remote)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remote_unattended(
    window: WebviewWindow,
    fingerprint: String,
    choice: Unattended,
) -> Result<Overview, String> {
    call(&window, move |app, remote| {
        let choice = match choice {
            Unattended::Off => None,
            Unattended::Always { password } => Some((None, password)),
            Unattended::For { hours, password } => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |time| time.as_millis() as i64);
                Some((Some(now + i64::from(hours) * 60 * 60 * 1000), password))
            }
        };
        service(app)?
            .set_unattended(
                &fingerprint,
                choice.as_ref().map(|(until, password)| (*until, password)),
            )
            .map_err(refused)?;
        overview(app, remote)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remote_decide(
    window: WebviewWindow,
    id: String,
    choice: Choice,
) -> Result<Overview, String> {
    call(&window, move |app, remote| {
        let decision = match choice {
            Choice::Refuse => Decision::Refuse,
            Choice::View => Decision::View,
            Choice::Accept => Decision::Accept,
        };
        if !remote.host.decide(&id, decision) {
            return Err("Este pedido já terminou.".into());
        }
        overview(app, remote)
    })
    .await
}

/// Abre o pedido do próprio sistema, ou a página de ajustes quando ele já foi respondido.
#[tauri::command]
pub(crate) async fn remote_ask_system(
    window: WebviewWindow,
    permission: SystemPermission,
) -> Result<Overview, String> {
    call(&window, move |app, remote| {
        #[cfg(target_os = "macos")]
        {
            use tauri_plugin_opener::OpenerExt;
            let (granted, page) = match permission {
                SystemPermission::Screen => (super::mac::request_screen(), "ScreenCapture"),
                SystemPermission::Input => (super::mac::request_input(), "Accessibility"),
            };
            if !granted {
                let address = format!(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_{page}"
                );
                app.opener().open_url(address, None::<&str>).map_err(|_| {
                    "Abra os Ajustes do Sistema, em Privacidade e Segurança, e permita o SYNC."
                })?;
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = permission;
        overview(app, remote)
    })
    .await
}

/// Encerra a sessão neste computador. Vale na janela principal e no aviso.
#[tauri::command]
pub(crate) fn remote_stop(window: WebviewWindow) -> Result<(), String> {
    if !["main", LABEL].contains(&window.label()) {
        return Err("Comando indisponível nesta janela.".into());
    }
    window.state::<Remote>().host.stop(End::Local);
    Ok(())
}

#[tauri::command]
pub(crate) fn remote_notice(window: WebviewWindow) -> Result<Notice, String> {
    if window.label() != LABEL {
        return Err("Comando indisponível nesta janela.".into());
    }
    let app = window.app_handle();
    let active = window.state::<Remote>().host.active();
    let label = active.as_ref().and_then(|active| {
        let known = crate::remote_computers::registered(app).ok()?;
        let label = known
            .entries()
            .find(|entry| entry.2 == Some(&active.fingerprint))
            .map(|entry| entry.1.to_owned());
        label
    });
    Ok(Notice {
        active,
        label,
        stop_letter: letter(app),
    })
}

#[tauri::command]
pub(crate) fn remote_move_notice(window: WebviewWindow) -> Result<(), String> {
    if window.label() != LABEL {
        return Err("Comando indisponível nesta janela.".into());
    }
    window.start_dragging().map_err(|_| String::new())
}

/// Pede para ver a tela de um par e espera a resposta de lá.
#[tauri::command]
pub(crate) async fn remote_open(
    window: WebviewWindow,
    fingerprint: String,
    control: bool,
    audio: bool,
    password: Option<Secret>,
    screen: Channel<InvokeResponseBody>,
) -> Result<Answer, String> {
    call(&window, move |app, remote| {
        let flow = Arc::new(Flow::default());
        if let Ok(mut current) = remote.flow.lock() {
            if remote.viewer.busy() {
                return Err("Já existe uma sessão aberta. Encerre a atual primeiro.".into());
            }
            *current = flow.clone();
        }
        let ask = Ask {
            control,
            audio,
            resume: None,
            password,
        };
        let output = Arc::new(move |packet| {
            flow.enter() && screen.send(InvokeResponseBody::Raw(packet)).is_ok()
        });
        remote
            .viewer
            .open(Arc::new(service(app)?), &fingerprint, ask, output)
            .map_err(|problem| {
                match problem.kind() {
                    io::ErrorKind::Unsupported => {
                        "O SYNC do outro computador ainda não faz isso. Atualize o SYNC nele."
                    }
                    io::ErrorKind::NotConnected => {
                        "O outro computador não está respondendo agora. Confira se o SYNC está \
                         aberto nele."
                    }
                    io::ErrorKind::PermissionDenied => {
                        "O outro computador não aceitou a conexão. Confira o pareamento nos dois."
                    }
                    io::ErrorKind::AlreadyExists => {
                        "Já existe uma sessão aberta. Encerre a atual primeiro."
                    }
                    _ => "A conexão caiu antes de a sessão começar. Tente de novo.",
                }
                .into()
            })
    })
    .await
}

/// Gestos daqui e quantos pacotes a tela já leu. Síncrono, para nada trocar de ordem.
#[tauri::command]
pub(crate) fn remote_send(
    window: WebviewWindow,
    messages: Vec<Message>,
    seen: u32,
) -> Result<(), String> {
    main_only(&window)?;
    let remote = window.state::<Remote>();
    if let Ok(flow) = remote.flow.lock() {
        flow.seen(seen);
    }
    if messages.is_empty() {
        return Ok(());
    }
    if messages.len() > BATCH {
        return Err("Gestos demais de uma vez.".into());
    }
    remote
        .viewer
        .send(messages)
        .map_err(|_| "A sessão está voltando ou já terminou.".into())
}

#[tauri::command]
pub(crate) fn remote_close(window: WebviewWindow) -> Result<(), String> {
    main_only(&window)?;
    window.state::<Remote>().viewer.close();
    Ok(())
}

#[tauri::command]
pub(crate) fn remote_fullscreen(window: WebviewWindow, on: bool) -> Result<(), String> {
    main_only(&window)?;
    window
        .set_fullscreen(on)
        .map_err(|_| "O sistema não mudou para tela cheia.".into())
}
