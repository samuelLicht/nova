//! Rutinas: varios pasos con nombre que se lanzan juntos, por voz («inicia mi
//! rutina de estudio») o a una hora fija.
//!
//! Cada paso es una herramienta normal con sus parámetros, validada igual que
//! si la pidiera el modelo. Las herramientas peligrosas no pueden ir en una
//! rutina: esas siempre necesitan una confirmación en el momento.

use chrono::{DateTime, Datelike, FixedOffset, Timelike, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::actions::fold;
use crate::config::parse_clock;
use crate::db::{now, Database};
use crate::error::{NovaError, Result};
use crate::recurrence::parse_days;
use crate::tools::{Risk, ToolContext, ToolOutcome, ToolSpec, Toolbox};

pub const MAX_STEPS: usize = 10;
/// Una rutina programada corre si la app la ve hasta 30 minutos después de su hora.
const LATE_WINDOW_MIN: u32 = 30;

const DAY_NAMES: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub tool: String,
    #[serde(default)]
    pub args: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Routine {
    pub id: i64,
    pub name: String,
    /// Frase extra con que se puede pedir, además del nombre.
    pub phrase: String,
    pub steps: Vec<Step>,
    /// "HH:MM" si corre sola.
    pub at_time: Option<String>,
    /// Días en que corre sola; vacío es todos.
    pub days: Vec<String>,
    pub enabled: bool,
    pub last_run: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RoutineInput {
    pub name: String,
    #[serde(default)]
    pub phrase: String,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub at_time: Option<String>,
    /// Días como texto, por ejemplo «lunes a viernes» o «sábado y domingo».
    #[serde(default)]
    pub days: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// Si una herramienta puede ir en una rutina.
pub fn allowed_in_routine(spec: &ToolSpec) -> bool {
    spec.risk != Risk::Peligrosa
        && !matches!(
            spec.name,
            "rutina_ejecutar" | "memoria_guardar" | "memoria_olvidar" | "organizar_vista_previa"
        )
}

fn weekday_name(d: Weekday) -> &'static str {
    DAY_NAMES[d.num_days_from_monday() as usize]
}

/// «lunes a viernes», «fines de semana» o una lista de días.
pub fn parse_routine_days(text: &str) -> Vec<String> {
    let f = fold(text);
    let days: Vec<Weekday> = if f.is_empty() || f.contains("todos") || f.contains("diario") {
        Vec::new()
    } else if f.contains("lunes a viernes") || f.contains("entre semana") {
        vec![
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
        ]
    } else if f.contains("fin de semana") || f.contains("fines de semana") {
        vec![Weekday::Sat, Weekday::Sun]
    } else {
        parse_days(text)
    };
    if days.len() == 7 {
        return Vec::new();
    }
    days.into_iter()
        .map(|d| weekday_name(d).to_string())
        .collect()
}

fn row_routine(r: &rusqlite::Row) -> rusqlite::Result<Routine> {
    let steps: String = r.get(3)?;
    let days: String = r.get(5)?;
    Ok(Routine {
        id: r.get(0)?,
        name: r.get(1)?,
        phrase: r.get(2)?,
        steps: serde_json::from_str(&steps).unwrap_or_default(),
        at_time: r.get(4)?,
        days: days
            .split(',')
            .filter(|d| !d.is_empty())
            .map(str::to_string)
            .collect(),
        enabled: r.get(6)?,
        last_run: r.get(7)?,
    })
}

const COLUMNS: &str = "id, name, phrase, steps, at_time, days, enabled, last_run";

pub struct Routines<'a> {
    db: &'a Database,
}

impl<'a> Routines<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.conn.lock().expect("bloqueo de la base de datos")
    }

    pub fn list(&self) -> Result<Vec<Routine>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM routines ORDER BY name COLLATE NOCASE"
        ))?;
        let rows = stmt.query_map([], row_routine)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn get(&self, id: i64) -> Result<Option<Routine>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM routines WHERE id = ?1"),
                [id],
                row_routine,
            )
            .optional()?)
    }

    /// Revisa nombre, hora y pasos, y devuelve los pasos con parámetros limpios.
    fn check(input: &RoutineInput, toolbox: &Toolbox) -> Result<Vec<Step>> {
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(NovaError::Tool(
                "la rutina necesita un nombre de hasta 60 letras".into(),
            ));
        }
        if input.steps.is_empty() || input.steps.len() > MAX_STEPS {
            return Err(NovaError::Tool(format!(
                "una rutina tiene de 1 a {MAX_STEPS} pasos"
            )));
        }
        if let Some(t) = input.at_time.as_deref().filter(|t| !t.trim().is_empty()) {
            if parse_clock(t).is_none() {
                return Err(NovaError::Tool(format!("«{t}» no es una hora HH:MM")));
            }
        }
        input
            .steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let spec = toolbox.get(&step.tool).ok_or_else(|| {
                    NovaError::Tool(format!(
                        "paso {}: no existe la herramienta {}",
                        i + 1,
                        step.tool
                    ))
                })?;
                if !allowed_in_routine(spec) {
                    return Err(NovaError::Tool(format!(
                        "paso {}: «{}» no puede ir en una rutina porque necesita confirmación",
                        i + 1,
                        spec.label
                    )));
                }
                let args = toolbox
                    .validate(&step.tool, &Value::Object(step.args.clone()))
                    .map_err(|e| NovaError::Tool(format!("paso {}: {e}", i + 1)))?;
                Ok(Step {
                    tool: step.tool.clone(),
                    args,
                })
            })
            .collect()
    }

    /// Crea (`id` vacío) o cambia una rutina.
    pub fn save(
        &self,
        id: Option<i64>,
        input: &RoutineInput,
        toolbox: &Toolbox,
    ) -> Result<Routine> {
        let steps = Self::check(input, toolbox)?;
        let steps = serde_json::to_string(&steps).map_err(|e| NovaError::Tool(e.to_string()))?;
        let at_time = input
            .at_time
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .and_then(|t| parse_clock(t).map(|m| format!("{:02}:{:02}", m / 60, m % 60)));
        let days = parse_routine_days(&input.days).join(",");
        let name = input.name.trim();
        let phrase = input.phrase.trim();
        let at = now();
        let id = {
            let conn = self.conn();
            let taken: Option<i64> = conn
                .query_row(
                    "SELECT id FROM routines WHERE name = ?1 COLLATE NOCASE",
                    [name],
                    |r| r.get(0),
                )
                .optional()?;
            if taken.is_some() && taken != id {
                return Err(NovaError::Tool(format!(
                    "ya hay una rutina que se llama «{name}»"
                )));
            }
            match id {
                None => {
                    conn.execute(
                        "INSERT INTO routines (name, phrase, steps, at_time, days, enabled, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                        params![name, phrase, steps, at_time, days, input.enabled, at],
                    )?;
                    conn.last_insert_rowid()
                }
                Some(id) => {
                    let n = conn.execute(
                        "UPDATE routines SET name = ?1, phrase = ?2, steps = ?3, at_time = ?4,
                         days = ?5, enabled = ?6, updated_at = ?7 WHERE id = ?8",
                        params![name, phrase, steps, at_time, days, input.enabled, at, id],
                    )?;
                    if n == 0 {
                        return Err(NovaError::Tool(format!("no existe la rutina {id}")));
                    }
                    id
                }
            }
        };
        Ok(self.get(id)?.expect("guardada"))
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let n = self
            .conn()
            .execute("DELETE FROM routines WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(NovaError::Tool(format!("no existe la rutina {id}")));
        }
        Ok(())
    }

    /// La rutina que nombra un texto («estudio», «modo noche»).
    pub fn find(&self, reference: &str) -> Result<Option<Routine>> {
        let wanted = fold(reference)
            .replace("rutina de ", "")
            .replace("rutina ", "")
            .replace("modo ", "")
            .trim()
            .to_string();
        if wanted.is_empty() {
            return Ok(None);
        }
        let list = self.list()?;
        let names = |r: &Routine| {
            let name = fold(&r.name).replace("rutina de ", "").replace("modo ", "");
            (name, fold(&r.phrase))
        };
        if let Some(r) = list.iter().find(|r| {
            let (n, p) = names(r);
            n == wanted || (!p.is_empty() && p == wanted)
        }) {
            return Ok(Some(r.clone()));
        }
        let partial: Vec<&Routine> = list
            .iter()
            .filter(|r| {
                let (n, p) = names(r);
                n.contains(&wanted)
                    || wanted.contains(&n)
                    || (!p.is_empty() && (p.contains(&wanted) || wanted.contains(&p)))
            })
            .collect();
        Ok(match partial.as_slice() {
            [one] => Some((*one).clone()),
            _ => None,
        })
    }

    /// Las rutinas programadas que tocan ahora y aún no corrieron hoy.
    pub fn due(&self, now_local: DateTime<FixedOffset>) -> Result<Vec<Routine>> {
        let minute = now_local.hour() * 60 + now_local.minute();
        let today = now_local.date_naive().to_string();
        let day = weekday_name(now_local.weekday());
        Ok(self
            .list()?
            .into_iter()
            .filter(|r| r.enabled)
            .filter(|r| r.days.is_empty() || r.days.iter().any(|d| d == day))
            .filter(|r| {
                r.at_time
                    .as_deref()
                    .and_then(parse_clock)
                    .is_some_and(|at| minute >= at && minute < at + LATE_WINDOW_MIN)
            })
            .filter(|r| {
                r.last_run.as_deref().map(|l| &l[..10.min(l.len())]) != Some(today.as_str())
            })
            .collect())
    }

    /// Anota que corrió hoy (fecha local), para no repetirla.
    pub fn mark_run(&self, id: i64, now_local: DateTime<FixedOffset>) -> Result<()> {
        self.conn().execute(
            "UPDATE routines SET last_run = ?1 WHERE id = ?2",
            params![now_local.format("%Y-%m-%dT%H:%M").to_string(), id],
        )?;
        Ok(())
    }
}

