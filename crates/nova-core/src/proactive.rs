//! Iniciativa propia: reglas que hacen que NOVA hable sin que se lo pidan.
//!
//! Todo es local y barato: un hilo revisa las reglas cada pocos segundos y
//! arma los mensajes con plantillas, sin el modelo de lenguaje. Antes de
//! hablar pasa por un filtro: nivel de iniciativa, modo concentración, modo
//! juego, horas de silencio y un máximo por hora. Cada intervención queda
//! anotada (dicha, solo notificada u omitida y por qué) y nunca se repite.

use chrono::{DateTime, Duration, FixedOffset, Timelike};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::agenda::{short_time, Agenda, Occurrence};
use crate::config::{parse_clock, ProactiveConfig};
use crate::db::{now as db_now, Database};
use crate::error::{NovaError, Result};
use crate::routines::parse_routine_days;

pub const BUILTIN: &[&str] = &[
    "antes_evento",
    "descanso",
    "pendientes",
    "retomar",
    "choques",
];
pub const CUSTOM: &str = "mensaje";
/// Sin actividad durante esto, cuenta como pausa.
pub const IDLE_BREAK_SECS: u64 = 300;
const ACTIVE_SINCE: &str = "proactive.active_since";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rule {
    pub id: i64,
    pub kind: String,
    pub params: Value,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub rule: String,
    /// Identifica el hecho concreto (evento, día, tarea): nunca se avisa dos veces.
    pub key: String,
    pub message: String,
    pub priority: String,
    /// El mensaje hace una pregunta: conviene escuchar la respuesta.
    pub question: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// Notificación y voz.
    Speak,
    /// Solo notificación, con el motivo.
    Notify { reason: String },
    /// No se dice, con el motivo.
    Skip { reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Intervention {
    pub id: i64,
    pub at: String,
    pub rule: String,
    pub message: String,
    pub status: String,
    pub reason: Option<String>,
}

/// Lo que el filtro necesita saber además de la configuración.
pub struct Situation {
    pub quiet: bool,
    /// Un juego detectado (fase 6) o puesto a mano.
    pub gaming: bool,
}

pub fn label(kind: &str) -> &'static str {
    match kind {
        "antes_evento" => "Antes de un evento",
        "descanso" => "Recordar descansar",
        "pendientes" => "Tareas del día",
        "retomar" => "Retomar pendientes",
        "choques" => "Choques de mañana",
        "mensaje" => "Mensaje programado",
        _ => "Regla",
    }
}

/// Qué reglas corren con cada nivel de iniciativa.
fn level_allows(level: &str, kind: &str) -> bool {
    match level {
        "apagada" => false,
        "baja" => matches!(kind, "antes_evento" | "choques" | "mensaje"),
        _ => true,
    }
}

fn num(params: &Value, key: &str, default: i64, range: std::ops::RangeInclusive<i64>) -> i64 {
    params[key]
        .as_i64()
        .or_else(|| params[key].as_str().and_then(|s| s.trim().parse().ok()))
        .filter(|n| range.contains(n))
        .unwrap_or(default)
}

fn clock(params: &Value, key: &str, default: u32) -> u32 {
    params[key]
        .as_str()
        .and_then(parse_clock)
        .unwrap_or(default)
}

/// Revisa y limpia los parámetros de una regla antes de guardarlos.
pub fn clean_params(kind: &str, params: &Value) -> Result<Value> {
    let bad = |m: &str| Err(NovaError::Tool(m.to_string()));
    let time = |key: &str| -> Result<String> {
        let t = params[key].as_str().unwrap_or_default();
        parse_clock(t)
            .map(|m| format!("{:02}:{:02}", m / 60, m % 60))
            .ok_or_else(|| NovaError::Tool(format!("«{t}» no es una hora HH:MM")))
    };
    Ok(match kind {
        "antes_evento" => json!({ "minutos": num(params, "minutos", 30, 5..=180) }),
        "descanso" => json!({ "minutos": num(params, "minutos", 90, 20..=240) }),
        "retomar" => json!({ "dias": num(params, "dias", 3, 1..=30) }),
        "pendientes" | "choques" => json!({ "hora": time("hora")? }),
        "mensaje" => {
            let text = params["texto"].as_str().unwrap_or_default().trim();
            if text.is_empty() || text.chars().count() > 200 {
                return bad("el mensaje debe tener entre 1 y 200 caracteres");
            }
            let priority = params["prioridad"].as_str().unwrap_or("normal");
            if !crate::agenda::PRIORITIES.contains(&priority) {
                return bad("la prioridad debe ser baja, normal o alta");
            }
            let days = parse_routine_days(params["dias"].as_str().unwrap_or_default());
            json!({ "hora": time("hora")?, "texto": text, "prioridad": priority, "dias": days.join(", ") })
        }
        _ => return bad("ese tipo de regla no existe"),
    })
}

pub struct Proactive<'a> {
    db: &'a Database,
    offset: FixedOffset,
}

