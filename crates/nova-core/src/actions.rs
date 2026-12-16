//! Herramientas de la fase 4: agenda, recordatorios, tareas y productividad.
//!
//! Siguen las mismas reglas que las de [`crate::tools`]: el modelo elige una
//! herramienta y le pasa texto, aquí se valida todo y las que pueden perder
//! algo esperan confirmación.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, FixedOffset};
use serde_json::{Map, Value};

use crate::agenda::{
    self, Agenda, EventChange, NewEvent, Occurrence, DEFAULT_REMIND_MIN, PRIORITIES,
};
use crate::config::is_path_allowed;
use crate::error::{NovaError, Result};
use crate::recurrence::{from_words, REPEAT_OPTIONS};
use crate::tools::{
    MediaKey, OpenTarget, Param, ParamKind, Risk, ToolContext, ToolOutcome, ToolSpec,
};
use crate::when::{self, parse_duration, When};

const WHEN: &str = "Fecha y hora con las mismas palabras del usuario, sin convertirla (por \
                    ejemplo 'hoy a la 1:30', 'mañana a las 6 pm', 'el viernes a las 7', \
                    'en 20 minutos'). NOVA calcula el día.";
const REPEAT: &str = "Si se repite: no, diario, lunes_a_viernes, fines_de_semana, semanal \
                      (mismo día cada semana) o dias (y entonces di cuáles en 'dias').";
const DAYS: &str = "Solo con repetir=dias: los días, por ejemplo 'lunes, miércoles y viernes'.";
const EVENT_REF: &str =
    "Opcional: número o parte del nombre del evento. Si no se da, es el último \
                         evento que se creó o cambió (sirve para 'mejor a las siete').";
const REMINDER_REF: &str =
    "Opcional: número o parte del texto del recordatorio. Si no se da, es el \
                            que acaba de sonar o el último que se creó.";

const PERIODS: &[&str] = &["hoy", "manana", "esta_semana", "proximos_30_dias"];
const MEDIA: &[&str] = &["pausar_reanudar", "siguiente", "anterior", "detener"];
const SORT_BY: &[&str] = &["tipo", "mes"];