/// Ejecuta los pasos en orden. Si uno falla, sigue con el resto y lo cuenta.
pub fn run(routine: &Routine, toolbox: &Toolbox, ctx: &ToolContext) -> Vec<(String, ToolOutcome)> {
    routine
        .steps
        .iter()
        .map(|step| {
            let label = toolbox
                .get(&step.tool)
                .map(|s| s.label.to_string())
                .unwrap_or_else(|| step.tool.clone());
            let outcome = match toolbox.get(&step.tool) {
                Some(spec) if allowed_in_routine(spec) => {
                    match toolbox.validate(&step.tool, &Value::Object(step.args.clone())) {
                        Ok(args) => toolbox.execute(&step.tool, &args, ctx),
                        Err(e) => ToolOutcome::fail(e.to_string()),
                    }
                }
                _ => ToolOutcome::fail("esta herramienta no puede ir en una rutina".to_string()),
            };
            (label, outcome)
        })
        .collect()
}

/// Una frase con el resultado, para decir o mostrar.
pub fn summary(name: &str, results: &[(String, ToolOutcome)]) -> String {
    let failed: Vec<&str> = results
        .iter()
        .filter(|(_, o)| !o.ok)
        .map(|(l, _)| l.as_str())
        .collect();
    match failed.len() {
        0 => format!("Rutina «{name}» lista: {} pasos hechos.", results.len()),
        n if n == results.len() => format!("La rutina «{name}» no pudo hacer ningún paso."),
        _ => format!(
            "Rutina «{name}»: {} de {} pasos hechos; fallaron: {}.",
            results.len() - failed.len(),
            results.len(),
            failed.join(", ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::testing::FakeHost;
    use chrono::TimeZone;
    use serde_json::json;

    fn input(name: &str, steps: Value) -> RoutineInput {
        serde_json::from_value(json!({ "name": name, "steps": steps })).unwrap()
    }

    fn bogota(h: u32, m: u32) -> DateTime<FixedOffset> {
        // Lunes 14 de diciembre de 2026.
        FixedOffset::west_opt(5 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 12, 14, h, m, 0)
            .unwrap()
    }

    #[test]
    fn validates_steps_and_blocks_dangerous_tools() {
        let db = Database::open_in_memory().unwrap();
        let r = Routines::new(&db);
        let tb = Toolbox::default();
        let ok = r
            .save(
                None,
                &input(
                    "Estudio",
                    json!([{ "tool": "volumen", "args": { "accion": "fijar", "nivel": "30" } },
                           { "tool": "temporizador", "args": { "duracion": "25 minutos" } }]),
                ),
                &tb,
            )
            .unwrap();
        assert_eq!(ok.steps.len(), 2);
        let bad = r.save(
            None,
            &input(
                "Cerrar",
                json!([{ "tool": "cerrar_app", "args": { "proceso": "chrome" } }]),
            ),
            &tb,
        );
        assert!(bad.unwrap_err().to_string().contains("confirmación"));
        let missing = r.save(
            None,
            &input("Mal", json!([{ "tool": "volumen", "args": {} }])),
            &tb,
        );
        assert!(missing.is_err());
        let dup = r.save(
            None,
            &input("estudio", json!([{ "tool": "fecha_hora" }])),
            &tb,
        );
        assert!(dup.is_err());
    }

    #[test]
    fn finds_routines_by_name_or_phrase() {
        let db = Database::open_in_memory().unwrap();
        let r = Routines::new(&db);
        let tb = Toolbox::default();
        let mut i = input("Modo estudio", json!([{ "tool": "fecha_hora" }]));
        i.phrase = "a estudiar".into();
        r.save(None, &i, &tb).unwrap();
        r.save(
            None,
            &input("Noche", json!([{ "tool": "fecha_hora" }])),
            &tb,
        )
        .unwrap();
        assert_eq!(
            r.find("rutina de estudio").unwrap().unwrap().name,
            "Modo estudio"
        );
        assert_eq!(r.find("a estudiar").unwrap().unwrap().name, "Modo estudio");
        assert_eq!(r.find("noche").unwrap().unwrap().name, "Noche");
        assert!(r.find("gimnasio").unwrap().is_none());
    }

    #[test]
    fn scheduled_routines_run_once_a_day_on_their_days() {
        let db = Database::open_in_memory().unwrap();
        let r = Routines::new(&db);
        let tb = Toolbox::default();
        let mut i = input("Mañana", json!([{ "tool": "fecha_hora" }]));
        i.at_time = Some("7:00".into());
        i.days = "lunes a viernes".into();
        let saved = r.save(None, &i, &tb).unwrap();
        assert_eq!(saved.at_time.as_deref(), Some("07:00"));
        assert_eq!(saved.days.len(), 5);
        assert!(r.due(bogota(6, 59)).unwrap().is_empty());
        assert_eq!(r.due(bogota(7, 5)).unwrap().len(), 1);
        assert!(r.due(bogota(7, 40)).unwrap().is_empty());
        r.mark_run(saved.id, bogota(7, 5)).unwrap();
        assert!(r.due(bogota(7, 10)).unwrap().is_empty());
        assert_eq!(
            parse_routine_days("sábado y domingo"),
            vec!["sábado", "domingo"]
        );
        assert!(parse_routine_days("todos los días").is_empty());
        // La página manda de vuelta la lista que guardó.
        assert_eq!(
            parse_routine_days("lunes, miércoles, viernes"),
            vec!["lunes", "miércoles", "viernes"]
        );
    }

    #[test]
    fn runs_every_step_and_summarizes() {
        let db = Database::open_in_memory().unwrap();
        let tb = Toolbox::default();
        let host = FakeHost::default();
        let ctx = ToolContext {
            allowed_folders: &[],
            host: &host,
            db: Some(&db),
            notes_dir: None,
            embedder: None,
            music: None,
            user_text: None,
            assist: None,
            captures_dir: None,
            weather: None,
        };
        let routine = Routine {
            id: 1,
            name: "Música".into(),
            phrase: String::new(),
            steps: vec![
                Step {
                    tool: "multimedia".into(),
                    args: json!({ "accion": "pausar_reanudar" })
                        .as_object()
                        .unwrap()
                        .clone(),
                },
                Step {
                    tool: "abrir_app".into(),
                    args: json!({ "app": "no existe" }).as_object().unwrap().clone(),
                },
            ],
            at_time: None,
            days: Vec::new(),
            enabled: true,
            last_run: None,
        };
        let results = run(&routine, &tb, &ctx);
        assert!(results[0].1.ok);
        assert!(!results[1].1.ok);
        assert!(summary("Música", &results).contains("1 de 2"));
    }
}
