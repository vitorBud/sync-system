mod core;
mod desktop;
mod integrations;
mod remote_computers;
#[cfg(feature = "lighting-tuya")]
mod tuya;
mod window;

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Err(error) = desktop::show(app) {
                eprintln!("Falha ao recuperar a janela: {error}");
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(tauri_plugin_window_state::StateFlags::POSITION)
                .build(),
        )
        .setup(|app| {
            core::setup_store(app)?;
            remote_computers::setup(app)?;
            integrations::games::setup_games_store(app)?;
            core::automation::setup_automation_store(app)?;
            core::automation::start_automation_loop(app.handle().clone());
            desktop::setup(app)
        });

    #[cfg(not(feature = "lighting-tuya"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        window::resize_panel,
        core::device_catalog,
        remote_computers::remote_computers,
        remote_computers::save_remote_computers,
        remote_computers::connect_remote_computer,
        remote_computers::open_remote_client,
        remote_computers::open_rustdesk_guide,
        core::control_settings,
        core::save_control_settings,
        core::execute_action,
        core::discover_ps5,
        core::ps5_credential_status,
        core::save_ps5_credential,
        core::clear_ps5_credential,
        integrations::games::games_catalog,
        integrations::game_artwork::epic_game_cover,
        integrations::games::launch_game,
        integrations::games::toggle_game_favorite,
        integrations::games::add_scan_folder,
        integrations::games::remove_scan_folder,
        integrations::games::add_custom_game,
        integrations::games::remove_custom_game,
        integrations::games::pick_game_file,
        integrations::games::pick_game_folder,
        core::automation::automation_config,
        core::automation::save_automation_config,
        core::automation::automation_logs,
        core::automation::run_automation_rule,
        desktop::hide_widget,
        desktop::quit_app,
    ]);
    #[cfg(feature = "lighting-tuya")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        window::resize_panel,
        core::device_catalog,
        remote_computers::remote_computers,
        remote_computers::save_remote_computers,
        remote_computers::connect_remote_computer,
        remote_computers::open_remote_client,
        remote_computers::open_rustdesk_guide,
        core::control_settings,
        core::save_control_settings,
        core::execute_action,
        core::discover_ps5,
        core::ps5_credential_status,
        core::save_ps5_credential,
        core::clear_ps5_credential,
        integrations::games::games_catalog,
        integrations::game_artwork::epic_game_cover,
        integrations::games::launch_game,
        integrations::games::toggle_game_favorite,
        integrations::games::add_scan_folder,
        integrations::games::remove_scan_folder,
        integrations::games::add_custom_game,
        integrations::games::remove_custom_game,
        integrations::games::pick_game_file,
        integrations::games::pick_game_folder,
        core::automation::automation_config,
        core::automation::save_automation_config,
        core::automation::automation_logs,
        core::automation::run_automation_rule,
        desktop::hide_widget,
        desktop::quit_app,
        tuya::tuya_connection,
        tuya::open_tuya_guide,
        tuya::connect_tuya,
        tuya::tuya_status,
        tuya::set_tuya_power,
        tuya::disconnect_tuya,
    ]);

    builder
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                match window.hide() {
                    Ok(()) => api.prevent_close(),
                    Err(error) => eprintln!("Falha ao ocultar a janela: {error}"),
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Falha ao iniciar o Sync System");
}
