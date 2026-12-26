use crate::core::language::tr;
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

/// Itens da bandeja que mudam: os da área de transferência com o estado dela, e todos com o idioma.
struct TrayItems {
    show: MenuItem<Wry>,
    minimize: MenuItem<Wry>,
    send: MenuItem<Wry>,
    pause: CheckMenuItem<Wry>,
    quit: MenuItem<Wry>,
}

const SHOW: &str = "Mostrar Sync System";
const MINIMIZE: &str = "Minimizar";
const SEND: &str = "Enviar área de transferência";
const PAUSE: &str = "Pausar área de transferência";
const QUIT: &str = "Sair";

/// O idioma mudou com o SYNC aberto.
pub(crate) fn rename_tray(app: &AppHandle) {
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.show.set_text(tr(SHOW));
        let _ = items.minimize.set_text(tr(MINIMIZE));
        let _ = items.send.set_text(tr(SEND));
        let _ = items.pause.set_text(tr(PAUSE));
        let _ = items.quit.set_text(tr(QUIT));
    }
}

/// `sharing` diz se há o que enviar, e `active` se há o que pausar.
pub(crate) fn show_clipboard(app: &AppHandle, sharing: bool, active: bool, paused: bool) {
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.send.set_enabled(sharing && !paused);
        let _ = items.pause.set_enabled(active);
        let _ = items.pause.set_checked(active && paused);
    }
}

pub fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
    }
    Ok(())
}

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show_item = MenuItem::with_id(app, "show", tr(SHOW), true, None::<&str>)?;
    let minimize_item = MenuItem::with_id(app, "minimize", tr(MINIMIZE), true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", tr(QUIT), true, None::<&str>)?;
    let send_item = MenuItem::with_id(app, "clipboard-send", tr(SEND), false, None::<&str>)?;
    let pause_item = CheckMenuItem::with_id(
        app,
        "clipboard-pause",
        tr(PAUSE),
        false,
        false,
        None::<&str>,
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &minimize_item,
            &PredefinedMenuItem::separator(app)?,
            &send_item,
            &pause_item,
            &PredefinedMenuItem::separator(app)?,
            &quit_item,
        ],
    )?;
    app.manage(TrayItems {
        show: show_item,
        minimize: minimize_item,
        send: send_item,
        pause: pause_item,
        quit: quit_item,
    });
    crate::clipboard::show_in_tray(app.handle());
    let icon = app
        .default_window_icon()
        .ok_or("Ícone do aplicativo indisponível")?
        .clone();

    TrayIconBuilder::with_id("sync-system")
        .icon(icon)
        .tooltip("Sync System")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let result = match event.id.as_ref() {
                "show" => show(app),
                "minimize" => app
                    .get_webview_window("main")
                    .map_or(Ok(()), |w| w.minimize()),
                "clipboard-send" => {
                    crate::clipboard::send_in_background(app);
                    Ok(())
                }
                "clipboard-pause" => {
                    crate::clipboard::toggle_pause(app);
                    Ok(())
                }
                "quit" => {
                    app.exit(0);
                    Ok(())
                }
                _ => Ok(()),
            };
            if let Err(error) = result {
                eprintln!("Falha na ação da bandeja: {error}");
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Err(error) = show(tray.app_handle()) {
                    eprintln!("Falha ao restaurar a janela: {error}");
                }
            }
        })
        .build(app)?;

    // Restore the panel when starting the app.
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = crate::window_geometry::setup(app.handle(), &window) {
            eprintln!("Não foi possível restaurar a geometria da janela: {error}");
        }
    }
    show(app.handle())?;
    // Aberto pelo sistema no login: fica minimizado, à espera na barra de tarefas ou no Dock.
    if crate::core::login_item::launched_at_login() {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.minimize();
        }
    }
    Ok(())
}

/// Só a janela principal usa os comandos do SYNC. O aviso de acesso remoto fica com os três dele e a leitura do idioma, e
/// uma janela desconhecida, com nenhum. Vale antes da conferência de cada comando.
pub(crate) fn may_call(window: &str, command: &str) -> bool {
    match window {
        "main" => true,
        crate::remote::INDICATOR => {
            matches!(
                command,
                "interface_language" | "remote_notice" | "remote_move_notice" | "remote_stop"
            )
        }
        _ => false,
    }
}

#[tauri::command]
pub fn minimize_window(window: tauri::WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn privacy_session_unlocked(window: tauri::WebviewWindow) -> Option<bool> {
    if window.label() != "main" {
        return None;
    }
    #[cfg(windows)]
    return crate::windows_session::session_unlocked();
    #[cfg(not(windows))]
    None
}

#[tauri::command]
pub fn toggle_maximize_window(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Controle disponível apenas na janela principal.".into());
    }
    crate::window_geometry::toggle_maximize(&window).map_err(|e| e.to_string())
}

/// Abre de novo depois de uma atualização. As partes que estão em uso terminam antes, como ao sair.
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.request_restart();
}

/// Os endereços são fixos. A interface só diz qual quer abrir.
#[tauri::command]
pub fn open_feedback(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(
            "https://github.com/vitorBud/sync-system/issues/new/choose",
            None::<&str>,
        )
        .map_err(|_| "Não foi possível abrir a página do projeto.".into())
}

/// O arquivo é criado na publicação e vai dentro do instalador.
#[tauri::command]
pub fn open_notices(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let notices = app
        .path()
        .resource_dir()
        .map(|folder| folder.join("THIRD-PARTY.txt"))
        .ok()
        .filter(|file| file.is_file())
        .ok_or("O arquivo de licenças acompanha só a versão instalada.")?;
    app.opener()
        .open_path(notices.to_string_lossy(), None::<&str>)
        .map_err(|_| "Não foi possível abrir o arquivo de licenças.".into())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::may_call;

    #[test]
    fn only_the_main_window_reaches_the_commands() {
        assert!(may_call("main", "save_control_settings"));
        for command in [
            "interface_language",
            "remote_notice",
            "remote_move_notice",
            "remote_stop",
        ] {
            assert!(may_call("remote-indicator", command));
        }
        for command in [
            "quit_app",
            "restart_app",
            "choose_language",
            "save_control_settings",
            "storage_clean",
            "remote_open",
        ] {
            assert!(!may_call("remote-indicator", command));
        }
        assert!(!may_call("outra", "remote_stop"));
        assert!(!may_call("", "quit_app"));
    }
}
