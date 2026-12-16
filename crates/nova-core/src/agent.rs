//! Un turno de conversación: el mensaje del usuario, las rondas de
//! herramientas que pida el modelo y la respuesta final.
//!
//! Todo queda guardado en la base de datos y cada herramienta en el
//! historial de acciones. Las herramientas peligrosas esperan confirmación.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use serde_json::Value;

use crate::chats::title_from;
use crate::db::Database;
use crate::error::{NovaError, Result};
use crate::intent;
use crate::llm::{ChatBackend, ChatMessage, ChatRequest};
use crate::tools::{Risk, ToolContext, ToolOutcome, Toolbox};

/// Texto con el que se guarda una acción que el usuario no permitió.
pub const DECLINED: &str = "el usuario no permitió esta acción.";
/// Lo que recibe el modelo cuando llama una acción que nadie pidió.
pub const BLOCKED: &str = "no ejecuté esta herramienta porque el último mensaje del usuario no \
pide esa acción. Responde a lo que dijo con texto, sin herramientas. Si crees que la acción le \
sirve, ofrécela en una frase y espera a que te diga que sí.";
/// Lo que recibe el modelo cuando dice que hizo algo sin llamar ninguna herramienta.
pub const NOT_DONE: &str = "Todavía no hiciste nada: no llamaste ninguna herramienta, así que \
lo que dijiste no pasó. Si el usuario pidió una acción o te dijo que sí a algo que ofreciste, \
llama ahora la herramienta que corresponde. Si te falta un dato, pregúntalo. Si no pidió ninguna \
acción, respóndele sin decir que hiciste algo.";

/// Mensajes anteriores que se le pasan al modelo.
pub const HISTORY_MESSAGES: u32 = 30;
/// Rondas de herramientas antes de cortar, para no quedar en un ciclo.
pub const MAX_ROUNDS: usize = 6;
/// Largo máximo de un mensaje del usuario.
pub const MAX_INPUT_CHARS: usize = 8000;

/// Lo que la interfaz ve pasar durante un turno.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    Start {
        conversation_id: i64,
        title: String,
    },
    Delta {
        text: String,
    },
    /// Empieza una ronda nueva de texto después de herramientas.
    Round,
    /// Quita de la pantalla el texto de la ronda: dijo que hizo algo sin
    /// hacerlo y se le pide de nuevo.
    Retract {
        text: String,
    },
    ToolStart {
        id: String,
        name: String,
        label: String,
        args: Value,
        risk: Risk,
        needs_confirmation: bool,
        /// Lo que la acción va a tocar, para que el permiso lo diga claro.
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    ToolResult {
        id: String,
        ok: bool,
        summary: String,
    },
    Done {
        content: String,
        stopped: bool,
    },
    Error {
        kind: String,
        message: String,
    },
}

/// Espera la respuesta del usuario a una confirmación.
pub trait Confirmer: Send + Sync {
    /// `true` si la permitió. Debe volver con `false` si se cancela el turno
    /// o pasa demasiado tiempo.
    fn wait(&self, call_id: &str, cancel: &AtomicBool) -> bool;
}

#[derive(Debug, Clone)]
pub struct TurnSettings {
    pub model: String,
    pub think: bool,
    pub keep_alive_secs: u32,
    pub context_tokens: u32,
    pub system_prompt: String,
}

pub struct Turn<'a> {
    pub db: &'a Database,
    pub backend: &'a dyn ChatBackend,
    pub toolbox: &'a Toolbox,
    pub tools: ToolContext<'a>,
    pub confirmer: &'a dyn Confirmer,
    pub settings: TurnSettings,
    pub cancel: &'a AtomicBool,
}

/// Clase de error para que la interfaz muestre la ayuda correcta.
pub fn error_kind(err: &NovaError) -> &'static str {
    match err {
        NovaError::OllamaUnavailable => "sin_ollama",
        NovaError::ModelMissing(_) => "sin_modelo",
        _ => "otro",
    }
}

/// El pedido con el que se revisan las acciones: el mensaje nuevo y, si NOVA
/// terminó su respuesta anterior con una pregunta, el mensaje anterior del usuario.
fn request_from(history: &[ChatMessage], text: &str) -> String {
    // El último mensaje del historial es el que acaba de llegar.
    let earlier = &history[..history.len().saturating_sub(1)];
    let reply = earlier
        .iter()
        .rev()
        .take_while(|m| m.role != "user")
        .find(|m| m.role == "assistant" && !m.content.trim().is_empty())
        .map(|m| m.content.as_str());
    let previous_user = earlier
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.as_str());
    intent::request_text(previous_user, reply, text)
}

