//! Canal con el motor de voz: un WebSocket local con el token del motor.
//!
//! Un hilo propio lee los eventos que manda el motor (estado de la voz, lo
//! que escuchó, cuándo termina de hablar) y escribe los comandos de NOVA.
//! Los comandos que esperan respuesta llevan un `id` y quien los manda espera
//! la respuesta con ese mismo `id`.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::Value;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::{Error as WsError, Message};

use crate::error::{NovaError, Result};

type Pending = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

pub struct VoiceLink {
    commands: Sender<Value>,
    pending: Pending,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl VoiceLink {
    /// Se conecta al motor y llama `on_event` con cada evento que no sea la
    /// respuesta a un pedido. Al cerrarse el canal llega `{"type": "link_closed"}`.
    pub fn connect(
        port: u16,
        token: &str,
        on_event: impl FnMut(Value) + Send + 'static,
    ) -> Result<Self> {
        let fail = |e: String| NovaError::Engine(format!("no pude conectar con la voz: {e}"));
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
            .map_err(|e| fail(e.to_string()))?;
        stream.set_nodelay(true).map_err(|e| fail(e.to_string()))?;
        let mut request = format!("ws://127.0.0.1:{port}/ws")
            .into_client_request()
            .map_err(|e| fail(e.to_string()))?;
        let auth =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| fail(e.to_string()))?;
        request.headers_mut().insert("Authorization", auth);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| fail(e.to_string()))?;
        let (socket, _) = tungstenite::client(request, stream).map_err(|e| fail(e.to_string()))?;
        // Lecturas cortas: entre una y otra el hilo manda los comandos pendientes.
        socket
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(40)))
            .map_err(|e| fail(e.to_string()))?;

        let (commands, queue) = mpsc::channel();
        let pending: Pending = Arc::default();
        let closed = Arc::new(AtomicBool::new(false));
        let thread = {
            let pending = pending.clone();
            let closed = closed.clone();
            std::thread::Builder::new()
                .name("nova-voice-link".into())
                .spawn(move || run(socket, queue, pending, closed, on_event))
                .map_err(|e| fail(e.to_string()))?
        };
        Ok(Self {
            commands,
            pending,
            next_id: AtomicU64::new(1),
            closed,
            thread: Some(thread),
        })
    }

    pub fn is_open(&self) -> bool {
        !self.closed.load(Ordering::Relaxed)
    }

    /// Manda un comando sin esperar respuesta.
    pub fn send(&self, mut message: Value) -> bool {
        message["id"] = Value::from(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.is_open() && self.commands.send(message).is_ok()
    }

    /// Manda un comando y espera su respuesta.
    pub fn request(&self, mut message: Value, timeout: Duration) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        message["id"] = Value::from(id);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().insert(id, tx);
        if !self.is_open() || self.commands.send(message).is_err() {
            self.pending.lock().unwrap().remove(&id);
            return Err(NovaError::Engine(
                "el motor de voz no está conectado".into(),
            ));
        }
        let reply = rx.recv_timeout(timeout);
        self.pending.lock().unwrap().remove(&id);
        let reply =
            reply.map_err(|_| NovaError::Engine("el motor de voz no respondió a tiempo".into()))?;
        if reply["type"] == "error" {
            let message = reply["message"]
                .as_str()
                .unwrap_or("error del motor de voz");
            return Err(NovaError::Engine(message.to_string()));
        }
        Ok(reply)
    }

    pub fn close(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for VoiceLink {
    fn drop(&mut self) {
        self.close();
    }
}

fn run(
    mut socket: tungstenite::WebSocket<TcpStream>,
    queue: Receiver<Value>,
    pending: Pending,
    closed: Arc<AtomicBool>,
    mut on_event: impl FnMut(Value),
) {
    loop {
        if closed.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            let _ = socket.flush();
            break;
        }
        let mut failed = false;
        while let Ok(command) = queue.try_recv() {
            if socket.send(Message::text(command.to_string())).is_err() {
                failed = true;
                break;
            }
        }
        if failed {
            break;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
                    log::warn!("el motor de voz mandó algo que no es JSON");
                    continue;
                };
                match value["id"].as_u64() {
                    // Respuesta a un comando: a quien la espera, o se descarta.
                    Some(id) => match pending.lock().unwrap().remove(&id) {
                        Some(tx) => {
                            let _ = tx.send(value);
                        }
                        None if value["type"] == "error" => {
                            log::warn!("el motor de voz rechazó un comando: {}", value["message"]);
                        }
                        None => {}
                    },
                    None => on_event(value),
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(WsError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => {
                log::warn!("se cerró el canal con el motor de voz: {e}");
                break;
            }
        }
    }
    closed.store(true, Ordering::Relaxed);
    pending.lock().unwrap().clear();
    on_event(serde_json::json!({ "type": "link_closed" }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use tungstenite::handshake::server::{Request, Response};

    /// Motor falso: revisa el token, saluda con un evento y contesta cada comando.
    fn fake_engine() -> (u16, JoinHandle<Vec<Value>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept_hdr(stream, |req: &Request, resp: Response| {
                assert_eq!(req.headers()["authorization"], "Bearer secreto");
                Ok(resp)
            })
            .unwrap();
            socket
                .send(Message::text(r#"{"type":"voice_state","state":"pasivo"}"#))
                .unwrap();
            let mut seen = Vec::new();
            while let Ok(msg) = socket.read() {
                let Message::Text(text) = msg else { break };
                let value: Value = serde_json::from_str(text.as_str()).unwrap();
                let reply = match value["type"].as_str().unwrap() {
                    "models_status" => serde_json::json!({"type": "models", "ready": true}),
                    "boom" => serde_json::json!({"type": "error", "message": "falló"}),
                    _ => serde_json::json!({"type": "ok"}),
                };
                let mut reply = reply;
                reply["id"] = value["id"].clone();
                seen.push(value);
                socket.send(Message::text(reply.to_string())).unwrap();
                socket.send(Message::text(r#"{"type":"wake"}"#)).unwrap();
            }
            seen
        });
        (port, handle)
    }

    #[test]
    fn requests_get_their_reply_and_events_go_to_the_callback() {
        let (port, server) = fake_engine();
        let (tx, rx) = mpsc::channel();
        let mut link = VoiceLink::connect(port, "secreto", move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(first["state"], "pasivo");

        let reply = link
            .request(
                serde_json::json!({"type": "models_status"}),
                Duration::from_secs(2),
            )
            .unwrap();
        assert_eq!(reply["ready"], true);
        let err = link
            .request(serde_json::json!({"type": "boom"}), Duration::from_secs(2))
            .unwrap_err();
        assert!(err.to_string().contains("falló"));
        assert!(link.send(serde_json::json!({"type": "voice_listen"})));

        let mut wakes = 0;
        while wakes < 3 {
            let event = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_ne!(event["type"], "ok", "las respuestas no van al callback");
            if event["type"] == "wake" {
                wakes += 1;
            }
        }
        link.close();
        assert!(!link.is_open());
        let seen = server.join().unwrap();
        let kinds: Vec<_> = seen.iter().map(|v| v["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["models_status", "boom", "voice_listen"]);
        let closed = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(closed["type"], "link_closed");
    }

    #[test]
    fn connecting_to_nothing_fails() {
        let port = crate::engine::free_port().unwrap();
        assert!(VoiceLink::connect(port, "x", |_| {}).is_err());
    }
}