impl<'a> Proactive<'a> {
    pub fn new(db: &'a Database, offset: FixedOffset) -> Self {
        Self { db, offset }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.conn.lock().expect("bloqueo de la base de datos")
    }

    // ---------- Reglas ----------

    pub fn rules(&self) -> Result<Vec<Rule>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, kind, params, enabled FROM rules ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            let params: String = r.get(2)?;
            Ok(Rule {
                id: r.get(0)?,
                kind: r.get(1)?,
                params: serde_json::from_str(&params).unwrap_or(Value::Null),
                enabled: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn rule(&self, id: i64) -> Result<Rule> {
        self.rules()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| NovaError::Tool(format!("no existe la regla {id}")))
    }

    /// Cambia si está activa y sus parámetros.
    pub fn update_rule(&self, id: i64, enabled: bool, params: &Value) -> Result<Rule> {
        let rule = self.rule(id)?;
        let params = clean_params(&rule.kind, params)?;
        self.conn().execute(
            "UPDATE rules SET enabled = ?1, params = ?2 WHERE id = ?3",
            params![enabled, params.to_string(), id],
        )?;
        self.rule(id)
    }

    /// Un mensaje propio a una hora («a las 10 pm: hora de dormir»).
    pub fn add_message(&self, params: &Value) -> Result<Rule> {
        let params = clean_params(CUSTOM, params)?;
        let id = {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO rules (kind, params, enabled, created_at) VALUES (?1, ?2, 1, ?3)",
                params![CUSTOM, params.to_string(), db_now()],
            )?;
            conn.last_insert_rowid()
        };
        self.rule(id)
    }

