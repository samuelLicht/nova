//! Chat con el modelo local: un turno a la vez, en un hilo aparte, y los
//! eventos llegan a la ventana como `chat-event`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nova_core::agent::{ChatEvent, Confirmer, Turn, TurnSettings};
use nova_core::assist::OllamaAssist;
use nova_core::chats::{Conversation, StoredMessage};
use nova_core::config::Config;
use nova_core::diagnostics;
use nova_core::llm::{has_model, Ollama};
use nova_core::memory::{Embedder, Memories, OllamaEmbedder};
use nova_core::persona::system_prompt;
use nova_core::spotify::MusicPlayer;
use nova_core::tools::{SystemHost, ToolContext, Toolbox};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

/// Tiempo que espera una confirmación antes de darla por negada.
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(120);

/// Confirmaciones pendientes de herramientas peligrosas.
#[derive(Default)]
pub struct PendingConfirms {
    answers: Mutex<HashMap<String, Option<bool>>>,
    changed: Condvar,
}

impl PendingConfirms {
    /// Guarda la respuesta del usuario. `false` si no había nada esperando.
    pub fn answer(&self, call_id: &str, approved: bool) -> bool {
        let mut answers = self.answers.lock().unwrap();
        match answers.get_mut(call_id) {
            Some(slot) => {
                *slot = Some(approved);
                self.changed.notify_all();
                true
            }
            None => false,
        }
    }
}

impl Confirmer for PendingConfirms {
    fn wait(&self, call_id: &str, cancel: &AtomicBool) -> bool {
        let deadline = Instant::now() + CONFIRM_TIMEOUT;
        let mut answers = self.answers.lock().unwrap();
        answers.insert(call_id.to_string(), None);
        let approved = loop {
            if let Some(Some(answer)) = answers.get(call_id) {
                break *answer;
            }
            if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
                break false;
            }
            answers = self
                .changed
                .wait_timeout(answers, Duration::from_millis(250))
                .unwrap()
                .0;
        };
        answers.remove(call_id);
        approved
    }
}

#[derive(Default)]
pub struct ChatRuntime {
    /// Señal de cancelación del turno en curso, si hay uno.
    running: Mutex<Option<Arc<AtomicBool>>>,
    confirms: Arc<PendingConfirms>,
    host: Mutex<Option<Arc<SystemHost>>>,
    /// Conversación abierta en la ventana: ahí siguen las órdenes por voz.
    view: Mutex<Option<i64>>,
}

/// De dónde vino el mensaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Texto,
    Voz,
}

/// Lo que dejó un turno, para decidir qué decir en voz alta.
#[derive(Debug, Default)]
pub struct TurnOutcome {
    pub content: String,
    pub stopped: bool,
    pub error: Option<(String, String)>,
}

/// Mensaje que llegó por fuera de la caja de texto (por ahora, la voz).
#[derive(Debug, Clone, Serialize)]
struct ExternalMessage<'a> {
    text: &'a str,
    source: Source,
    conversation_id: Option<i64>,
}

impl ChatRuntime {
    pub(crate) fn host(&self) -> CmdResult<Arc<SystemHost>> {
        let mut host = self.host.lock().unwrap();
        if host.is_none() {
            *host = Some(Arc::new(SystemHost::new().map_err(|e| e.to_string())?));
        }
        Ok(host.clone().unwrap())
    }
}

/// Modelo configurado o, si está vacío, el recomendado para este equipo.
pub(crate) fn chosen_model(state: &AppState, config: &Config) -> String {
    if !config.ai.model.trim().is_empty() {
        return config.ai.model.trim().to_string();
    }
    let mut hardware = state.hardware.lock().unwrap();
    if hardware.is_none() {
        *hardware = diagnostics::hardware_report().ok();
    }
    hardware
        .as_ref()
        .map(|h| h.recommendation.llm_model.clone())
        .unwrap_or_else(|| "qwen3.5:4b".into())
}

#[tauri::command]
pub fn chat_send(app: AppHandle, conversation_id: Option<i64>, text: String) -> CmdResult<()> {
    start_turn(&app, conversation_id, text, Source::Texto, |_, _| {})
}

