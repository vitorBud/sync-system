use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

pub fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.unminimize()?;
        window.show()?;
        window.set_focus()?;
    }
    Ok(())
}

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show_item = MenuItem::with_id(app, "show", "Mostrar Sync System", true, None::<&str>)?;
    let minimize_item = MenuItem::with_id(app, "minimize", "Minimizar", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &minimize_item, &quit_item])?;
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

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
