//! Agenda en la app: avisos a tiempo, resumen del día, páginas de la
//! interfaz y la conexión con Google Calendar.
//!
//! Un hilo revisa la agenda cada pocos segundos. Cuando algo toca, muestra
//! una notificación de Windows, lo dice en voz alta si el motor de voz está
//! activo (y no es hora de silencio) y avisa a la ventana.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, Duration as Span, FixedOffset, Timelike};
use nova_core::agenda::{
    Agenda, Event, EventChange, NewEvent, Occurrence, Reminder, Task, GOOGLE_CONNECTED,
};
use nova_core::config::parse_clock;
use nova_core::google::{self, GoogleCalendar, SyncReport};
use nova_core::recurrence::from_words;
use nova_core::secrets::{system_store, SecretStore};
use nova_core::tools::{Host, OpenTarget, SystemHost};
use nova_core::when::{parse_duration, parse_when};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

const TICK: Duration = Duration::from_secs(15);
/// Cada cuánto se reintenta subir la cola a Google si hay algo pendiente.
const SYNC_EVERY: Duration = Duration::from_secs(60);
const SUMMARY_DAY: &str = "agenda.summary_day";
const LAST_SYNC: &str = "google.last_sync";
const LAST_ERROR: &str = "google.last_error";

pub struct AgendaRuntime {
    secrets: Box<dyn SecretStore>,
    google: Mutex<Option<GoogleCalendar>>,
    connecting: Mutex<Option<std::sync::Arc<AtomicBool>>>,
    sync_now: AtomicBool,
}

impl Default for AgendaRuntime {
    fn default() -> Self {
        Self {
            secrets: system_store(),
            google: Mutex::new(None),
            connecting: Mutex::new(None),
            sync_now: AtomicBool::new(true),
        }
    }
}

impl AgendaRuntime {
    /// El Administrador de credenciales.
    pub fn secrets(&self) -> &dyn SecretStore {
        self.secrets.as_ref()
    }

    /// Pide subir la cola a Google en la próxima vuelta del hilo.
    pub fn sync_now_soon(&self) {
        self.sync_now.store(true, Ordering::Relaxed);
    }
}

fn now() -> DateTime<FixedOffset> {
    chrono::Local::now().fixed_offset()
}

fn agenda(state: &AppState) -> Agenda<'_> {
    Agenda::new(&state.db, *now().offset())
}

pub fn changed(app: &AppHandle) {
    let _ = app.emit("agenda-changed", ());
}

