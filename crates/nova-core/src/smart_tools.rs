//! Herramientas de la fase 5: memoria de largo plazo y rutinas.

use serde_json::{Map, Value};

use crate::error::{NovaError, Result};
use crate::memory::{Memories, Memory, KINDS};
use crate::routines::{self, RoutineInput, Routines, Step};
use crate::tools::{Param, ParamKind, Risk, ToolContext, ToolOutcome, ToolSpec, Toolbox};

pub(crate) static SMART_TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "memoria_guardar",
        label: "Recordar",
        description: "Guarda algo que el usuario pide que recuerdes de forma permanente: \
                      preferencias, rutinas, proyectos, estudios, objetivos o datos personales \
                      («recuerda que estoy aprendiendo guitarra»). Escríbelo como un dato corto \
                      en tercera persona sobre el usuario. No es para avisos a una hora: eso es \
                      recordatorio_crear. Nunca guardes contraseñas, claves ni números de \
                      tarjetas o documentos.",
        risk: Risk::Cambio,
        params: &[
            Param {
                name: "texto",
                description:
                    "El dato, corto y claro, por ejemplo 'Está aprendiendo guitarra eléctrica'.",
                kind: ParamKind::Text,
                required: true,
            },
            Param {
                name: "tipo",
                description: "personal, preferencia, rutina, proyecto, estudio, objetivo u otro.",
                kind: ParamKind::OneOf(KINDS),
                required: false,
            },
        ],
    },
    ToolSpec {
        name: "memoria_buscar",
        label: "Buscar en la memoria",
        description: "Busca en lo que recuerdas del usuario. Úsala para «¿qué sabes sobre mí?» \
                      (sin consulta) o cuando necesites un dato suyo que no está en el contexto.",
        risk: Risk::Lectura,
        params: &[Param {
            name: "consulta",
            description: "Opcional: de qué tema. Vacío lista todo.",
            kind: ParamKind::Text,
            required: false,
        }],
    },
    ToolSpec {
        name: "memoria_olvidar",
        label: "Olvidar",
        description: "Borra un recuerdo cuando el usuario pide olvidarlo («olvida mi horario \
                      anterior»). Si varios coinciden, te devuelve la lista para preguntar cuál.",
        risk: Risk::Peligrosa,
        params: &[Param {
            name: "que",
            description: "Número del recuerdo o parte de su texto.",
            kind: ParamKind::Text,
            required: true,
        }],
    },
    ToolSpec {
        name: "rutina_ejecutar",
        label: "Rutina",
        description:
            "Ejecuta una rutina guardada por su nombre («inicia mi rutina de estudio», \
                      «activa el modo noche»). Las rutinas se crean en la sección Automatizaciones.",
        risk: Risk::Cambio,
        params: &[Param {
            name: "nombre",
            description: "Nombre de la rutina.",
            kind: ParamKind::Text,
            required: true,
        }],
    },
    ToolSpec {
        name: "rutina_crear",
        label: "Crear rutina",
        description: "Crea una rutina nueva cuando el usuario la pide («crea la rutina estudio \
                      que pause la música y abra VS Code a las 11:15»). Llámala en ese momento, \
                      sin preguntar si la configuras ahora. Si falta un paso que no sabes hacer, \
                      te lo dice.",
        risk: Risk::Cambio,
        params: &[
            Param {
                name: "nombre",
                description: "Nombre corto de la rutina, por ejemplo 'Estudio'.",
                kind: ParamKind::Text,
                required: true,
            },
            Param {
                name: "pasos",
                description: "Lo que hace, en orden y separado por comas, por ejemplo \
                              'pausar la música, abrir vscode, temporizador de 25 minutos'. \
                              Sabe: pausar o reanudar la música, siguiente o anterior canción, \
                              detener la música, abrir una app o una página, temporizador, \
                              volumen (subir, bajar, silenciar o a un número).",
                kind: ParamKind::Text,
                required: true,
            },
            Param {
                name: "hora",
                description: "Opcional: a qué hora corre sola, por ejemplo '11:15' o 'a las 7 pm'.",
                kind: ParamKind::Text,
                required: false,
            },
            Param {
                name: "dias",
                description:
                    "Opcional: qué días, por ejemplo 'lunes a viernes'. Todos si no se dice.",
                kind: ParamKind::Text,
                required: false,
            },
        ],
    },
    ToolSpec {
        name: "rutina_listar",
        label: "Ver rutinas",
        description: "Lista las rutinas guardadas con sus pasos y horarios.",
        risk: Risk::Lectura,
        params: &[],
    },
];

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
        "memoria_guardar" => guardar(text("texto").unwrap_or_default(), text("tipo"), ctx),
        "memoria_buscar" => buscar(text("consulta"), ctx),
        "memoria_olvidar" => olvidar(text("que").unwrap_or_default(), ctx),
        "rutina_ejecutar" => rutina(text("nombre").unwrap_or_default(), ctx),
        "rutina_crear" => crear_rutina(
            text("nombre").unwrap_or_default(),
            text("pasos").unwrap_or_default(),
            text("hora"),
            text("dias"),
            ctx,
        ),
        "rutina_listar" => listar(ctx),
        _ => return None,
    };
    Some(result)
}