/// Empieza un turno en un hilo aparte. `on_event` ve cada evento además de la
/// ventana; `finish` recibe el resultado cuando termina.
pub fn start_turn(
    app: &AppHandle,
    conversation_id: Option<i64>,
    text: String,
    source: Source,
    finish: impl FnOnce(&AppHandle, TurnOutcome) + Send + 'static,
) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let cancel = {
        let mut running = state.chat.running.lock().unwrap();
        if running.is_some() {
            return Err("Espera a que termine la respuesta actual.".into());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *running = Some(cancel.clone());
        cancel
    };
    if source == Source::Voz {
        let _ = app.emit(
            "chat-external",
            ExternalMessage {
                text: &text,
                source,
                conversation_id,
            },
        );
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let mut outcome = TurnOutcome::default();
        if let Err(message) = run_turn(
            &handle,
            &state,
            conversation_id,
            &text,
            source,
            &cancel,
            &mut outcome,
        ) {
            outcome.error = Some(("otro".into(), message.clone()));
            let _ = handle.emit(
                "chat-event",
                ChatEvent::Error {
                    kind: "otro".into(),
                    message,
                },
            );
        }
        *state.chat.running.lock().unwrap() = None;
        let _ = handle.emit("chat-idle", ());
        finish(&handle, outcome);
    });
    Ok(())
}

/// Conversación donde sigue lo que se diga por voz.
pub fn view_conversation(state: &AppState) -> Option<i64> {
    *state.chat.view.lock().unwrap()
}

pub fn is_running(state: &AppState) -> bool {
    state.chat.running.lock().unwrap().is_some()
}

/// Imágenes\NOVA\Capturas, donde se guardan los pantallazos.
pub fn captures_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .picture_dir()
        .ok()
        .map(|d| d.join("NOVA").join("Capturas"))
}

/// El modelo de embeddings local, si está configurado.
pub fn embedder_for(config: &Config) -> Option<OllamaEmbedder> {
    let model = config.ai.embed_model.trim();
    (!model.is_empty()).then(|| OllamaEmbedder::new(&config.ai.ollama_url, model))
}

fn run_turn(
    app: &AppHandle,
    state: &AppState,
    conversation_id: Option<i64>,
    text: &str,
    source: Source,
    cancel: &AtomicBool,
    outcome: &mut TurnOutcome,
) -> CmdResult<()> {
    let config = state.config.lock().unwrap().clone();
    let model = chosen_model(state, &config);
    let host = state.chat.host()?;
    let backend = Ollama::new(&config.ai.ollama_url);
    let mut toolbox = Toolbox::default();
    if !config.permissions.search_contents {
        toolbox = toolbox.without("buscar_contenido");
    }
    let folders = config.permissions.allowed_folders.clone();
    let notes_dir = app
        .path()
        .document_dir()
        .ok()
        .map(|d| d.join("NOVA").join("Notas"));
    let now = chrono_now();
    let embedder = embedder_for(&config);
    let embedder_ref = embedder.as_ref().map(|e| e as &dyn Embedder);
    let music = crate::music::player(app);
    let captures_dir = captures_dir(app);
    let weather = nova_core::briefing::OpenMeteo::new(config.proactive.weather_here);
    let assist = OllamaAssist::new(
        &config.ai.ollama_url,
        &model,
        &config.ai.vision_model,
        config.ai.keep_alive_secs,
        config.ai.context_tokens,
    );
    // Si falla la memoria, el turno sigue sin ella.
    let memories = Memories::new(&state.db)
        .context_for(text, embedder_ref, 8)
        .unwrap_or_default();
    let turn = Turn {
        db: &state.db,
        backend: &backend,
        toolbox: &toolbox,
        tools: ToolContext {
            allowed_folders: &folders,
            host: host.as_ref(),
            db: Some(&state.db),
            notes_dir: notes_dir.as_deref(),
            embedder: embedder_ref,
            music: music.as_deref().map(|m| m as &dyn MusicPlayer),
            user_text: None,
            assist: Some(&assist),
            captures_dir: captures_dir.as_deref(),
            weather: Some(&weather),
        },
        confirmer: state.chat.confirms.as_ref(),
        settings: TurnSettings {
            model,
            think: config.ai.think,
            keep_alive_secs: config.ai.keep_alive_secs,
            context_tokens: config.ai.context_tokens,
            system_prompt: system_prompt(
                &config.user,
                now,
                &folders,
                source == Source::Voz,
                &memories,
            ),
        },
        cancel,
    };
    // Los errores del turno ya llegan a la ventana como evento.
    let _ = turn.run(conversation_id, text, &mut |event| {
        match &event {
            ChatEvent::Start {
                conversation_id, ..
            } => {
                *state.chat.view.lock().unwrap() = Some(*conversation_id);
            }
            ChatEvent::Done { content, stopped } => {
                outcome.content = content.clone();
                outcome.stopped = *stopped;
            }
            ChatEvent::Error { kind, message } => {
                outcome.error = Some((kind.clone(), message.clone()));
            }
            ChatEvent::ToolStart {
                needs_confirmation: true,
                ..
            } if source == Source::Voz => crate::voice::ask_on_screen(app),
            ChatEvent::ToolResult { ok: true, .. } => {
                // Puede haber cambiado la agenda: la página se refresca y la cola se sube.
                state.agenda.sync_now_soon();
                crate::agenda::changed(app);
                let _ = app.emit("memory-changed", ());
                let _ = app.emit("routines-changed", ());
            }
            _ => {}
        }
        let _ = app.emit("chat-event", event);
    });
    Ok(())
}