/// Arranca el hilo de avisos y sincronización.
pub fn start(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("nova-agenda".into())
        .spawn(move || {
            let mut last_sync = Instant::now() - SYNC_EVERY;
            loop {
                tick(&app);
                let state = app.state::<AppState>();
                let nudged = state.agenda.sync_now.swap(false, Ordering::Relaxed);
                if nudged || last_sync.elapsed() >= SYNC_EVERY {
                    last_sync = Instant::now();
                    if let Err(e) = sync(&app) {
                        log::warn!("Google Calendar: {e}");
                    }
                }
                // Duerme en pasos cortos para atender un «sincronizar ya».
                let until = Instant::now() + TICK;
                while Instant::now() < until && !state.agenda.sync_now.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        });
    if let Err(e) = spawned {
        log::error!("no pude iniciar los avisos de la agenda: {e}");
    }
}

fn tick(app: &AppHandle) {
    crate::smart::tick(app);
    let state = app.state::<AppState>();
    let now = now();
    let agenda = agenda(&state);
    match agenda.take_due_alerts(now) {
        Ok(alerts) if !alerts.is_empty() => {
            for alert in &alerts {
                let title = match alert {
                    nova_core::agenda::Alert::Event { .. } => "Evento",
                    nova_core::agenda::Alert::Reminder { .. } => "Recordatorio",
                };
                deliver(app, title, &alert.message());
                let _ = app.emit("agenda-alert", alert);
            }
            changed(app);
        }
        Ok(_) => {}
        Err(e) => log::warn!("no pude revisar la agenda: {e}"),
    }

    // Resumen del día, una vez por día, a la hora elegida o al prender el PC después.
    let summary_at = parse_clock(&state.config.lock().unwrap().agenda.daily_summary);
    let today = now.format("%Y-%m-%d").to_string();
    if let Some(at) = summary_at {
        let minute = now.hour() * 60 + now.minute();
        let done = state.db.kv_get(SUMMARY_DAY).ok().flatten();
        if minute >= at && done.as_deref() != Some(today.as_str()) {
            let _ = state.db.kv_set(SUMMARY_DAY, Some(&today));
            if let Ok(text) = agenda.day_summary(now) {
                deliver(app, "Tu día", &text);
            }
        }
    }
}

/// Notificación, voz y registro de un aviso.
fn deliver(app: &AppHandle, title: &str, text: &str) {
    let state = app.state::<AppState>();
    let now = now();
    let quiet = state
        .config
        .lock()
        .unwrap()
        .agenda
        .is_quiet(now.hour() * 60 + now.minute());
    notify(app, title, text, !quiet, "aviso");
}

/// Muestra una notificación (si están activas), la dice en voz alta si
/// `speak` y la voz de avisos está activa, y la anota en el historial.
pub fn notify(app: &AppHandle, title: &str, text: &str, speak: bool, kind: &str) {
    let state = app.state::<AppState>();
    let config = state.config.lock().unwrap().agenda.clone();
    if config.notify {
        let shown = app
            .notification()
            .builder()
            .title(format!("NOVA · {title}"))
            .body(text)
            .show();
        if let Err(e) = shown {
            log::warn!("no pude mostrar la notificación: {e}");
        }
    }
    let spoken = speak && config.speak_alerts;
    if spoken {
        // En voz, sin las viñetas del resumen.
        let words = text.replace("\n- ", ". ").replace('\n', " ");
        crate::voice::say(app, &words);
    }
    let _ = state.db.log_action(
        "nova",
        kind,
        &json!({ "titulo": title, "texto": text, "en_voz": spoken }),
        "ok",
        None,
    );
}

// ---------- Páginas ----------

#[derive(Serialize)]
pub struct AgendaView {
    pub events: Vec<Occurrence>,
    pub reminders: Vec<Reminder>,
    pub tasks: Vec<Task>,
    pub now: DateTime<FixedOffset>,
}

#[tauri::command]
pub fn agenda_view(state: State<'_, AppState>, days: Option<i64>) -> CmdResult<AgendaView> {
    let now = now();
    let agenda = agenda(&state);
    let start = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(*now.offset()).single())
        .unwrap_or(now);
    let days = days.unwrap_or(14).clamp(1, 62);
    let e = |e: nova_core::NovaError| e.to_string();
    Ok(AgendaView {
        events: agenda
            .occurrences(start, start + Span::days(days))
            .map_err(e)?,
        reminders: agenda.pending_reminders().map_err(e)?,
        tasks: agenda.open_tasks().map_err(e)?,
        now,
    })
}

