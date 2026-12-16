//! Revisa que el usuario haya pedido una acción antes de ejecutarla.
//!
//! Los modelos locales a veces llaman herramientas sin que nadie las pida
//! (por ejemplo, abrir el navegador ante una pregunta). Las herramientas que
//! cambian algo solo corren si el último mensaje del usuario usa una palabra
//! de esa acción o es un «sí» corto a algo que NOVA ofreció.

use crate::tools::{Risk, Toolbox};

const OPEN: &[&str] = &[
    "abre", "abri", "abra", "abro", "inici", "lanz", "ejecut", "arranc", "pon", "ponme", "ponle",
    "poner", "pongas", "ponga", "open", "launch", "run", "start", "entra", "llev", "muestr",
    "ensen", "visit",
];
const SEARCH: &[&str] = &["busc", "googl", "investig", "search"];
const LISTEN: &[&str] = &["escuch", "reproduc", "suen", "spotify", "youtube"];
const CLOSE: &[&str] = &[
    "cierr", "cerr", "mata", "termin", "close", "kill", "quit", "sal", "salte", "apag",
];
const VOLUME: &[&str] = &[
    "volum", "sube", "subi", "subas", "subel", "baja", "baje", "bajes", "silenci", "mute", "mutea",
    "desmute", "sonido", "audio", "alto", "fuerte", "duro", "bajito", "suena",
];
const SCHEDULE: &[&str] = &[
    "agend",
    "record",
    "recuerd",
    "anot",
    "apunt",
    "crea",
    "pon",
    "ponme",
    "ponle",
    "programa",
    "avis",
    "cita",
    "reunion",
    "evento",
    "tarea",
    "agrega",
    "anade",
    "guarda",
    "calendario",
    "alarma",
    "despiert",
    "temporiz",
    "timer",
    "cronometr",
    "minut",
    "segund",
    "hora",
    "horas",
    "acuerd",
    "acord",
    "manana",
    "noche",
];
const CHANGE: &[&str] = &[
    "mejor",
    "cambi",
    "mueve",
    "muev",
    "pasa",
    "pasal",
    "corr",
    "reprogram",
    "aplaz",
    "adelant",
    "atras",
    "posp",
    "despues",
    "luego",
    "tarde",
    "temprano",
    "otra",
    "otro",
    "nombre",
    "llam",
    "renombr",
    "titul",
];
const DELETE: &[&str] = &["borr", "elimin", "quit", "cancel", "anul", "sac", "olvi"];
const REMEMBER: &[&str] = &[
    "recuerd", "acuerd", "guarda", "anot", "apunt", "memori", "aprend", "sab", "remember",
];
const ROUTINE: &[&str] = &["rutina", "modo", "activ", "empez", "comenz"];
const SETUP: &[&str] = &[
    "crea", "cree", "creal", "configur", "program", "arma", "armal", "hazm", "haz", "pon", "ponla",
    "ponlo", "guarda", "confirm", "agreg", "anad",
];
const DONE: &[&str] = &[
    "hice", "hech", "termin", "list", "complet", "acab", "marc", "ya",
];
const MEDIA: &[&str] = &[
    "paus",
    "reanud",
    "sigu",
    "siguiente",
    "anterior",
    "musica",
    "cancion",
    "tema",
    "play",
    "deten",
    "para",
    "pare",
    "next",
    "skip",
    "salt",
    "repro",
    "spotify",
    "video",
];
const NOTE: &[&str] = &["nota", "anot", "apunt", "escrib", "guarda"];
const ORGANIZE: &[&str] = &["organiz", "orden", "acomod", "limpi", "clasific"];
const YES: &[&str] = &[
    "si", "dale", "hazlo", "ok", "okay", "okey", "claro", "va", "porfa", "listo", "adelante",
    "yes", "sale", "bueno", "perfecto", "venga", "exacto", "eso", "hagale", "procede",
];
const SCREEN: &[&str] = &[
    "pantall", "ves", "ver", "veas", "veo", "mira", "mire", "mires", "miras", "fija", "fijat",
    "revis", "ventan", "error", "aparec", "screen", "abierto", "esto",
];
const CAPTURE: &[&str] = &["captur", "pantallaz", "screenshot", "foto"];
const LOCK: &[&str] = &["bloque", "lock"];
const BRIGHT: &[&str] = &[
    "brill", "luz", "oscur", "clar", "sube", "subi", "subel", "baja", "baje", "bajal", "monitor",
    "pantall",
];
const CLIPBOARD: &[&str] = &[
    "copi",
    "portapapel",
    "pega",
    "pegue",
    "pegad",
    "pegal",
    "clipboard",
];
const TRANSLATE: &[&str] = &[
    "traduc", "translat", "ingles", "espanol", "frances", "aleman", "portugu", "italian", "idioma",
    "english", "spanish",
];
const WINDOWS: &[&str] = &[
    "ventan",
    "maximiz",
    "minimiz",
    "restaur",
    "agrand",
    "izquierd",
    "derech",
    "lado",
    "mitad",
    "monitor",
    "pantall",
    "mueve",
    "muev",
    "mover",
    "pasa",
    "pasal",
    "acomod",
    "orden",
    "divid",
    "escritorio",
    "abiert",
];
/// Herramientas que solo leen pero ven algo privado: también esperan que el
/// usuario las pida.
const PRIVATE_READS: &[&str] = &["ver_pantalla", "portapapeles_leer", "traducir"];
/// Un «sí» cuenta como permiso solo si el mensaje es corto.
const SHORT_REPLY_WORDS: usize = 6;