fn db<'a>(ctx: &ToolContext<'a>) -> Result<&'a crate::db::Database> {
    ctx.db
        .ok_or_else(|| NovaError::Tool("la memoria no está disponible ahora".into()))
}

fn line(m: &Memory) -> String {
    format!("#{} [{}] {}", m.id, m.kind, m.text)
}

fn guardar(texto: &str, tipo: Option<&str>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let memories = Memories::new(db(ctx)?);
    let (m, new) = memories.add(texto, tipo.unwrap_or("otro"))?;
    Ok(if new {
        ToolOutcome::ok(
            format!("Lo recordaré: {}", m.text),
            format!("Guardado como recuerdo #{}: {}", m.id, m.text),
        )
    } else {
        ToolOutcome::ok(
            "Ya lo tenía guardado",
            format!("Ya estaba guardado como recuerdo #{}: {}", m.id, m.text),
        )
    })
}

fn buscar(consulta: Option<&str>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let memories = Memories::new(db(ctx)?);
    let list: Vec<Memory> = match consulta {
        None => memories.list()?.into_iter().take(40).collect(),
        Some(q) => {
            let vector = ctx.embedder.and_then(|e| {
                e.embed(&[q.to_string()])
                    .ok()
                    .and_then(|mut v| v.pop())
                    .map(|v| (v, e.model().to_string()))
            });
            memories
                .search(
                    q,
                    vector.as_ref().map(|(v, m)| (v.as_slice(), m.as_str())),
                    10,
                )?
                .into_iter()
                .map(|h| h.memory)
                .collect()
        }
    };
    if list.is_empty() {
        let content = match consulta {
            None => "Aún no tienes recuerdos guardados del usuario.".to_string(),
            Some(q) => format!("No hay recuerdos sobre «{q}»."),
        };
        return Ok(ToolOutcome::ok("No encontré recuerdos", content));
    }
    let content = list.iter().map(line).collect::<Vec<_>>().join("\n");
    Ok(ToolOutcome::ok(
        format!("Encontré {} recuerdos", list.len()),
        content,
    ))
}

/// Qué haría memoria_olvidar con una referencia.
enum Forget {
    /// Coincide un recuerdo con todas las palabras pedidas: se puede borrar.
    Delete(Memory),
    /// No se borra nada; el texto le dice al modelo qué preguntar.
    Ask(String),
}

/// Palabras que no ayudan a saber qué recuerdo es.
const FORGET_FILLER: &[&str] = &[
    "olvida",
    "olvidar",
    "olvidate",
    "borra",
    "borrar",
    "recuerdo",
    "recuerdos",
    "dato",
    "datos",
    "sobre",
    "este",
    "esta",
    "esto",
    "todo",
    "toda",
    "anterior",
    "antes",
    "ahora",
];

fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}

/// ¿El recuerdo tiene cada palabra que importa de la referencia?
fn covers(text: &str, reference: &str) -> bool {
    let words: Vec<String> = fold(text).split_whitespace().map(str::to_string).collect();
    fold(reference)
        .split_whitespace()
        .filter(|w| w.chars().count() >= 4 && !FORGET_FILLER.contains(w))
        .all(|w| {
            let stem: String = w.chars().take(5).collect();
            words.iter().any(|t| t.starts_with(&stem))
        })
}

fn decide_forget(que: &str, memories: &Memories) -> Result<Forget> {
    let by_number = que.trim().trim_start_matches('#').parse::<i64>().is_ok();
    let found = memories.matching(que)?;
    Ok(match found.as_slice() {
        [] => Forget::Ask(format!(
            "No encontré un recuerdo que coincida con «{que}». Dile que no lo tienes guardado \
             y usa memoria_buscar si quiere ver la lista."
        )),
        [one] if by_number || covers(&one.text, que) => Forget::Delete(one.clone()),
        [one] => Forget::Ask(format!(
            "No borré nada: no tengo un recuerdo que diga «{que}». El más parecido es {}. \
             Pregúntale si es ese; si dice que sí, vuelve a llamar con «#{}».",
            line(one),
            one.id
        )),
        many => Forget::Ask(format!(
            "No borré nada: coinciden varios. Pregunta cuál borrar y vuelve a llamar con su número:\n{}",
            many.iter().map(line).collect::<Vec<_>>().join("\n")
        )),
    })
}

/// Lo que una acción que pide permiso va a tocar. `None` si no hay nada que
/// mostrar, y `Some(None)` si no va a hacer nada y no hace falta preguntar.
pub(crate) fn target(name: &str, args: &Value, ctx: &ToolContext) -> Option<Option<String>> {
    if name != "memoria_olvidar" {
        return None;
    }
    let que = args.get("que").and_then(Value::as_str).unwrap_or_default();
    let memories = Memories::new(db(ctx).ok()?);
    match decide_forget(que, &memories).ok()? {
        Forget::Delete(m) => Some(Some(m.text)),
        Forget::Ask(_) => Some(None),
    }
}

fn olvidar(que: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let memories = Memories::new(db(ctx)?);
    match decide_forget(que, &memories)? {
        Forget::Delete(one) => {
            memories.delete(one.id)?;
            Ok(ToolOutcome::ok(
                format!("Olvidé: {}", one.text),
                format!("Borré el recuerdo #{}: {}", one.id, one.text),
            ))
        }
        Forget::Ask(text) => Ok(ToolOutcome::fail(text)),
    }
}

/// Apps que se pueden abrir, con otras formas de decirlas.
const APP_NAMES: &[(&str, &[&str])] = &[
    (
        "vscode",
        &[
            "vscode",
            "vs code",
            "visual studio code",
            "visual studio",
            "code",
        ],
    ),
    ("spotify", &["spotify"]),
    ("discord", &["discord"]),
    ("steam", &["steam"]),
    (
        "navegador",
        &["navegador", "chrome", "edge", "firefox", "brave", "opera"],
    ),
    ("explorador", &["explorador", "archivos"]),
    ("calculadora", &["calculadora"]),
    ("bloc_de_notas", &["bloc de notas", "notepad", "bloc"]),
    ("configuracion", &["configuracion", "ajustes"]),
    ("administrador_de_tareas", &["administrador de tareas"]),
    ("terminal", &["terminal", "consola", "cmd", "powershell"]),
];

fn has(text: &str, words: &[&str]) -> bool {
    let list: Vec<&str> = text.split_whitespace().collect();
    words.iter().any(|w| {
        if w.contains(' ') {
            text.contains(w)
        } else {
            list.iter().any(|t| t.starts_with(w))
        }
    })
}

