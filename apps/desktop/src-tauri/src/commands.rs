use std::path::PathBuf;

use nova_core::config::Config;
use nova_core::db::ActionEntry;
use nova_core::diagnostics::{self, HardwareReport, LiveStats};
use nova_core::engine::EngineStatus;
use serde_json::json;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::state::{self, AppState};

type CmdResult<T> = Result<T, String>;

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
pub fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Config,
) -> CmdResult<Config> {
    config.validate().map_err(|e| e.to_string())?;
    crate::hotkey::parse(&config.voice.hotkey)?;
    for optional in [&config.voice.pause_hotkey, &config.voice.dictation_hotkey] {
        if !optional.trim().is_empty() {
            crate::hotkey::parse(optional)?;
        }
    }
    let previous = state.config.lock().unwrap().clone();
    config.save(&state.data_dir).map_err(|e| e.to_string())?;

    if previous.startup.autostart != config.startup.autostart {
        let launcher = app.autolaunch();
        let applied = if config.startup.autostart {
            launcher.enable()
        } else {
            launcher.disable()
        };
        if let Err(err) = applied {
            log::warn!("no pude cambiar el inicio con Windows: {err}");
        }
    }

    *state.config.lock().unwrap() = config.clone();
    if previous.voice != config.voice {
        crate::voice::configure(&app);
        crate::voice::refresh_core(&app);
        if previous.voice.hotkey != config.voice.hotkey
            || previous.voice.pause_hotkey != config.voice.pause_hotkey
            || previous.voice.dictation_hotkey != config.voice.dictation_hotkey
        {
            crate::hotkey::apply(&app)?;
        }
    }
    if previous.proactive.gaming != config.proactive.gaming
        || previous.gaming.free_gpu != config.gaming.free_gpu
    {
        crate::gaming::manual_changed(&app);
    }
    let _ = state
        .db
        .log_action("usuario", "guardar_configuracion", &json!({}), "ok", None);
    Ok(config)
}

#[tauri::command]
pub fn default_folders(app: AppHandle) -> CmdResult<Vec<PathBuf>> {
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    Ok(Config::default_folders(&home))
}

#[tauri::command]
pub async fn get_hardware(app: AppHandle) -> CmdResult<HardwareReport> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut cached = state.hardware.lock().unwrap();
        if cached.is_none() {
            *cached = Some(diagnostics::hardware_report().map_err(|e| e.to_string())?);
        }
        Ok(cached.clone().unwrap())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_live_stats(app: AppHandle) -> CmdResult<LiveStats> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let pids = state.nova_pids();
        let mut sys = state.sys.lock().unwrap();
        let sys = sys
            .as_mut()
            .ok_or_else(|| "no pude leer el consumo del sistema".to_string())?;
        Ok(diagnostics::live_stats(sys, &pids))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_engine_status(state: State<'_, AppState>) -> EngineStatus {
    let mut engine = state.engine.lock().unwrap();
    if let Some(running) = engine.as_mut() {
        if !running.is_running() {
            *engine = None;
            let status = EngineStatus::Fallo {
                message: "El motor se cerró. Puedes reiniciarlo.".into(),
            };
            *state.engine_status.lock().unwrap() = status.clone();
            return status;
        }
    }
    state.engine_status.lock().unwrap().clone()
}

#[tauri::command]
pub fn restart_engine(app: AppHandle) {
    state::start_engine(app);
}

#[tauri::command]
pub fn get_actions(state: State<'_, AppState>, limit: Option<u32>) -> CmdResult<Vec<ActionEntry>> {
    state
        .db
        .recent_actions(limit.unwrap_or(50).min(500))
        .map_err(|e| e.to_string())
}
