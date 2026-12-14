//! Cliente de Ollama: conversación con respuestas en streaming y llamadas a
//! herramientas.
//!
//! Ollama responde a `/api/chat` con una línea JSON por fragmento (NDJSON).
//! Cada fragmento trae un trozo de texto y, al final, las llamadas a
//! herramientas que pidió el modelo.

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{NovaError, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionCall {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub function: FunctionCall,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self::plain("system", content)
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self::plain("user", content)
    }

    pub fn assistant(content: impl Into<String>, tool_calls: Vec<ToolCall>) -> Self {
        Self {
            role: "assistant".into(),
            content: content.into(),
            tool_calls,
            tool_name: None,
        }
    }

    pub fn tool(name: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: "tool".into(),
            content: content.into(),
            tool_calls: Vec::new(),
            tool_name: Some(name.into()),
        }
    }

    fn plain(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            tool_calls: Vec::new(),
            tool_name: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    /// Definiciones de herramientas en el formato de Ollama.
    pub tools: Vec<Value>,
    pub think: bool,
    pub keep_alive_secs: u32,
    pub context_tokens: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChatReply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub eval_tokens: u64,
}

/// Lo que NOVA necesita de un modelo de lenguaje. Las pruebas usan uno falso.
pub trait ChatBackend: Send + Sync {
    fn chat(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<ChatReply>;
}

#[derive(Debug, Deserialize)]
struct Chunk {
    #[serde(default)]
    message: Option<ChatMessage>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    eval_count: Option<u64>,
    #[serde(default)]
    error: Option<String>,
}

/// Une los fragmentos NDJSON de una respuesta. Se separa de la red para
/// probarla sin Ollama.
pub fn read_stream(
    reader: impl BufRead,
    on_delta: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> Result<ChatReply> {
    let mut reply = ChatReply::default();
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            return Err(NovaError::Cancelled);
        }
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let chunk: Chunk = serde_json::from_str(&line)
            .map_err(|e| NovaError::Llm(format!("respuesta ilegible: {e}")))?;
        if let Some(error) = chunk.error {
            return Err(NovaError::Llm(error));
        }
        if let Some(message) = chunk.message {
            if !message.content.is_empty() {
                on_delta(&message.content);
                reply.content.push_str(&message.content);
            }
            reply.tool_calls.extend(message.tool_calls);
        }
        if chunk.done {
            reply.eval_tokens = chunk.eval_count.unwrap_or(0);
            return Ok(reply);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(NovaError::Cancelled);
    }
    Err(NovaError::Llm(
        "la respuesta se cortó antes de terminar".into(),
    ))
}

/// Arma el cuerpo de `/api/chat`.
pub fn request_body(request: &ChatRequest, include_think: bool) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages,
        "stream": true,
        "keep_alive": request.keep_alive_secs,
        "options": {
            "num_ctx": request.context_tokens,
            "temperature": 0.6,
        },
    });
    if !request.tools.is_empty() {
        body["tools"] = Value::Array(request.tools.clone());
    }
    if include_think {
        body["think"] = Value::Bool(request.think);
    }
    body
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OllamaStatus {
    pub available: bool,
    pub version: Option<String>,
    pub models: Vec<String>,
}

pub struct Ollama {
    base: String,
    agent: ureq::Agent,
    quick: ureq::Agent,
}

impl Ollama {
    pub fn new(base_url: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(2)))
            // La primera respuesta puede tardar mientras el modelo se carga en la GPU.
            .timeout_recv_response(Some(Duration::from_secs(180)))
            .timeout_recv_body(None)
            .build()
            .into();
        let quick = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(3)))
            .build()
            .into();
        Self {
            base: base_url.trim_end_matches('/').to_string(),
            agent,
            quick,
        }
    }

    fn get_json(&self, path: &str) -> Result<Value> {
        let mut response = self
            .quick
            .get(format!("{}{path}", self.base))
            .call()
            .map_err(|_| NovaError::OllamaUnavailable)?;
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| NovaError::Llm(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| NovaError::Llm(e.to_string()))
    }

    pub fn status(&self) -> OllamaStatus {
        let version = self
            .get_json("/api/version")
            .ok()
            .and_then(|v| v["version"].as_str().map(str::to_string));
        if version.is_none() {
            return OllamaStatus {
                available: false,
                version: None,
                models: Vec::new(),
            };
        }
        let models = self
            .get_json("/api/tags")
            .map(|v| parse_model_names(&v))
            .unwrap_or_default();
        OllamaStatus {
            available: true,
            version,
            models,
        }
    }

    /// Saca un modelo de la memoria de la GPU al instante (modo juego).
    pub fn unload(&self, model: &str) -> Result<()> {
        self.quick
            .post(format!("{}/api/generate", self.base))
            .send_json(json!({ "model": model, "keep_alive": 0 }))
            .map_err(|_| NovaError::OllamaUnavailable)?;
        Ok(())
    }

    fn post_chat(&self, body: &Value) -> Result<ureq::http::Response<ureq::Body>> {
        self.agent
            .post(format!("{}/api/chat", self.base))
            .send_json(body)
            .map_err(|e| match e {
                // En Windows, conectar a un puerto cerrado tarda unos dos segundos
                // y puede terminar como tiempo de conexión agotado.
                ureq::Error::Io(_)
                | ureq::Error::ConnectionFailed
                | ureq::Error::HostNotFound
                | ureq::Error::Timeout(ureq::Timeout::Connect | ureq::Timeout::Resolve) => {
                    NovaError::OllamaUnavailable
                }
                other => NovaError::Llm(other.to_string()),
            })
    }
}

