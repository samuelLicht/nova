mod agenda;
mod chat;
mod commands;
mod gaming;
mod hotkey;
mod listening;
mod music;
mod smart;
mod state;
mod tray;
mod update;
mod voice;

use nova_core::config::Config;
use nova_core::db::Database;
use serde_json::json;
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::state::AppState;

/// Argumento con el que Windows abre NOVA al iniciar sesión.
const MINIMIZED_ARG: &str = "--minimized";

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        // Una sola instancia: abrir NOVA otra vez solo muestra la ventana.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(hotkey::plugin())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let mut config = Config::load(&data_dir).unwrap_or_else(|err| {
                log::warn!("configuración inválida, uso la de fábrica: {err}");
                Config::default()
            });
            if config.permissions.allowed_folders.is_empty() {
                let home = app.path().home_dir()?;
                config.permissions.allowed_folders = Config::default_folders(&home);
                config.save(&data_dir)?;
            }
            let db = Database::open(&data_dir)?;
            db.log_action("sistema", "iniciar_nova", &json!({}), "ok", None)?;

            let start_minimized =
                config.startup.start_minimized || std::env::args().any(|arg| arg == MINIMIZED_ARG);
            let root = state::service_root(app.path().resource_dir().ok());
            app.manage(AppState::new(data_dir, root, config, db));

            tray::create(app.handle())?;
            if !start_minimized {
                show_main_window(app.handle());
            }
            if let Err(err) = hotkey::apply(app.handle()) {
                log::warn!("{err}");
            }
            state::start_engine(app.handle().clone());
            agenda::start(app.handle().clone());
            listening::start(app.handle().clone());
            Ok(())
        })
        // Cerrar la ventana la esconde en la bandeja; NOVA sigue en segundo plano.
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::default_folders,
            commands::get_hardware,
            commands::get_live_stats,
            commands::get_engine_status,
            commands::restart_engine,
            commands::get_actions,
            chat::chat_send,
            chat::chat_cancel,
            chat::chat_running,
            chat::chat_view,
            chat::chat_confirm,
            chat::list_conversations,
            chat::get_conversation,
            chat::delete_conversation,
            chat::llm_status,
            voice::voice_state,
            voice::voice_toggle,
            voice::voice_stop_speaking,
            voice::voice_speak,
            voice::voice_preview,
            voice::voice_models,
            voice::voice_download,
            voice::voice_devices,
            voice::show_main,
            agenda::agenda_view,
            agenda::agenda_event,
            agenda::agenda_save_event,
            agenda::agenda_delete_event,
            agenda::reminder_save,
            agenda::reminder_snooze,
            agenda::reminder_delete,
            agenda::task_save,
            agenda::task_done,
            agenda::task_delete,
            agenda::google_status,
            agenda::google_connect,
            agenda::google_cancel,
            agenda::google_disconnect,
            agenda::google_sync_now,
            gaming::gaming_status,
            listening::listening_status,
            listening::listening_set_paused,
            music::spotify_status,
            music::spotify_connect,
            music::spotify_cancel,
            music::spotify_disconnect,
            update::update_check,
            update::update_start,
            update::update_status,
            smart::memory_list,
            smart::memory_status,
            smart::memory_save,
            smart::memory_delete,
            smart::memory_export,
            smart::memory_import,
            smart::routine_tools,
            smart::routines_list,
            smart::routine_save,
            smart::routine_delete,
            smart::routine_run,
            smart::morning_summary_now,
            smart::rules_list,
            smart::rule_update,
            smart::rule_add_message,
            smart::rule_delete,
            smart::interventions_list,
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar NOVA");
}
