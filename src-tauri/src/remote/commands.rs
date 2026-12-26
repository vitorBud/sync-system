//! Comandos da tela de acesso remoto. A imagem segue por um canal binário, fora do JSON.

use std::{
    io,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, Manager, WebviewWindow,
};

use super::{
    desk::Native,
    guard::{attendant::covers, Call, Report, Return},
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
    /// `None` onde o SYNC não alcança a tela de login.
    guard: Option<GuardState>,
}

/// O serviço que mostra a tela de login e os avisos do Windows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GuardState {
    installed: bool,
    responding: bool,
    /// O SYNC foi atualizado e o serviço ficou na versão anterior.
    outdated: bool,
    peers: Vec<GuardPeer>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GuardPeer {
    fingerprint: String,
    /// Falso quando ele permite menos do que o SYNC permite agora.
    current: bool,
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
    let mut peers: Vec<RemotePeer> = peers;
    let guard = remote.guard.as_ref().map(|attendant| {
        let report = attendant.report();
        let known = report.as_ref().map_or(&[][..], |report| &report.peers);
        GuardState {
            installed: report.is_some() || guard_installed(),
            responding: report.is_some(),
            outdated: report
                .as_ref()
                .is_some_and(|report| report.version != env!("CARGO_PKG_VERSION")),
            peers: known
                .iter()
                .filter_map(|there| {
                    let peer = peers
                        .iter_mut()
                        .find(|peer| peer.fingerprint == there.fingerprint)?;
                    // As senhas erradas de lá também são desta pessoa.
                    peer.password_failures += there.failures;
                    peer.password_paused_until_utc_ms = peer
                        .password_paused_until_utc_ms
                        .max(there.paused_until_utc_ms);
                    Some(GuardPeer {
                        current: covers(there.permission, peer.permission),
                        fingerprint: there.fingerprint.clone(),
                    })
                })
                .collect(),
        }
    });
    Ok(Overview {
        guard,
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

fn guard_installed() -> bool {
    #[cfg(target_os = "windows")]
    return super::win::guard::installed();
    #[cfg(not(target_os = "windows"))]
    false
}

/// Pede a permissão de administrador e entrega o cadastro ao serviço. Só volta sem erro depois
/// que o próprio serviço confirma que atende o par.
fn watch_login(app: &AppHandle, remote: &Remote, fingerprint: &str) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let attendant = remote
        .guard
        .as_ref()
        .ok_or("Este sistema não mostra a tela de login pelo SYNC.")?;
    let _one = ONE
        .try_lock()
        .map_err(|_| "O Windows já está pedindo a permissão. Responda ao aviso dele.")?;
    let enrollment =
        service(app)?
            .guard_enrollment(fingerprint)
            .map_err(|problem| match problem.kind() {
                io::ErrorKind::ResourceBusy => refused(problem),
                _ => "Ligue Entrar com senha antes, e tente de novo.".into(),
            })?;
    let (since, permission) = (enrollment.peer.since, enrollment.peer.permission);
    #[cfg(target_os = "windows")]
    let result = super::win::guard::install(enrollment);
    #[cfg(not(target_os = "windows"))]
    let result = {
        drop(enrollment);
        Err::<(), _>(io::Error::from(io::ErrorKind::Unsupported))
    };
    result.map_err(|problem| match problem.raw_os_error() {
        // ERROR_CANCELLED
        Some(1223) => "O Windows não recebeu a permissão de administrador. Nada mudou.".to_owned(),
        _ => format!("Não foi possível instalar o serviço. Detalhe técnico: {problem}"),
    })?;
    let ready = attendant.wait_for(
        |report| {
            report.peers.iter().any(|peer| {
                peer.fingerprint == fingerprint
                    && peer.since == since
                    && covers(peer.permission, permission)
            })
        },
        Duration::from_secs(12),
    );
    if ready {
        Ok(())
    } else {
        Err("O serviço foi instalado, mas ainda não respondeu. Espere um minuto e abra esta tela de novo.".into())
    }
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

/// A tela de login e os avisos do Windows, para um par que já entra com senha.
#[tauri::command]
pub(crate) async fn remote_guard(
    window: WebviewWindow,
    fingerprint: String,
    on: bool,
) -> Result<Overview, String> {
    call(&window, move |app, remote| {
        if on {
            watch_login(app, remote, &fingerprint)?;
        } else if let Some(attendant) = &remote.guard {
            let failed = "O serviço não confirmou. Tente de novo, ou desligue Entrar com senha.";
            let call = Call::Forget {
                fingerprint: fingerprint.clone(),
            };
            if !matches!(attendant.call(&call), Ok(Return::Done)) {
                return Err(failed.into());
            }
            let gone = |report: &Report| {
                let mut peers = report.peers.iter();
                !peers.any(|peer| peer.fingerprint == fingerprint)
            };
            if !attendant.wait_for(gone, Duration::from_secs(5)) {
                return Err(failed.into());
            }
        }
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