fn chrono_now() -> chrono::DateTime<chrono::FixedOffset> {
    chrono::Local::now().fixed_offset()
}

#[tauri::command]
pub fn chat_cancel(state: State<'_, AppState>) -> bool {
    match state.chat.running.lock().unwrap().as_ref() {
        Some(cancel) => {
            cancel.store(true, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

/// La ventana avisa qué conversación tiene abierta (`None`: una nueva).
#[tauri::command]
pub fn chat_view(state: State<'_, AppState>, conversation_id: Option<i64>) {
    *state.chat.view.lock().unwrap() = conversation_id;
}

#[tauri::command]
pub fn chat_running(state: State<'_, AppState>) -> bool {
    state.chat.running.lock().unwrap().is_some()
}

#[tauri::command]
pub fn chat_confirm(state: State<'_, AppState>, call_id: String, approved: bool) -> bool {
    state.chat.confirms.answer(&call_id, approved)
}

#[tauri::command]
pub fn list_conversations(state: State<'_, AppState>) -> CmdResult<Vec<Conversation>> {
    state.db.list_conversations(100).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_conversation(state: State<'_, AppState>, id: i64) -> CmdResult<Vec<StoredMessage>> {
    state
        .db
        .conversation_messages(id, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_conversation(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    if let Some(cancel) = state.chat.running.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
    {
        let mut view = state.chat.view.lock().unwrap();
        if *view == Some(id) {
            *view = None;
        }
    }
    state.db.delete_conversation(id).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct LlmStatus {
    pub available: bool,
    pub version: Option<String>,
    pub model: String,
    pub model_ready: bool,
    pub models: Vec<String>,
}

#[tauri::command]
pub async fn llm_status(app: AppHandle) -> CmdResult<LlmStatus> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let config = state.config.lock().unwrap().clone();
        let model = chosen_model(&state, &config);
        let status = Ollama::new(&config.ai.ollama_url).status();
        Ok(LlmStatus {
            available: status.available,
            version: status.version,
            model_ready: has_model(&status.models, &model),
            model,
            models: status.models,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_answers_reach_the_waiting_turn() {
        let confirms = Arc::new(PendingConfirms::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let waiter = {
            let confirms = confirms.clone();
            let cancel = cancel.clone();
            std::thread::spawn(move || confirms.wait("7-0", &cancel))
        };
        while !confirms.answer("7-0", true) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(waiter.join().unwrap());
        assert!(!confirms.answer("7-0", true), "ya no está pendiente");
    }

    #[test]
    fn cancelling_denies_a_pending_confirmation() {
        let confirms = Arc::new(PendingConfirms::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let waiter = {
            let confirms = confirms.clone();
            let cancel = cancel.clone();
            std::thread::spawn(move || confirms.wait("8-0", &cancel))
        };
        std::thread::sleep(Duration::from_millis(50));
        cancel.store(true, Ordering::Relaxed);
        assert!(!waiter.join().unwrap());
    }
}