fn number(text: &str) -> Option<u32> {
    text.split_whitespace()
        .find_map(|w| w.trim_end_matches('%').parse().ok())
}

/// «25 minutos», «una hora»: lo que dura un temporizador.
fn duration(text: &str) -> String {
    let unit = if has(text, &["hora"]) {
        "horas"
    } else if has(text, &["segundo"]) {
        "segundos"
    } else {
        "minutos"
    };
    match number(text) {
        Some(n) => format!("{n} {unit}"),
        None if unit == "horas" => "1 hora".into(),
        None => "25 minutos".into(),
    }
}

/// Convierte un paso dicho con palabras en una herramienta.
fn step_from(part: &str) -> Option<Step> {
    let t = fold(part);
    let t = t.trim();
    let step = |tool: &str, args: Value| Step {
        tool: tool.into(),
        args: args.as_object().cloned().unwrap_or_default(),
    };
    if has(
        t,
        &["temporiz", "pomodoro", "cronometr", "cuenta regresiva"],
    ) {
        return Some(step(
            "temporizador",
            serde_json::json!({ "duracion": duration(t) }),
        ));
    }
    if has(t, &["volumen", "silenci", "mute"]) {
        let (accion, nivel) = if has(t, &["silenci", "mute"]) {
            ("silenciar", None)
        } else if has(t, &["sub", "aument"]) {
            ("subir", number(t))
        } else if has(t, &["baj", "disminu"]) {
            ("bajar", number(t))
        } else {
            ("fijar", Some(number(t)?))
        };
        let mut args = serde_json::json!({ "accion": accion });
        if let Some(n) = nivel {
            args["nivel"] = Value::String(n.min(100).to_string());
        }
        return Some(step("volumen", args));
    }
    let music = has(t, &["music", "cancion", "spotify", "tema", "reproduc"]);
    if has(t, &["siguiente", "salta", "proxima"]) && (music || !has(t, &["abr"])) {
        return Some(step(
            "multimedia",
            serde_json::json!({ "accion": "siguiente" }),
        ));
    }
    if has(t, &["anterior"]) {
        return Some(step(
            "multimedia",
            serde_json::json!({ "accion": "anterior" }),
        ));
    }
    if has(t, &["paus", "reanud", "play"]) {
        return Some(step(
            "multimedia",
            serde_json::json!({ "accion": "pausar_reanudar" }),
        ));
    }
    if music && has(t, &["deten", "para", "pare", "quita", "apaga"]) {
        return Some(step(
            "multimedia",
            serde_json::json!({ "accion": "detener" }),
        ));
    }
    let raw = part.to_lowercase();
    if let Some(url) = raw.split_whitespace().find(|w| {
        w.starts_with("http")
            || [".com", ".co", ".org", ".net", ".io"]
                .iter()
                .any(|d| w.contains(d))
    }) {
        return Some(step("abrir_web", serde_json::json!({ "url": url })));
    }
    if has(t, &["abr", "inici", "lanz", "ejecut", "pon"])
        || APP_NAMES.iter().any(|(_, n)| has(t, n))
    {
        let app = APP_NAMES
            .iter()
            .find(|(_, names)| has(t, names))
            .map(|(app, _)| *app)?;
        return Some(step("abrir_app", serde_json::json!({ "app": app })));
    }
    None
}