    /// Solo los mensajes propios se borran; las reglas de fábrica se apagan.
    pub fn delete_rule(&self, id: i64) -> Result<()> {
        let rule = self.rule(id)?;
        if rule.kind != CUSTOM {
            return Err(NovaError::Tool(
                "las reglas de NOVA no se borran: se pueden apagar".into(),
            ));
        }
        self.conn()
            .execute("DELETE FROM rules WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---------- Actividad ----------

    /// Lleva la cuenta del tiempo frente al equipo sin pausas. `idle_secs` es
    /// cuánto lleva sin tocar teclado ni ratón. Devuelve (inicio, minutos activos).
    pub fn track_activity(
        &self,
        idle_secs: u64,
        now: DateTime<FixedOffset>,
    ) -> Result<(String, i64)> {
        let since = self
            .db
            .kv_get(ACTIVE_SINCE)?
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok());
        let since = match since {
            Some(s) if idle_secs < IDLE_BREAK_SECS && now - s < Duration::hours(16) => s,
            _ => {
                // Pausa (o primera vez): la cuenta empieza cuando volvió.
                let back = now - Duration::seconds(idle_secs.min(IDLE_BREAK_SECS) as i64);
                let back = if idle_secs >= IDLE_BREAK_SECS {
                    now
                } else {
                    back
                };
                self.db.kv_set(ACTIVE_SINCE, Some(&back.to_rfc3339()))?;
                back
            }
        };
        Ok((since.to_rfc3339(), (now - since).num_minutes()))
    }

    // ---------- Evaluación ----------

    fn fired(&self, rule: &str, key: &str) -> Result<bool> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT 1 FROM interventions WHERE rule = ?1 AND key = ?2 LIMIT 1",
                params![rule, key],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    fn fired_since(&self, rule: &str, since: DateTime<FixedOffset>) -> Result<bool> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT 1 FROM interventions WHERE rule = ?1 AND at >= ?2 LIMIT 1",
                params![rule, since.with_timezone(&chrono::Utc).to_rfc3339()],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Lo que las reglas activas quieren decir ahora y aún no se dijo.
    /// `active` es (inicio, minutos) de [`Self::track_activity`], si se sabe.
    pub fn evaluate(
        &self,
        now: DateTime<FixedOffset>,
        nickname: &str,
        active: Option<(String, i64)>,
    ) -> Result<Vec<Candidate>> {
        let now = now.with_timezone(&self.offset);
        let agenda = Agenda::new(self.db, self.offset);
        let minute = now.hour() * 60 + now.minute();
        let today = now.date_naive();
        let nick = if nickname.trim().is_empty() {
            String::new()
        } else {
            format!("{}, ", nickname.trim())
        };
        let cap = |s: String| {
            let mut c = s.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => s,
            }
        };
        let mut out = Vec::new();
        for rule in self.rules()?.into_iter().filter(|r| r.enabled) {
            let p = &rule.params;
            match rule.kind.as_str() {
                "antes_evento" => {
                    let lead = num(p, "minutos", 30, 5..=180);
                    // Solo si faltan entre lead-10 y lead minutos: un evento recién
                    // creado para dentro de cinco minutos ya tiene su aviso normal.
                    let from = now + Duration::minutes((lead - 10).max(1));
                    let to = now + Duration::minutes(lead);
                    for o in agenda.occurrences(from, to + Duration::minutes(1))? {
                        if o.start < from || o.start > to {
                            continue;
                        }
                        out.push(Candidate {
                            rule: rule.kind.clone(),
                            key: format!("{}@{}", o.event_id, o.start.to_rfc3339()),
                            message: cap(format!(
                                "{nick}son las {} Tienes {} a las {} ¿Quieres que te recuerde algo antes de salir?",
                                dot(short_time(now)),
                                o.title,
                                dot(short_time(o.start))
                            )),
                            priority: o.priority.clone(),
                            question: true,
                        });
                    }
                }
                "descanso" => {
                    let limit = num(p, "minutos", 90, 20..=240);
                    if let Some((since, minutes)) = &active {
                        if *minutes >= limit {
                            let round = minutes / limit;
                            let hours = *minutes as f64 / 60.0;
                            let span = if hours >= 1.0 {
                                format!("{:.1} horas", hours)
                                    .replace(".0 ", " ")
                                    .replace('.', ",")
                            } else {
                                format!("{minutes} minutos")
                            };
                            out.push(Candidate {
                                rule: rule.kind.clone(),
                                key: format!("{since}#{round}"),
                                message: cap(format!(
                                    "{nick}llevas {span} frente al computador sin parar. ¿Una pausa de cinco minutos? Estira y toma agua."
                                )),
                                priority: "normal".into(),
                                question: false,
                            });
                        }
                    }
                }
                "pendientes" => {
                    let at = clock(p, "hora", 18 * 60);
                    if minute < at || minute >= at + 180 {
                        continue;
                    }
                    let due: Vec<String> = agenda
                        .open_tasks()?
                        .into_iter()
                        .filter(|t| t.due_on.is_some_and(|d| d <= today))
                        .map(|t| t.title)
                        .collect();
                    if due.is_empty() {
                        continue;
                    }
                    let list = join_names(&due, 3);
                    out.push(Candidate {
                        rule: rule.kind.clone(),
                        key: today.to_string(),
                        message: cap(format!(
                            "{nick}te {} para hoy: {list}.",
                            if due.len() == 1 {
                                "queda una tarea".to_string()
                            } else {
                                format!("quedan {} tareas", due.len())
                            }
                        )),
                        priority: "normal".into(),
                        question: false,
                    });
                }
                "retomar" => {
                    let days = num(p, "dias", 3, 1..=30);
                    if !(10 * 60..20 * 60).contains(&minute) {
                        continue;
                    }
                    let day_start = now - Duration::minutes(minute as i64);
                    if self.fired_since("retomar", day_start)? {
                        continue;
                    }
                    let period = today
                        .signed_duration_since(chrono::NaiveDate::default())
                        .num_days()
                        / days;
                    let cutoff = (now - Duration::days(days))
                        .with_timezone(&chrono::Utc)
                        .to_rfc3339();
                    let old: Vec<(i64, String)> = {
                        let conn = self.conn();
                        let mut stmt = conn.prepare(
                            "SELECT id, title FROM tasks WHERE done_at IS NULL AND due_on IS NULL
                             AND created_at <= ?1 ORDER BY created_at",
                        )?;
                        let rows = stmt.query_map([cutoff], |r| Ok((r.get(0)?, r.get(1)?)))?;
                        rows.collect::<std::result::Result<_, _>>()?
                    };
                    for (id, title) in old {
                        let key = format!("{id}/{period}");
                        if !self.fired(&rule.kind, &key)? {
                            out.push(Candidate {
                                rule: rule.kind.clone(),
                                key,
                                message: cap(format!(
                                    "{nick}tienes pendiente «{title}» desde hace días. ¿Le dedicas un rato hoy?"
                                )),
                                priority: "baja".into(),
                                question: false,
                            });
                            break;
                        }
                    }
                }
                "choques" => {
                    let at = clock(p, "hora", 20 * 60);
                    if minute < at {
                        continue;
                    }
                    let tomorrow = now - Duration::minutes(minute as i64) + Duration::days(1);
                    let list = agenda.occurrences(tomorrow, tomorrow + Duration::days(1))?;
                    if let Some((a, b)) = first_overlap(&list) {
                        out.push(Candidate {
                            rule: rule.kind.clone(),
                            key: tomorrow.date_naive().to_string(),
                            message: cap(format!(
                                "{nick}mañana se cruzan {} ({}) y {} ({}). ¿Quieres mover alguno?",
                                a.title,
                                short_time(a.start),
                                b.title,
                                short_time(b.start)
                            )),
                            priority: "normal".into(),
                            question: true,
                        });
                    }
                }
                "mensaje" => {
                    let at = clock(p, "hora", 0);
                    let days = p["dias"].as_str().unwrap_or_default();
                    let day_ok = days.trim().is_empty()
                        || parse_routine_days(days).iter().any(|d| {
                            d == [
                                "lunes",
                                "martes",
                                "miércoles",
                                "jueves",
                                "viernes",
                                "sábado",
                                "domingo",
                            ]
                                [chrono::Datelike::weekday(&now).num_days_from_monday() as usize]
                        });
                    if !day_ok || minute < at || minute >= at + 15 {
                        continue;
                    }
                    out.push(Candidate {
                        rule: rule.kind.clone(),
                        key: format!("{}#{}", rule.id, today),
                        message: p["texto"].as_str().unwrap_or_default().to_string(),
                        priority: p["prioridad"].as_str().unwrap_or("normal").to_string(),
                        question: false,
                    });
                }
                _ => {}
            }
        }
        let mut fresh = Vec::new();
        for c in out {
            if !self.fired(&c.rule, &c.key)? {
                fresh.push(c);
            }
        }
        Ok(fresh)
    }