/// Palabras que piden la herramienta, o `None` si no hace falta revisar.
fn triggers(tool: &str) -> Option<Vec<&'static [&'static str]>> {
    Some(match tool {
        "abrir_app" | "abrir_archivo" | "abrir_web" => vec![OPEN],
        "buscar_web" => vec![SEARCH, OPEN],
        "poner_musica" => vec![SEARCH, OPEN, MEDIA, LISTEN],
        "cerrar_app" => vec![CLOSE],
        "volumen" => vec![VOLUME],
        "agenda_crear" | "recordatorio_crear" | "tarea_crear" | "temporizador" => vec![SCHEDULE],
        "agenda_cambiar" | "recordatorio_posponer" => vec![CHANGE, SCHEDULE],
        "agenda_borrar" | "recordatorio_borrar" => vec![DELETE],
        "tarea_completar" => vec![DONE],
        "multimedia" => vec![MEDIA],
        "abrir_carpeta" | "abrir_proyecto" => vec![OPEN],
        "nota_crear" => vec![NOTE],
        "organizar_archivos" => vec![ORGANIZE],
        "memoria_guardar" => vec![REMEMBER],
        "memoria_olvidar" => vec![DELETE],
        "rutina_ejecutar" => vec![ROUTINE, OPEN],
        "rutina_crear" => vec![ROUTINE, SETUP],
        "ver_pantalla" => vec![SCREEN],
        "captura_pantalla" => vec![CAPTURE],
        "bloquear_pc" => vec![LOCK],
        "brillo" => vec![BRIGHT],
        "portapapeles_leer" | "copiar_texto" => vec![CLIPBOARD],
        "ventanas" => vec![WINDOWS],
        "traducir" => vec![TRANSLATE],
        _ => return None,
    })
}

/// Minúsculas y sin tildes, partido en palabras.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Palabras cortas se comparan completas; las de 4 letras o más, como raíz.
fn matches(word: &str, stem: &str) -> bool {
    if stem.len() >= 4 {
        word.starts_with(stem)
    } else {
        word == stem
    }
}

/// Herramientas que hacen algo: las que revisa este módulo.
const ACTION_TOOLS: &[&str] = &[
    "abrir_app",
    "abrir_archivo",
    "abrir_web",
    "buscar_web",
    "poner_musica",
    "cerrar_app",
    "volumen",
    "agenda_crear",
    "recordatorio_crear",
    "tarea_crear",
    "temporizador",
    "agenda_cambiar",
    "recordatorio_posponer",
    "agenda_borrar",
    "recordatorio_borrar",
    "tarea_completar",
    "multimedia",
    "nota_crear",
    "memoria_guardar",
    "rutina_ejecutar",
    "rutina_crear",
    "ver_pantalla",
    "captura_pantalla",
    "bloquear_pc",
    "brillo",
    "copiar_texto",
    "ventanas",
];

