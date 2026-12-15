//! Google Calendar: conexión con OAuth 2.0 y subida de la agenda.
//!
//! Se usa el flujo para apps de escritorio de Google: el navegador abre la
//! página de permiso de Google y vuelve a un puerto local de este equipo
//! (`127.0.0.1`), con PKCE para que nadie más pueda usar el código. Solo se
//! pide el permiso `calendar.events` (ver y editar eventos), que es gratis.
//!
//! La agenda local sigue siendo la principal: NOVA sube sus eventos y
//! recordatorios a Google para que el celular los muestre y avise, y si no
//! hay internet los cambios esperan en la cola.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, FixedOffset, SecondsFormat};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::agenda::{Agenda, Event, Reminder, SyncJob};
use crate::error::{NovaError, Result};

pub const SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";
pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
pub const EVENTS_URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
/// Claves en el Administrador de credenciales.
pub const REFRESH_KEY: &str = "google_refresh_token";
pub const SECRET_KEY: &str = "google_client_secret";
/// Después de tantos intentos fallidos, un cambio deja de reintentarse solo.
pub const MAX_ATTEMPTS: i64 = 20;

fn base64url(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(ABC[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

pub(crate) fn random_token(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf)
        .map_err(|e| NovaError::System(format!("sin azar del sistema: {e}")))?;
    Ok(base64url(&buf))
}

pub(crate) fn pkce_challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

pub(crate) fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Una conexión a medias: la página de Google está abierta y NOVA espera
/// la vuelta en un puerto local.
pub struct AuthRequest {
    pub url: String,
    pub redirect_uri: String,
    verifier: String,
    state: String,
    listener: TcpListener,
}

/// Prepara la página de permiso de Google.
pub fn begin_auth(client_id: &str) -> Result<AuthRequest> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err(NovaError::Config("falta el id de cliente de Google".into()));
    }
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}");
    let verifier = random_token(48)?;
    let state = random_token(16)?;
    let query = form(&[
        ("client_id", client_id),
        ("redirect_uri", &redirect_uri),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", &pkce_challenge(&verifier)),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("prompt", "consent"),
        ("state", &state),
    ]);
    Ok(AuthRequest {
        url: format!("{AUTH_URL}?{query}"),
        redirect_uri,
        verifier,
        state,
        listener,
    })
}

/// Saca el código de la primera línea de la petición que hizo el navegador.
pub fn parse_redirect(request_line: &str, expected_state: &str) -> Result<String> {
    let target = request_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| NovaError::Tool("respuesta de Google no válida".into()))?;
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code = None;
    let mut state = None;
    let mut error = None;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "code" => code = Some(percent_decode(v)),
            "state" => state = Some(percent_decode(v)),
            "error" => error = Some(percent_decode(v)),
            _ => {}
        }
    }
    if let Some(e) = error {
        return Err(NovaError::Tool(if e == "access_denied" {
            "no diste permiso en Google".into()
        } else {
            format!("Google respondió con un error: {e}")
        }));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(NovaError::Tool(
            "la respuesta no venía de esta conexión".into(),
        ));
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| NovaError::Tool("Google no mandó el código".into()))
}

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>NOVA</title>\
<body style=\"font-family:system-ui;background:#0b0b10;color:#eee;display:grid;place-items:center;height:100vh;margin:0\">\
<div><h1>Listo</h1><p>NOVA ya está conectado a Google Calendar. Puedes cerrar esta pestaña.</p></div>";
const PAGE_FAIL: &str = "<!doctype html><meta charset=utf-8><title>NOVA</title>\
<body style=\"font-family:system-ui;background:#0b0b10;color:#eee;display:grid;place-items:center;height:100vh;margin:0\">\
<div><h1>No se conectó</h1><p>Vuelve a NOVA para ver qué pasó.</p></div>";