pub(crate) static ACTION_TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "agenda_crear",
        label: "Crear evento",
        description: "Crea un evento nuevo en la agenda. Úsala solo para algo nuevo: si el \
                      usuario corrige la hora de lo que acabas de agendar, usa agenda_cambiar. \
                      Avisa 10 minutos antes salvo que se diga otra cosa.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "titulo", description: "Nombre corto del evento.", kind: ParamKind::Text, required: true },
            Param { name: "cuando", description: WHEN, kind: ParamKind::Text, required: true },
            Param { name: "duracion", description: "Opcional: cuánto dura, por ejemplo '30 minutos' o '2 horas'. Una hora si no se dice.", kind: ParamKind::Text, required: false },
            Param { name: "repetir", description: REPEAT, kind: ParamKind::OneOf(REPEAT_OPTIONS), required: false },
            Param { name: "dias", description: DAYS, kind: ParamKind::Text, required: false },
            Param { name: "aviso_min", description: "Opcional: minutos antes para avisar; 0 para avisar al empezar.", kind: ParamKind::Text, required: false },
            Param { name: "prioridad", description: "Opcional: baja, normal o alta.", kind: ParamKind::OneOf(PRIORITIES), required: false },
        ],
    },
    ToolSpec {
        name: "agenda_cambiar",
        label: "Cambiar evento",
        description: "Cambia un evento que ya existe: hora, duración, nombre, repetición, aviso \
                      o prioridad. Si solo se dice la hora ('mejor a las siete'), queda el mismo día.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "evento", description: EVENT_REF, kind: ParamKind::Text, required: false },
            Param { name: "cuando", description: WHEN, kind: ParamKind::Text, required: false },
            Param { name: "duracion", description: "Opcional: nueva duración.", kind: ParamKind::Text, required: false },
            Param { name: "titulo", description: "Opcional: nuevo nombre.", kind: ParamKind::Text, required: false },
            Param { name: "repetir", description: REPEAT, kind: ParamKind::OneOf(REPEAT_OPTIONS), required: false },
            Param { name: "dias", description: DAYS, kind: ParamKind::Text, required: false },
            Param { name: "aviso_min", description: "Opcional: minutos antes para avisar.", kind: ParamKind::Text, required: false },
            Param { name: "prioridad", description: "Opcional: baja, normal o alta.", kind: ParamKind::OneOf(PRIORITIES), required: false },
        ],
    },
    ToolSpec {
        name: "agenda_consultar",
        label: "Ver agenda",
        description: "Lee la agenda: eventos, recordatorios pendientes y tareas. Úsala para \
                      preguntas como '¿qué tengo hoy?' o '¿cuándo es el médico?'.",
        risk: Risk::Lectura,
        params: &[
            Param { name: "periodo", description: "Qué días mirar. hoy si no se dice.", kind: ParamKind::OneOf(PERIODS), required: false },
            Param { name: "buscar", description: "Opcional: parte del nombre para buscar un evento o recordatorio.", kind: ParamKind::Text, required: false },
        ],
    },
    ToolSpec {
        name: "agenda_borrar",
        label: "Borrar evento",
        description: "Borra un evento de la agenda (todas sus repeticiones). El usuario lo confirma.",
        risk: Risk::Peligrosa,
        params: &[Param { name: "evento", description: EVENT_REF, kind: ParamKind::Text, required: false }],
    },
    ToolSpec {
        name: "recordatorio_crear",
        label: "Crear recordatorio",
        description: "Crea un recordatorio que suena a una hora, una vez o repetido.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "texto", description: "Qué hay que recordar.", kind: ParamKind::Text, required: true },
            Param { name: "cuando", description: WHEN, kind: ParamKind::Text, required: true },
            Param { name: "repetir", description: REPEAT, kind: ParamKind::OneOf(REPEAT_OPTIONS), required: false },
            Param { name: "dias", description: DAYS, kind: ParamKind::Text, required: false },
            Param { name: "prioridad", description: "Opcional: baja, normal o alta.", kind: ParamKind::OneOf(PRIORITIES), required: false },
        ],
    },
    ToolSpec {
        name: "recordatorio_posponer",
        label: "Posponer recordatorio",
        description: "Hace sonar otra vez un recordatorio más tarde.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "recordatorio", description: REMINDER_REF, kind: ParamKind::Text, required: false },
            Param { name: "tiempo", description: "Cuánto posponer ('10 minutos', 'una hora') o hasta cuándo ('mañana a las 8'). 10 minutos si no se dice.", kind: ParamKind::Text, required: false },
        ],
    },
    ToolSpec {
        name: "recordatorio_borrar",
        label: "Borrar recordatorio",
        description: "Borra un recordatorio. El usuario lo confirma.",
        risk: Risk::Peligrosa,
        params: &[Param { name: "recordatorio", description: REMINDER_REF, kind: ParamKind::Text, required: false }],
    },
    ToolSpec {
        name: "tarea_crear",
        label: "Crear tarea",
        description: "Anota una tarea pendiente, sin hora fija.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "titulo", description: "La tarea.", kind: ParamKind::Text, required: true },
            Param { name: "prioridad", description: "Opcional: baja, normal o alta.", kind: ParamKind::OneOf(PRIORITIES), required: false },
            Param { name: "para", description: "Opcional: para qué día es, por ejemplo 'el viernes'.", kind: ParamKind::Text, required: false },
        ],
    },
    ToolSpec {
        name: "tarea_completar",
        label: "Completar tarea",
        description: "Marca como hecha una tarea pendiente.",
        risk: Risk::Cambio,
        params: &[Param { name: "tarea", description: "Número o parte del nombre de la tarea.", kind: ParamKind::Text, required: true }],
    },
    ToolSpec {
        name: "temporizador",
        label: "Temporizador",
        description: "Pone un temporizador que avisa cuando pasa el tiempo.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "duracion", description: "Cuánto tiempo, por ejemplo '25 minutos'.", kind: ParamKind::Text, required: true },
            Param { name: "nombre", description: "Opcional: para qué es, por ejemplo 'la pasta'.", kind: ParamKind::Text, required: false },
        ],
    },
    ToolSpec {
        name: "multimedia",
        label: "Música y video",
        description: "Controla lo que está sonando en el equipo (Spotify, YouTube, etc.) con las \
                      teclas multimedia.",
        risk: Risk::Cambio,
        params: &[Param { name: "accion", description: "Qué hacer.", kind: ParamKind::OneOf(MEDIA), required: true }],
    },
    ToolSpec {
        name: "abrir_carpeta",
        label: "Abrir carpeta",
        description: "Abre una carpeta en el Explorador: por nombre ('descargas', 'fotos del \
                      viaje') o por ruta, siempre dentro de las carpetas permitidas.",
        risk: Risk::Cambio,
        params: &[Param { name: "carpeta", description: "Nombre o ruta de la carpeta.", kind: ParamKind::Text, required: true }],
    },
    ToolSpec {
        name: "abrir_proyecto",
        label: "Abrir proyecto",
        description: "Busca un proyecto de programación por nombre dentro de las carpetas \
                      permitidas y lo abre en Visual Studio Code.",
        risk: Risk::Cambio,
        params: &[Param { name: "nombre", description: "Nombre o parte del nombre del proyecto.", kind: ParamKind::Text, required: true }],
    },
    ToolSpec {
        name: "nota_crear",
        label: "Guardar nota",
        description: "Guarda una nota de texto en Documentos\\NOVA\\Notas.",
        risk: Risk::Cambio,
        params: &[
            Param { name: "texto", description: "El contenido de la nota.", kind: ParamKind::Text, required: true },
            Param { name: "titulo", description: "Opcional: título corto.", kind: ParamKind::Text, required: false },
        ],
    },
    ToolSpec {
        name: "organizar_vista_previa",
        label: "Planear orden de carpeta",
        description: "Muestra cómo quedarían ordenados los archivos sueltos de una carpeta, sin \
                      mover nada. Úsala siempre antes de organizar_archivos.",
        risk: Risk::Lectura,
        params: &[
            Param { name: "carpeta", description: "Ruta o nombre de una carpeta permitida, por ejemplo 'descargas'.", kind: ParamKind::Text, required: true },
            Param { name: "criterio", description: "tipo (Imágenes, Documentos…) o mes (2026-12…). tipo si no se dice.", kind: ParamKind::OneOf(SORT_BY), required: false },
        ],
    },
    ToolSpec {
        name: "organizar_archivos",
        label: "Organizar carpeta",
        description: "Mueve los archivos sueltos de una carpeta a subcarpetas según el plan de \
                      organizar_vista_previa. Nunca borra ni reemplaza archivos. El usuario lo confirma.",
        risk: Risk::Peligrosa,
        params: &[
            Param { name: "carpeta", description: "La misma carpeta de la vista previa.", kind: ParamKind::Text, required: true },
            Param { name: "criterio", description: "El mismo criterio de la vista previa.", kind: ParamKind::OneOf(SORT_BY), required: false },
        ],
    },
];

/// Ejecuta una herramienta de este módulo, o `None` si no es de aquí.
pub(crate) fn execute(
    name: &str,
    args: &Map<String, Value>,
    ctx: &ToolContext,
) -> Option<Result<ToolOutcome>> {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let result = match name {
        "agenda_crear" => agenda_crear(args, ctx),
        "agenda_cambiar" => agenda_cambiar(args, ctx),
        "agenda_consultar" => agenda_consultar(text("periodo"), text("buscar"), ctx),
        "agenda_borrar" => agenda_borrar(text("evento"), ctx),
        "recordatorio_crear" => recordatorio_crear(args, ctx),
        "recordatorio_posponer" => recordatorio_posponer(text("recordatorio"), text("tiempo"), ctx),
        "recordatorio_borrar" => recordatorio_borrar(text("recordatorio"), ctx),
        "tarea_crear" => tarea_crear(
            text("titulo").unwrap_or_default(),
            text("prioridad"),
            text("para"),
            ctx,
        ),
        "tarea_completar" => tarea_completar(text("tarea").unwrap_or_default(), ctx),
        "temporizador" => temporizador(text("duracion").unwrap_or_default(), text("nombre"), ctx),
        "multimedia" => multimedia(text("accion").unwrap_or_default(), ctx),
        "abrir_carpeta" => abrir_carpeta(text("carpeta").unwrap_or_default(), ctx),
        "abrir_proyecto" => abrir_proyecto(text("nombre").unwrap_or_default(), ctx),
        "nota_crear" => nota_crear(text("texto").unwrap_or_default(), text("titulo"), ctx),
        "organizar_vista_previa" => organizar(
            text("carpeta").unwrap_or_default(),
            text("criterio"),
            false,
            ctx,
        ),
        "organizar_archivos" => organizar(
            text("carpeta").unwrap_or_default(),
            text("criterio"),
            true,
            ctx,
        ),
        _ => return None,
    };
    Some(result)
}

