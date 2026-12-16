//! Modo juego en la app: mira cada medio minuto si hay un juego de la lista
//! abierto. Mientras dura, NOVA no habla por su cuenta, suelta el modelo de IA
//! de la GPU, pasa a la voz ligera y el núcleo deja de animarse.

use std::sync::Mutex;

use nova_core::gaming::{detect, display_name};
use nova_core::llm::Ollama;
use serde::Serialize;
use serde_json::json;
use sysinfo::ProcessesToUpdate;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

static ACTIVE: Mutex<Option<String>> = Mutex::new(None);

#[derive(Clone, Serialize)]
pub struct GamingStatus {
    /// Proceso del juego detectado, si hay uno.
    pub process: Option<String>,
    /// Nombre para mostrar.
    pub game: Option<String>,
    /// También cuenta el modo juego puesto a mano.
    pub manual: bool,
}

/// El juego detectado ahora, si hay uno.
pub fn current() -> Option<String> {
    ACTIVE.lock().unwrap().clone()
}

/// `true` si hay un juego abierto o el modo juego está puesto a mano.
pub fn is_on(app: &AppHandle) -> bool {
    current().is_some()
        || app
            .state::<AppState>()
            .config
            .lock()
            .unwrap()
            .proactive
            .gaming
}

fn status(app: &AppHandle) -> GamingStatus {
    let process = current();
    GamingStatus {
        game: process.as_deref().map(display_name),
        process,
        manual: app
            .state::<AppState>()
            .config
            .lock()
            .unwrap()
            .proactive
            .gaming,
    }
}

/// Revisa la lista de procesos y avisa si empezó o terminó un juego.
pub fn check(app: &AppHandle) {
    let state = app.state::<AppState>();
    let gaming = state.config.lock().unwrap().gaming.clone();
    let found = if gaming.auto_detect && !gaming.processes.is_empty() {
        let mut sys = state.sys.lock().unwrap();
        let Some(sys) = sys.as_mut() else { return };
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let names: Vec<String> = sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().into_owned())
            .collect();
        detect(names.iter().map(String::as_str), &gaming.processes)
    } else {
        None
    };
    let changed = {
        let mut active = ACTIVE.lock().unwrap();
        if *active == found {
            false
        } else {
            *active = found.clone();
            true
        }
    };
    if changed {
        on_change(app, found);
    }
}

fn on_change(app: &AppHandle, found: Option<String>) {
    let state = app.state::<AppState>();
    let config = state.config.lock().unwrap().clone();
    if found.is_some() && config.gaming.free_gpu {
        let model = crate::chat::chosen_model(&state, &config);
        let ollama = Ollama::new(&config.ai.ollama_url);
        for m in [
            model.as_str(),
            config.ai.embed_model.trim(),
            config.ai.vision_model.trim(),
        ] {
            if !m.is_empty() {
                if let Err(e) = ollama.unload(m) {
                    log::debug!("no pude soltar {m}: {e}");
                }
            }
        }
    }
    // La voz natural vive en la GPU: durante el juego se habla con Kokoro.
    crate::voice::configure(app);
    let _ = state.db.log_action(
        "sistema",
        "modo_juego",
        &json!({ "juego": found, "activo": found.is_some() }),
        "ok",
        None,
    );
    let _ = app.emit("gaming-changed", status(app));
}

/// Avisa a las ventanas cuando se pone o quita el modo juego a mano.
pub fn manual_changed(app: &AppHandle) {
    crate::voice::configure(app);
    let _ = app.emit("gaming-changed", status(app));
}

#[tauri::command]
pub fn gaming_status(app: AppHandle) -> GamingStatus {
    status(&app)
}