impl AuthRequest {
    /// Espera a que el navegador vuelva con el código.
    pub fn wait_for_code(&self, timeout: Duration, cancel: &AtomicBool) -> Result<String> {
        self.listener.set_nonblocking(true)?;
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(NovaError::Cancelled);
            }
            if Instant::now() > deadline {
                return Err(NovaError::Tool(
                    "se acabó el tiempo para dar permiso en Google".into(),
                ));
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line)?;
                    // El navegador también pide /favicon.ico: se ignora.
                    if !line.contains("code=") && !line.contains("error=") {
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        continue;
                    }
                    let result = parse_redirect(&line, &self.state);
                    let page = if result.is_ok() { PAGE_OK } else { PAGE_FAIL };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                        page.len()
                    );
                    return result;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(150));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Cambia el código por los tokens. Devuelve el token de renovación.
    pub fn finish(&self, client_id: &str, client_secret: &str, code: &str) -> Result<String> {
        let body = form(&[
            ("client_id", client_id.trim()),
            ("client_secret", client_secret.trim()),
            ("code", code),
            ("code_verifier", &self.verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &self.redirect_uri),
        ]);
        let reply = post_form(&agent(), TOKEN_URL, &body)?;
        reply["refresh_token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| NovaError::Tool("Google no devolvió el permiso de largo plazo".into()))
    }
}

pub(crate) fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

fn network(e: ureq::Error) -> NovaError {
    NovaError::Tool(format!("sin conexión con Google: {e}"))
}

/// Respuesta de error de Google en palabras.
fn google_error(status: u16, body: &Value) -> NovaError {
    let code = body["error"]
        .as_str()
        .or_else(|| body["error"]["status"].as_str())
        .unwrap_or("");
    if code == "invalid_grant" {
        return NovaError::Tool(
            "Google pidió volver a conectar la cuenta (el permiso venció o se quitó)".into(),
        );
    }
    if code == "invalid_client" {
        return NovaError::Tool("el id o el secreto de cliente de Google no son válidos".into());
    }
    let detail = body["error_description"]
        .as_str()
        .or_else(|| body["error"]["message"].as_str())
        .unwrap_or(code);
    NovaError::Tool(format!("Google respondió {status}: {detail}"))
}

pub(crate) fn read_json(response: ureq::http::Response<ureq::Body>) -> Result<(u16, Value)> {
    let status = response.status().as_u16();
    let text = response.into_body().read_to_string().map_err(network)?;
    let value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).unwrap_or(Value::Null)
    };
    Ok((status, value))
}

fn post_form(agent: &ureq::Agent, url: &str, body: &str) -> Result<Value> {
    let response = agent
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body)
        .map_err(network)?;
    let (status, value) = read_json(response)?;
    if status >= 400 {
        return Err(google_error(status, &value));
    }
    Ok(value)
}

/// Lo que la cola necesita de Google Calendar. La app usa [`GoogleCalendar`];
/// las pruebas, uno falso.
pub trait CalendarApi {
    /// Crea o actualiza un evento y devuelve su id en Google.
    fn upsert(&self, google_id: Option<&str>, body: &Value) -> Result<String>;
    fn delete(&self, google_id: &str) -> Result<()>;
}

pub struct GoogleCalendar {
    agent: ureq::Agent,
    client_id: String,
    client_secret: String,
    refresh_token: String,
    access: Mutex<Option<(String, Instant)>>,
}

impl GoogleCalendar {
    pub fn new(client_id: &str, client_secret: &str, refresh_token: &str) -> Self {
        Self {
            agent: agent(),
            client_id: client_id.trim().to_string(),
            client_secret: client_secret.trim().to_string(),
            refresh_token: refresh_token.to_string(),
            access: Mutex::new(None),
        }
    }

