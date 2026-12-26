// No Linux, as partes sem suporte ficam compiladas e sem uso (docs/linux.md). O aviso de código morto
// continua valendo no Windows e no macOS.
#![cfg_attr(
    not(any(windows, target_os = "macos")),
    allow(dead_code, unused_imports)
)]

mod assistant;
mod automations;
mod clipboard;
mod connect;
mod core;
mod desktop;
mod games;
mod integrations;
mod memory;
mod remote;
mod remote_computers;
mod storage;
mod window_geometry;
#[cfg(windows)]
mod windows_session;
mod workspace;

use tauri::Manager;

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Err(error) = desktop::show(app) {
                eprintln!("Falha ao recuperar a janela: {error}");
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(tauri_plugin_window_state::StateFlags::POSITION)
                .skip_initial_state("main")
                .with_denylist(&["remote-indicator"])
                .build(),
        )
        .setup(|app| {
            core::diagnostics::mark_start();
            app.manage(core::events::Events::default());
            integrations::system_events::start(
                app.handle().clone(),
                app.state::<core::events::Events>().inner().clone(),
            );
            core::language::setup(app);
            core::setup_store(app)?;
            core::notifications::setup(app)?;
            remote_computers::setup(app)?;
            games::setup(app)?;
            memory::setup(app);
            clipboard::setup(app)?;
            storage::setup(app)?;
            remote::setup(app)?;
            workspace::setup(app)?;
            connect::setup(app);
            workspace::start(app)?;
            automations::setup(app)?;
            assistant::setup(app);
            desktop::setup(app)
        });

    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());

    let commands: Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync> =
        Box::new(tauri::generate_handler![
            core::device_catalog,
            core::language::interface_language,
            core::language::choose_language,
            core::diagnostics::diagnostics_read,
            core::diagnostics::diagnostics_compact,
            core::diagnostics::diagnostics_export,
            remote_computers::remote_computers,
            remote_computers::probe_local_rustdesk,
            remote_computers::save_remote_computer,
            remote_computers::relink_remote_computer,
            remote_computers::remove_remote_computer,
            remote_computers::connect_remote_computer,
            remote_computers::open_remote_client,
            remote_computers::open_rustdesk_guide,
            core::control_settings,
            core::save_control_settings,
            core::execute_action,
            core::actions::commands::action_audit,
            core::actions::commands::clear_action_audit,
            games::artwork::epic_game_cover,
            games::commands::games_library,
            games::commands::games_catalog,
            games::commands::launch_game,
            games::commands::games_favorite,
            games::commands::games_add_folder,
            games::commands::games_remove_folder,
            games::commands::games_add_game,
            games::commands::games_remove_game,
            games::commands::games_set_apart,
            games::commands::games_measure_size,
            games::commands::games_save_collection,
            games::commands::games_remove_collection,
            games::commands::games_collect,
            games::commands::games_set_measuring,
            games::commands::games_clear_measured,
            games::commands::games_steam_connect,
            games::commands::games_steam_refresh,
            games::commands::games_steam_disconnect,
            games::commands::games_steam_key_page,
            games::commands::games_peers,
            games::commands::games_allow,
            games::commands::games_ask_peer,
            games::commands::games_play_there,
            games::commands::games_trip,
            games::commands::games_end_trip,
            automations::commands::automations_overview,
            automations::commands::automations_live,
            automations::commands::automation_save,
            automations::commands::automation_enable,
            automations::commands::automation_authorize,
            automations::commands::automation_remove,
            automations::commands::automation_discard,
            automations::commands::automation_preferences,
            automations::commands::automation_preview,
            automations::commands::automation_run,
            automations::commands::automation_cancel,
            automations::commands::automation_answer,
            automations::commands::automation_history,
            automations::commands::clear_automation_history,
            automations::commands::automation_add_network,
            automations::commands::automation_remove_network,
            automations::commands::automation_pick_application,
            automations::commands::automation_pick_file,
            clipboard::commands::clipboard_overview,
            clipboard::commands::clipboard_choose,
            clipboard::commands::clipboard_pause,
            clipboard::commands::clipboard_resume,
            clipboard::commands::clipboard_allow,
            clipboard::commands::clipboard_send,
            clipboard::commands::clipboard_applications,
            clipboard::commands::clipboard_block,
            clipboard::commands::clipboard_unblock,
            clipboard::commands::clipboard_history,
            clipboard::commands::clipboard_reveal,
            clipboard::commands::clipboard_copy,
            clipboard::commands::clipboard_pin,
            clipboard::commands::clipboard_forget,
            clipboard::commands::clipboard_clear,
            storage::commands::storage_overview,
            storage::commands::storage_add_folder,
            storage::commands::storage_remove_folder,
            storage::commands::storage_forget,
            storage::commands::storage_start,
            storage::commands::storage_drives,
            storage::commands::storage_sweep,
            storage::commands::storage_open_trash,
            storage::commands::storage_open_system,
            storage::commands::storage_pause,
            storage::commands::storage_cancel,
            storage::commands::storage_items,
            storage::commands::storage_map,
            storage::commands::storage_reveal,
            storage::commands::storage_preview,
            storage::commands::storage_clean,
            storage::commands::storage_peers,
            storage::commands::storage_allow,
            storage::commands::storage_of_peer,
            workspace::commands::workspace_overview,
            workspace::commands::workspace_details,
            workspace::commands::workspace_add,
            workspace::commands::workspace_join,
            workspace::commands::workspace_remove,
            workspace::commands::workspace_save,
            workspace::commands::workspace_pause,
            workspace::commands::workspace_share,
            workspace::commands::workspace_unshare,
            workspace::commands::workspace_begin,
            workspace::commands::workspace_sync_now,
            workspace::commands::workspace_exclude,
            workspace::commands::workspace_allow,
            workspace::commands::workspace_resolve,
            workspace::commands::workspace_settle_missing,
            workspace::commands::workspace_settle_deletions,
            workspace::commands::workspace_restore,
            workspace::commands::workspace_forget_kept,
            workspace::commands::workspace_reveal,
            workspace::commands::workspace_reopen,
            workspace::commands::workspace_open,
            workspace::commands::workspace_add_link,
            workspace::commands::workspace_adopt_link,
            workspace::commands::workspace_add_application,
            workspace::commands::workspace_unshelve,
            workspace::commands::workspace_git,
            workspace::commands::workspace_git_route,
            workspace::commands::workspace_git_run,
            core::recovery::storage_copies,
            core::recovery::storage_restore,
            core::recovery::storage_damaged,
            core::recovery::storage_start_over,
            core::database::storage_restarted,
            core::notifications::notification_preferences,
            core::notifications::save_notification_preferences,
            core::login_item::login_item_status,
            core::login_item::set_login_item,
            memory::commands::memory_status,
            memory::commands::memory_identity,
            memory::commands::memory_preferences,
            memory::commands::memory_counts,
            memory::commands::memory_history,
            memory::commands::memory_enable,
            memory::commands::memory_disable,
            memory::commands::memory_set_paused,
            memory::commands::memory_set_retention,
            memory::commands::memory_exclusions,
            memory::commands::memory_add_exclusion,
            memory::commands::memory_remove_exclusion,
            memory::commands::memory_clear_history,
            memory::commands::memory_retry,
            memory::commands::memory_set_collector,
            memory::commands::memory_folders,
            memory::commands::memory_set_folder_use,
            memory::commands::memory_choose_folder,
            memory::commands::memory_remove_folder,
            memory::commands::memory_record_location,
            memory::commands::memory_search,
            memory::commands::memory_summary,
            memory::commands::memory_recovery,
            memory::commands::memory_projects,
            memory::commands::memory_choose_project,
            memory::commands::memory_save_project,
            memory::commands::memory_revoke_project,
            memory::commands::memory_project_git,
            memory::commands::memory_refresh_project_git,
            memory::commands::memory_open_project,
            memory::commands::memory_reveal_file,
            memory::commands::memory_index_sources,
            memory::commands::memory_index_authorize,
            memory::commands::memory_index_action,
            memory::commands::memory_index_search,
            memory::commands::memory_index_detail,
            memory::commands::memory_index_reveal,
            connect::commands::connect_status,
            connect::commands::connect_set_private_listener,
            connect::commands::connect_set_private_endpoint,
            connect::commands::connect_route_suggestions,
            connect::commands::connect_offer_route,
            connect::commands::connect_answer_route,
            connect::commands::connect_test_route,
            connect::commands::connect_set_internet_server,
            connect::commands::connect_use_peer_server,
            connect::commands::connect_enable_internet,
            connect::commands::connect_allow_internet,
            connect::commands::connect_internet_access_list,
            connect::commands::connect_bridge_status,
            connect::commands::connect_enable_bridge,
            connect::commands::connect_bridge_options,
            connect::commands::connect_save_bridge_target,
            connect::commands::connect_remove_bridge_target,
            connect::commands::connect_check_bridge,
            connect::commands::connect_request_bridge_wake,
            connect::commands::connect_check_now,
            connect::commands::connect_set_enabled,
            connect::commands::connect_acknowledge_identity,
            connect::commands::connect_reset_identity,
            connect::commands::connect_pair,
            connect::commands::connect_decide,
            connect::commands::connect_pairing_code,
            connect::commands::connect_revoke,
            connect::commands::connect_sharing,
            connect::commands::connect_save_sharing,
            connect::commands::connect_assistant_use,
            connect::commands::connect_allow_assistant,
            connect::commands::connect_search_shared,
            connect::commands::connect_sync_now,
            connect::commands::connect_cancel_sync,
            connect::commands::connect_clear_received,
            connect::commands::connect_send_files,
            connect::commands::connect_send_dropped,
            connect::commands::connect_transfer_respond,
            connect::commands::connect_cancel_transfer,
            connect::commands::connect_retry_transfer,
            connect::commands::connect_open_received,
            connect::commands::connect_request_file,
            connect::commands::connect_approve_file_request,
            remote::commands::remote_overview,
            remote::commands::remote_allow,
            remote::commands::remote_unattended,
            remote::commands::remote_decide,
            remote::commands::remote_ask_system,
            remote::commands::remote_stop,
            remote::commands::remote_notice,
            remote::commands::remote_move_notice,
            remote::commands::remote_open,
            remote::commands::remote_send,
            remote::commands::remote_close,
            remote::commands::remote_fullscreen,
            assistant::commands::assistant_status,
            assistant::commands::assistant_conversations,
            assistant::commands::assistant_read,
            assistant::commands::assistant_send,
            assistant::commands::assistant_retry,
            assistant::commands::assistant_cancel,
            assistant::commands::assistant_decide,
            assistant::commands::assistant_rename,
            assistant::commands::assistant_delete,
            assistant::commands::assistant_raise_limit,
            assistant::commands::assistant_models,
            assistant::commands::assistant_set_model,
            assistant::commands::assistant_set_limit,
            assistant::commands::assistant_sign_in,
            assistant::commands::assistant_cancel_sign_in,
            assistant::commands::assistant_sign_out,
            assistant::commands::assistant_open_usage,
            assistant::commands::assistant_consent,
            assistant::commands::assistant_preview,
            assistant::commands::assistant_blocked,
            desktop::minimize_window,
            desktop::privacy_session_unlocked,
            desktop::toggle_maximize_window,
            desktop::quit_app,
            desktop::restart_app,
            desktop::open_feedback,
            desktop::open_notices,
        ]);
    let builder = builder.invoke_handler(move |invoke| {
        let message = &invoke.message;
        if desktop::may_call(message.webview_ref().label(), message.command()) {
            return commands(invoke);
        }
        invoke.resolver.reject("Comando indisponível nesta janela.");
        true
    });

    builder
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => match window.minimize() {
                Ok(()) => api.prevent_close(),
                Err(error) => eprintln!("Falha ao minimizar a janela: {error}"),
            },
            tauri::WindowEvent::DragDrop(event) => connect::dropped::handle(window, event),
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Falha ao iniciar o Sync System")
        .run(|app, event| {
            // Clicar no ícone do Dock traz a janela minimizada de volta.
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                if let Err(error) = desktop::show(app) {
                    eprintln!("Falha ao recuperar a janela: {error}");
                }
            }
            if matches!(event, tauri::RunEvent::Exit) {
                assistant::stop(app);
                workspace::stop(app);
                games::stop(app);
                connect::stop(app);
                memory::stop(app);
                window_geometry::save(app);
            }
        });
}