fn agenda<'a>(ctx: &'a ToolContext) -> Result<(Agenda<'a>, DateTime<FixedOffset>)> {
    let db = ctx
        .db
        .ok_or_else(|| NovaError::Tool("la agenda no está disponible ahora".into()))?;
    let now = ctx.host.now();
    Ok((Agenda::new(db, *now.offset()), now))
}

/// «6:00 p. m.» si es hoy; «viernes 18 de diciembre, 6:00 p. m.» si no.
fn when_text(t: DateTime<FixedOffset>, now: DateTime<FixedOffset>) -> String {
    let full = crate::tools::spanish_datetime(t);
    if t.date_naive() == now.date_naive() {
        format!("hoy a las {}", agenda::short_time(t))
    } else if t.date_naive() == now.date_naive() + Duration::days(1) {
        format!("mañana a las {}", agenda::short_time(t))
    } else {
        // Quita el año si es este mismo.
        full.replace(&format!(" de {}", now.format("%Y")), "")
    }
}

fn minutes(text: Option<&str>, name: &str) -> Result<Option<i64>> {
    text.map(|t| {
        t.trim()
            .trim_end_matches("minutos")
            .trim_end_matches("min")
            .trim()
            .parse::<i64>()
            .map_err(|_| NovaError::Tool(format!("{name} debe ser un número de minutos")))
    })
    .transpose()
}

fn conflicts_text(conflicts: &[Occurrence], now: DateTime<FixedOffset>) -> String {
    if conflicts.is_empty() {
        return String::new();
    }
    let list: Vec<String> = conflicts
        .iter()
        .take(3)
        .map(|c| format!("«{}» ({})", c.title, when_text(c.start, now)))
        .collect();
    format!(" Ojo: se cruza con {}.", list.join(", "))
}

/// La fecha que dijo el usuario. Si el modelo la convirtió a una fecha exacta
/// que el usuario no dijo (por ejemplo, copió una de ejemplo), se le pide que
/// pase las palabras del usuario.
fn when_said(
    text: &str,
    now: DateTime<FixedOffset>,
    base: Option<DateTime<FixedOffset>>,
    ctx: &ToolContext,
) -> Result<When> {
    let parsed = when::parse_when_near(text, now, base)?;
    if let Some(said) = ctx.user_text {
        when::check_exact_was_said(text, said, &parsed)?;
    }
    Ok(parsed)
}

fn agenda_crear(args: &Map<String, Value>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let text = |key: &str| args.get(key).and_then(Value::as_str);
    let (agenda, now) = agenda(ctx)?;
    let when = when_said(text("cuando").unwrap_or_default(), now, None, ctx)?;
    if !when.has_time {
        return Err(NovaError::Tool(
            "falta la hora del evento; pregúntale al usuario a qué hora".into(),
        ));
    }
    let duration = match text("duracion") {
        Some(d) => parse_duration(d)?,
        None => Duration::hours(1),
    };
    let rule = from_words(text("repetir").unwrap_or("no"), text("dias"))?;
    let remind = minutes(text("aviso_min"), "aviso_min")?.unwrap_or(DEFAULT_REMIND_MIN);
    let (event, conflicts) = agenda.create_event(NewEvent {
        title: text("titulo").unwrap_or_default().to_string(),
        start: when.at,
        end: when.at + duration,
        rule,
        remind_min: Some(remind),
        priority: text("prioridad").unwrap_or("normal").to_string(),
    })?;
    let mut content = format!(
        "Evento {} creado: «{}», {}",
        event.id,
        event.title,
        when_text(event.start, now)
    );
    if let Some(r) = &event.repeat {
        content.push_str(&format!(", {r}"));
    }
    content.push('.');
    content.push_str(&conflicts_text(&conflicts, now));
    Ok(ToolOutcome::ok(
        format!("Agendé «{}» {}", event.title, when_text(event.start, now)),
        content,
    ))
}

/// Palabras que no ayudan a reconocer un evento («la cita del gimnasio»).
const EVENT_FILLER: &[&str] = &[
    "el", "la", "los", "las", "un", "una", "mi", "mis", "tu", "su", "de", "del", "al", "a", "en",
    "para", "con", "por", "que", "cita", "evento", "eventos", "agenda", "ese", "esa", "este",
    "esta", "lo", "le", "y", "o", "hoy", "manana", "pm", "am",
];

/// Eventos cuyo nombre comparte alguna palabra importante con `reference`,
/// sin importar tildes ni palabras de relleno.
fn events_by_words(agenda: &Agenda, reference: &str) -> Result<Vec<agenda::Event>> {
    let wanted: Vec<String> = fold(reference)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !EVENT_FILLER.contains(w))
        .map(str::to_string)
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    Ok(agenda
        .all_events()?
        .into_iter()
        .filter(|e| {
            let title = fold(&e.title);
            title
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| !w.is_empty() && wanted.iter().any(|x| w == x))
        })
        .collect())
}

/// Los próximos eventos, para que el modelo pueda preguntar o crear el que falta.
fn upcoming_hint(agenda: &Agenda, now: DateTime<FixedOffset>) -> String {
    let list: Vec<String> = agenda
        .upcoming_events(now, 14)
        .unwrap_or_default()
        .iter()
        .take(5)
        .map(|o| format!("{} «{}» {}", o.event_id, o.title, when_text(o.start, now)))
        .collect();
    if list.is_empty() {
        " La agenda no tiene eventos próximos; si quiere uno nuevo, créalo con agenda_crear.".into()
    } else {
        format!(
            " Próximos eventos: {}. Si ninguno es el que quiere, créalo con agenda_crear.",
            list.join("; ")
        )
    }
}

fn resolve_event(
    agenda: &Agenda,
    reference: Option<&str>,
    now: DateTime<FixedOffset>,
) -> Result<i64> {
    let Some(reference) = reference.map(str::trim).filter(|r| !r.is_empty()) else {
        return agenda.last_event_id()?.ok_or_else(|| {
            NovaError::Tool(format!(
                "no sé cuál evento; dime su nombre.{}",
                upcoming_hint(agenda, now)
            ))
        });
    };
    if let Ok(id) = reference.trim_start_matches('#').parse::<i64>() {
        return Ok(id);
    }
    let mut found = agenda.find_events(reference)?;
    if found.is_empty() {
        found = events_by_words(agenda, reference)?;
    }
    match found.as_slice() {
        [] => Err(NovaError::Tool(format!(
            "no hay ningún evento con «{reference}».{}",
            upcoming_hint(agenda, now)
        ))),
        [one] => Ok(one.id),
        many => {
            let list: Vec<String> = many
                .iter()
                .take(5)
                .map(|e| format!("{} «{}»", e.id, e.title))
                .collect();
            Err(NovaError::Tool(format!(
                "hay varios eventos con «{reference}»: {}; pregunta cuál",
                list.join(", ")
            )))
        }
    }
}

