//! Voz: une el motor de voz (Python) con el chat y la ventana.
//!
//! El motor manda eventos por el WebSocket local; aquí se reenvían a la
//! ventana como `voice-event`, y cuando llega lo que dijiste se arma un turno
//! de chat cuya respuesta se lee en voz alta.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nova_core::config::VoiceConfig;
use nova_core::voice_link::VoiceLink;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::webview::WebviewWindowBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl};

use crate::chat::{self, Source, TurnOutcome};
use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

const CORE_LABEL: &str = "core";
const CORE_SIZE: f64 = 148.0;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
/// Cuánto espera un dictado a que hables antes de olvidarse de la ventana.
const DICTATION_WINDOW: Duration = Duration::from_secs(60);

/// Un dictado pedido con el atajo: lo próximo que digas va a esa ventana.
struct Dictation {
    window: isize,
    since: Instant,
}

#[derive(Default)]
pub struct VoiceRuntime {
    link: Mutex<Option<Arc<VoiceLink>>>,
    snapshot: Mutex<VoiceSnapshot>,
    /// Hay un turno de chat que empezó por voz.
    voice_turn: Mutex<bool>,
    /// Cuenta los cambios de estado, para no esconder el núcleo con un aviso viejo.
    changes: AtomicU64,
    dictation: Mutex<Option<Dictation>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceSnapshot {
    pub connected: bool,
    pub state: String,
    pub device: String,
}

impl Default for VoiceSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            state: "apagado".into(),
            device: "sin cargar".into(),
        }
    }
}

fn link(app: &AppHandle) -> Option<Arc<VoiceLink>> {
    let state = app.state::<AppState>();
    let link = state.voice.link.lock().unwrap().clone();
    link.filter(|l| l.is_open())
}

fn require_link(app: &AppHandle) -> CmdResult<Arc<VoiceLink>> {
    link(app).ok_or_else(|| "El motor de voz no está activo todavía.".to_string())
}

/// Se conecta al motor recién arrancado.
pub fn connect(app: &AppHandle, port: u16, token: &str) {
    let handle = app.clone();
    match VoiceLink::connect(port, token, move |event| on_event(&handle, event)) {
        Ok(link) => {
            let state = app.state::<AppState>();
            *state.voice.link.lock().unwrap() = Some(Arc::new(link));
            state.voice.snapshot.lock().unwrap().connected = true;
            configure(app);
        }
        Err(err) => log::warn!("{err}"),
    }
}

/// Manda al motor los ajustes de voz guardados.
pub fn configure(app: &AppHandle) {
    let Some(link) = link(app) else { return };
    let voice = app.state::<AppState>().config.lock().unwrap().voice.clone();
    let mut settings = settings(&voice);
    if crate::gaming::is_on(app)
        && app
            .state::<AppState>()
            .config
            .lock()
            .unwrap()
            .gaming
            .free_gpu
    {
        // Jugando, la voz natural suelta la GPU y se habla con la ligera.
        settings["engine"] = json!("kokoro");
    }
    if crate::listening::paused() {
        // En pausa (a mano o por una llamada) no se escucha la frase ni se
        // sigue escuchando después de responder: las voces de la llamada
        // pasarían por órdenes. El atajo sigue funcionando.
        settings["passive"] = json!(false);
        settings["follow_up"] = json!(0);
    }
    link.send(json!({ "type": "voice_configure", "settings": settings }));
}

fn settings(voice: &VoiceConfig) -> Value {
    json!({
        "passive": voice.passive_listening,
        "wake_phrases": voice.wake_phrases,
        "wake_strict": voice.wake_strict,
        "own_detector": voice.own_wake_detector,
        "engine": voice.tts_engine,
        "voice": voice.tts_voice,
        "speed": voice.tts_speed,
        "input_device": voice.input_device,
        "output_device": voice.output_device,
        "chime": voice.activation_sound,
        "wake_model": voice.wake_model,
        "stt_model": voice.stt_model,
        "follow_up": voice.conversation_secs,
    })
}