    /// Decide qué se dice, qué solo se notifica y qué se omite, y lo anota.
    pub fn decide(
        &self,
        candidates: Vec<Candidate>,
        config: &ProactiveConfig,
        situation: &Situation,
        now: DateTime<FixedOffset>,
    ) -> Result<Vec<(Candidate, Outcome)>> {
        let hour_ago = now - Duration::hours(1);
        let mut delivered: i64 = {
            let conn = self.conn();
            conn.query_row(
                "SELECT COUNT(*) FROM interventions WHERE status != 'omitida' AND at >= ?1",
                [hour_ago.with_timezone(&chrono::Utc).to_rfc3339()],
                |r| r.get(0),
            )?
        };
        let gaming = situation.gaming || config.gaming;
        let mut out = Vec::new();
        for c in candidates {
            let high = c.priority == "alta";
            let outcome = if !level_allows(&config.level, &c.rule) {
                Outcome::Skip {
                    reason: format!("iniciativa {}", config.level),
                }
            } else if c.rule == "antes_evento" && c.priority == "baja" && config.level != "alta" {
                Outcome::Skip {
                    reason: "evento de prioridad baja".into(),
                }
            } else if gaming && !high {
                Outcome::Skip {
                    reason: "modo juego".into(),
                }
            } else if config.focus && !high {
                Outcome::Skip {
                    reason: "modo concentración".into(),
                }
            } else if !high && delivered >= config.max_per_hour as i64 {
                Outcome::Skip {
                    reason: "límite por hora".into(),
                }
            } else if gaming {
                Outcome::Notify {
                    reason: "modo juego".into(),
                }
            } else if situation.quiet {
                Outcome::Notify {
                    reason: "horas de silencio".into(),
                }
            } else {
                Outcome::Speak
            };
            let (status, reason) = match &outcome {
                Outcome::Speak => ("dicha", None),
                Outcome::Notify { reason } => ("notificada", Some(reason.clone())),
                Outcome::Skip { reason } => ("omitida", Some(reason.clone())),
            };
            if status != "omitida" {
                delivered += 1;
            }
            self.conn().execute(
                "INSERT INTO interventions (at, rule, key, message, status, reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    now.with_timezone(&chrono::Utc).to_rfc3339(),
                    c.rule,
                    c.key,
                    c.message,
                    status,
                    reason
                ],
            )?;
            out.push((c, outcome));
        }
        Ok(out)
    }

    pub fn interventions(&self, limit: usize) -> Result<Vec<Intervention>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, at, rule, message, status, reason FROM interventions
             ORDER BY at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
            Ok(Intervention {
                id: r.get(0)?,
                at: r.get(1)?,
                rule: r.get(2)?,
                message: r.get(3)?,
                status: r.get(4)?,
                reason: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Borra intervenciones de hace más de 30 días.
    pub fn prune(&self, now: DateTime<FixedOffset>) -> Result<()> {
        let cutoff = (now - Duration::days(30))
            .with_timezone(&chrono::Utc)
            .to_rfc3339();
        self.conn()
            .execute("DELETE FROM interventions WHERE at < ?1", [cutoff])?;
        Ok(())
    }
}

/// Termina una frase con punto sin duplicar el de «p. m.».
fn dot(s: String) -> String {
    if s.ends_with('.') {
        s
    } else {
        s + "."
    }
}

fn join_names(names: &[String], max: usize) -> String {
    let shown: Vec<&str> = names.iter().take(max).map(String::as_str).collect();
    let rest = names.len().saturating_sub(max);
    let mut text = match shown.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [init @ .., last] => format!("{} y {last}", init.join(", ")),
    };
    if rest > 0 {
        text.push_str(&format!(" (y {rest} más)"));
    }
    text
}

