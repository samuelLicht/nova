//! Agenda local: eventos, recordatorios y tareas.
//!
//! Todo vive en la base de datos de NOVA y funciona sin internet. Las horas se
//! guardan en UTC y se muestran en la zona horaria del equipo. Si Google
//! Calendar está conectado, cada cambio también queda en una cola para
//! subirlo cuando haya conexión.

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::db::{now as db_now, Database};
use crate::error::{NovaError, Result};
use crate::recurrence::{describe, Rule};

pub const PRIORITIES: &[&str] = &["baja", "normal", "alta"];
/// Aviso antes de un evento si no se dice otra cosa.
pub const DEFAULT_REMIND_MIN: i64 = 10;
/// Clave de `kv` que dice si Google Calendar está conectado.
pub const GOOGLE_CONNECTED: &str = "google.connected";
const LAST_EVENT: &str = "agenda.last_event";
const LAST_REMINDER: &str = "agenda.last_reminder";
/// Cuánto hacia adelante se buscan choques de horario.
const CONFLICT_WINDOW_DAYS: i64 = 60;
const MAX_TITLE: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub id: i64,
    pub title: String,
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub rrule: Option<String>,
    /// La repetición en palabras, por ejemplo «de lunes a viernes».
    pub repeat: Option<String>,
    pub remind_min: Option<i64>,
    pub priority: String,
    pub google_id: Option<String>,
}

impl Event {
    fn rule(&self) -> Option<Rule> {
        self.rrule.as_deref().and_then(|r| Rule::parse(r).ok())
    }

    fn duration(&self) -> Duration {
        self.end - self.start
    }

    /// Las veces que ocurre y empiezan en `[from, to)`.
    pub fn occurrences(
        &self,
        from: DateTime<FixedOffset>,
        to: DateTime<FixedOffset>,
    ) -> Vec<Occurrence> {
        let starts = match self.rule() {
            Some(rule) => rule.between(self.start, from - self.duration(), to),
            None => vec![self.start],
        };
        starts
            .into_iter()
            .filter(|s| *s < to && *s + self.duration() > from)
            .map(|start| Occurrence {
                event_id: self.id,
                title: self.title.clone(),
                start,
                end: start + self.duration(),
                priority: self.priority.clone(),
                repeat: self.repeat.clone(),
            })
            .collect()
    }
}

/// Una vez concreta de un evento (un evento que se repite tiene muchas).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Occurrence {
    pub event_id: i64,
    pub title: String,
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub priority: String,
    pub repeat: Option<String>,
}

impl Occurrence {
    fn overlaps(&self, other: &Occurrence) -> bool {
        self.start < other.end && other.start < self.end
    }
}

#[derive(Debug, Clone)]
pub struct NewEvent {
    pub title: String,
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub rule: Option<Rule>,
    pub remind_min: Option<i64>,
    pub priority: String,
}

#[derive(Debug, Clone, Default)]
pub struct EventChange {
    pub title: Option<String>,
    pub start: Option<DateTime<FixedOffset>>,
    pub end: Option<DateTime<FixedOffset>>,
    /// Si cambia el inicio y no se da `end`, se usa esta duración (o la de antes).
    pub duration: Option<Duration>,
    pub rule: Option<Option<Rule>>,
    pub remind_min: Option<Option<i64>>,
    pub priority: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reminder {
    pub id: i64,
    pub text: String,
    pub anchor: DateTime<FixedOffset>,
    /// Cuándo suena la próxima vez; `None` si ya sonó y no se repite.
    pub next: Option<DateTime<FixedOffset>>,
    pub rrule: Option<String>,
    pub repeat: Option<String>,
    pub priority: String,
    pub google_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub priority: String,
    pub due_on: Option<NaiveDate>,
    pub done_at: Option<String>,
}

/// Algo que hay que avisar ahora.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Alert {
    Event {
        event_id: i64,
        title: String,
        start: DateTime<FixedOffset>,
        minutes_before: i64,
    },
    Reminder {
        reminder_id: i64,
        text: String,
        priority: String,
    },
}

impl Alert {
    /// Lo que se dice o se muestra en la notificación.
    pub fn message(&self) -> String {
        match self {
            Alert::Event {
                title,
                start,
                minutes_before,
                ..
            } => {
                if *minutes_before <= 0 {
                    format!("Empieza ahora: {title}.")
                } else {
                    format!(
                        "{title} empieza a las {} (en {} min).",
                        short_time(*start),
                        minutes_before
                    )
                }
            }
            Alert::Reminder { text, .. } => format!("Recordatorio: {text}."),
        }
    }
}