/// Deja el historial empezando en un mensaje del usuario, para no mandar
/// resultados de herramientas sin la llamada que los pidió.
fn trim_history(mut history: Vec<ChatMessage>) -> Vec<ChatMessage> {
    let start = history
        .iter()
        .position(|m| m.role == "user")
        .unwrap_or(history.len());
    history.drain(..start);
    history
}

impl Turn<'_> {
    /// Corre un turno completo y devuelve el id de la conversación.
    pub fn run(
        &self,
        conversation_id: Option<i64>,
        text: &str,
        emit: &mut dyn FnMut(ChatEvent),
    ) -> Result<i64> {
        let text = text.trim();
        if text.is_empty() {
            return Err(NovaError::Tool("el mensaje está vacío".into()));
        }
        if text.chars().count() > MAX_INPUT_CHARS {
            return Err(NovaError::Tool(format!(
                "el mensaje pasa de {MAX_INPUT_CHARS} caracteres"
            )));
        }
        let (id, title) = match conversation_id {
            Some(id) if self.db.conversation_exists(id)? => (id, None),
            _ => {
                let title = title_from(text);
                (self.db.create_conversation(&title)?, Some(title))
            }
        };
        emit(ChatEvent::Start {
            conversation_id: id,
            title: title.unwrap_or_default(),
        });
        self.db.add_message(id, &ChatMessage::user(text))?;

        let history = self
            .db
            .conversation_messages(id, Some(HISTORY_MESSAGES))?
            .iter()
            .map(|m| m.to_chat())
            .collect();
        let history = trim_history(history);
        let request = request_from(&history, text);
        let mut messages = vec![ChatMessage::system(&self.settings.system_prompt)];
        messages.extend(history);

        match self.rounds(id, &request, messages, emit) {
            Ok(()) => Ok(id),
            Err(err) => {
                emit(ChatEvent::Error {
                    kind: error_kind(&err).into(),
                    message: err.to_string(),
                });
                Err(err)
            }
        }
    }

    fn rounds(
        &self,
        id: i64,
        user_text: &str,
        mut messages: Vec<ChatMessage>,
        emit: &mut dyn FnMut(ChatEvent),
    ) -> Result<()> {
        let definitions = self.toolbox.definitions();
        // Alguna herramienta corrió en este turno.
        let mut acted = false;
        // Ya se le pidió una vez que hiciera lo que dijo.
        let mut nudged = false;
        for round in 0..MAX_ROUNDS {
            if round > 0 {
                emit(ChatEvent::Round);
            }
            let request = ChatRequest {
                model: self.settings.model.clone(),
                messages: messages.clone(),
                tools: definitions.clone(),
                think: self.settings.think,
                keep_alive_secs: self.settings.keep_alive_secs,
                context_tokens: self.settings.context_tokens,
            };
            let mut partial = String::new();
            let result = self.backend.chat(
                &request,
                &mut |delta| {
                    partial.push_str(delta);
                    emit(ChatEvent::Delta {
                        text: delta.to_string(),
                    });
                },
                self.cancel,
            );
            let reply = match result {
                Ok(reply) => reply,
                Err(NovaError::Cancelled) => {
                    let content = partial.trim().to_string();
                    if !content.is_empty() {
                        self.db
                            .add_message(id, &ChatMessage::assistant(&content, Vec::new()))?;
                    }
                    emit(ChatEvent::Done {
                        content,
                        stopped: true,
                    });
                    return Ok(());
                }
                Err(err) => return Err(err),
            };

            let content = reply.content.trim().to_string();
            if reply.tool_calls.is_empty()
                && !acted
                && !nudged
                && round + 1 < MAX_ROUNDS
                && intent::claims_action(&content)
            {
                // Dijo que lo hizo sin hacerlo: no se guarda y se le pide de nuevo.
                nudged = true;
                emit(ChatEvent::Retract { text: partial });
                messages.push(ChatMessage::assistant(&content, Vec::new()));
                messages.push(ChatMessage::system(NOT_DONE));
                continue;
            }
            let assistant = ChatMessage::assistant(&content, reply.tool_calls.clone());
            let message_id = self.db.add_message(id, &assistant)?;
            messages.push(assistant);

            if reply.tool_calls.is_empty() {
                emit(ChatEvent::Done {
                    content,
                    stopped: false,
                });
                return Ok(());
            }

            for (index, call) in reply.tool_calls.iter().enumerate() {
                let call_id = format!("{message_id}-{index}");
                let name = call.function.name.as_str();
                let outcome = if intent::asks_for(self.toolbox, name, user_text) {
                    acted = true;
                    let outcome =
                        self.run_tool(&call_id, name, &call.function.arguments, user_text, emit);
                    emit(ChatEvent::ToolResult {
                        id: call_id,
                        ok: outcome.ok,
                        summary: outcome.summary.clone(),
                    });
                    outcome
                } else {
                    self.block_tool(name, &call.function.arguments)
                };
                let tool_message = ChatMessage::tool(name, &outcome.content);
                self.db.add_message(id, &tool_message)?;
                messages.push(tool_message);
            }

            if self.cancel.load(Ordering::Relaxed) {
                emit(ChatEvent::Done {
                    content: String::new(),
                    stopped: true,
                });
                return Ok(());
            }
        }

        let content = "Paré aquí porque encadené demasiadas herramientas seguidas. \
                       ¿Me dices qué parte quieres que retome?"
            .to_string();
        self.db
            .add_message(id, &ChatMessage::assistant(&content, Vec::new()))?;
        emit(ChatEvent::Delta {
            text: content.clone(),
        });
        emit(ChatEvent::Done {
            content,
            stopped: false,
        });
        Ok(())
    }

    fn run_tool(
        &self,
        call_id: &str,
        name: &str,
        args: &Value,
        user_text: &str,
        emit: &mut dyn FnMut(ChatEvent),
    ) -> ToolOutcome {
        let tools = ToolContext {
            user_text: Some(user_text),
            ..self.tools
        };
        let spec = self.toolbox.get(name);
        let risk = spec.map(|s| s.risk).unwrap_or(Risk::Lectura);
        let mut needs_confirmation = risk == Risk::Peligrosa;
        let mut target = None;
        if needs_confirmation {
            match self.toolbox.target(name, args, &tools) {
                // No va a hacer nada (por ejemplo, no sabe qué recuerdo es): no pregunta.
                Some(None) => needs_confirmation = false,
                Some(Some(text)) => target = Some(text),
                None => {}
            }
        }
        emit(ChatEvent::ToolStart {
            id: call_id.to_string(),
            name: name.to_string(),
            label: spec.map(|s| s.label).unwrap_or(name).to_string(),
            args: args.clone(),
            risk,
            needs_confirmation,
            target,
        });

        let (outcome, status) = match self.toolbox.validate(name, args) {
            Err(err) => (failed(err.to_string()), "error"),
            Ok(clean) => {
                if self.cancel.load(Ordering::Relaxed) {
                    (
                        declined("Detuviste la respuesta antes de esta acción."),
                        "cancelada",
                    )
                } else if needs_confirmation && !self.confirmer.wait(call_id, self.cancel) {
                    (
                        declined("No lo permitiste, así que no lo hice."),
                        "cancelada",
                    )
                } else {
                    let outcome = self.toolbox.execute(name, &clean, &tools);
                    let status = if outcome.ok { "ok" } else { "error" };
                    (outcome, status)
                }
            }
        };
        let params = match args {
            Value::Object(_) => args.clone(),
            _ => Value::Null,
        };
        if let Err(err) = self
            .db
            .log_action("chat", name, &params, status, Some(&outcome.summary))
        {
            log::warn!("no se pudo registrar la acción {name}: {err}");
        }
        outcome
    }
}