#[tauri::command]
pub fn agenda_event(state: State<'_, AppState>, id: i64) -> CmdResult<Option<Event>> {
    agenda(&state).event(id).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Saved {
    pub event: Event,
    pub conflicts: Vec<Occurrence>,
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn agenda_save_event(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<i64>,
    title: String,
    start: String,
    duration: String,
    repeat: String,
    days: Option<String>,
    remind_min: Option<i64>,
    priority: String,
) -> CmdResult<Saved> {
    let now = now();
    let agenda = agenda(&state);
    let when = parse_when(&start, now).map_err(|e| e.to_string())?;
    let length = parse_duration(&duration).map_err(|e| e.to_string())?;
    let rule = from_words(&repeat, days.as_deref()).map_err(|e| e.to_string())?;
    let result = match id {
        None => agenda.create_event(NewEvent {
            title: title.clone(),
            start: when.at,
            end: when.at + length,
            rule,
            remind_min,
            priority,
        }),
        Some(id) => agenda.update_event(
            id,
            EventChange {
                title: Some(title.clone()),
                start: Some(when.at),
                end: Some(when.at + length),
                duration: None,
                rule: Some(rule),
                remind_min: Some(remind_min),
                priority: Some(priority),
            },
        ),
    };
    let (event, conflicts) = result.map_err(|e| e.to_string())?;
    let _ = state.db.log_action(
        "usuario",
        if id.is_some() {
            "agenda_cambiar"
        } else {
            "agenda_crear"
        },
        &json!({ "titulo": title }),
        "ok",
        None,
    );
    state.agenda.sync_now.store(true, Ordering::Relaxed);
    changed(&app);
    Ok(Saved { event, conflicts })
}

#[tauri::command]
pub fn agenda_delete_event(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    let event = agenda(&state).delete_event(id).map_err(|e| e.to_string())?;
    let _ = state.db.log_action(
        "usuario",
        "agenda_borrar",
        &json!({ "titulo": event.title }),
        "ok",
        None,
    );
    state.agenda.sync_now.store(true, Ordering::Relaxed);
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn reminder_save(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    when: String,
    repeat: String,
    days: Option<String>,
    priority: String,
) -> CmdResult<Reminder> {
    let now = now();
    let at = parse_when(&when, now).map_err(|e| e.to_string())?.at;
    if at <= now {
        return Err("esa hora ya pasó".into());
    }
    let rule = from_words(&repeat, days.as_deref()).map_err(|e| e.to_string())?;
    let r = agenda(&state)
        .create_reminder(&text, at, rule, &priority)
        .map_err(|e| e.to_string())?;
    let _ = state.db.log_action(
        "usuario",
        "recordatorio_crear",
        &json!({ "texto": r.text }),
        "ok",
        None,
    );
    state.agenda.sync_now.store(true, Ordering::Relaxed);
    changed(&app);
    Ok(r)
}

#[tauri::command]
pub fn reminder_snooze(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    minutes: i64,
) -> CmdResult<Reminder> {
    if !(1..=24 * 60).contains(&minutes) {
        return Err("se puede posponer entre 1 minuto y un día".into());
    }
    let r = agenda(&state)
        .snooze_reminder(id, now() + Span::minutes(minutes))
        .map_err(|e| e.to_string())?;
    changed(&app);
    Ok(r)
}

#[tauri::command]
pub fn reminder_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    let r = agenda(&state)
        .delete_reminder(id)
        .map_err(|e| e.to_string())?;
    let _ = state.db.log_action(
        "usuario",
        "recordatorio_borrar",
        &json!({ "texto": r.text }),
        "ok",
        None,
    );
    state.agenda.sync_now.store(true, Ordering::Relaxed);
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn task_save(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
    priority: String,
    due: Option<String>,
) -> CmdResult<Task> {
    let due_on = match due.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => Some(
            parse_when(d, now())
                .map_err(|e| e.to_string())?
                .at
                .date_naive(),
        ),
        None => None,
    };
    let task = agenda(&state)
        .create_task(&title, &priority, due_on)
        .map_err(|e| e.to_string())?;
    changed(&app);
    Ok(task)
}

#[tauri::command]
pub fn task_done(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<Task> {
    let task = agenda(&state)
        .complete_task(id)
        .map_err(|e| e.to_string())?;
    changed(&app);
    Ok(task)
}

#[tauri::command]
pub fn task_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    agenda(&state).delete_task(id).map_err(|e| e.to_string())?;
    changed(&app);
    Ok(())
}

// ---------- Google Calendar ----------

#[derive(Serialize)]
pub struct GoogleStatus {
    pub client_id: String,
    pub has_secret: bool,
    pub connected: bool,
    pub connecting: bool,
    pub pending: i64,
    pub last_sync: Option<String>,
    pub last_error: Option<String>,
}

#[tauri::command]
pub fn google_status(state: State<'_, AppState>) -> CmdResult<GoogleStatus> {
    let kv = |k: &str| state.db.kv_get(k).ok().flatten();
    Ok(GoogleStatus {
        client_id: state.config.lock().unwrap().agenda.google_client_id.clone(),
        has_secret: state
            .agenda
            .secrets
            .get(google::SECRET_KEY)
            .ok()
            .flatten()
            .is_some(),
        connected: kv(GOOGLE_CONNECTED).as_deref() == Some("1"),
        connecting: state.agenda.connecting.lock().unwrap().is_some(),
        pending: agenda(&state).sync_queue_len().unwrap_or(0),
        last_sync: kv(LAST_SYNC),
        last_error: kv(LAST_ERROR),
    })
}

/// Guarda el id y el secreto de cliente, abre la página de permiso de
/// Google en el navegador y espera la vuelta (hasta 5 minutos).
#[tauri::command]
pub async fn google_connect(
    app: AppHandle,
    client_id: String,
    client_secret: String,
) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || connect(&app, client_id, client_secret))
        .await
        .map_err(|e| e.to_string())?
}