/// Un cambio que hay que subir a Google Calendar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SyncJob {
    pub id: i64,
    pub kind: String,
    pub item_id: i64,
    pub op: String,
    pub google_id: Option<String>,
    pub attempts: i64,
}

/// «6:30 p. m.»
pub fn short_time(t: DateTime<FixedOffset>) -> String {
    t.format("%-I:%M %P")
        .to_string()
        .replace("pm", "p. m.")
        .replace("am", "a. m.")
}

fn to_db(t: DateTime<FixedOffset>) -> String {
    t.with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn from_db(text: &str, offset: FixedOffset) -> rusqlite::Result<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(text)
        .map(|t| t.with_timezone(&offset))
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })
}

fn check_priority(p: &str) -> Result<()> {
    if PRIORITIES.contains(&p) {
        Ok(())
    } else {
        Err(NovaError::Tool(format!("prioridad no válida: {p}")))
    }
}

fn check_title(t: &str) -> Result<String> {
    let t = t.trim();
    if t.is_empty() {
        return Err(NovaError::Tool("falta el nombre".into()));
    }
    if t.chars().count() > MAX_TITLE {
        return Err(NovaError::Tool("el nombre es demasiado largo".into()));
    }
    Ok(t.to_string())
}

fn check_remind(m: Option<i64>) -> Result<()> {
    match m {
        Some(m) if !(0..=10_080).contains(&m) => Err(NovaError::Tool(
            "el aviso debe ser entre 0 minutos y una semana antes".into(),
        )),
        _ => Ok(()),
    }
}

const EVENT_COLUMNS: &str = "id, title, start_at, end_at, rrule, remind_min, priority, google_id";
const REMINDER_COLUMNS: &str = "id, text, anchor_at, next_at, rrule, priority, google_id";

fn event_from_row(row: &Row, offset: FixedOffset) -> rusqlite::Result<Event> {
    let rrule: Option<String> = row.get(4)?;
    Ok(Event {
        id: row.get(0)?,
        title: row.get(1)?,
        start: from_db(&row.get::<_, String>(2)?, offset)?,
        end: from_db(&row.get::<_, String>(3)?, offset)?,
        repeat: rrule
            .as_deref()
            .and_then(|r| Rule::parse(r).ok())
            .map(|r| describe(&r)),
        rrule,
        remind_min: row.get(5)?,
        priority: row.get(6)?,
        google_id: row.get(7)?,
    })
}

fn reminder_from_row(row: &Row, offset: FixedOffset) -> rusqlite::Result<Reminder> {
    let rrule: Option<String> = row.get(4)?;
    let next: Option<String> = row.get(3)?;
    Ok(Reminder {
        id: row.get(0)?,
        text: row.get(1)?,
        anchor: from_db(&row.get::<_, String>(2)?, offset)?,
        next: next.map(|n| from_db(&n, offset)).transpose()?,
        repeat: rrule
            .as_deref()
            .and_then(|r| Rule::parse(r).ok())
            .map(|r| describe(&r)),
        rrule,
        priority: row.get(5)?,
        google_id: row.get(6)?,
    })
}

fn task_from_row(row: &Row) -> rusqlite::Result<Task> {
    let due: Option<String> = row.get(3)?;
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        priority: row.get(2)?,
        due_on: due.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
        done_at: row.get(4)?,
    })
}

fn kv_get(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
        .optional()
}