fn on_event(app: &AppHandle, event: Value) {
    let _ = app.emit("voice-event", &event);
    let state = app.state::<AppState>();
    match event["type"].as_str().unwrap_or_default() {
        "voice_state" => {
            let mut snap = state.voice.snapshot.lock().unwrap();
            snap.state = event["state"].as_str().unwrap_or("apagado").to_string();
            if let Some(device) = event["device"].as_str() {
                snap.device = device.to_string();
            }
            drop(snap);
            refresh_core(app);
        }
        "wake" => refresh_core(app),
        "transcript" => {
            if let Some(text) = event["text"].as_str() {
                heard(app, text.to_string());
            }
        }
        "no_speech" => {
            state.voice.dictation.lock().unwrap().take();
        }
        "voice_error" => {
            let message = event["message"].as_str().unwrap_or("error de voz");
            log::warn!("voz: {message}");
            let _ = state.db.log_action(
                "voz",
                "error",
                &json!({ "tipo": event["kind"] }),
                "error",
                Some(message),
            );
        }
        "link_closed" => {
            // Este evento llega desde el hilo del canal: soltarlo en otro hilo.
            let handle = app.clone();
            std::thread::spawn(move || {
                let state = handle.state::<AppState>();
                let mut link = state.voice.link.lock().unwrap();
                if link.as_ref().is_some_and(|l| !l.is_open()) {
                    *link = None;
                }
                drop(link);
                *state.voice.snapshot.lock().unwrap() = VoiceSnapshot::default();
                let _ = handle.emit(
                    "voice-event",
                    json!({ "type": "voice_state", "state": "apagado" }),
                );
                refresh_core(&handle);
            });
        }
        _ => {}
    }
}

/// Lo que dijiste se vuelve un turno de chat, o se escribe donde estás si
/// pediste dictar.
fn heard(app: &AppHandle, text: String) {
    let state = app.state::<AppState>();
    let pending = state
        .voice
        .dictation
        .lock()
        .unwrap()
        .take()
        .filter(|d| d.since.elapsed() < DICTATION_WINDOW);
    if let Some(dictation) = pending {
        write_dictation(app, dictation.window, &text);
        return;
    }
    if let Some(rest) = dictation_request(&text) {
        if let Some(window) = nova_core::winsys::active_window() {
            write_dictation(app, window.id, &rest);
            return;
        }
    }
    if chat::is_running(&state) {
        speak(app, "Dame un momento, todavía estoy con lo anterior.");
        return;
    }
    *state.voice.voice_turn.lock().unwrap() = true;
    refresh_core(app);
    let _ = state
        .db
        .log_action("voz", "orden", &json!({ "texto": text }), "ok", None);
    let conversation = chat::view_conversation(&state);
    let started = chat::start_turn(app, conversation, text, Source::Voz, |app, outcome| {
        finished(app, outcome)
    });
    if let Err(message) = started {
        *state.voice.voice_turn.lock().unwrap() = false;
        speak(app, &message);
    }
}