/// El texto con el que se revisa el pedido. Si NOVA terminó su respuesta
/// anterior con una pregunta, la respuesta del usuario sigue ese pedido
/// («¿cómo se llama?» → «gimnasio»), así que también cuenta el mensaje
/// anterior del usuario.
pub fn request_text(
    previous_user: Option<&str>,
    previous_reply: Option<&str>,
    text: &str,
) -> String {
    let asked = previous_reply.is_some_and(|r| {
        let tail: String = r.trim_end().chars().rev().take(160).collect();
        tail.contains('?')
    });
    match previous_user {
        Some(prev) if asked => format!("{prev}\n{text}"),
        _ => text.to_string(),
    }
}

/// `true` si el mensaje pide alguna acción (agendar, abrir, recordar…).
pub fn wants_action(toolbox: &Toolbox, text: &str) -> bool {
    ACTION_TOOLS.iter().any(|tool| {
        toolbox.get(tool).is_some()
            && triggers(tool).is_some_and(|groups| {
                words(text)
                    .iter()
                    .any(|w| groups.iter().flat_map(|g| g.iter()).any(|s| matches(w, s)))
            })
    })
}

/// Verbos con los que una respuesta dice que ya hizo algo.
const DONE_PARTICIPLES: &[&str] = &[
    "creado",
    "agendado",
    "cambiado",
    "movido",
    "programado",
    "guardado",
    "anotado",
    "apuntado",
    "borrado",
    "eliminado",
    "puesto",
    "configurado",
    "actualizado",
    "reprogramado",
    "renombrado",
    "cancelado",
    "pospuesto",
    "anadido",
    "agregado",
    "abierto",
    "cerrado",
    "subido",
    "bajado",
];
const DONE_AUX: &[&str] = &[
    "he", "ha", "hemos", "queda", "quedo", "quedó", "esta", "está", "ya", "tengo", "dejo", "dejé",
    "deje", "dejado",
];
/// Frases que dicen que algo ya pasó sin un verbo de la lista.
const DONE_PHRASES: &[&str] = &[
    "ya no existe",
    "ya quedo",
    "ya quedó",
    "ya esta listo",
    "ya lo tengo",
];
const DONE_PRETERITE: &[&str] = &[
    "agendé",
    "creé",
    "cambié",
    "moví",
    "programé",
    "guardé",
    "anoté",
    "apunté",
    "borré",
    "eliminé",
    "añadí",
    "agregué",
    "pospuse",
    "reprogramé",
    "configuré",
    "renombré",
    "cancelé",
    "abrí",
    "cerré",
    "subí",
    "bajé",
    "puse",
];

/// `true` si la respuesta dice que NOVA ya hizo una acción («He creado el
/// evento», «Agendé…»). Sirve para notar cuando el modelo lo dice sin haber
/// llamado ninguna herramienta.
pub fn claims_action(reply: &str) -> bool {
    let lower = reply.to_lowercase();
    let raw: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && !"áéíóúüñ".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    if raw.iter().any(|w| DONE_PRETERITE.contains(w)) {
        return true;
    }
    // «Hecho.» o «Listo, …» al empezar dice que ya lo hizo.
    if matches!(raw.first(), Some(&"hecho") | Some(&"listo")) {
        return true;
    }
    if DONE_PHRASES.iter().any(|p| lower.contains(p)) {
        return true;
    }
    raw.iter().enumerate().any(|(i, w)| {
        DONE_PARTICIPLES.contains(&words(w).concat().as_str())
            && (i >= 1 && DONE_AUX.contains(&raw[i - 1])
                || i >= 2 && DONE_AUX.contains(&raw[i - 2]))
    })
}

