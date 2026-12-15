//! Herramientas de la fase 5: memoria de largo plazo y rutinas.

use serde_json::{Map, Value};

use crate::error::{NovaError, Result};
use crate::memory::{Memories, Memory, KINDS};
use crate::routines::{self, Routines};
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