/// Parte «pausar la música y abrir vscode, luego un temporizador» en pasos.
fn split_steps(text: &str) -> Vec<String> {
    let mut parts = vec![text.to_string()];
    for sep in [
        ";",
        ",",
        " y luego ",
        " luego ",
        " despues ",
        " después ",
        " y ",
    ] {
        parts = parts
            .iter()
            .flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>())
            .collect();
    }
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn crear_rutina(
    nombre: &str,
    pasos: &str,
    hora: Option<&str>,
    dias: Option<&str>,
    ctx: &ToolContext,
) -> Result<ToolOutcome> {
    let store = Routines::new(db(ctx)?);
    let mut steps = Vec::new();
    let mut unknown = Vec::new();
    for part in split_steps(pasos) {
        match step_from(&part) {
            Some(s) => steps.push(s),
            None => unknown.push(part),
        }
    }
    if !unknown.is_empty() || steps.is_empty() {
        let missing = if unknown.is_empty() {
            "No entendí ningún paso.".to_string()
        } else {
            format!("No sé hacer en una rutina: {}.", unknown.join("; "))
        };
        return Ok(ToolOutcome::fail(format!(
            "No creé la rutina. {missing} Dile qué pasos sí puedes poner (música, abrir apps o \
             páginas, temporizador, volumen) y pregúntale si la creas sin esos; los demás se \
             agregan en Automatizaciones."
        )));
    }
    let at_time = match hora.map(str::trim).filter(|h| !h.is_empty()) {
        None => None,
        Some(h) if crate::config::parse_clock(h).is_some() => Some(h.to_string()),
        Some(h) => {
            let when = crate::when::parse_when(h, ctx.host.now())
                .ok()
                .filter(|w| w.has_time)
                .ok_or_else(|| NovaError::Tool(format!("no entendí la hora «{h}»")))?;
            Some(when.at.format("%H:%M").to_string())
        }
    };
    let input = RoutineInput {
        name: nombre.trim().to_string(),
        phrase: String::new(),
        steps,
        at_time,
        days: dias.unwrap_or_default().to_string(),
        enabled: true,
    };
    let toolbox = Toolbox::default();
    let routine = store.save(None, &input, &toolbox)?;
    let labels: Vec<String> = routine
        .steps
        .iter()
        .map(|s| {
            let label = toolbox.get(&s.tool).map(|t| t.label).unwrap_or(&s.tool);
            let detail: Vec<String> = s
                .args
                .values()
                .filter_map(Value::as_str)
                .map(|v| v.replace('_', " "))
                .collect();
            if detail.is_empty() {
                label.to_string()
            } else {
                format!("{label} ({})", detail.join(", "))
            }
        })
        .collect();
    let when = match &routine.at_time {
        Some(t) if routine.days.is_empty() => format!(", todos los días a las {t}"),
        Some(t) => format!(", {} a las {t}", routine.days.join(", ")),
        None => String::new(),
    };
    let summary = format!("Creé la rutina «{}»{when}", routine.name);
    Ok(ToolOutcome::ok(
        summary.clone(),
        format!("{summary}. Pasos: {}.", labels.join("; ")),
    ))
}

fn rutina(nombre: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let store = Routines::new(db(ctx)?);
    let Some(routine) = store.find(nombre)? else {
        let names: Vec<String> = store.list()?.into_iter().map(|r| r.name).collect();
        let content = if names.is_empty() {
            "No hay rutinas guardadas. Se crean en Automatizaciones.".to_string()
        } else {
            format!(
                "No hay una rutina «{nombre}». Las que hay: {}.",
                names.join(", ")
            )
        };
        return Ok(ToolOutcome::fail(content));
    };
    let toolbox = Toolbox::default();
    let results = routines::run(&routine, &toolbox, ctx);
    let summary = routines::summary(&routine.name, &results);
    let detail = results
        .iter()
        .map(|(label, o)| format!("- {label}: {}", if o.ok { &o.summary } else { &o.content }))
        .collect::<Vec<_>>()
        .join("\n");
    let ok = results.iter().any(|(_, o)| o.ok);
    let outcome = if ok {
        ToolOutcome::ok(summary.clone(), format!("{summary}\n{detail}"))
    } else {
        ToolOutcome::fail(format!("{summary}\n{detail}"))
    };
    Ok(outcome)
}