fn kv_set(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO kv (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// Anota un cambio para Google Calendar, si está conectado. Si el mismo
/// elemento ya tenía un cambio pendiente, queda solo el último.
fn enqueue(
    conn: &Connection,
    kind: &str,
    item_id: i64,
    op: &str,
    google_id: Option<&str>,
) -> rusqlite::Result<()> {
    if kv_get(conn, GOOGLE_CONNECTED)?.as_deref() != Some("1") {
        return Ok(());
    }
    conn.execute(
        "DELETE FROM sync_queue WHERE kind = ?1 AND item_id = ?2",
        params![kind, item_id],
    )?;
    if op == "delete" && google_id.is_none() {
        // Nunca llegó a Google: no hay nada que borrar allá.
        return Ok(());
    }
    conn.execute(
        "INSERT INTO sync_queue (kind, item_id, op, google_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![kind, item_id, op, google_id, db_now()],
    )?;
    Ok(())
}

pub struct Agenda<'a> {
    db: &'a Database,
    offset: FixedOffset,
}

impl<'a> Agenda<'a> {
    /// `offset` es la zona horaria en que se muestran y repiten las horas.
    pub fn new(db: &'a Database, offset: FixedOffset) -> Self {
        Self { db, offset }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.conn.lock().expect("bloqueo de la base de datos")
    }

    // ---------- Eventos ----------

    pub fn event(&self, id: i64) -> Result<Option<Event>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &format!("SELECT {EVENT_COLUMNS} FROM events WHERE id = ?1"),
                [id],
                |r| event_from_row(r, self.offset),
            )
            .optional()?)
    }

    /// El último evento que se creó o cambió, para «mejor a las siete».
    pub fn last_event_id(&self) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(kv_get(&conn, LAST_EVENT)?.and_then(|v| v.parse().ok()))
    }

    fn validate_event(start: DateTime<FixedOffset>, end: DateTime<FixedOffset>) -> Result<()> {
        if end <= start {
            return Err(NovaError::Tool(
                "el evento debe terminar después de empezar".into(),
            ));
        }
        if end - start > Duration::days(14) {
            return Err(NovaError::Tool(
                "un evento no puede durar más de 14 días".into(),
            ));
        }
        Ok(())
    }

    pub fn create_event(&self, new: NewEvent) -> Result<(Event, Vec<Occurrence>)> {
        let title = check_title(&new.title)?;
        check_priority(&new.priority)?;
        check_remind(new.remind_min)?;
        Self::validate_event(new.start, new.end)?;
        let id = {
            let conn = self.conn();
            let now = db_now();
            conn.execute(
                "INSERT INTO events (title, start_at, end_at, rrule, remind_min, priority, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![
                    title,
                    to_db(new.start),
                    to_db(new.end),
                    new.rule.as_ref().map(Rule::to_rrule),
                    new.remind_min,
                    new.priority,
                    now
                ],
            )?;
            let id = conn.last_insert_rowid();
            kv_set(&conn, LAST_EVENT, &id.to_string())?;
            enqueue(&conn, "event", id, "upsert", None)?;
            id
        };
        let event = self.event(id)?.expect("evento recién creado");
        let conflicts = self.conflicts_for(&event)?;
        Ok((event, conflicts))
    }

    pub fn update_event(&self, id: i64, change: EventChange) -> Result<(Event, Vec<Occurrence>)> {
        let old = self
            .event(id)?
            .ok_or_else(|| NovaError::Tool(format!("no existe el evento {id}")))?;
        let title = match &change.title {
            Some(t) => check_title(t)?,
            None => old.title.clone(),
        };
        let start = change.start.unwrap_or(old.start);
        let end = match (change.end, change.duration) {
            (Some(e), _) => e,
            (None, Some(d)) => start + d,
            (None, None) => start + old.duration(),
        };
        Self::validate_event(start, end)?;
        let priority = change.priority.clone().unwrap_or(old.priority.clone());
        check_priority(&priority)?;
        let remind = change.remind_min.unwrap_or(old.remind_min);
        check_remind(remind)?;
        let rrule = match &change.rule {
            Some(r) => r.as_ref().map(Rule::to_rrule),
            None => old.rrule.clone(),
        };
        {
            let conn = self.conn();
            conn.execute(
                "UPDATE events SET title = ?1, start_at = ?2, end_at = ?3, rrule = ?4,
                 remind_min = ?5, priority = ?6, updated_at = ?7 WHERE id = ?8",
                params![
                    title,
                    to_db(start),
                    to_db(end),
                    rrule,
                    remind,
                    priority,
                    db_now(),
                    id
                ],
            )?;
            // Si cambió la hora, el aviso puede volver a sonar.
            if start != old.start {
                conn.execute(
                    "DELETE FROM alerts_fired WHERE kind = 'event' AND item_id = ?1",
                    [id],
                )?;
            }
            kv_set(&conn, LAST_EVENT, &id.to_string())?;
            enqueue(&conn, "event", id, "upsert", old.google_id.as_deref())?;
        }
        let event = self.event(id)?.expect("evento existente");
        let conflicts = self.conflicts_for(&event)?;
        Ok((event, conflicts))
    }

    pub fn delete_event(&self, id: i64) -> Result<Event> {
        let old = self
            .event(id)?
            .ok_or_else(|| NovaError::Tool(format!("no existe el evento {id}")))?;
        let conn = self.conn();
        conn.execute("DELETE FROM events WHERE id = ?1", [id])?;
        conn.execute(
            "DELETE FROM alerts_fired WHERE kind = 'event' AND item_id = ?1",
            [id],
        )?;
        if kv_get(&conn, LAST_EVENT)?.as_deref() == Some(id.to_string().as_str()) {
            conn.execute("DELETE FROM kv WHERE key = ?1", [LAST_EVENT])?;
        }
        enqueue(&conn, "event", id, "delete", old.google_id.as_deref())?;
        Ok(old)
    }

    fn events_touching(
        &self,
        from: DateTime<FixedOffset>,
        to: DateTime<FixedOffset>,
    ) -> Result<Vec<Event>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {EVENT_COLUMNS} FROM events
             WHERE start_at < ?1 AND (rrule IS NOT NULL OR end_at > ?2)
             ORDER BY start_at"
        ))?;
        let rows = stmt.query_map(params![to_db(to), to_db(from)], |r| {
            event_from_row(r, self.offset)
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Todo lo que pasa entre `from` y `to`, en orden.
    pub fn occurrences(
        &self,
        from: DateTime<FixedOffset>,
        to: DateTime<FixedOffset>,
    ) -> Result<Vec<Occurrence>> {
        let mut all: Vec<Occurrence> = self
            .events_touching(from, to)?
            .iter()
            .flat_map(|e| e.occurrences(from, to))
            .collect();
        all.sort_by(|a, b| a.start.cmp(&b.start).then(a.event_id.cmp(&b.event_id)));
        Ok(all)
    }

    /// Lo que se cruza con las próximas veces de `event`.
    pub fn conflicts_for(&self, event: &Event) -> Result<Vec<Occurrence>> {
        let from = event.start;
        let to = from + Duration::days(CONFLICT_WINDOW_DAYS);
        let mine: Vec<Occurrence> = event.occurrences(from, to).into_iter().take(30).collect();
        let Some(last) = mine.last() else {
            return Ok(Vec::new());
        };
        let others = self.occurrences(from, last.end)?;
        let mut found: Vec<Occurrence> = Vec::new();
        for other in others.into_iter().filter(|o| o.event_id != event.id) {
            if mine.iter().any(|m| m.overlaps(&other))
                && !found.iter().any(|f| f.event_id == other.event_id)
            {
                found.push(other);
            }
        }
        Ok(found)
    }

    /// Eventos cuyo nombre contiene `text`, del más próximo al más lejano.
    pub fn find_events(&self, text: &str) -> Result<Vec<Event>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {EVENT_COLUMNS} FROM events WHERE title LIKE ?1 ESCAPE '\\' ORDER BY start_at"
        ))?;
        let pattern = format!("%{}%", like_escape(text.trim()));
        let rows = stmt.query_map([pattern], |r| event_from_row(r, self.offset))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Todos los eventos guardados (hasta 500), del más próximo al más lejano.
    pub fn all_events(&self) -> Result<Vec<Event>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {EVENT_COLUMNS} FROM events ORDER BY start_at LIMIT 500"
        ))?;
        let rows = stmt.query_map([], |r| event_from_row(r, self.offset))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn upcoming_events(
        &self,
        now: DateTime<FixedOffset>,
        days: i64,
    ) -> Result<Vec<Occurrence>> {
        self.occurrences(now, now + Duration::days(days))
    }

    // ---------- Recordatorios ----------

    pub fn reminder(&self, id: i64) -> Result<Option<Reminder>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &format!("SELECT {REMINDER_COLUMNS} FROM reminders WHERE id = ?1"),
                [id],
                |r| reminder_from_row(r, self.offset),
            )
            .optional()?)
    }

    /// El recordatorio que acaba de sonar o que se creó por último.
    pub fn last_reminder_id(&self) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(kv_get(&conn, LAST_REMINDER)?.and_then(|v| v.parse().ok()))
    }

    pub fn create_reminder(
        &self,
        text: &str,
        at: DateTime<FixedOffset>,
        rule: Option<Rule>,
        priority: &str,
    ) -> Result<Reminder> {
        let text = check_title(text)?;
        check_priority(priority)?;
        let id = {
            let conn = self.conn();
            let now = db_now();
            conn.execute(
                "INSERT INTO reminders (text, anchor_at, next_at, rrule, priority, created_at, updated_at)
                 VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?5)",
                params![text, to_db(at), rule.as_ref().map(Rule::to_rrule), priority, now],
            )?;
            let id = conn.last_insert_rowid();
            kv_set(&conn, LAST_REMINDER, &id.to_string())?;
            enqueue(&conn, "reminder", id, "upsert", None)?;
            id
        };
        Ok(self.reminder(id)?.expect("recordatorio recién creado"))
    }

    /// Hace sonar el recordatorio otra vez en `until`.
    pub fn snooze_reminder(&self, id: i64, until: DateTime<FixedOffset>) -> Result<Reminder> {
        let old = self
            .reminder(id)?
            .ok_or_else(|| NovaError::Tool(format!("no existe el recordatorio {id}")))?;
        {
            let conn = self.conn();
            conn.execute(
                "UPDATE reminders SET next_at = ?1, updated_at = ?2 WHERE id = ?3",
                params![to_db(until), db_now(), id],
            )?;
            kv_set(&conn, LAST_REMINDER, &id.to_string())?;
            enqueue(&conn, "reminder", id, "upsert", old.google_id.as_deref())?;
        }
        Ok(self.reminder(id)?.expect("recordatorio existente"))
    }

    pub fn delete_reminder(&self, id: i64) -> Result<Reminder> {
        let old = self
            .reminder(id)?
            .ok_or_else(|| NovaError::Tool(format!("no existe el recordatorio {id}")))?;
        let conn = self.conn();
        conn.execute("DELETE FROM reminders WHERE id = ?1", [id])?;
        if kv_get(&conn, LAST_REMINDER)?.as_deref() == Some(id.to_string().as_str()) {
            conn.execute("DELETE FROM kv WHERE key = ?1", [LAST_REMINDER])?;
        }
        enqueue(&conn, "reminder", id, "delete", old.google_id.as_deref())?;
        Ok(old)
    }

    /// Recordatorios que todavía van a sonar, del más próximo al más lejano.
    pub fn pending_reminders(&self) -> Result<Vec<Reminder>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {REMINDER_COLUMNS} FROM reminders WHERE next_at IS NOT NULL ORDER BY next_at"
        ))?;
        let rows = stmt.query_map([], |r| reminder_from_row(r, self.offset))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn find_reminders(&self, text: &str) -> Result<Vec<Reminder>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {REMINDER_COLUMNS} FROM reminders WHERE text LIKE ?1 ESCAPE '\\' ORDER BY next_at IS NULL, next_at"
        ))?;
        let pattern = format!("%{}%", like_escape(text.trim()));
        let rows = stmt.query_map([pattern], |r| reminder_from_row(r, self.offset))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---------- Tareas ----------

    pub fn create_task(
        &self,
        title: &str,
        priority: &str,
        due_on: Option<NaiveDate>,
    ) -> Result<Task> {
        let title = check_title(title)?;
        check_priority(priority)?;
        let conn = self.conn();
        let now = db_now();
        conn.execute(
            "INSERT INTO tasks (title, priority, due_on, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![title, priority, due_on.map(|d| d.to_string()), now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(conn.query_row(
            "SELECT id, title, priority, due_on, done_at FROM tasks WHERE id = ?1",
            [id],
            task_from_row,
        )?)
    }

    pub fn complete_task(&self, id: i64) -> Result<Task> {
        let conn = self.conn();
        let changed = conn.execute(
            "UPDATE tasks SET done_at = ?1, updated_at = ?1 WHERE id = ?2 AND done_at IS NULL",
            params![db_now(), id],
        )?;
        let task = conn
            .query_row(
                "SELECT id, title, priority, due_on, done_at FROM tasks WHERE id = ?1",
                [id],
                task_from_row,
            )
            .optional()?
            .ok_or_else(|| NovaError::Tool(format!("no existe la tarea {id}")))?;
        if changed == 0 {
            return Err(NovaError::Tool(format!("«{}» ya estaba hecha", task.title)));
        }
        Ok(task)
    }

    pub fn delete_task(&self, id: i64) -> Result<()> {
        let conn = self.conn();
        if conn.execute("DELETE FROM tasks WHERE id = ?1", [id])? == 0 {
            return Err(NovaError::Tool(format!("no existe la tarea {id}")));
        }
        Ok(())
    }

    /// Tareas sin hacer: primero las de prioridad alta y las que vencen antes.
    pub fn open_tasks(&self) -> Result<Vec<Task>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, title, priority, due_on, done_at FROM tasks WHERE done_at IS NULL
             ORDER BY CASE priority WHEN 'alta' THEN 0 WHEN 'normal' THEN 1 ELSE 2 END,
                      due_on IS NULL, due_on, id",
        )?;
        let rows = stmt.query_map([], task_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn find_open_tasks(&self, text: &str) -> Result<Vec<Task>> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        Ok(self
            .open_tasks()?
            .into_iter()
            .filter(|t| {
                let title = t.title.to_lowercase();
                words.iter().all(|w| title.contains(w.as_str()))
            })
            .collect())
    }

    // ---------- Avisos ----------

    /// Lo que hay que avisar en este momento. Cada aviso sale una sola vez:
    /// queda anotado y los recordatorios pasan a su próxima vez.
    pub fn take_due_alerts(&self, now: DateTime<FixedOffset>) -> Result<Vec<Alert>> {
        let mut alerts = Vec::new();

        // Recordatorios vencidos (si el equipo estuvo apagado, suenan tarde una vez).
        let due: Vec<Reminder> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(&format!(
                "SELECT {REMINDER_COLUMNS} FROM reminders WHERE next_at IS NOT NULL AND next_at <= ?1 ORDER BY next_at"
            ))?;
            let rows = stmt.query_map([to_db(now)], |r| reminder_from_row(r, self.offset))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        for r in due {
            let fired_at = r.next.expect("filtrado por next_at");
            let next = r
                .rrule
                .as_deref()
                .and_then(|x| Rule::parse(x).ok())
                .and_then(|rule| rule.next_after(r.anchor, now.max(fired_at)));
            let conn = self.conn();
            let fresh = conn.execute(
                "INSERT OR IGNORE INTO alerts_fired (kind, item_id, occurrence, fired_at) VALUES ('reminder', ?1, ?2, ?3)",
                params![r.id, to_db(fired_at), db_now()],
            )?;
            conn.execute(
                "UPDATE reminders SET next_at = ?1, last_fired_at = ?2 WHERE id = ?3",
                params![next.map(to_db), to_db(now), r.id],
            )?;
            kv_set(&conn, LAST_REMINDER, &r.id.to_string())?;
            if fresh > 0 {
                alerts.push(Alert::Reminder {
                    reminder_id: r.id,
                    text: r.text,
                    priority: r.priority,
                });
            }
        }

        // Eventos que empiezan pronto y tienen aviso.
        let window_end = now + Duration::days(7) + Duration::minutes(1);
        for occ in self.occurrences(now - Duration::minutes(5), window_end)? {
            if occ.start < now - Duration::minutes(5) {
                continue;
            }
            let Some(event) = self.event(occ.event_id)? else {
                continue;
            };
            let Some(before) = event.remind_min else {
                continue;
            };
            if occ.start - Duration::minutes(before) > now {
                continue;
            }
            let conn = self.conn();
            let fresh = conn.execute(
                "INSERT OR IGNORE INTO alerts_fired (kind, item_id, occurrence, fired_at) VALUES ('event', ?1, ?2, ?3)",
                params![occ.event_id, to_db(occ.start), db_now()],
            )?;
            if fresh > 0 {
                alerts.push(Alert::Event {
                    event_id: occ.event_id,
                    title: occ.title,
                    start: occ.start,
                    minutes_before: (occ.start - now).num_minutes().max(0),
                });
            }
        }
        Ok(alerts)
    }

    /// Resumen del día en frases cortas.
    pub fn day_summary(&self, now: DateTime<FixedOffset>) -> Result<String> {
        let day_start = now
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|d| d.and_local_timezone(self.offset).single())
            .unwrap_or(now);
        let day_end = day_start + Duration::days(1);
        let events = self.occurrences(day_start, day_end)?;
        let reminders: Vec<Reminder> = self
            .pending_reminders()?
            .into_iter()
            .filter(|r| r.next.is_some_and(|n| n < day_end))
            .collect();
        let tasks = self.open_tasks()?;
        let mut lines = Vec::new();
        if events.is_empty() {
            lines.push("Hoy no tienes eventos.".to_string());
        } else {
            lines.push(format!("Hoy tienes {} evento(s):", events.len()));
            for e in &events {
                lines.push(format!("- {}: {}", short_time(e.start), e.title));
            }
        }
        for r in &reminders {
            lines.push(format!(
                "- Recordatorio a las {}: {}",
                short_time(r.next.expect("filtrado")),
                r.text
            ));
        }
        if !tasks.is_empty() {
            let top: Vec<&str> = tasks.iter().take(5).map(|t| t.title.as_str()).collect();
            lines.push(format!(
                "Tareas pendientes ({}): {}.",
                tasks.len(),
                top.join(", ")
            ));
        }
        Ok(lines.join("\n"))
    }

    // ---------- Cola de Google Calendar ----------

    pub fn pending_sync(&self, limit: u32) -> Result<Vec<SyncJob>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, kind, item_id, op, google_id, attempts FROM sync_queue ORDER BY id LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| {
            Ok(SyncJob {
                id: r.get(0)?,
                kind: r.get(1)?,
                item_id: r.get(2)?,
                op: r.get(3)?,
                google_id: r.get(4)?,
                attempts: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn sync_queue_len(&self) -> Result<i64> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT COUNT(*) FROM sync_queue", [], |r| r.get(0))?)
    }

    /// El cambio ya está en Google. Guarda el id que Google le dio.
    pub fn mark_synced(&self, job: &SyncJob, google_id: Option<&str>) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM sync_queue WHERE id = ?1", [job.id])?;
        if job.op == "upsert" {
            let table = if job.kind == "event" {
                "events"
            } else {
                "reminders"
            };
            conn.execute(
                &format!("UPDATE {table} SET google_id = ?1 WHERE id = ?2"),
                params![google_id, job.item_id],
            )?;
        }
        Ok(())
    }

    pub fn mark_sync_failed(&self, job: &SyncJob, error: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE sync_queue SET attempts = attempts + 1, last_error = ?1 WHERE id = ?2",
            params![error, job.id],
        )?;
        Ok(())
    }

    /// Al desconectar Google, lo pendiente ya no se sube.
    pub fn clear_sync_queue(&self) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM sync_queue", [])?;
        Ok(())
    }

    /// Al conectar Google, sube todo lo que ya estaba en la agenda.
    pub fn enqueue_all_for_sync(&self) -> Result<usize> {
        let conn = self.conn();
        let mut count = 0;
        for (kind, table) in [("event", "events"), ("reminder", "reminders")] {
            let ids: Vec<(i64, Option<String>)> = {
                let mut stmt = conn.prepare(&format!("SELECT id, google_id FROM {table}"))?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<std::result::Result<_, _>>()?
            };
            for (id, google_id) in ids {
                enqueue(&conn, kind, id, "upsert", google_id.as_deref())?;
                count += 1;
            }
        }
        Ok(count)
    }
}