/// `true` si el último mensaje del usuario permite correr `tool`.
pub fn asks_for(toolbox: &Toolbox, tool: &str, user_text: &str) -> bool {
    match toolbox.get(tool) {
        Some(spec) if spec.risk != Risk::Lectura || PRIVATE_READS.contains(&tool) => {}
        _ => return true,
    }
    let Some(groups) = triggers(tool) else {
        return true;
    };
    let words = words(user_text);
    let asked = words
        .iter()
        .any(|w| groups.iter().flat_map(|g| g.iter()).any(|s| matches(w, s)));
    let short_yes =
        words.len() <= SHORT_REPLY_WORDS && words.iter().any(|w| YES.iter().any(|s| w == s));
    asked || short_yes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(tool: &str, text: &str) -> bool {
        asks_for(&Toolbox::default(), tool, text)
    }

    #[test]
    fn real_requests_pass() {
        assert!(ok("abrir_app", "abre la calculadora"));
        assert!(ok("abrir_app", "Ábreme el bloc de notas, porfa"));
        assert!(ok("abrir_app", "¿puedes abrir Spotify?"));
        assert!(ok("abrir_archivo", "busca mi factura y ábrela"));
        assert!(ok("abrir_web", "entra a youtube"));
        assert!(ok("buscar_web", "búscame recetas de arepas en google"));
        assert!(ok("cerrar_app", "cierra el bloc de notas"));
        assert!(ok("volumen", "súbele al volumen"));
        assert!(ok("volumen", "está muy alto el sonido"));
        assert!(ok("volumen", "silencia el pc"));
        assert!(ok("agenda_crear", "agenda gimnasio mañana a las 6"));
        assert!(ok("agenda_cambiar", "mejor a las siete"));
        assert!(ok("recordatorio_crear", "recuérdame tomar agua a las 4"));
        assert!(ok(
            "recordatorio_crear",
            "Acuérdame en un minuto que tengo que ir a tomar agua."
        ));
        assert!(ok("recordatorio_posponer", "en 10 minutos otra vez"));
        assert!(ok("temporizador", "pon un temporizador de 25 minutos"));
        assert!(ok("agenda_borrar", "borra la cita del médico"));
        assert!(ok("tarea_completar", "ya pagué el internet"));
        assert!(ok("multimedia", "pasa a la siguiente canción"));
        assert!(ok("abrir_proyecto", "abre mi proyecto nova"));
        assert!(ok("nota_crear", "anota que debo comprar café"));
        assert!(ok("organizar_archivos", "organiza mis descargas"));
        assert!(ok(
            "memoria_guardar",
            "Recuerda que estoy aprendiendo guitarra eléctrica"
        ));
        assert!(ok("memoria_guardar", "acuérdate de que no tomo café"));
        assert!(ok("memoria_olvidar", "olvida mi horario anterior"));
        // Whisper a veces escribe «olvía».
        assert!(ok("memoria_olvidar", "Olvía mi horario de guitarra."));
        assert!(ok("rutina_ejecutar", "inicia mi rutina de estudio"));
        assert!(ok("rutina_ejecutar", "activa el modo noche"));
        assert!(ok("rutina_crear", "crea una rutina que se llame estudio"));
        assert!(ok("rutina_crear", "Configuralo ahora."));
        assert!(ok("poner_musica", "Abre Spotify y busca Francesc Limon."));
        assert!(ok("poner_musica", "quiero escuchar algo de Bad Bunny"));
        assert!(ok("poner_musica", "ponme música de Francesc Limon"));
        assert!(ok("ver_pantalla", "¿qué ves en mi pantalla?"));
        assert!(ok("ver_pantalla", "mira este error y dime qué hago"));
        assert!(ok("ver_pantalla", "qué dice esto"));
        assert!(ok("captura_pantalla", "toma una captura"));
        assert!(ok("captura_pantalla", "hazme un pantallazo"));
        assert!(ok("bloquear_pc", "bloquea el pc"));
        assert!(ok("brillo", "baja el brillo"));
        assert!(ok("brillo", "está muy clara la pantalla"));
        assert!(ok("ventanas", "maximiza chrome"));
        assert!(ok("ventanas", "pon word y chrome lado a lado"));
        assert!(ok("ventanas", "pásalo al otro monitor"));
        assert!(!ok("ventanas", "qué hora es"));
        assert!(ok("copiar_texto", "cópiame el correo"));
        assert!(ok("portapapeles_leer", "qué opinas de lo que copié"));
    }

    #[test]
    fn questions_do_not_trigger_actions() {
        assert!(!ok("abrir_app", "cual es la clave de aprenderlo"));
        assert!(!ok("abrir_web", "qué es un sistema operativo?"));
        assert!(!ok("buscar_web", "dame consejos para aprender inglés"));
        assert!(!ok("cerrar_app", "hola, cómo vas?"));
        assert!(!ok("volumen", "cuéntame un chiste"));
        assert!(!ok("agenda_borrar", "qué tengo hoy?"));
        assert!(!ok(
            "organizar_archivos",
            "cuántos archivos hay en descargas?"
        ));
        assert!(!ok("memoria_guardar", "qué hora es?"));
        assert!(!ok("memoria_olvidar", "qué sabes de mí?"));
        assert!(!ok("rutina_ejecutar", "cuéntame un chiste"));
        assert!(!ok("ver_pantalla", "cuéntame un chiste"));
        assert!(!ok("portapapeles_leer", "qué hora es?"));
        assert!(!ok("bloquear_pc", "qué tengo hoy?"));
    }

    #[test]
    fn short_yes_answers_an_offer() {
        assert!(ok("abrir_app", "sí, dale"));
        assert!(ok("cerrar_app", "ok"));
        assert!(!ok(
            "abrir_app",
            "si fuera una persona que esta aprendiendo ingles por donde empiezo"
        ));
    }

    #[test]
    fn read_only_tools_are_never_blocked() {
        assert!(ok("fecha_hora", "cual es la clave de aprenderlo"));
        assert!(ok("buscar_archivos", "hola"));
        assert!(ok("agenda_consultar", "hola"));
        assert!(ok("organizar_vista_previa", "hola"));
        assert!(ok("no_existe", "hola"));
    }

    #[test]
    fn answer_to_a_question_keeps_the_request() {
        let text = request_text(
            Some("Y mejor agéndame mi cita del gimnasio para las 7 pm."),
            Some("¿Cómo se llama ese evento en tu agenda?"),
            "Pues dejemos ese nombre como gimnasio y ya.",
        );
        assert!(ok("agenda_cambiar", &text));
        // Sin pregunta de NOVA, el mensaje se revisa solo.
        let alone = request_text(
            Some("abre la calculadora"),
            Some("Listo, la abrí."),
            "qué hora es",
        );
        assert!(!ok("abrir_app", &alone));
    }

    #[test]
    fn notices_claimed_actions() {
        assert!(claims_action(
            "He creado el evento \"gimnasio\" para mañana a las 6 pm. ¿Cuánto dura?"
        ));
        assert!(claims_action(
            "Perfecto, ya he cambiado tu cita al gimnasio."
        ));
        assert!(claims_action("Listo, agendé la reunión."));
        assert!(claims_action("Quedó agendado para el viernes."));
        assert!(claims_action("Hecho. Ya lo tengo guardado para siempre."));
        assert!(claims_action(
            "Hecho. El recordatorio de las 10:50 ya no existe. ¿Algo más?"
        ));
        assert!(!claims_action("¿Quieres que lo deje así?"));
        assert!(!claims_action("¿Quieres que lo cambie a las 7?"));
        assert!(!claims_action("Son las 3:20 de la tarde."));
        assert!(!claims_action("Mañana tienes la reunión que creaste ayer."));
    }

    #[test]
    fn translating_waits_for_the_request() {
        assert!(ok("traducir", "tradúceme lo que tengo en pantalla"));
        assert!(ok("traducir", "pásame al inglés lo que copié"));
        assert!(!ok("traducir", "qué hora es"));
        // Buscar por contenido solo lee tus carpetas: no espera palabras.
        assert!(ok("buscar_contenido", "cuéntame un chiste"));
    }

    #[test]
    fn spots_messages_that_want_an_action() {
        let tb = Toolbox::default();
        assert!(wants_action(&tb, "agenda gimnasio mañana a las 6 pm"));
        assert!(wants_action(&tb, "abre spotify"));
        assert!(!wants_action(&tb, "cuéntame un chiste"));
    }
}