fn agenda_cambiar(args: &Map<String, Value>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let text = |key: &str| args.get(key).and_then(Value::as_str);
    let (agenda, now) = agenda(ctx)?;
    let id = resolve_event(&agenda, text("evento"), now)?;
    let old = agenda
        .event(id)?
        .ok_or_else(|| NovaError::Tool(format!("no existe el evento {id}")))?;
    let mut change = EventChange {
        title: text("titulo").map(str::to_string),
        priority: text("prioridad").map(str::to_string),
        ..Default::default()
    };
    if let Some(w) = text("cuando") {
        let when = when_said(w, now, Some(old.start), ctx)?;
        change.start = Some(if when.has_time {
            when.at
        } else {
            // Solo cambió el día: misma hora.
            when.at
                .date_naive()
                .and_time(old.start.time())
                .and_local_timezone(*now.offset())
                .single()
                .unwrap_or(when.at)
        });
    }
    if let Some(d) = text("duracion") {
        change.duration = Some(parse_duration(d)?);
    }
    if let Some(r) = text("repetir") {
        change.rule = Some(from_words(r, text("dias"))?);
    }
    if let Some(m) = minutes(text("aviso_min"), "aviso_min")? {
        change.remind_min = Some(Some(m));
    }
    let nothing = change.title.is_none()
        && change.priority.is_none()
        && change.start.is_none()
        && change.duration.is_none()
        && change.rule.is_none()
        && change.remind_min.is_none();
    if nothing {
        return Err(NovaError::Tool("no dijiste qué cambiar del evento".into()));
    }
    let (event, conflicts) = agenda.update_event(id, change)?;
    let content = format!(
        "Evento {} actualizado: «{}», {}{}.{}",
        event.id,
        event.title,
        when_text(event.start, now),
        event
            .repeat
            .as_deref()
            .map(|r| format!(", {r}"))
            .unwrap_or_default(),
        conflicts_text(&conflicts, now)
    );
    Ok(ToolOutcome::ok(
        format!("Cambié «{}» a {}", event.title, when_text(event.start, now)),
        content,
    ))
}

fn agenda_consultar(
    period: Option<&str>,
    search: Option<&str>,
    ctx: &ToolContext,
) -> Result<ToolOutcome> {
    let (agenda, now) = agenda(ctx)?;
    if let Some(q) = search {
        let events = agenda.find_events(q)?;
        let reminders = agenda.find_reminders(q)?;
        let mut lines = Vec::new();
        for e in &events {
            let next = e
                .occurrences(now, now + Duration::days(370))
                .first()
                .map(|o| o.start)
                .unwrap_or(e.start);
            lines.push(format!(
                "Evento {} «{}»: {}{}",
                e.id,
                e.title,
                when_text(next, now),
                e.repeat
                    .as_deref()
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default()
            ));
        }
        for r in &reminders {
            lines.push(match r.next {
                Some(n) => format!("Recordatorio {} «{}»: {}", r.id, r.text, when_text(n, now)),
                None => format!("Recordatorio {} «{}»: ya sonó", r.id, r.text),
            });
        }
        let summary = if lines.is_empty() {
            format!("No encontré «{q}» en la agenda")
        } else {
            format!("Encontré {} resultado(s) de «{q}»", lines.len())
        };
        let content = if lines.is_empty() {
            summary.clone()
        } else {
            lines.join("\n")
        };
        return Ok(ToolOutcome::ok(summary, content));
    }

    let period = period.unwrap_or("hoy");
    if period == "hoy" {
        let text = agenda.day_summary(now)?;
        return Ok(ToolOutcome::ok("Leí tu agenda de hoy", text));
    }
    let midnight = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(*now.offset()).single())
        .unwrap_or(now);
    let (from, to, label) = match period {
        "manana" => (
            midnight + Duration::days(1),
            midnight + Duration::days(2),
            "mañana",
        ),
        "esta_semana" => (now, midnight + Duration::days(7), "los próximos 7 días"),
        _ => (now, midnight + Duration::days(30), "los próximos 30 días"),
    };
    let events = agenda.occurrences(from, to)?;
    let reminders: Vec<_> = agenda
        .pending_reminders()?
        .into_iter()
        .filter(|r| r.next.is_some_and(|n| n >= from && n < to))
        .collect();
    let mut lines = Vec::new();
    for e in events.iter().take(40) {
        lines.push(format!("- {}: {}", when_text(e.start, now), e.title));
    }
    for r in reminders.iter().take(20) {
        lines.push(format!(
            "- Recordatorio {}: {}",
            when_text(r.next.expect("filtrado"), now),
            r.text
        ));
    }
    let content = if lines.is_empty() {
        format!("No hay nada agendado para {label}.")
    } else {
        format!("Agenda de {label}:\n{}", lines.join("\n"))
    };
    Ok(ToolOutcome::ok(
        format!("Leí tu agenda de {label}"),
        content,
    ))
}

fn agenda_borrar(reference: Option<&str>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let (agenda, now) = agenda(ctx)?;
    let id = resolve_event(&agenda, reference, now)?;
    let event = agenda.delete_event(id)?;
    Ok(ToolOutcome::ok(
        format!("Borré «{}»", event.title),
        format!(
            "Evento {} «{}» ({}) borrado.",
            event.id,
            event.title,
            when_text(event.start, now)
        ),
    ))
}

fn recordatorio_crear(args: &Map<String, Value>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let text = |key: &str| args.get(key).and_then(Value::as_str);
    let (agenda, now) = agenda(ctx)?;
    let when = when_said(text("cuando").unwrap_or_default(), now, None, ctx)?;
    if when.at <= now {
        return Err(NovaError::Tool(
            "esa hora ya pasó; pide una hora futura".into(),
        ));
    }
    let rule = from_words(text("repetir").unwrap_or("no"), text("dias"))?;
    let r = agenda.create_reminder(
        text("texto").unwrap_or_default(),
        when.at,
        rule,
        text("prioridad").unwrap_or("normal"),
    )?;
    let at = when_text(when.at, now);
    let repeat = r
        .repeat
        .as_deref()
        .map(|x| format!(", {x}"))
        .unwrap_or_default();
    Ok(ToolOutcome::ok(
        format!("Te recuerdo «{}» {at}", r.text),
        format!("Recordatorio {} creado: «{}», {at}{repeat}.", r.id, r.text),
    ))
}