fn like_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recurrence::from_words;

    fn at(s: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(s).unwrap()
    }

    fn bogota() -> FixedOffset {
        FixedOffset::west_opt(5 * 3600).unwrap()
    }

    fn event(title: &str, start: &str, minutes: i64) -> NewEvent {
        let start = at(start);
        NewEvent {
            title: title.into(),
            start,
            end: start + Duration::minutes(minutes),
            rule: None,
            remind_min: Some(DEFAULT_REMIND_MIN),
            priority: "normal".into(),
        }
    }

    #[test]
    fn creates_events_and_finds_conflicts() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        let (gym, conflicts) = agenda
            .create_event(event("Gimnasio", "2026-12-16T18:00:00-05:00", 60))
            .unwrap();
        assert!(conflicts.is_empty());
        assert_eq!(gym.start.offset(), &bogota());
        let (_, conflicts) = agenda
            .create_event(event("Llamada con Ana", "2026-12-16T18:30:00-05:00", 30))
            .unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].title, "Gimnasio");
        // Uno que empieza justo cuando el otro termina no choca.
        let (_, conflicts) = agenda
            .create_event(event("Cena", "2026-12-16T19:00:00-05:00", 60))
            .unwrap();
        assert!(conflicts.is_empty());
    }

    #[test]
    fn later_please_moves_the_last_event_instead_of_duplicating_it() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        let (gym, _) = agenda
            .create_event(event("Gimnasio", "2026-12-16T18:00:00-05:00", 60))
            .unwrap();
        assert_eq!(agenda.last_event_id().unwrap(), Some(gym.id));
        let (moved, _) = agenda
            .update_event(
                gym.id,
                EventChange {
                    start: Some(at("2026-12-16T19:00:00-05:00")),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(moved.end, at("2026-12-16T20:00:00-05:00"));
        let day = agenda
            .occurrences(
                at("2026-12-16T00:00:00-05:00"),
                at("2026-12-17T00:00:00-05:00"),
            )
            .unwrap();
        assert_eq!(day.len(), 1);
        assert!(agenda
            .update_event(
                gym.id,
                EventChange {
                    end: Some(at("2026-12-16T18:00:00-05:00")),
                    ..Default::default()
                }
            )
            .is_err());
    }

    #[test]
    fn repeating_events_show_every_time_and_clash_with_one_offs() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        let mut gym = event("Gimnasio", "2026-12-14T18:00:00-05:00", 60);
        gym.rule = from_words("lunes_a_viernes", None).unwrap();
        let (gym, _) = agenda.create_event(gym).unwrap();
        assert_eq!(gym.repeat.as_deref(), Some("de lunes a viernes"));
        let week = agenda
            .occurrences(
                at("2026-12-14T00:00:00-05:00"),
                at("2026-12-21T00:00:00-05:00"),
            )
            .unwrap();
        assert_eq!(week.len(), 5);
        let (_, conflicts) = agenda
            .create_event(event("Médico", "2026-12-17T18:15:00-05:00", 30))
            .unwrap();
        assert_eq!(conflicts.len(), 1);
        // El fin de semana no choca.
        let (_, conflicts) = agenda
            .create_event(event("Fútbol", "2026-12-19T18:00:00-05:00", 90))
            .unwrap();
        assert!(conflicts.is_empty());
    }

    #[test]
    fn alerts_fire_once_and_repeating_reminders_move_on() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        agenda
            .create_event(event("Reunión", "2026-12-16T10:00:00-05:00", 30))
            .unwrap();
        let pills = agenda
            .create_reminder(
                "tomar agua",
                at("2026-12-16T09:00:00-05:00"),
                from_words("diario", None).unwrap(),
                "normal",
            )
            .unwrap();
        assert!(agenda
            .take_due_alerts(at("2026-12-16T08:59:00-05:00"))
            .unwrap()
            .is_empty());
        let first = agenda
            .take_due_alerts(at("2026-12-16T09:00:30-05:00"))
            .unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].message(), "Recordatorio: tomar agua.");
        let again = agenda.reminder(pills.id).unwrap().unwrap();
        assert_eq!(again.next, Some(at("2026-12-17T09:00:00-05:00")));
        assert_eq!(agenda.last_reminder_id().unwrap(), Some(pills.id));

        let soon = agenda
            .take_due_alerts(at("2026-12-16T09:50:00-05:00"))
            .unwrap();
        assert_eq!(soon.len(), 1);
        assert!(matches!(
            soon[0],
            Alert::Event {
                minutes_before: 10,
                ..
            }
        ));
        assert_eq!(
            soon[0].message(),
            "Reunión empieza a las 10:00 a. m. (en 10 min)."
        );
        assert!(agenda
            .take_due_alerts(at("2026-12-16T09:55:00-05:00"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn snooze_and_one_time_reminders() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        let r = agenda
            .create_reminder(
                "sacar la basura",
                at("2026-12-15T20:00:00-05:00"),
                None,
                "alta",
            )
            .unwrap();
        assert_eq!(
            agenda
                .take_due_alerts(at("2026-12-15T20:01:00-05:00"))
                .unwrap()
                .len(),
            1
        );
        assert!(agenda.reminder(r.id).unwrap().unwrap().next.is_none());
        assert!(agenda.pending_reminders().unwrap().is_empty());
        agenda
            .snooze_reminder(r.id, at("2026-12-15T20:11:00-05:00"))
            .unwrap();
        assert!(agenda
            .take_due_alerts(at("2026-12-15T20:05:00-05:00"))
            .unwrap()
            .is_empty());
        assert_eq!(
            agenda
                .take_due_alerts(at("2026-12-15T20:11:00-05:00"))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn tasks_by_priority() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        agenda.create_task("lavar ropa", "baja", None).unwrap();
        let urgent = agenda
            .create_task("pagar el arriendo", "alta", None)
            .unwrap();
        agenda.create_task("leer", "normal", None).unwrap();
        let titles: Vec<String> = agenda
            .open_tasks()
            .unwrap()
            .into_iter()
            .map(|t| t.title)
            .collect();
        assert_eq!(titles, vec!["pagar el arriendo", "leer", "lavar ropa"]);
        assert_eq!(agenda.find_open_tasks("Arriendo").unwrap().len(), 1);
        agenda.complete_task(urgent.id).unwrap();
        assert!(agenda.complete_task(urgent.id).is_err());
        assert_eq!(agenda.open_tasks().unwrap().len(), 2);
        assert!(agenda.create_task("x", "urgente", None).is_err());
    }

    #[test]
    fn changes_wait_in_the_queue_only_when_google_is_connected() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        agenda
            .create_event(event("Antes de conectar", "2026-12-16T10:00:00-05:00", 30))
            .unwrap();
        assert_eq!(agenda.sync_queue_len().unwrap(), 0);
        db.kv_set(GOOGLE_CONNECTED, Some("1")).unwrap();
        assert_eq!(agenda.enqueue_all_for_sync().unwrap(), 1);
        let (e, _) = agenda
            .create_event(event("Después", "2026-12-16T12:00:00-05:00", 30))
            .unwrap();
        agenda
            .update_event(
                e.id,
                EventChange {
                    title: Some("Después (cambiado)".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        // Dos cambios del mismo evento quedan como uno.
        let jobs = agenda.pending_sync(10).unwrap();
        assert_eq!(jobs.len(), 2);
        agenda.mark_synced(&jobs[1], Some("g123")).unwrap();
        assert_eq!(
            agenda.event(e.id).unwrap().unwrap().google_id.as_deref(),
            Some("g123")
        );
        agenda.delete_event(e.id).unwrap();
        let jobs = agenda.pending_sync(10).unwrap();
        assert_eq!(jobs.last().unwrap().op, "delete");
        assert_eq!(jobs.last().unwrap().google_id.as_deref(), Some("g123"));
        agenda.mark_sync_failed(&jobs[0], "sin internet").unwrap();
        assert_eq!(agenda.pending_sync(10).unwrap()[0].attempts, 1);
    }

    #[test]
    fn summary_reads_like_a_person() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, bogota());
        agenda
            .create_event(event("Gimnasio", "2026-12-15T18:00:00-05:00", 60))
            .unwrap();
        agenda
            .create_task("pagar el arriendo", "alta", None)
            .unwrap();
        let text = agenda.day_summary(at("2026-12-15T08:00:00-05:00")).unwrap();
        assert!(text.contains("6:00 p. m.: Gimnasio"), "{text}");
        assert!(text.contains("pagar el arriendo"));
    }
}