fn listar(ctx: &ToolContext) -> Result<ToolOutcome> {
    let list = Routines::new(db(ctx)?).list()?;
    if list.is_empty() {
        return Ok(ToolOutcome::ok(
            "No hay rutinas",
            "No hay rutinas guardadas. Se crean en Automatizaciones.",
        ));
    }
    let toolbox = Toolbox::default();
    let content = list
        .iter()
        .map(|r| {
            let steps: Vec<&str> = r
                .steps
                .iter()
                .map(|s| {
                    toolbox
                        .get(&s.tool)
                        .map(|t| t.label)
                        .unwrap_or(s.tool.as_str())
                })
                .collect();
            let when = match &r.at_time {
                Some(t) if r.enabled => format!(
                    ", sola a las {t}{}",
                    if r.days.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", r.days.join(", "))
                    }
                ),
                _ => String::new(),
            };
            format!("- {}: {}{when}", r.name, steps.join(", "))
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(ToolOutcome::ok(format!("{} rutinas", list.len()), content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::memory::tests::FakeEmbedder;
    use crate::routines::RoutineInput;
    use crate::tools::testing::FakeHost;
    use serde_json::json;

    fn run(tool: &str, args: Value, db: &Database, host: &FakeHost) -> ToolOutcome {
        let tb = Toolbox::default();
        let e = FakeEmbedder;
        let ctx = ToolContext {
            allowed_folders: &[],
            host,
            db: Some(db),
            notes_dir: None,
            embedder: Some(&e),
            music: None,
            user_text: None,
            assist: None,
            captures_dir: None,
            weather: None,
        };
        let args = tb.validate(tool, &args).unwrap();
        tb.execute(tool, &args, &ctx)
    }

    #[test]
    fn remembers_searches_and_forgets() {
        let db = Database::open_in_memory().unwrap();
        let host = FakeHost::default();
        let o = run(
            "memoria_guardar",
            json!({ "texto": "Está aprendiendo guitarra eléctrica", "tipo": "estudio" }),
            &db,
            &host,
        );
        assert!(o.ok, "{o:?}");
        let o = run(
            "memoria_guardar",
            json!({ "texto": "Su clave del wifi es perro123" }),
            &db,
            &host,
        );
        assert!(!o.ok);
        let o = run("memoria_buscar", json!({}), &db, &host);
        assert!(o.content.contains("guitarra"));
        let o = run(
            "memoria_buscar",
            json!({ "consulta": "música" }),
            &db,
            &host,
        );
        assert!(o.content.contains("guitarra") || o.content.contains("No hay"));
        // Una palabra que el recuerdo no tiene: pregunta en vez de borrar.
        let o = run(
            "memoria_olvidar",
            json!({ "que": "horario de guitarra" }),
            &db,
            &host,
        );
        assert!(!o.ok);
        assert!(o.content.contains("Pregúntale si es ese"));
        assert_eq!(Memories::new(&db).count().unwrap(), 1);
        let o = run("memoria_olvidar", json!({ "que": "guitarra" }), &db, &host);
        assert!(o.ok);
        assert_eq!(Memories::new(&db).count().unwrap(), 0);
    }

    #[test]
    fn forget_permission_names_the_memory() {
        let db = Database::open_in_memory().unwrap();
        let host = FakeHost::default();
        run(
            "memoria_guardar",
            json!({ "texto": "Está aprendiendo guitarra eléctrica" }),
            &db,
            &host,
        );
        let e = FakeEmbedder;
        let ctx = ToolContext {
            allowed_folders: &[],
            host: &host,
            db: Some(&db),
            notes_dir: None,
            embedder: Some(&e),
            music: None,
            user_text: None,
            assist: None,
            captures_dir: None,
            weather: None,
        };
        let tb = Toolbox::default();
        assert_eq!(
            tb.target("memoria_olvidar", &json!({ "que": "guitarra" }), &ctx),
            Some(Some("Está aprendiendo guitarra eléctrica".to_string()))
        );
        assert_eq!(
            tb.target(
                "memoria_olvidar",
                &json!({ "que": "horario de guitarra" }),
                &ctx
            ),
            Some(None)
        );
        assert_eq!(
            tb.target("cerrar_app", &json!({ "proceso": "chrome" }), &ctx),
            None
        );
    }

    #[test]
    fn creates_a_routine_from_words() {
        let db = Database::open_in_memory().unwrap();
        let host = FakeHost::default();
        let o = run(
            "rutina_crear",
            json!({
                "nombre": "Estudio",
                "pasos": "pausar Spotify y abrir VS Code, temporizador de 25 minutos",
                "hora": "a las 7 y cuarto de la noche"
            }),
            &db,
            &host,
        );
        assert!(o.ok, "{}", o.content);
        let r = Routines::new(&db).find("estudio").unwrap().unwrap();
        let tools: Vec<&str> = r.steps.iter().map(|s| s.tool.as_str()).collect();
        assert_eq!(tools, ["multimedia", "abrir_app", "temporizador"]);
        assert_eq!(r.steps[1].args["app"], "vscode");
        assert_eq!(r.steps[2].args["duracion"], "25 minutos");
        assert_eq!(r.at_time.as_deref(), Some("19:15"));
        assert!(o.summary.contains("19:15"));
    }

    #[test]
    fn routine_steps_it_cannot_do_are_named() {
        let db = Database::open_in_memory().unwrap();
        let host = FakeHost::default();
        let o = run(
            "rutina_crear",
            json!({ "nombre": "Noche", "pasos": "baja el volumen a 20, apaga las luces" }),
            &db,
            &host,
        );
        assert!(!o.ok);
        assert!(o.content.contains("apaga las luces"));
        assert!(Routines::new(&db).list().unwrap().is_empty());
    }

    #[test]
    fn reads_routine_steps() {
        let tool = |p: &str| step_from(p).map(|s| s.tool);
        assert_eq!(tool("silenciar").as_deref(), Some("volumen"));
        assert_eq!(tool("volumen al 30").as_deref(), Some("volumen"));
        assert_eq!(tool("siguiente canción").as_deref(), Some("multimedia"));
        assert_eq!(tool("abre youtube.com").as_deref(), Some("abrir_web"));
        assert_eq!(tool("abrir discord").as_deref(), Some("abrir_app"));
        assert_eq!(tool("cocinar pasta"), None);
    }

    #[test]
    fn forget_checks_every_word() {
        assert!(covers("Mi horario de clases es de 7 a 12", "mi horario"));
        assert!(covers("Está aprendiendo guitarra eléctrica", "la guitarra"));
        assert!(!covers(
            "Está aprendiendo guitarra eléctrica",
            "horario de guitarra"
        ));
        assert!(covers("Su perro se llama Toby", "olvida lo de Toby"));
    }

    #[test]
    fn runs_a_routine_by_name() {
        let db = Database::open_in_memory().unwrap();
        let host = FakeHost::default();
        let input: RoutineInput = serde_json::from_value(json!({
            "name": "Estudio",
            "steps": [{ "tool": "multimedia", "args": { "accion": "pausar_reanudar" } },
                      { "tool": "temporizador", "args": { "duracion": "25 minutos" } }]
        }))
        .unwrap();
        Routines::new(&db)
            .save(None, &input, &Toolbox::default())
            .unwrap();
        let o = run(
            "rutina_ejecutar",
            json!({ "nombre": "mi rutina de estudio" }),
            &db,
            &host,
        );
        assert!(o.ok, "{o:?}");
        assert!(o.summary.contains("2 pasos"));
        assert_eq!(host.media.lock().unwrap().len(), 1);
        let o = run("rutina_ejecutar", json!({ "nombre": "noche" }), &db, &host);
        assert!(!o.ok);
        assert!(o.content.contains("Estudio"));
        assert!(run("rutina_listar", json!({}), &db, &host)
            .content
            .contains("Temporizador"));
    }
}