fn resolve_reminder(agenda: &Agenda, reference: Option<&str>) -> Result<i64> {
    let Some(reference) = reference else {
        return agenda
            .last_reminder_id()?
            .ok_or_else(|| NovaError::Tool("no sé cuál recordatorio; dime cuál".into()));
    };
    if let Ok(id) = reference.trim().trim_start_matches('#').parse::<i64>() {
        return Ok(id);
    }
    let found = agenda.find_reminders(reference)?;
    match found.as_slice() {
        [] => Err(NovaError::Tool(format!(
            "no hay ningún recordatorio con «{reference}»"
        ))),
        [one] => Ok(one.id),
        many => {
            let list: Vec<String> = many
                .iter()
                .take(5)
                .map(|r| format!("{} «{}»", r.id, r.text))
                .collect();
            Err(NovaError::Tool(format!(
                "hay varios recordatorios con «{reference}»: {}; pregunta cuál",
                list.join(", ")
            )))
        }
    }
}

fn recordatorio_posponer(
    reference: Option<&str>,
    time: Option<&str>,
    ctx: &ToolContext,
) -> Result<ToolOutcome> {
    let (agenda, now) = agenda(ctx)?;
    let id = resolve_reminder(&agenda, reference)?;
    let until = match time {
        None => now + Duration::minutes(10),
        Some(t) => match parse_duration(t) {
            Ok(d) => now + d,
            Err(_) => when_said(t, now, None, ctx)?.at,
        },
    };
    if until <= now {
        return Err(NovaError::Tool("esa hora ya pasó".into()));
    }
    let r = agenda.snooze_reminder(id, until)?;
    let at = when_text(until, now);
    Ok(ToolOutcome::ok(
        format!("Pospuse «{}» para {at}", r.text),
        format!("Recordatorio {} «{}» sonará otra vez {at}.", r.id, r.text),
    ))
}

fn recordatorio_borrar(reference: Option<&str>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let (agenda, _) = agenda(ctx)?;
    let id = resolve_reminder(&agenda, reference)?;
    let r = agenda.delete_reminder(id)?;
    Ok(ToolOutcome::ok(
        format!("Borré el recordatorio «{}»", r.text),
        format!("Recordatorio {} «{}» borrado.", r.id, r.text),
    ))
}

fn tarea_crear(
    title: &str,
    priority: Option<&str>,
    due: Option<&str>,
    ctx: &ToolContext,
) -> Result<ToolOutcome> {
    let (agenda, now) = agenda(ctx)?;
    let due_on = due
        .map(|d| when_said(d, now, None, ctx).map(|w| w.at.date_naive()))
        .transpose()?;
    let task = agenda.create_task(title, priority.unwrap_or("normal"), due_on)?;
    let due_text = task
        .due_on
        .map(|d| format!(" para el {}", d.format("%d/%m")))
        .unwrap_or_default();
    Ok(ToolOutcome::ok(
        format!("Anoté la tarea «{}»", task.title),
        format!(
            "Tarea {} creada: «{}», prioridad {}{due_text}.",
            task.id, task.title, task.priority
        ),
    ))
}

fn tarea_completar(reference: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let (agenda, _) = agenda(ctx)?;
    let id = match reference.trim().trim_start_matches('#').parse::<i64>() {
        Ok(id) => id,
        Err(_) => {
            let found = agenda.find_open_tasks(reference)?;
            match found.as_slice() {
                [] => {
                    return Err(NovaError::Tool(format!(
                        "no hay tareas pendientes con «{reference}»"
                    )))
                }
                [one] => one.id,
                many => {
                    let list: Vec<String> = many
                        .iter()
                        .take(5)
                        .map(|t| format!("{} «{}»", t.id, t.title))
                        .collect();
                    return Err(NovaError::Tool(format!(
                        "hay varias tareas con «{reference}»: {}; pregunta cuál",
                        list.join(", ")
                    )));
                }
            }
        }
    };
    let task = agenda.complete_task(id)?;
    let left = agenda.open_tasks()?.len();
    Ok(ToolOutcome::ok(
        format!("Marqué «{}» como hecha", task.title),
        format!("Tarea «{}» hecha. Quedan {left} pendientes.", task.title),
    ))
}

fn temporizador(duration: &str, name: Option<&str>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let (agenda, now) = agenda(ctx)?;
    let d = parse_duration(duration)?;
    if d < Duration::seconds(10) {
        return Err(NovaError::Tool(
            "el temporizador debe ser de al menos 10 segundos".into(),
        ));
    }
    let label = match name {
        Some(n) => format!("Temporizador de {n}"),
        None => format!("Temporizador de {duration}"),
    };
    let r = agenda.create_reminder(&label, now + d, None, "alta")?;
    Ok(ToolOutcome::ok(
        format!("{label} listo, suena a las {}", agenda::short_time(now + d)),
        format!(
            "{} creado (recordatorio {}); suena a las {}.",
            label,
            r.id,
            agenda::short_time(now + d)
        ),
    ))
}

fn multimedia(action: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let (key, summary) = match action {
        "pausar_reanudar" => (MediaKey::PlayPause, "Pausé o reanudé lo que suena"),
        "siguiente" => (MediaKey::Next, "Pasé a la siguiente"),
        "anterior" => (MediaKey::Previous, "Volví a la anterior"),
        "detener" => (MediaKey::Stop, "Detuve la reproducción"),
        other => return Err(NovaError::Tool(format!("acción desconocida: {other}"))),
    };
    ctx.host.media_key(key)?;
    Ok(ToolOutcome::ok(summary, summary))
}

pub(crate) fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            '_' | '-' => ' ',
            c => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Carpetas (no archivos) cuyo nombre contiene todas las palabras.
fn find_dirs(
    name: &str,
    roots: &[PathBuf],
    max_depth: usize,
    accept: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let want = fold(name);
    let words: Vec<&str> = want.split(' ').filter(|w| !w.is_empty()).collect();
    let mut found = Vec::new();
    let mut visited = 0usize;
    let mut queue: std::collections::VecDeque<(PathBuf, usize)> =
        roots.iter().map(|r| (r.clone(), 0)).collect();
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 20_000 || found.len() >= 10 {
                return found;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if !kind.is_dir() || kind.is_symlink() {
                continue;
            }
            let raw = entry.file_name().to_string_lossy().to_string();
            if raw.starts_with('.')
                || ["node_modules", "target", "__pycache__", ".venv"].contains(&raw.as_str())
            {
                continue;
            }
            let folded = fold(&raw);
            let path = entry.path();
            if !words.is_empty() && words.iter().all(|w| folded.contains(w)) && accept(&path) {
                found.push(path.clone());
            }
            if depth + 1 < max_depth {
                queue.push_back((path, depth + 1));
            }
        }
    }
    found
}