/// «Dicta hola a todos» → «Hola a todos».
fn dictation_request(text: &str) -> Option<String> {
    let clean = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    let lower = clean.to_lowercase();
    let prefix = ["dictado", "dicta"]
        .into_iter()
        .find(|p| lower.starts_with(p))?;
    let rest = clean[prefix.len()..].trim_start_matches(|c: char| !c.is_alphanumeric());
    if rest.is_empty() || !clean[prefix.len()..].starts_with(|c: char| !c.is_alphanumeric()) {
        return None;
    }
    let mut chars = rest.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// Escribe lo dictado en la ventana, con un espacio al final para que el
/// siguiente dictado no quede pegado.
fn write_dictation(app: &AppHandle, window: isize, text: &str) {
    let text = text.trim();
    let state = app.state::<AppState>();
    if text.is_empty() {
        return;
    }
    let typed = nova_core::winsys::type_text(window, &format!("{text} "));
    let _ = state.db.log_action(
        "voz",
        "dictado",
        &json!({ "caracteres": text.chars().count() }),
        if typed.is_ok() { "ok" } else { "error" },
        typed.as_ref().err().map(|e| e.to_string()).as_deref(),
    );
    if let Err(err) = typed {
        log::warn!("dictado: {err}");
        speak(app, &format!("No pude escribirlo: {err}."));
    }
    refresh_core(app);
}

/// El atajo de dictar: escucha y escribe lo que digas en la ventana que
/// estás usando. Si ya está esperando el dictado, lo cancela.
pub fn dictate(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(link) = link(app) else {
        let _ = app.emit(
            "voice-event",
            json!({ "type": "voice_error", "kind": "sin_motor", "message": "El motor de voz no está activo." }),
        );
        return;
    };
    let waiting = state.voice.dictation.lock().unwrap().take().is_some();
    let listening = matches!(
        state.voice.snapshot.lock().unwrap().state.as_str(),
        "escuchando" | "transcribiendo"
    );
    if waiting && listening {
        link.send(json!({ "type": "voice_cancel" }));
        return;
    }
    let Some(window) = nova_core::winsys::active_window() else {
        speak(
            app,
            "Abre la ventana donde quieres escribir y vuelve a pedirlo.",
        );
        return;
    };
    *state.voice.dictation.lock().unwrap() = Some(Dictation {
        window: window.id,
        since: Instant::now(),
    });
    link.send(json!({ "type": "voice_listen" }));
}

fn finished(app: &AppHandle, outcome: TurnOutcome) {
    let state = app.state::<AppState>();
    *state.voice.voice_turn.lock().unwrap() = false;
    let speak_replies = state.config.lock().unwrap().voice.speak_replies;
    let reply = match &outcome.error {
        Some((kind, _)) if kind == "sin_ollama" => {
            Some("No puedo pensar ahora: Ollama no está abierto.".to_string())
        }
        Some((kind, _)) if kind == "sin_modelo" => {
            Some("Me falta descargar el modelo de lenguaje. Te dejé los pasos en el chat.".into())
        }
        Some(_) => Some("Algo falló al responder. Te dejé el detalle en el chat.".into()),
        None if outcome.stopped || outcome.content.trim().is_empty() => None,
        None => speak_replies.then(|| outcome.content.clone()),
    };
    // Solo una respuesta de verdad abre el modo conversación, no un error.
    let answered = outcome.error.is_none();
    match reply {
        Some(text) => send_speech(app, &text, answered),
        None => refresh_core(app),
    }
}

/// Una herramienta peligrosa necesita tu sí en pantalla.
pub fn ask_on_screen(app: &AppHandle) {
    speak(app, "Necesito que lo confirmes en la pantalla.");
    crate::show_main_window(app);
    let _ = app.emit("navigate", "chat");
}

/// Dice algo en voz alta si el motor de voz está activo.
pub fn say(app: &AppHandle, text: &str) {
    speak(app, text);
}

fn speak(app: &AppHandle, text: &str) {
    send_speech(app, text, false);
}

/// `follow_up`: al terminar de hablar sigue escuchando unos segundos para que
/// puedas responder sin repetir la frase de activación (modo conversación).
fn send_speech(app: &AppHandle, text: &str, follow_up: bool) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let Some(link) = link(app) else { return };
    let id = format!("r{}", NEXT.fetch_add(1, Ordering::Relaxed));
    link.send(json!({
        "type": "speak",
        "speak_id": id,
        "text": text,
        "follow_up": follow_up,
    }));
}

/// El atajo: si escucha, deja de escuchar; si habla, se calla; si no, escucha.
pub fn toggle(app: &AppHandle) {
    let Some(link) = link(app) else {
        let _ = app.emit(
            "voice-event",
            json!({ "type": "voice_error", "kind": "sin_motor", "message": "El motor de voz no está activo." }),
        );
        return;
    };
    let current = app
        .state::<AppState>()
        .voice
        .snapshot
        .lock()
        .unwrap()
        .state
        .clone();
    let kind = match current.as_str() {
        "escuchando" | "transcribiendo" => "voice_cancel",
        "hablando" => "stop_speaking",
        _ => "voice_listen",
    };
    link.send(json!({ "type": kind }));
}

// ---------- núcleo flotante ----------

fn core_active(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let voice_turn = *state.voice.voice_turn.lock().unwrap();
    let snap = state.voice.snapshot.lock().unwrap().state.clone();
    voice_turn || matches!(snap.as_str(), "escuchando" | "transcribiendo" | "hablando")
}

/// Muestra el núcleo mientras NOVA escucha, piensa o habla, y lo esconde
/// un momento después de terminar.
pub fn refresh_core(app: &AppHandle) {
    let state = app.state::<AppState>();
    let change = state.voice.changes.fetch_add(1, Ordering::Relaxed) + 1;
    let enabled = state.config.lock().unwrap().voice.floating_core;
    if enabled && core_active(app) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || show_core(&handle));
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1400));
        let state = handle.state::<AppState>();
        if state.voice.changes.load(Ordering::Relaxed) != change {
            return;
        }
        if let Some(window) = handle.get_webview_window(CORE_LABEL) {
            let _ = window.hide();
        }
    });
}