fn connect(app: &AppHandle, client_id: String, client_secret: String) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let client_id = client_id.trim().to_string();
    {
        let mut config = state.config.lock().unwrap();
        let mut next = config.clone();
        next.agenda.google_client_id = client_id.clone();
        next.save(&state.data_dir).map_err(|e| e.to_string())?;
        *config = next;
    }
    let secret = match client_secret.trim() {
        "" => state
            .agenda
            .secrets
            .get(google::SECRET_KEY)
            .map_err(|e| e.to_string())?
            .ok_or("falta el secreto de cliente de Google")?,
        s => {
            state
                .agenda
                .secrets
                .set(google::SECRET_KEY, s)
                .map_err(|e| e.to_string())?;
            s.to_string()
        }
    };
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    {
        let mut connecting = state.agenda.connecting.lock().unwrap();
        if connecting.is_some() {
            return Err("ya hay una conexión con Google en curso".into());
        }
        *connecting = Some(cancel.clone());
    }
    let result = (|| {
        let request = google::begin_auth(&client_id).map_err(|e| e.to_string())?;
        SystemHost::new()
            .map_err(|e| e.to_string())?
            .open(&OpenTarget::Uri(request.url.clone()))
            .map_err(|e| e.to_string())?;
        let code = request
            .wait_for_code(Duration::from_secs(300), &cancel)
            .map_err(|e| e.to_string())?;
        let refresh = request
            .finish(&client_id, &secret, &code)
            .map_err(|e| e.to_string())?;
        state
            .agenda
            .secrets
            .set(google::REFRESH_KEY, &refresh)
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(())
    })();
    *state.agenda.connecting.lock().unwrap() = None;
    let _ = app.emit("google-status", ());
    result?;

    *state.agenda.google.lock().unwrap() = None;
    state
        .db
        .kv_set(GOOGLE_CONNECTED, Some("1"))
        .map_err(|e| e.to_string())?;
    let _ = state.db.kv_set(LAST_ERROR, None);
    let queued = agenda(&state)
        .enqueue_all_for_sync()
        .map_err(|e| e.to_string())?;
    let _ = state.db.log_action(
        "usuario",
        "google_conectar",
        &json!({ "pendientes": queued }),
        "ok",
        None,
    );
    state.agenda.sync_now.store(true, Ordering::Relaxed);
    let _ = app.emit("google-status", ());
    Ok(())
}

#[tauri::command]
pub fn google_cancel(state: State<'_, AppState>) {
    if let Some(cancel) = state.agenda.connecting.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn google_disconnect(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    if let Ok(Some(refresh)) = state.agenda.secrets.get(google::REFRESH_KEY) {
        std::thread::spawn(move || GoogleCalendar::revoke(&refresh));
    }
    state
        .agenda
        .secrets
        .delete(google::REFRESH_KEY)
        .map_err(|e| e.to_string())?;
    *state.agenda.google.lock().unwrap() = None;
    let _ = state.db.kv_set(GOOGLE_CONNECTED, None);
    let _ = state.db.kv_set(LAST_ERROR, None);
    agenda(&state)
        .clear_sync_queue()
        .map_err(|e| e.to_string())?;
    let _ = state
        .db
        .log_action("usuario", "google_desconectar", &json!({}), "ok", None);
    let _ = app.emit("google-status", ());
    Ok(())
}

#[tauri::command]
pub fn google_sync_now(state: State<'_, AppState>) {
    state.agenda.sync_now.store(true, Ordering::Relaxed);
}

/// Sube la cola a Google si está conectado y hay algo pendiente.
fn sync(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.db.kv_get(GOOGLE_CONNECTED).ok().flatten().as_deref() != Some("1") {
        return Ok(());
    }
    let agenda = agenda(&state);
    if agenda.sync_queue_len().map_err(|e| e.to_string())? == 0 {
        return Ok(());
    }
    let (client_id, tz) = {
        let config = state.config.lock().unwrap();
        (
            config.agenda.google_client_id.clone(),
            config.user.timezone.clone(),
        )
    };
    let tz = if tz.trim().is_empty() {
        "America/Bogota".to_string()
    } else {
        tz
    };
    let mut google = state.agenda.google.lock().unwrap();
    if google.is_none() {
        let secret = state
            .agenda
            .secrets
            .get(google::SECRET_KEY)
            .map_err(|e| e.to_string())?;
        let refresh = state
            .agenda
            .secrets
            .get(google::REFRESH_KEY)
            .map_err(|e| e.to_string())?;
        let (Some(secret), Some(refresh)) = (secret, refresh) else {
            let _ = state
                .db
                .kv_set(LAST_ERROR, Some("Falta volver a conectar Google Calendar."));
            return Ok(());
        };
        *google = Some(GoogleCalendar::new(&client_id, &secret, &refresh));
    }
    let report: SyncReport =
        google::sync_once(&agenda, google.as_ref().expect("creado arriba"), &tz, 50)
            .map_err(|e| e.to_string())?;
    drop(google);
    if report.done > 0 {
        let _ = state.db.kv_set(LAST_SYNC, Some(&now().to_rfc3339()));
    }
    let _ = state.db.kv_set(LAST_ERROR, report.last_error.as_deref());
    if report.done > 0 || report.failed > 0 {
        let _ = app.emit("google-status", ());
    }
    Ok(())
}