/// Resuelve una carpeta permitida por ruta o por nombre.
fn resolve_folder(name: &str, ctx: &ToolContext) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NovaError::Tool("falta la carpeta".into()));
    }
    let as_path = PathBuf::from(name);
    if as_path.is_absolute() {
        if !is_path_allowed(&as_path, ctx.allowed_folders) {
            return Err(NovaError::Tool(format!(
                "{name} está fuera de las carpetas permitidas"
            )));
        }
        if !as_path.is_dir() {
            return Err(NovaError::Tool(format!("{name} no es una carpeta")));
        }
        return Ok(as_path);
    }
    let want = fold(name);
    let aliases: &[(&str, &[&str])] = &[
        ("descargas", &["descargas", "downloads"]),
        ("documentos", &["documentos", "documents"]),
        ("escritorio", &["escritorio", "desktop"]),
        ("imagenes", &["imagenes", "pictures", "fotos"]),
        ("musica", &["musica", "music"]),
        ("videos", &["videos"]),
    ];
    for root in ctx.allowed_folders {
        let base = root
            .file_name()
            .map(|n| fold(&n.to_string_lossy()))
            .unwrap_or_default();
        let same = base == want
            || aliases
                .iter()
                .any(|(_, names)| names.contains(&want.as_str()) && names.contains(&base.as_str()));
        if same {
            return Ok(root.clone());
        }
    }
    find_dirs(name, ctx.allowed_folders, 4, |_| true)
        .into_iter()
        .next()
        .ok_or_else(|| {
            NovaError::Tool(format!(
                "no encontré la carpeta «{name}» en las carpetas permitidas"
            ))
        })
}

fn abrir_carpeta(name: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let dir = resolve_folder(name, ctx)?;
    ctx.host.open(&OpenTarget::Path(dir.clone()))?;
    Ok(ToolOutcome::ok(
        format!(
            "Abrí {}",
            dir.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
        format!("Abrí la carpeta {}", dir.display()),
    ))
}

const PROJECT_MARKERS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "composer.json",
    ".sln",
    "CMakeLists.txt",
    "index.html",
];

fn looks_like_project(dir: &Path) -> bool {
    PROJECT_MARKERS.iter().any(|m| dir.join(m).exists())
        || std::fs::read_dir(dir)
            .map(|it| {
                it.flatten()
                    .any(|e| e.file_name().to_string_lossy().ends_with(".sln"))
            })
            .unwrap_or(false)
}

/// Dirección que abre una carpeta en VS Code.
pub fn vscode_uri(dir: &Path) -> String {
    let mut path = dir.display().to_string().replace('\\', "/");
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    let encoded: String = path
        .chars()
        .map(|c| match c {
            ' ' => "%20".to_string(),
            '#' => "%23".to_string(),
            '?' => "%3F".to_string(),
            '%' => "%25".to_string(),
            c => c.to_string(),
        })
        .collect();
    format!("vscode://file{encoded}")
}

fn abrir_proyecto(name: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    if ctx.allowed_folders.is_empty() {
        return Err(NovaError::Tool(
            "no hay carpetas permitidas; agrégalas en Configuración".into(),
        ));
    }
    let found = find_dirs(name, ctx.allowed_folders, 5, looks_like_project);
    let dir = match found.as_slice() {
        [] => {
            return Err(NovaError::Tool(format!(
                "no encontré un proyecto llamado «{name}» en las carpetas permitidas"
            )))
        }
        [one] => one.clone(),
        many => {
            // Si uno se llama exactamente así, ese; si no, se pregunta.
            let want = fold(name);
            match many
                .iter()
                .find(|p| p.file_name().map(|n| fold(&n.to_string_lossy())) == Some(want.clone()))
            {
                Some(p) => p.clone(),
                None => {
                    let list: Vec<String> = many
                        .iter()
                        .take(5)
                        .map(|p| p.display().to_string())
                        .collect();
                    return Err(NovaError::Tool(format!(
                        "encontré varios proyectos: {}; pregunta cuál",
                        list.join(", ")
                    )));
                }
            }
        }
    };
    ctx.host.open(&OpenTarget::Uri(vscode_uri(&dir)))?;
    let short = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(ToolOutcome::ok(
        format!("Abrí {short} en VS Code"),
        format!("Abrí el proyecto {} en Visual Studio Code.", dir.display()),
    ))
}

/// Nombre de archivo seguro a partir de un título.
fn safe_file_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .chars()
        .take(60)
        .collect::<String>()
        .trim()
        .to_string()
}

fn nota_crear(text: &str, title: Option<&str>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let dir = ctx
        .notes_dir
        .ok_or_else(|| NovaError::Tool("no encuentro la carpeta de notas".into()))?;
    let text = text.trim();
    if text.is_empty() {
        return Err(NovaError::Tool("la nota está vacía".into()));
    }
    std::fs::create_dir_all(dir)?;
    let now = ctx.host.now();
    let title = title
        .map(safe_file_name)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| safe_file_name(&text.chars().take(40).collect::<String>()));
    let base = format!(
        "{} {}",
        now.format("%Y-%m-%d"),
        if title.is_empty() { "nota" } else { &title }
    );
    let mut path = dir.join(format!("{base}.md"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} ({n}).md"));
        n += 1;
    }
    let body = format!(
        "# {title}\n\n{text}\n\n_{}_\n",
        crate::tools::spanish_datetime(now)
    );
    std::fs::write(&path, body)?;
    Ok(ToolOutcome::ok(
        format!("Guardé la nota «{title}»"),
        format!("Nota guardada en {}", path.display()),
    ))
}

fn category(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "heic" | "tif" | "tiff"
        | "ico" | "raw" => "Imágenes",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "ods" | "csv"
        | "ppt" | "pptx" | "odp" | "epub" => "Documentos",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv" | "m4v" => "Videos",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "wma" => "Música",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" => "Comprimidos",
        "exe" | "msi" | "msix" | "appx" | "bat" | "cmd" => "Instaladores",
        "py" | "rs" | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "json" | "java" | "c"
        | "cpp" | "h" | "cs" | "go" | "php" | "rb" | "sh" | "ps1" | "sql" | "ipynb" | "toml"
        | "yaml" | "yml" => "Código",
        "ttf" | "otf" | "woff" | "woff2" => "Fuentes",
        _ => "Otros",
    }
}

const MAX_ORGANIZE: usize = 2000;