/// Lee los nombres de `/api/tags`.
pub fn parse_model_names(tags: &Value) -> Vec<String> {
    tags["models"]
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|m| m["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Compara nombres de modelo: un nombre sin etiqueta equivale a `:latest`.
pub fn has_model(models: &[String], wanted: &str) -> bool {
    let normalize = |name: &str| {
        if name.contains(':') {
            name.to_string()
        } else {
            format!("{name}:latest")
        }
    };
    let wanted = normalize(wanted);
    models.iter().any(|m| normalize(m) == wanted)
}

fn error_message(status: u16, body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("Ollama respondió {status}"))
}

impl ChatBackend for Ollama {
    fn chat(
        &self,
        request: &ChatRequest,
        on_delta: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<ChatReply> {
        let mut include_think = true;
        loop {
            let mut response = self.post_chat(&request_body(request, include_think))?;
            let status = response.status().as_u16();
            if status == 200 {
                let reader = BufReader::new(response.body_mut().as_reader());
                return read_stream(reader, on_delta, cancel);
            }
            let body = response.body_mut().read_to_string().unwrap_or_default();
            let message = error_message(status, &body);
            // Algunos modelos no aceptan el parámetro `think`: se reintenta sin él.
            if include_think && message.contains("think") {
                include_think = false;
                continue;
            }
            if status == 404 && message.contains("not found") {
                return Err(NovaError::ModelMissing(request.model.clone()));
            }
            return Err(NovaError::Llm(message));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(stream: &str) -> (Result<ChatReply>, String) {
        let mut seen = String::new();
        let cancel = AtomicBool::new(false);
        let reply = read_stream(stream.as_bytes(), &mut |d| seen.push_str(d), &cancel);
        (reply, seen)
    }

    #[test]
    fn joins_streamed_text() {
        let stream = r#"{"message":{"role":"assistant","content":"Hola"},"done":false}
{"message":{"role":"assistant","content":", Sam."},"done":false}
{"message":{"role":"assistant","content":""},"done":true,"eval_count":7}
"#;
        let (reply, seen) = collect(stream);
        let reply = reply.unwrap();
        assert_eq!(reply.content, "Hola, Sam.");
        assert_eq!(seen, "Hola, Sam.");
        assert_eq!(reply.eval_tokens, 7);
        assert!(reply.tool_calls.is_empty());
    }

    #[test]
    fn reads_tool_calls() {
        let stream = r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"fecha_hora","arguments":{}}}]},"done":false}
{"message":{"role":"assistant","content":""},"done":true}
"#;
        let reply = collect(stream).0.unwrap();
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].function.name, "fecha_hora");
    }

    #[test]
    fn surfaces_stream_errors_and_cut_streams() {
        let (reply, _) = collect("{\"error\":\"sin memoria\"}\n");
        assert!(matches!(reply, Err(NovaError::Llm(m)) if m == "sin memoria"));
        let (reply, _) =
            collect("{\"message\":{\"role\":\"assistant\",\"content\":\"a\"},\"done\":false}\n");
        assert!(matches!(reply, Err(NovaError::Llm(_))));
    }

    #[test]
    fn stops_when_cancelled() {
        let cancel = AtomicBool::new(true);
        let stream = "{\"message\":{\"role\":\"assistant\",\"content\":\"a\"},\"done\":false}\n";
        let reply = read_stream(stream.as_bytes(), &mut |_| {}, &cancel);
        assert!(matches!(reply, Err(NovaError::Cancelled)));
    }

    #[test]
    fn builds_request_body() {
        let request = ChatRequest {
            model: "qwen3.5:9b".into(),
            messages: vec![ChatMessage::system("s"), ChatMessage::user("hola")],
            tools: vec![json!({"type": "function"})],
            think: false,
            keep_alive_secs: 300,
            context_tokens: 8192,
        };
        let body = request_body(&request, true);
        assert_eq!(body["model"], "qwen3.5:9b");
        assert_eq!(body["stream"], true);
        assert_eq!(body["think"], false);
        assert_eq!(body["options"]["num_ctx"], 8192);
        assert_eq!(body["messages"][1]["content"], "hola");
        assert!(body["messages"][1].get("tool_calls").is_none());
        assert_eq!(body["tools"].as_array().unwrap().len(), 1);
        assert!(request_body(&request, false).get("think").is_none());
    }

    #[test]
    fn matches_model_names() {
        let models = vec!["qwen3.5:9b".to_string(), "llama3".to_string()];
        assert!(has_model(&models, "qwen3.5:9b"));
        assert!(has_model(&models, "llama3:latest"));
        assert!(!has_model(&models, "qwen3.5:4b"));
        let tags = json!({"models": [{"name": "qwen3.5:9b"}, {"name": "nomic-embed-text:latest"}]});
        assert_eq!(
            parse_model_names(&tags),
            vec!["qwen3.5:9b", "nomic-embed-text:latest"]
        );
    }

    #[test]
    fn reports_unavailable_when_nothing_listens() {
        let port = crate::engine::free_port().unwrap();
        let ollama = Ollama::new(&format!("http://127.0.0.1:{port}"));
        assert!(!ollama.status().available);
        let request = ChatRequest {
            model: "m".into(),
            messages: vec![ChatMessage::user("hola")],
            tools: vec![],
            think: false,
            keep_alive_secs: 0,
            context_tokens: 2048,
        };
        let result = ollama.chat(&request, &mut |_| {}, &AtomicBool::new(false));
        assert!(matches!(result, Err(NovaError::OllamaUnavailable)));
    }
}
