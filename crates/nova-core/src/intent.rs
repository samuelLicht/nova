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
const CLOSE: &[&str] = &[
    "cierr", "cerr", "mata", "termin", "close", "kill", "quit", "sal", "salte", "apag",
];
const VOLUME: &[&str] = &[
    "volum", "sube", "subi", "subas", "subel", "baja", "baje", "bajes", "silenci", "mute", "mutea",
    "desmute", "sonido", "audio", "alto", "fuerte", "duro", "bajito", "suena",
];
const YES: &[&str] = &[
    "si", "dale", "hazlo", "ok", "okay", "okey", "claro", "va", "porfa", "listo", "adelante",
    "yes", "sale", "bueno", "perfecto", "venga", "exacto", "eso", "hagale", "procede",
];
/// Un «sí» cuenta como permiso solo si el mensaje es corto.
const SHORT_REPLY_WORDS: usize = 6;

/// Palabras que piden la herramienta, o `None` si no hace falta revisar.
fn triggers(tool: &str) -> Option<Vec<&'static [&'static str]>> {
    Some(match tool {
        "abrir_app" | "abrir_archivo" | "abrir_web" => vec![OPEN],
        "buscar_web" => vec![SEARCH, OPEN],
        "cerrar_app" => vec![CLOSE],
        "volumen" => vec![VOLUME],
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

/// `true` si el último mensaje del usuario permite correr `tool`.
pub fn asks_for(toolbox: &Toolbox, tool: &str, user_text: &str) -> bool {
    match toolbox.get(tool) {
        Some(spec) if spec.risk != Risk::Lectura => {}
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
    }

    #[test]
    fn questions_do_not_trigger_actions() {
        assert!(!ok("abrir_app", "cual es la clave de aprenderlo"));
        assert!(!ok("abrir_web", "qué es un sistema operativo?"));
        assert!(!ok("buscar_web", "dame consejos para aprender inglés"));
        assert!(!ok("cerrar_app", "hola, cómo vas?"));
        assert!(!ok("volumen", "cuéntame un chiste"));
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
        assert!(ok("no_existe", "hola"));
    }
}