/// Archivos sueltos de la carpeta y adónde iría cada uno.
pub fn organize_plan(dir: &Path, by: &str) -> Result<Vec<(PathBuf, String)>> {
    let mut plan = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        // Ocultos, descargas a medias y archivos del sistema se quedan.
        if name.starts_with('.')
            || name.starts_with('~')
            || lower == "desktop.ini"
            || lower == "thumbs.db"
            || [
                ".crdownload",
                ".part",
                ".tmp",
                ".partial",
                ".download",
                ".lnk",
            ]
            .iter()
            .any(|e| lower.ends_with(e))
        {
            continue;
        }
        let target = if by == "mes" {
            let modified = entry.metadata().and_then(|m| m.modified()).ok();
            match modified {
                Some(t) => chrono::DateTime::<chrono::Local>::from(t)
                    .format("%Y-%m")
                    .to_string(),
                None => "Sin fecha".to_string(),
            }
        } else {
            let ext = Path::new(&lower)
                .extension()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_default();
            category(&ext).to_string()
        };
        plan.push((entry.path(), target));
        if plan.len() > MAX_ORGANIZE {
            return Err(NovaError::Tool(format!(
                "la carpeta tiene más de {MAX_ORGANIZE} archivos sueltos; organízala por partes"
            )));
        }
    }
    plan.sort();
    Ok(plan)
}