impl Turn<'_> {
    /// El modelo pidió una acción que el usuario no pidió: no se ejecuta ni
    /// se muestra, y el modelo recibe la razón para responder con texto.
    fn block_tool(&self, name: &str, args: &Value) -> ToolOutcome {
        let params = match args {
            Value::Object(_) => args.clone(),
            _ => Value::Null,
        };
        let summary = "No la ejecuté porque el mensaje no pedía esa acción.";
        if let Err(err) = self
            .db
            .log_action("chat", name, &params, "cancelada", Some(summary))
        {
            log::warn!("no se pudo registrar la acción {name}: {err}");
        }
        ToolOutcome {
            ok: false,
            summary: summary.into(),
            content: format!("Error: {BLOCKED}"),
        }
    }
}

fn failed(message: String) -> ToolOutcome {
    ToolOutcome {
        ok: false,
        summary: message.clone(),
        content: format!("Error: {message}"),
    }
}

fn declined(summary: &str) -> ToolOutcome {
    ToolOutcome {
        ok: false,
        summary: summary.into(),
        content: format!("Error: {DECLINED} No la hagas ni la intentes de otra forma."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{ChatReply, FunctionCall, ToolCall};
    use crate::tools::testing::FakeHost;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// Modelo falso que devuelve respuestas preparadas en orden.
    struct Script {
        replies: Mutex<Vec<Result<ChatReply>>>,
        seen: Mutex<Vec<ChatRequest>>,
    }

    impl Script {
        fn new(replies: Vec<Result<ChatReply>>) -> Self {
            Self {
                replies: Mutex::new(replies.into_iter().rev().collect()),
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    impl ChatBackend for Script {
        fn chat(
            &self,
            request: &ChatRequest,
            on_delta: &mut dyn FnMut(&str),
            _cancel: &AtomicBool,
        ) -> Result<ChatReply> {
            self.seen.lock().unwrap().push(request.clone());
            let reply = self
                .replies
                .lock()
                .unwrap()
                .pop()
                .unwrap_or_else(|| Ok(text("fin")));
            if let Ok(r) = &reply {
                for word in r.content.split_inclusive(' ') {
                    on_delta(word);
                }
            }
            reply
        }
    }

    struct Answer(bool);

    impl Confirmer for Answer {
        fn wait(&self, _: &str, _: &AtomicBool) -> bool {
            self.0
        }
    }

    fn text(content: &str) -> ChatReply {
        ChatReply {
            content: content.into(),
            ..Default::default()
        }
    }

    fn call(name: &str, args: Value) -> ChatReply {
        ChatReply {
            content: String::new(),
            tool_calls: vec![ToolCall {
                function: FunctionCall {
                    name: name.into(),
                    arguments: args,
                },
            }],
            eval_tokens: 0,
        }
    }

    struct Harness {
        db: Database,
        host: FakeHost,
        toolbox: Toolbox,
        cancel: AtomicBool,
        folders: Vec<PathBuf>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                db: Database::open_in_memory().unwrap(),
                host: FakeHost {
                    running: vec!["chrome"],
                    ..Default::default()
                },
                toolbox: Toolbox::default(),
                cancel: AtomicBool::new(false),
                folders: Vec::new(),
            }
        }

        fn run(
            &self,
            backend: &Script,
            confirm: bool,
            conversation: Option<i64>,
            text: &str,
        ) -> (Result<i64>, Vec<ChatEvent>) {
            let confirmer = Answer(confirm);
            let turn = Turn {
                db: &self.db,
                backend,
                toolbox: &self.toolbox,
                tools: ToolContext {
                    allowed_folders: &self.folders,
                    host: &self.host,
                    db: None,
                    notes_dir: None,
                    embedder: None,
                    music: None,
                    user_text: None,
                    assist: None,
                    captures_dir: None,
                    weather: None,
                },
                confirmer: &confirmer,
                settings: TurnSettings {
                    model: "qwen3.5:9b".into(),
                    think: false,
                    keep_alive_secs: 300,
                    context_tokens: 8192,
                    system_prompt: "Eres NOVA.".into(),
                },
                cancel: &self.cancel,
            };
            let mut events = Vec::new();
            let result = turn.run(conversation, text, &mut |e| events.push(e));
            (result, events)
        }
    }

    #[test]
    fn plain_answer_is_streamed_and_saved() {
        let h = Harness::new();
        let backend = Script::new(vec![Ok(text("Hola Sam, ¿en qué te ayudo?"))]);
        let (id, events) = h.run(&backend, true, None, "  hola nova  ");
        let id = id.unwrap();
        assert_eq!(
            events[0],
            ChatEvent::Start {
                conversation_id: id,
                title: "hola nova".into()
            }
        );
        assert!(events.iter().any(|e| matches!(e, ChatEvent::Delta { .. })));
        assert_eq!(
            events.last().unwrap(),
            &ChatEvent::Done {
                content: "Hola Sam, ¿en qué te ayudo?".into(),
                stopped: false
            }
        );
        let saved = h.db.conversation_messages(id, None).unwrap();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0].content, "hola nova");
        let sent = backend.seen.lock().unwrap();
        assert_eq!(sent[0].messages[0].role, "system");
        assert!(!sent[0].tools.is_empty());
    }

    #[test]
    fn tool_round_trip_reaches_the_model() {
        let h = Harness::new();
        let backend = Script::new(vec![
            Ok(call("abrir_app", serde_json::json!({"app": "calculadora"}))),
            Ok(text("Listo, abrí la calculadora.")),
        ]);
        let (id, events) = h.run(&backend, true, None, "abre la calculadora");
        let id = id.unwrap();
        assert!(events.iter().any(|e| matches!(
            e,
            ChatEvent::ToolResult { ok: true, summary, .. } if summary == "Abrí calculadora"
        )));
        assert_eq!(h.host.opened.lock().unwrap().len(), 1);
        let sent = backend.seen.lock().unwrap();
        let last = sent[1].messages.last().unwrap();
        assert_eq!(last.role, "tool");
        assert_eq!(last.tool_name.as_deref(), Some("abrir_app"));
        let roles: Vec<_> =
            h.db.conversation_messages(id, None)
                .unwrap()
                .into_iter()
                .map(|m| m.role)
                .collect();
        assert_eq!(roles, ["user", "assistant", "tool", "assistant"]);
        let log = h.db.recent_actions(5).unwrap();
        assert_eq!(log[0].action, "abrir_app");
        assert_eq!(log[0].status, "ok");
    }

    #[test]
    fn claimed_action_without_tool_is_asked_again() {
        let h = Harness::new();
        let backend = Script::new(vec![
            Ok(text("Listo, abrí la calculadora.")),
            Ok(call("abrir_app", serde_json::json!({"app": "calculadora"}))),
            Ok(text("Ahora sí abrí la calculadora.")),
        ]);
        let (id, events) = h.run(&backend, true, None, "abre la calculadora");
        let id = id.unwrap();
        assert!(events.iter().any(|e| matches!(
            e,
            ChatEvent::Retract { text } if text == "Listo, abrí la calculadora."
        )));
        assert_eq!(h.host.opened.lock().unwrap().len(), 1);
        let sent = backend.seen.lock().unwrap();
        let nudge = sent[1].messages.last().unwrap();
        assert_eq!(nudge.role, "system");
        assert_eq!(nudge.content, NOT_DONE);
        // La respuesta falsa no queda guardada.
        let saved: Vec<_> =
            h.db.conversation_messages(id, None)
                .unwrap()
                .into_iter()
                .map(|m| m.content)
                .collect();
        assert!(!saved.iter().any(|c| c == "Listo, abrí la calculadora."));
    }

    #[test]
    fn answer_after_a_question_can_finish_the_action() {
        let h = Harness::new();
        let first = Script::new(vec![Ok(text("¿Qué aplicación quieres que abra?"))]);
        let (id, _) = h.run(&first, true, None, "ábreme una aplicación");
        let id = id.unwrap();
        let second = Script::new(vec![
            Ok(call("abrir_app", serde_json::json!({"app": "calculadora"}))),
            Ok(text("Listo.")),
        ]);
        let (_, events) = h.run(&second, true, Some(id), "la calculadora");
        assert!(events
            .iter()
            .any(|e| matches!(e, ChatEvent::ToolResult { ok: true, .. })));
    }

    #[test]
    fn dangerous_tool_waits_for_confirmation() {
        let h = Harness::new();
        let backend = Script::new(vec![
            Ok(call("cerrar_app", serde_json::json!({"proceso": "chrome"}))),
            Ok(text("Entendido, no lo cierro.")),
        ]);
        let (_, events) = h.run(&backend, false, None, "cierra chrome");
        assert!(events.iter().any(|e| matches!(
            e,
            ChatEvent::ToolStart {
                needs_confirmation: true,
                risk: Risk::Peligrosa,
                ..
            }
        )));
        assert!(h.host.killed.lock().unwrap().is_empty());
        assert_eq!(h.db.recent_actions(1).unwrap()[0].status, "cancelada");

        let backend = Script::new(vec![
            Ok(call("cerrar_app", serde_json::json!({"proceso": "chrome"}))),
            Ok(text("Cerré Chrome.")),
        ]);
        h.run(&backend, true, None, "cierra chrome").0.unwrap();
        assert_eq!(*h.host.killed.lock().unwrap(), vec!["chrome"]);
    }

    #[test]
    fn actions_nobody_asked_for_are_blocked() {
        let h = Harness::new();
        let backend = Script::new(vec![
            Ok(call("abrir_app", serde_json::json!({"app": "navegador"}))),
            Ok(text("La clave es la constancia.")),
        ]);
        let (result, events) = h.run(&backend, true, None, "cual es la clave de aprenderlo");
        assert!(result.is_ok());
        assert!(h.host.opened.lock().unwrap().is_empty());
        assert!(!events.iter().any(|e| matches!(
            e,
            ChatEvent::ToolStart { .. } | ChatEvent::ToolResult { .. }
        )));
        let sent = backend.seen.lock().unwrap();
        let tool = sent[1].messages.last().unwrap();
        assert_eq!(tool.content, format!("Error: {BLOCKED}"));
        assert_eq!(h.db.recent_actions(1).unwrap()[0].status, "cancelada");
        assert!(matches!(
            events.last().unwrap(),
            ChatEvent::Done { content, .. } if content == "La clave es la constancia."
        ));
    }

    #[test]
    fn bad_tool_calls_become_errors_for_the_model() {
        let h = Harness::new();
        let backend = Script::new(vec![
            Ok(call("formatear_disco", serde_json::json!({}))),
            Ok(text("No puedo hacer eso.")),
        ]);
        let (result, _) = h.run(&backend, true, None, "formatea C:");
        assert!(result.is_ok());
        let sent = backend.seen.lock().unwrap();
        let tool = sent[1].messages.last().unwrap();
        assert!(tool.content.starts_with("Error: no existe la herramienta"));
        assert_eq!(h.db.recent_actions(1).unwrap()[0].status, "error");
    }

    #[test]
    fn stops_after_too_many_rounds() {
        let h = Harness::new();
        let replies = (0..MAX_ROUNDS + 2)
            .map(|_| Ok(call("fecha_hora", serde_json::json!({}))))
            .collect();
        let backend = Script::new(replies);
        let (result, events) = h.run(&backend, true, None, "¿qué hora es?");
        assert!(result.is_ok());
        assert_eq!(backend.seen.lock().unwrap().len(), MAX_ROUNDS);
        assert!(matches!(
            events.last().unwrap(),
            ChatEvent::Done { content, .. } if content.starts_with("Paré aquí")
        ));
    }

    #[test]
    fn missing_ollama_is_reported_with_a_kind() {
        let h = Harness::new();
        let backend = Script::new(vec![Err(NovaError::OllamaUnavailable)]);
        let (result, events) = h.run(&backend, true, None, "hola");
        assert!(result.is_err());
        assert!(matches!(
            events.last().unwrap(),
            ChatEvent::Error { kind, .. } if kind == "sin_ollama"
        ));
    }

    #[test]
    fn continues_an_existing_conversation() {
        let h = Harness::new();
        let backend = Script::new(vec![Ok(text("Uno.")), Ok(text("Dos."))]);
        let (id, _) = h.run(&backend, true, None, "primero");
        let id = id.unwrap();
        let (again, events) = h.run(&backend, true, Some(id), "segundo");
        assert_eq!(again.unwrap(), id);
        assert_eq!(
            events[0],
            ChatEvent::Start {
                conversation_id: id,
                title: String::new()
            }
        );
        let sent = backend.seen.lock().unwrap();
        assert_eq!(sent[1].messages.len(), 4);
        assert!(h.run(&backend, true, None, "   ").0.is_err());
    }

    #[test]
    fn history_never_starts_with_a_tool_result() {
        let trimmed = trim_history(vec![
            ChatMessage::tool("fecha_hora", "lunes"),
            ChatMessage::assistant("Es lunes.", Vec::new()),
            ChatMessage::user("gracias"),
        ]);
        assert_eq!(trimmed.len(), 1);
        assert_eq!(trimmed[0].role, "user");
    }
}