fn first_overlap(list: &[Occurrence]) -> Option<(&Occurrence, &Occurrence)> {
    let mut sorted: Vec<&Occurrence> = list.iter().collect();
    sorted.sort_by_key(|o| o.start);
    sorted
        .windows(2)
        .find(|w| w[1].start < w[0].end)
        .map(|w| (w[0], w[1]))
}

/// Parámetros por defecto de una regla, para la interfaz.
pub fn default_params(kind: &str) -> Value {
    clean_params(kind, &Value::Object(Map::new())).unwrap_or_else(|_| match kind {
        "pendientes" => json!({ "hora": "18:00" }),
        "choques" => json!({ "hora": "20:00" }),
        _ => json!({}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agenda::NewEvent;
    use chrono::TimeZone;

    fn tz() -> FixedOffset {
        FixedOffset::west_opt(5 * 3600).unwrap()
    }

    fn at(d: u32, h: u32, m: u32) -> DateTime<FixedOffset> {
        tz().with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap()
    }

    fn event(db: &Database, title: &str, start: DateTime<FixedOffset>, mins: i64, priority: &str) {
        Agenda::new(db, tz())
            .create_event(NewEvent {
                title: title.into(),
                start,
                end: start + Duration::minutes(mins),
                rule: None,
                remind_min: Some(10),
                priority: priority.into(),
            })
            .unwrap();
    }

    fn situation() -> Situation {
        Situation {
            quiet: false,
            gaming: false,
        }
    }

    #[test]
    fn warns_before_an_event_once() {
        let db = Database::open_in_memory().unwrap();
        event(&db, "gimnasio", at(15, 18, 0), 60, "normal");
        let p = Proactive::new(&db, tz());
        assert!(p.evaluate(at(15, 17, 0), "Sam", None).unwrap().is_empty());
        let c = p.evaluate(at(15, 17, 30), "Sam", None).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].message,
            "Sam, son las 5:30 p. m. Tienes gimnasio a las 6:00 p. m. ¿Quieres que te recuerde algo antes de salir?"
        );
        let d = p
            .decide(c, &ProactiveConfig::default(), &situation(), at(15, 17, 30))
            .unwrap();
        assert_eq!(d[0].1, Outcome::Speak);
        assert!(p.evaluate(at(15, 17, 31), "Sam", None).unwrap().is_empty());
    }

    #[test]
    fn filters_by_focus_quiet_and_rate() {
        let db = Database::open_in_memory().unwrap();
        let p = Proactive::new(&db, tz());
        let cand = |k: &str, pri: &str| Candidate {
            rule: "mensaje".into(),
            key: k.into(),
            message: "hola".into(),
            priority: pri.into(),
            question: false,
        };
        let now = at(15, 12, 0);
        let focus = ProactiveConfig {
            focus: true,
            ..Default::default()
        };
        let d = p
            .decide(
                vec![cand("a", "normal"), cand("b", "alta")],
                &focus,
                &situation(),
                now,
            )
            .unwrap();
        assert!(matches!(d[0].1, Outcome::Skip { .. }));
        assert_eq!(d[1].1, Outcome::Speak);
        let quiet = Situation {
            quiet: true,
            gaming: false,
        };
        let d = p
            .decide(
                vec![cand("c", "normal")],
                &ProactiveConfig::default(),
                &quiet,
                now,
            )
            .unwrap();
        assert!(matches!(d[0].1, Outcome::Notify { .. }));
        // Ya van 2 entregadas en la hora; con máximo 3, la cuarta se omite.
        let d = p
            .decide(
                vec![cand("d", "normal"), cand("e", "normal")],
                &ProactiveConfig::default(),
                &situation(),
                now,
            )
            .unwrap();
        assert_eq!(d[0].1, Outcome::Speak);
        assert!(matches!(&d[1].1, Outcome::Skip { reason } if reason == "límite por hora"));
        let off = ProactiveConfig {
            level: "apagada".into(),
            ..Default::default()
        };
        let d = p
            .decide(vec![cand("f", "alta")], &off, &situation(), now)
            .unwrap();
        assert!(matches!(d[0].1, Outcome::Skip { .. }));
        assert_eq!(p.interventions(10).unwrap().len(), 6);
    }

    #[test]
    fn suggests_breaks_after_long_activity() {
        let db = Database::open_in_memory().unwrap();
        let p = Proactive::new(&db, tz());
        let start = at(15, 9, 0);
        p.track_activity(0, start).unwrap();
        let active = p.track_activity(10, start + Duration::minutes(95)).unwrap();
        assert_eq!(active.1, 95);
        let c = p
            .evaluate(start + Duration::minutes(95), "Sam", Some(active))
            .unwrap();
        assert!(c
            .iter()
            .any(|c| c.rule == "descanso" && c.message.contains("1,6 horas")));
        // Una pausa de cinco minutos reinicia la cuenta.
        let after = p
            .track_activity(400, start + Duration::minutes(110))
            .unwrap();
        assert_eq!(after.1, 0);
    }

    #[test]
    fn lists_due_tasks_and_tomorrows_clashes() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, tz());
        agenda
            .create_task("pagar el internet", "alta", Some(at(15, 0, 0).date_naive()))
            .unwrap();
        event(&db, "clase", at(16, 10, 0), 60, "normal");
        event(&db, "reunión", at(16, 10, 30), 60, "normal");
        let p = Proactive::new(&db, tz());
        let c = p.evaluate(at(15, 18, 5), "", None).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].message,
            "Te queda una tarea para hoy: pagar el internet."
        );
        let c = p.evaluate(at(15, 20, 30), "Sam", None).unwrap();
        assert!(c.iter().any(|c| c.rule == "choques"
            && c.message
                .contains("clase (10:00 a. m.) y reunión (10:30 a. m.)")));
    }

    #[test]
    fn custom_messages_follow_their_days() {
        let db = Database::open_in_memory().unwrap();
        let p = Proactive::new(&db, tz());
        let r = p
            .add_message(
                &json!({ "hora": "22:00", "texto": "Hora de dormir", "dias": "lunes a viernes" }),
            )
            .unwrap();
        assert_eq!(
            r.params["dias"],
            "lunes, martes, miércoles, jueves, viernes"
        );
        // 14 es lunes, 19 es sábado.
        assert_eq!(p.evaluate(at(14, 22, 5), "", None).unwrap().len(), 1);
        assert!(p.evaluate(at(19, 22, 5), "", None).unwrap().is_empty());
        assert!(p
            .add_message(&json!({ "hora": "25:00", "texto": "x" }))
            .is_err());
        assert!(p.delete_rule(1).is_err());
        p.delete_rule(r.id).unwrap();
        let rule = p
            .update_rule(2, false, &json!({ "minutos": "60" }))
            .unwrap();
        assert!(!rule.enabled);
        assert_eq!(rule.params["minutos"], 60);
    }
}