/// Un destino libre: si ya existe, agrega « (2)», « (3)»…
fn free_destination(dir: &Path, file_name: &str) -> PathBuf {
    let first = dir.join(file_name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("siempre hay un nombre libre")
}

fn organizar(
    folder: &str,
    by: Option<&str>,
    apply: bool,
    ctx: &ToolContext,
) -> Result<ToolOutcome> {
    let dir = resolve_folder(folder, ctx)?;
    let by = by.unwrap_or("tipo");
    let plan = organize_plan(&dir, by)?;
    let short = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| dir.display().to_string());
    if plan.is_empty() {
        return Ok(ToolOutcome::ok(
            format!("{short} no tiene archivos sueltos"),
            format!(
                "No hay archivos sueltos para organizar en {}.",
                dir.display()
            ),
        ));
    }
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (path, target) in &plan {
        groups.entry(target.as_str()).or_default().push(
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
        );
    }
    if !apply {
        let lines: Vec<String> = groups
            .iter()
            .map(|(target, files)| {
                let sample: Vec<&str> = files.iter().take(3).map(String::as_str).collect();
                let more = if files.len() > 3 {
                    format!(" y {} más", files.len() - 3)
                } else {
                    String::new()
                };
                format!(
                    "- {target}: {} archivo(s), como {}{more}",
                    files.len(),
                    sample.join(", ")
                )
            })
            .collect();
        return Ok(ToolOutcome::ok(
            format!("Plan para {short}: {} archivos en {} carpetas", plan.len(), groups.len()),
            format!(
                "Plan (sin mover nada todavía) para {} por {by}:\n{}\nSi el usuario está de acuerdo, llama organizar_archivos con la misma carpeta y criterio.",
                dir.display(),
                lines.join("\n")
            ),
        ));
    }
    let mut moved = 0;
    let mut failed = Vec::new();
    for (path, target) in &plan {
        let dest_dir = dir.join(target);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let result = std::fs::create_dir_all(&dest_dir)
            .and_then(|_| std::fs::rename(path, free_destination(&dest_dir, &name)));
        match result {
            Ok(()) => moved += 1,
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    let mut content = format!(
        "Moví {moved} archivo(s) de {} a {} carpeta(s).",
        dir.display(),
        groups.len()
    );
    if !failed.is_empty() {
        content.push_str(&format!(
            " No pude mover {}: {}.",
            failed.len(),
            failed
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    Ok(ToolOutcome {
        ok: failed.is_empty() || moved > 0,
        summary: format!("Organicé {short}: {moved} archivos"),
        content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::tools::testing::FakeHost;
    use crate::tools::Toolbox;
    use serde_json::json;

    struct Env {
        db: Database,
        host: FakeHost,
        folders: Vec<PathBuf>,
        notes: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let downloads = dir.path().join("Descargas");
        std::fs::create_dir_all(&downloads).unwrap();
        Env {
            db: Database::open_in_memory().unwrap(),
            host: FakeHost::default(),
            folders: vec![downloads],
            notes: dir.path().join("Notas"),
            _dir: dir,
        }
    }

    fn run(env: &Env, tool: &str, args: Value) -> ToolOutcome {
        let tb = Toolbox::default();
        let ctx = ToolContext {
            allowed_folders: &env.folders,
            host: &env.host,
            db: Some(&env.db),
            notes_dir: Some(&env.notes),
            embedder: None,
            music: None,
            user_text: None,
            assist: None,
            captures_dir: None,
            weather: None,
        };
        let clean = tb.validate(tool, &args).unwrap();
        tb.execute(tool, &clean, &ctx)
    }

    #[test]
    fn schedule_then_move_it_later_without_duplicating() {
        // El FakeHost dice que es lunes 14 de diciembre de 2026, 3:05 p. m.
        let env = env();
        let out = run(
            &env,
            "agenda_crear",
            json!({"titulo": "Gimnasio", "cuando": "mañana a las 6"}),
        );
        assert!(out.ok, "{}", out.summary);
        assert_eq!(out.summary, "Agendé «Gimnasio» mañana a las 6:00 p. m.");
        let out = run(
            &env,
            "agenda_cambiar",
            json!({"cuando": "mejor a las siete"}),
        );
        assert!(out.ok, "{}", out.summary);
        assert_eq!(out.summary, "Cambié «Gimnasio» a mañana a las 7:00 p. m.");
        let out = run(&env, "agenda_consultar", json!({"periodo": "mañana"}));
        assert_eq!(
            out.content.matches("Gimnasio").count(),
            1,
            "{}",
            out.content
        );
        assert!(out.content.contains("7:00 p. m."));
    }

    #[test]
    fn warns_about_clashes_and_asks_for_missing_time() {
        let env = env();
        run(
            &env,
            "agenda_crear",
            json!({"titulo": "Clase", "cuando": "el miércoles a las 2 pm", "duracion": "2 horas"}),
        );
        let out = run(
            &env,
            "agenda_crear",
            json!({"titulo": "Dentista", "cuando": "el miércoles a las 3 pm"}),
        );
        assert!(
            out.content.contains("Ojo: se cruza con «Clase»"),
            "{}",
            out.content
        );
        let out = run(
            &env,
            "agenda_crear",
            json!({"titulo": "Algo", "cuando": "el sábado"}),
        );
        assert!(!out.ok);
        assert!(out.summary.contains("falta la hora"));
    }

    #[test]
    fn finds_events_by_their_words_or_lists_the_upcoming_ones() {
        let env = env();
        run(
            &env,
            "agenda_crear",
            json!({"titulo": "Gimnasio", "cuando": "el miércoles a las 6 pm"}),
        );
        let out = run(
            &env,
            "agenda_cambiar",
            json!({"evento": "mi cita del gimnásio", "cuando": "el miércoles a las 7 pm"}),
        );
        assert!(out.ok, "{}", out.content);
        let out = run(
            &env,
            "agenda_cambiar",
            json!({"evento": "dentista", "cuando": "el miércoles a las 8 pm"}),
        );
        assert!(!out.ok);
        assert!(out.content.contains("«Gimnasio»"), "{}", out.content);
        assert!(out.content.contains("agenda_crear"), "{}", out.content);
    }

    #[test]
    fn reminders_snooze_and_timers() {
        let env = env();
        let out = run(
            &env,
            "recordatorio_crear",
            json!({"texto": "tomar agua", "cuando": "a las 4 pm", "repetir": "lunes a viernes"}),
        );
        assert!(out.ok, "{}", out.summary);
        assert!(out.content.contains("de lunes a viernes"));
        let out = run(
            &env,
            "recordatorio_posponer",
            json!({"tiempo": "15 minutos"}),
        );
        assert!(out.ok, "{}", out.summary);
        assert!(out.summary.contains("3:20 p. m."), "{}", out.summary);
        let out = run(
            &env,
            "temporizador",
            json!({"duracion": "25 minutos", "nombre": "la pasta"}),
        );
        assert_eq!(
            out.summary,
            "Temporizador de la pasta listo, suena a las 3:30 p. m."
        );
        let out = run(
            &env,
            "recordatorio_crear",
            json!({"texto": "x", "cuando": "2020-01-01T10:00"}),
        );
        assert!(!out.ok);
    }

    #[test]
    fn tasks_are_completed_by_name() {
        let env = env();
        run(
            &env,
            "tarea_crear",
            json!({"titulo": "pagar el internet", "prioridad": "alta"}),
        );
        run(&env, "tarea_crear", json!({"titulo": "lavar la loza"}));
        let out = run(&env, "tarea_completar", json!({"tarea": "internet"}));
        assert!(out.ok, "{}", out.summary);
        assert!(out.content.contains("Quedan 1 pendientes"));
        let out = run(&env, "agenda_consultar", json!({}));
        assert!(out.content.contains("lavar la loza"));
    }

    #[test]
    fn deleting_finds_the_event_by_name() {
        let env = env();
        run(
            &env,
            "agenda_crear",
            json!({"titulo": "Cita médica", "cuando": "el jueves a las 9"}),
        );
        run(
            &env,
            "agenda_crear",
            json!({"titulo": "Cine", "cuando": "el viernes a las 8 pm"}),
        );
        let out = run(&env, "agenda_borrar", json!({"evento": "médica"}));
        assert!(out.ok, "{}", out.summary);
        let out = run(&env, "agenda_consultar", json!({"buscar": "cita"}));
        assert!(out.summary.starts_with("No encontré"));
    }

    #[test]
    fn media_keys_reach_the_host() {
        let env = env();
        let out = run(&env, "multimedia", json!({"accion": "siguiente"}));
        assert!(out.ok);
        assert_eq!(*env.host.media.lock().unwrap(), vec![MediaKey::Next]);
    }

    #[test]
    fn opens_folders_and_projects_by_name() {
        let env = env();
        let project = env.folders[0].join("proyectos").join("mi-app");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        std::fs::create_dir_all(env.folders[0].join("proyectos").join("mi-app-notas")).unwrap();
        let out = run(&env, "abrir_proyecto", json!({"nombre": "mi app"}));
        assert!(out.ok, "{}", out.summary);
        let opened = env.host.opened.lock().unwrap().clone();
        match &opened[0] {
            OpenTarget::Uri(u) => assert!(
                u.starts_with("vscode://file/") && u.ends_with("mi-app"),
                "{u}"
            ),
            other => panic!("{other:?}"),
        }
        let out = run(&env, "abrir_carpeta", json!({"carpeta": "downloads"}));
        assert!(out.ok, "{}", out.summary);
        let out = run(&env, "abrir_carpeta", json!({"carpeta": "/etc"}));
        assert!(!out.ok);
    }

    #[test]
    fn notes_are_saved_as_markdown() {
        let env = env();
        let out = run(
            &env,
            "nota_crear",
            json!({"texto": "comprar café y arepas", "titulo": "Mercado/semana"}),
        );
        assert!(out.ok, "{}", out.summary);
        let saved = env.notes.join("2026-12-14 Mercado semana.md");
        assert!(std::fs::read_to_string(saved)
            .unwrap()
            .contains("comprar café"));
    }

    #[test]
    fn organizing_previews_first_and_never_overwrites() {
        let env = env();
        let dl = &env.folders[0];
        for name in [
            "foto.JPG",
            "factura.pdf",
            "setup.exe",
            "cancion.mp3",
            "raro.xyz",
            "a medias.crdownload",
            ".oculto",
        ] {
            std::fs::write(dl.join(name), "x").unwrap();
        }
        std::fs::create_dir_all(dl.join("Documentos")).unwrap();
        std::fs::write(dl.join("Documentos").join("factura.pdf"), "viejo").unwrap();

        let out = run(
            &env,
            "organizar_vista_previa",
            json!({"carpeta": "descargas"}),
        );
        assert!(out.ok, "{}", out.summary);
        assert!(
            out.summary.contains("5 archivos en 5 carpetas"),
            "{}",
            out.summary
        );
        assert!(
            dl.join("foto.JPG").exists(),
            "la vista previa no mueve nada"
        );

        let out = run(&env, "organizar_archivos", json!({"carpeta": "descargas"}));
        assert!(out.ok, "{}", out.content);
        assert!(dl.join("Imágenes").join("foto.JPG").exists());
        assert!(dl.join("Instaladores").join("setup.exe").exists());
        assert!(dl.join("Otros").join("raro.xyz").exists());
        assert_eq!(
            std::fs::read_to_string(dl.join("Documentos").join("factura.pdf")).unwrap(),
            "viejo"
        );
        assert!(dl.join("Documentos").join("factura (2).pdf").exists());
        assert!(dl.join("a medias.crdownload").exists());
        assert!(dl.join(".oculto").exists());
    }

    #[test]
    fn vscode_uris_work_on_windows_paths() {
        assert_eq!(
            vscode_uri(Path::new(r"C:\Users\Sam\Mis proyectos\nova")),
            "vscode://file/C:/Users/Sam/Mis%20proyectos/nova"
        );
    }
}