    fn access_token(&self) -> Result<String> {
        let mut cached = self.access.lock().unwrap();
        if let Some((token, until)) = cached.as_ref() {
            if Instant::now() < *until {
                return Ok(token.clone());
            }
        }
        let body = form(&[
            ("client_id", &self.client_id),
            ("client_secret", &self.client_secret),
            ("refresh_token", &self.refresh_token),
            ("grant_type", "refresh_token"),
        ]);
        let reply = post_form(&self.agent, TOKEN_URL, &body)?;
        let token = reply["access_token"]
            .as_str()
            .ok_or_else(|| NovaError::Tool("Google no devolvió un token".into()))?
            .to_string();
        let secs = reply["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .saturating_sub(120);
        *cached = Some((token.clone(), Instant::now() + Duration::from_secs(secs)));
        Ok(token)
    }

    fn call(&self, method: &str, url: &str, body: Option<&Value>) -> Result<(u16, Value)> {
        for attempt in 0..2 {
            let token = self.access_token()?;
            let auth = format!("Bearer {token}");
            let response = match (method, body) {
                ("POST", Some(b)) => self
                    .agent
                    .post(url)
                    .header("Authorization", &auth)
                    .send_json(b),
                ("PUT", Some(b)) => self
                    .agent
                    .put(url)
                    .header("Authorization", &auth)
                    .send_json(b),
                ("DELETE", _) => self.agent.delete(url).header("Authorization", &auth).call(),
                _ => return Err(NovaError::Tool("petición no válida".into())),
            }
            .map_err(network)?;
            let (status, value) = read_json(response)?;
            if status == 401 && attempt == 0 {
                // El token venció antes de lo esperado: se pide otro.
                *self.access.lock().unwrap() = None;
                continue;
            }
            return Ok((status, value));
        }
        unreachable!("el ciclo siempre devuelve")
    }

    /// Quita el permiso en Google. Si falla, igual se borra localmente.
    pub fn revoke(refresh_token: &str) {
        let body = form(&[("token", refresh_token)]);
        if let Err(e) = post_form(&agent(), REVOKE_URL, &body) {
            log::warn!("no pude quitar el permiso en Google: {e}");
        }
    }
}

fn valid_google_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 1024 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl CalendarApi for GoogleCalendar {
    fn upsert(&self, google_id: Option<&str>, body: &Value) -> Result<String> {
        if let Some(id) = google_id.filter(|id| valid_google_id(id)) {
            let (status, value) = self.call("PUT", &format!("{EVENTS_URL}/{id}"), Some(body))?;
            match status {
                200..=299 => return Ok(value["id"].as_str().unwrap_or(id).to_string()),
                // Lo borraron en Google: se crea de nuevo.
                404 | 410 => {}
                _ => return Err(google_error(status, &value)),
            }
        }
        let (status, value) = self.call("POST", EVENTS_URL, Some(body))?;
        if !(200..=299).contains(&status) {
            return Err(google_error(status, &value));
        }
        value["id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| NovaError::Tool("Google no devolvió el id del evento".into()))
    }

    fn delete(&self, google_id: &str) -> Result<()> {
        if !valid_google_id(google_id) {
            return Ok(());
        }
        let (status, value) = self.call("DELETE", &format!("{EVENTS_URL}/{google_id}"), None)?;
        match status {
            200..=299 | 404 | 410 => Ok(()),
            _ => Err(google_error(status, &value)),
        }
    }
}

fn google_time(t: DateTime<FixedOffset>, tz: &str) -> Value {
    json!({ "dateTime": t.to_rfc3339_opts(SecondsFormat::Secs, false), "timeZone": tz })
}

/// Un evento de NOVA como evento de Google, con su aviso en el celular.
pub fn event_body(e: &Event, tz: &str) -> Value {
    let overrides: Vec<Value> = e
        .remind_min
        .map(|m| vec![json!({ "method": "popup", "minutes": m })])
        .unwrap_or_default();
    let mut body = json!({
        "summary": e.title,
        "description": "Creado desde NOVA.",
        "start": google_time(e.start, tz),
        "end": google_time(e.end, tz),
        "reminders": { "useDefault": false, "overrides": overrides },
    });
    if let Some(r) = &e.rrule {
        body["recurrence"] = json!([format!("RRULE:{r}")]);
    }
    body
}

/// Un recordatorio como evento corto de Google que no ocupa tiempo y avisa
/// en el celular a la hora justa.
pub fn reminder_body(r: &Reminder, tz: &str) -> Value {
    let start = if r.rrule.is_some() {
        r.anchor
    } else {
        r.next.unwrap_or(r.anchor)
    };
    let mut body = json!({
        "summary": format!("Recordatorio: {}", r.text),
        "description": "Recordatorio de NOVA.",
        "start": google_time(start, tz),
        "end": google_time(start + chrono::Duration::minutes(15), tz),
        "transparency": "transparent",
        "reminders": { "useDefault": false, "overrides": [{ "method": "popup", "minutes": 0 }] },
    });
    if let Some(rule) = &r.rrule {
        body["recurrence"] = json!([format!("RRULE:{rule}")]);
    }
    body
}

#[derive(Debug, Default, Clone, PartialEq, serde::Serialize)]
pub struct SyncReport {
    pub done: usize,
    pub failed: usize,
    pub last_error: Option<String>,
}

/// Sube lo que haya en la cola. Para en el primer error de red, porque
/// probablemente no hay internet y lo demás también fallaría.
pub fn sync_once(
    agenda: &Agenda,
    api: &dyn CalendarApi,
    tz: &str,
    limit: u32,
) -> Result<SyncReport> {
    let mut report = SyncReport::default();
    for job in agenda.pending_sync(limit)? {
        if job.attempts >= MAX_ATTEMPTS {
            continue;
        }
        match run_job(agenda, api, tz, &job) {
            Ok(google_id) => {
                agenda.mark_synced(&job, google_id.as_deref())?;
                report.done += 1;
            }
            Err(e) => {
                let message = e.to_string();
                agenda.mark_sync_failed(&job, &message)?;
                report.failed += 1;
                let offline = message.starts_with("sin conexión");
                report.last_error = Some(message);
                if offline {
                    break;
                }
            }
        }
    }
    Ok(report)
}

fn run_job(
    agenda: &Agenda,
    api: &dyn CalendarApi,
    tz: &str,
    job: &SyncJob,
) -> Result<Option<String>> {
    if job.op == "delete" {
        if let Some(id) = &job.google_id {
            api.delete(id)?;
        }
        return Ok(None);
    }
    let body = if job.kind == "event" {
        match agenda.event(job.item_id)? {
            Some(e) => event_body(&e, tz),
            None => return Ok(None),
        }
    } else {
        match agenda.reminder(job.item_id)? {
            Some(r) => reminder_body(&r, tz),
            None => return Ok(None),
        }
    };
    api.upsert(job.google_id.as_deref(), &body).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agenda::{NewEvent, GOOGLE_CONNECTED};
    use crate::db::Database;
    use crate::recurrence::from_words;
    use std::cell::RefCell;

    #[test]
    fn base64url_matches_the_rfc_examples() {
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        // Ejemplo de PKCE del RFC 7636, apéndice B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn auth_url_asks_only_for_calendar_events_with_pkce() {
        let req = begin_auth("123-abc.apps.googleusercontent.com").unwrap();
        assert!(req.url.starts_with(AUTH_URL));
        assert!(req
            .url
            .contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fcalendar.events"));
        assert!(req.url.contains("code_challenge_method=S256"));
        assert!(req.url.contains("access_type=offline"));
        assert!(req.redirect_uri.starts_with("http://127.0.0.1:"));
        assert!(begin_auth(" ").is_err());
    }

    #[test]
    fn reads_the_redirect_and_checks_state() {
        let line = "GET /?state=abc&code=4%2F0Ab-x&scope=x HTTP/1.1";
        assert_eq!(parse_redirect(line, "abc").unwrap(), "4/0Ab-x");
        assert!(parse_redirect(line, "otro").is_err());
        let denied = parse_redirect("GET /?error=access_denied&state=abc HTTP/1.1", "abc");
        assert!(denied.unwrap_err().to_string().contains("no diste permiso"));
    }

    #[test]
    fn local_loopback_receives_the_code() {
        let req = begin_auth("123-abc.apps.googleusercontent.com").unwrap();
        let addr = req.redirect_uri.trim_start_matches("http://").to_string();
        let state = req.state.clone();
        let client = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let mut s = std::net::TcpStream::connect(&addr).unwrap();
            write!(
                s,
                "GET /?code=xyz&state={state} HTTP/1.1\r\nHost: x\r\n\r\n"
            )
            .unwrap();
            let mut reply = String::new();
            std::io::Read::read_to_string(&mut s, &mut reply).unwrap();
            reply
        });
        let code = req
            .wait_for_code(Duration::from_secs(5), &AtomicBool::new(false))
            .unwrap();
        assert_eq!(code, "xyz");
        assert!(client.join().unwrap().contains("Listo"));
    }

    struct FakeCalendar {
        calls: RefCell<Vec<String>>,
        offline: bool,
    }

    impl CalendarApi for FakeCalendar {
        fn upsert(&self, google_id: Option<&str>, body: &Value) -> Result<String> {
            if self.offline {
                return Err(NovaError::Tool("sin conexión con Google: dns".into()));
            }
            self.calls.borrow_mut().push(format!(
                "upsert {} {}",
                google_id.unwrap_or("-"),
                body["summary"].as_str().unwrap()
            ));
            Ok(google_id
                .map(str::to_string)
                .unwrap_or_else(|| format!("g{}", self.calls.borrow().len())))
        }

        fn delete(&self, google_id: &str) -> Result<()> {
            self.calls.borrow_mut().push(format!("delete {google_id}"));
            Ok(())
        }
    }

    #[test]
    fn the_queue_uploads_and_waits_when_offline() {
        let db = Database::open_in_memory().unwrap();
        db.kv_set(GOOGLE_CONNECTED, Some("1")).unwrap();
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();
        let agenda = Agenda::new(&db, tz);
        let start = DateTime::parse_from_rfc3339("2026-12-16T18:00:00-05:00").unwrap();
        let (gym, _) = agenda
            .create_event(NewEvent {
                title: "Gimnasio".into(),
                start,
                end: start + chrono::Duration::hours(1),
                rule: from_words("lunes_a_viernes", None).unwrap(),
                remind_min: Some(10),
                priority: "normal".into(),
            })
            .unwrap();
        agenda
            .create_reminder("tomar agua", start, None, "normal")
            .unwrap();

        let offline = FakeCalendar {
            calls: RefCell::new(vec![]),
            offline: true,
        };
        let report = sync_once(&agenda, &offline, "America/Bogota", 10).unwrap();
        assert_eq!(report.failed, 1, "para en el primer error de red");
        assert_eq!(agenda.sync_queue_len().unwrap(), 2);

        let online = FakeCalendar {
            calls: RefCell::new(vec![]),
            offline: false,
        };
        let report = sync_once(&agenda, &online, "America/Bogota", 10).unwrap();
        assert_eq!(report.done, 2);
        assert_eq!(agenda.sync_queue_len().unwrap(), 0);
        let google_id = agenda.event(gym.id).unwrap().unwrap().google_id.unwrap();
        agenda.delete_event(gym.id).unwrap();
        sync_once(&agenda, &online, "America/Bogota", 10).unwrap();
        assert_eq!(
            online.calls.borrow().last().unwrap(),
            &format!("delete {google_id}")
        );
    }

    #[test]
    fn bodies_carry_phone_alerts_and_repetition() {
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();
        let start = DateTime::parse_from_rfc3339("2026-12-16T18:00:00-05:00")
            .unwrap()
            .with_timezone(&tz);
        let e = Event {
            id: 1,
            title: "Gimnasio".into(),
            start,
            end: start + chrono::Duration::hours(1),
            rrule: Some("FREQ=WEEKLY;BYDAY=MO,WE".into()),
            repeat: None,
            remind_min: Some(15),
            priority: "normal".into(),
            google_id: None,
        };
        let body = event_body(&e, "America/Bogota");
        assert_eq!(body["start"]["dateTime"], "2026-12-16T18:00:00-05:00");
        assert_eq!(body["start"]["timeZone"], "America/Bogota");
        assert_eq!(body["reminders"]["overrides"][0]["minutes"], 15);
        assert_eq!(body["recurrence"][0], "RRULE:FREQ=WEEKLY;BYDAY=MO,WE");
        let r = Reminder {
            id: 2,
            text: "tomar agua".into(),
            anchor: start,
            next: Some(start),
            rrule: None,
            repeat: None,
            priority: "normal".into(),
            google_id: None,
        };
        let body = reminder_body(&r, "America/Bogota");
        assert_eq!(body["summary"], "Recordatorio: tomar agua");
        assert_eq!(body["transparency"], "transparent");
        assert_eq!(body["reminders"]["overrides"][0]["minutes"], 0);
    }
}