fn show_core(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(CORE_LABEL) {
        let _ = window.show();
        return;
    }
    let (x, y) = core_position(app);
    let built = WebviewWindowBuilder::new(
        app,
        CORE_LABEL,
        WebviewUrl::App("index.html?view=core".into()),
    )
    .title("NOVA")
    .inner_size(CORE_SIZE, CORE_SIZE)
    .position(x, y)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .focusable(false)
    .visible(true)
    .build();
    if let Err(err) = built {
        log::warn!("no pude mostrar el núcleo flotante: {err}");
    }
}

/// Esquina inferior derecha del monitor principal, sobre la barra de tareas.
fn core_position(app: &AppHandle) -> (f64, f64) {
    let margin = 24.0;
    match app.primary_monitor() {
        Ok(Some(monitor)) => {
            let scale = monitor.scale_factor();
            let area = monitor.work_area();
            let x = (f64::from(area.position.x) + f64::from(area.size.width)) / scale;
            let y = (f64::from(area.position.y) + f64::from(area.size.height)) / scale;
            (x - CORE_SIZE - margin, y - CORE_SIZE - margin)
        }
        _ => (margin, margin),
    }
}

// ---------- comandos de la ventana ----------

#[tauri::command]
pub fn voice_state(state: State<'_, AppState>) -> VoiceSnapshot {
    let mut snap = state.voice.snapshot.lock().unwrap().clone();
    snap.connected = state
        .voice
        .link
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|l| l.is_open());
    snap
}

#[tauri::command]
pub fn voice_toggle(app: AppHandle) {
    toggle(&app);
}

#[tauri::command]
pub fn voice_stop_speaking(app: AppHandle) -> CmdResult<()> {
    require_link(&app)?.send(json!({ "type": "stop_speaking" }));
    Ok(())
}

#[tauri::command]
pub fn voice_speak(app: AppHandle, text: String) -> CmdResult<()> {
    require_link(&app)?;
    speak(&app, &text);
    Ok(())
}

#[tauri::command]
pub async fn voice_preview(app: AppHandle, voice: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        require_link(&app)?
            .request(
                json!({ "type": "voice_preview", "voice": voice }),
                REQUEST_TIMEOUT,
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn voice_models(app: AppHandle) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        require_link(&app)?
            .request(json!({ "type": "models_status" }), REQUEST_TIMEOUT)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn voice_download(app: AppHandle) -> CmdResult<()> {
    require_link(&app)?.send(json!({ "type": "models_download" }));
    let _ = app.state::<AppState>().db.log_action(
        "usuario",
        "descargar_modelos_voz",
        &json!({}),
        "ok",
        None,
    );
    Ok(())
}

#[tauri::command]
pub async fn voice_devices(app: AppHandle) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        require_link(&app)?
            .request(json!({ "type": "devices" }), REQUEST_TIMEOUT)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn show_main(app: AppHandle) {
    crate::show_main_window(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_carry_every_voice_option() {
        let voice = VoiceConfig {
            tts_voice: "em_santa".into(),
            tts_engine: "chatterbox".into(),
            input_device: Some("Micrófono".into()),
            ..VoiceConfig::default()
        };
        let value = settings(&voice);
        assert_eq!(value["voice"], "em_santa");
        assert_eq!(value["engine"], "chatterbox");
        assert_eq!(value["passive"], true);
        assert_eq!(value["input_device"], "Micrófono");
        assert_eq!(value["output_device"], Value::Null);
        assert_eq!(value["stt_model"], "large-v3-turbo");
        assert_eq!(value["wake_phrases"], json!(["activación nova"]));
        assert_eq!(value["wake_strict"], json!(true));
        assert_eq!(value["own_detector"], json!(true));
    }

    #[test]
    fn understands_spoken_dictation() {
        assert_eq!(
            dictation_request("Dicta: hola a todos.").as_deref(),
            Some("Hola a todos.")
        );
        assert_eq!(
            dictation_request("¡dicta nos vemos mañana!").as_deref(),
            Some("Nos vemos mañana!")
        );
        assert_eq!(
            dictation_request("dictado, listo").as_deref(),
            Some("Listo")
        );
        assert_eq!(dictation_request("dictadura de los números"), None);
        assert_eq!(dictation_request("dicta"), None);
        assert_eq!(dictation_request("abre chrome"), None);
    }
}
