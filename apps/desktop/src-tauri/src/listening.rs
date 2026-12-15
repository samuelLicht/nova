//! Pausa de la escucha de la frase de activación.
//!
//! Se pausa de dos maneras: a mano (bandeja, botón del inicio o atajo) o sola
//! mientras una app de llamadas usa el micrófono, para que las voces de la
//! llamada no despierten a NOVA. El atajo para hablarle sigue funcionando.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use nova_core::calls;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

/// Cada cuánto se mira si empezó o terminó una llamada.
const CHECK_EVERY: Duration = Duration::from_secs(3);

static MANUAL: AtomicBool = AtomicBool::new(false);
static CALL: Mutex<Option<String>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListeningStatus {
    /// Pausada a mano.
    pub manual: bool,
    /// App de llamadas que tiene el micrófono, si hay una y la pausa en
    /// llamadas está encendida.
    pub call: Option<String>,
    /// La escucha de la frase de activación está en pausa ahora.
    pub paused: bool,
}

pub fn status() -> ListeningStatus {
    let manual = MANUAL.load(Ordering::Relaxed);
    let call = CALL.lock().unwrap().clone();
    ListeningStatus {
        paused: manual || call.is_some(),
        manual,
        call,
    }
}

/// `true` si la frase de activación no se debe escuchar ahora.
pub fn paused() -> bool {
    status().paused
}

fn changed(app: &AppHandle) {
    crate::voice::configure(app);
    crate::tray::refresh(app);
    let _ = app.emit("listening-status", status());
}

/// Pausa o reanuda a mano.
pub fn set_manual(app: &AppHandle, paused: bool) {
    if MANUAL.swap(paused, Ordering::Relaxed) == paused {
        return;
    }
    let _ = app.state::<AppState>().db.log_action(
        "usuario",
        if paused {
            "pausar_escucha"
        } else {
            "reanudar_escucha"
        },
        &json!({}),
        "ok",
        None,
    );
    changed(app);
}

pub fn toggle_manual(app: &AppHandle) {
    set_manual(app, !MANUAL.load(Ordering::Relaxed));
}

/// Mira si hay una llamada y avisa si cambió.
pub fn check(app: &AppHandle) {
    let voice = app.state::<AppState>().config.lock().unwrap().voice.clone();
    let found = if voice.pause_in_calls {
        calls::find_call(&calls::microphone_users(), &voice.call_apps)
    } else {
        None
    };
    let previous = {
        let mut call = CALL.lock().unwrap();
        if *call == found {
            return;
        }
        std::mem::replace(&mut *call, found.clone())
    };
    match &found {
        Some(app_name) => log::info!("llamada en {app_name}: escucha en pausa"),
        None => log::info!(
            "terminó la llamada en {}: vuelvo a escuchar",
            previous.unwrap_or_default()
        ),
    }
    changed(app);
}

/// Arranca el hilo que mira las llamadas.
pub fn start(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("nova-llamadas".into())
        .spawn(move || loop {
            check(&app);
            std::thread::sleep(CHECK_EVERY);
        });
    if let Err(e) = spawned {
        log::error!("no pude iniciar la revisión de llamadas: {e}");
    }
}

#[tauri::command]
pub fn listening_status() -> ListeningStatus {
    status()
}

#[tauri::command]
pub fn listening_set_paused(app: AppHandle, paused: bool) -> ListeningStatus {
    set_manual(&app, paused);
    status()
}
