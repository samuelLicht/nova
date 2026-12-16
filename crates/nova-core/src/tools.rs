//! Herramientas que el modelo puede pedir.
//!
//! El modelo nunca ejecuta comandos libres: solo elige una herramienta de esta
//! lista y le pasa parámetros, que aquí se validan antes de hacer nada. Cada
//! herramienta tiene un nivel de riesgo, y las peligrosas esperan tu
//! confirmación.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, FixedOffset, Timelike};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::config::is_path_allowed;
use crate::error::{NovaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Solo lee información.
    Lectura,
    /// Cambia algo que se deshace fácil, como abrir una app.
    Cambio,
    /// Puede perder trabajo o datos: siempre pide confirmación.
    Peligrosa,
}

#[derive(Debug, Clone, Copy)]
pub enum ParamKind {
    Text,
    OneOf(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub description: &'static str,
    pub kind: ParamKind,
    pub required: bool,
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    /// Lo que se muestra en la interfaz.
    pub label: &'static str,
    pub description: &'static str,
    pub risk: Risk,
    pub params: &'static [Param],
}

impl ToolSpec {
    /// Definición en el formato de herramientas de Ollama.
    pub fn definition(&self) -> Value {
        let mut properties = Map::new();
        let mut required = Vec::new();
        for p in self.params {
            let mut prop = json!({ "type": "string", "description": p.description });
            if let ParamKind::OneOf(options) = p.kind {
                prop["enum"] = json!(options);
            }
            properties.insert(p.name.to_string(), prop);
            if p.required {
                required.push(p.name);
            }
        }
        json!({
            "type": "function",
            "function": {
                "name": self.name,
                "description": self.description,
                "parameters": {
                    "type": "object",
                    "properties": properties,
                    "required": required,
                },
            },
        })
    }
}

/// Qué abrir en el sistema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTarget {
    Program(&'static str),
    Uri(String),
    Path(PathBuf),
}

/// Lo que las herramientas necesitan del sistema operativo. La app usa
/// [`SystemHost`]; las pruebas, uno falso que solo anota.
pub trait Host: Send + Sync {
    fn open(&self, target: &OpenTarget) -> Result<()>;
    /// Cierra todos los procesos con ese nombre y devuelve cuántos cerró.
    fn kill_processes(&self, name: &str) -> Result<usize>;
    fn stats_summary(&self) -> String;
    fn now(&self) -> DateTime<FixedOffset>;
    /// Volumen del altavoz predeterminado.
    fn volume(&self) -> Result<Volume>;
    fn set_volume(&self, level: Option<u8>, muted: Option<bool>) -> Result<()>;
    /// Pulsa una tecla multimedia (como las del teclado).
    fn media_key(&self, _key: MediaKey) -> Result<()> {
        Err(NovaError::Tool(
            "las teclas multimedia solo funcionan en Windows".into(),
        ))
    }
    /// Captura la ventana que estás usando o, con `whole`, la pantalla entera.
    fn capture(&self, whole: bool) -> Result<crate::screen::Capture> {
        crate::winsys::capture(whole)
    }
    /// Bloquea la sesión de Windows.
    fn lock(&self) -> Result<()> {
        crate::winsys::lock()
    }
    /// Brillo del monitor, de 0 a 100.
    fn brightness(&self) -> Result<u8> {
        crate::winsys::brightness()
    }
    /// Cambia el brillo y devuelve el que quedó.
    fn set_brightness(&self, level: u8) -> Result<u8> {
        crate::winsys::set_brightness(level)
    }
    fn clipboard_text(&self) -> Result<String> {
        crate::winsys::clipboard_text()
    }
    fn set_clipboard_text(&self, text: &str) -> Result<()> {
        crate::winsys::set_clipboard_text(text)
    }
    /// Las ventanas abiertas de otras apps, de adelante hacia atrás.
    fn windows(&self) -> Result<Vec<crate::winsys::WindowInfo>> {
        crate::winsys::windows()
    }
    /// La ventana que el usuario está usando.
    fn active_window(&self) -> Option<crate::winsys::WindowInfo> {
        crate::winsys::active_window()
    }
    fn place_window(&self, id: isize, placement: crate::winsys::Placement) -> Result<()> {
        crate::winsys::place_window(id, placement)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    /// De 0 a 100.
    pub level: u8,
    pub muted: bool,
}

#[derive(Clone, Copy)]
pub struct ToolContext<'a> {
    pub allowed_folders: &'a [PathBuf],
    pub host: &'a dyn Host,
    /// La base de datos, para la agenda. Sin ella esas herramientas fallan.
    pub db: Option<&'a crate::db::Database>,
    /// Dónde se guardan las notas (Documentos\NOVA\Notas).
    pub notes_dir: Option<&'a Path>,
    /// Para buscar recuerdos por significado; sin él se busca por palabras.
    pub embedder: Option<&'a dyn crate::memory::Embedder>,
    /// Spotify conectado, para poner música. Sin él solo se abre la búsqueda.
    pub music: Option<&'a dyn crate::spotify::MusicPlayer>,
    /// Lo que pidió el usuario en este turno, para revisar fechas. `None` en
    /// rutinas y pruebas.
    pub user_text: Option<&'a str>,
    /// El modelo local para mirar la pantalla y leer documentos largos.
    pub assist: Option<&'a dyn crate::assist::Assist>,
    /// Dónde se guardan las capturas (Imágenes\NOVA\Capturas).
    pub captures_dir: Option<&'a Path>,
    /// El clima (Open-Meteo) y la ciudad del usuario.
    pub weather: Option<&'a dyn crate::briefing::WeatherSource>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolOutcome {
    pub ok: bool,
    /// Frase corta para la interfaz.
    pub summary: String,
    /// Lo que se le devuelve al modelo.
    pub content: String,
}

impl ToolOutcome {
    pub(crate) fn ok(summary: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            ok: true,
            summary: summary.into(),
            content: content.into(),
        }
    }

    pub(crate) fn fail(message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            ok: false,
            summary: message.clone(),
            content: format!("Error: {message}"),
        }
    }
}

const APPS: &[&str] = &[
    "navegador",
    "explorador",
    "calculadora",
    "bloc_de_notas",
    "configuracion",
    "administrador_de_tareas",
    "terminal",
    "spotify",
    "discord",
    "steam",
    "vscode",
];

fn app_target(app: &str) -> Option<OpenTarget> {
    Some(match app {
        "navegador" => OpenTarget::Uri("https://www.google.com".into()),
        "explorador" => OpenTarget::Program("explorer.exe"),
        "calculadora" => OpenTarget::Program("calc.exe"),
        "bloc_de_notas" => OpenTarget::Program("notepad.exe"),
        "configuracion" => OpenTarget::Uri("ms-settings:".into()),
        "administrador_de_tareas" => OpenTarget::Program("taskmgr.exe"),
        "terminal" => OpenTarget::Program("wt.exe"),
        "spotify" => OpenTarget::Uri("spotify:".into()),
        "discord" => OpenTarget::Uri("discord:".into()),
        "steam" => OpenTarget::Uri("steam:".into()),
        "vscode" => OpenTarget::Uri("vscode:".into()),
        _ => return None,
    })
}

/// Procesos que NOVA nunca cierra, aunque se lo pidan.
const PROTECTED_PROCESSES: &[&str] = &[
    "system",
    "registry",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "explorer",
    "fontdrvhost",
    "sihost",
    "ctfmon",
    "msmpeng",
    "securityhealthservice",
    "nova",
    "nova-desktop",
    "ollama",
    "ollama app",
    "python",
    "pythonw",
    "vgc",
    "vgtray",
];

static TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "fecha_hora",
        label: "Fecha y hora",
        description: "Devuelve la fecha y la hora actuales del equipo.",
        risk: Risk::Lectura,
        params: &[],
    },
    ToolSpec {
        name: "info_sistema",
        label: "Estado del equipo",
        description: "Devuelve el uso actual de CPU, RAM, GPU y VRAM del equipo.",
        risk: Risk::Lectura,
        params: &[],
    },
    ToolSpec {
        name: "buscar_archivos",
        label: "Buscar archivos",
        description: "Busca archivos y carpetas por nombre dentro de las carpetas permitidas \
                      (Escritorio, Descargas, Documentos y las que el usuario agregó). \
                      Devuelve hasta 20 rutas.",
        risk: Risk::Lectura,
        params: &[
            Param {
                name: "consulta",
                description:
                    "Palabras que debe tener el nombre, por ejemplo 'factura celular' o '.pdf'.",
                kind: ParamKind::Text,
                required: true,
            },
            Param {
                name: "carpeta",
                description: "Opcional: ruta de una carpeta permitida para buscar solo ahí.",
                kind: ParamKind::Text,
                required: false,
            },
        ],
    },
    ToolSpec {
        name: "abrir_archivo",
        label: "Abrir archivo",
        description: "Abre un archivo o carpeta con su programa predeterminado. La ruta debe \
                      estar dentro de las carpetas permitidas; usa buscar_archivos antes si no \
                      sabes la ruta exacta.",
        risk: Risk::Cambio,
        params: &[Param {
            name: "ruta",
            description: "Ruta completa del archivo o carpeta.",
            kind: ParamKind::Text,
            required: true,
        }],
    },
    ToolSpec {
        name: "abrir_app",
        label: "Abrir app",
        description: "Abre una aplicación de la lista.",
        risk: Risk::Cambio,
        params: &[Param {
            name: "app",
            description: "Aplicación a abrir.",
            kind: ParamKind::OneOf(APPS),
            required: true,
        }],
    },
    ToolSpec {
        name: "abrir_web",
        label: "Abrir página",
        description: "Abre una dirección web http o https en el navegador.",
        risk: Risk::Cambio,
        params: &[Param {
            name: "url",
            description: "Dirección completa, empezando por https://.",
            kind: ParamKind::Text,
            required: true,
        }],
    },
    ToolSpec {
        name: "poner_musica",
        label: "Poner música",
        description: "Pone música en Spotify: un artista, canción, álbum o playlist («ponme \
                      música de Francesc Limon», «pon Bohemian Rhapsody»). Si Spotify no está \
                      conectado en NOVA, abre la búsqueda y el usuario le da play. Con donde \
                      youtube abre la búsqueda en YouTube Music. Para pausar o pasar de \
                      canción usa multimedia.",
        risk: Risk::Cambio,
        params: &[
            Param {
                name: "busqueda",
                description: "Qué poner: artista, canción, álbum o playlist, como lo dijo.",
                kind: ParamKind::Text,
                required: true,
            },
            Param {
                name: "tipo",
                description: "cancion, artista, album o playlist si lo dijo; si no, nada.",
                kind: ParamKind::OneOf(&["cancion", "artista", "album", "playlist"]),
                required: false,
            },
            Param {
                name: "donde",
                description: "spotify o youtube. spotify si no se dice.",
                kind: ParamKind::OneOf(&["spotify", "youtube"]),
                required: false,
            },
        ],
    },
    ToolSpec {
        name: "buscar_web",
        label: "Buscar en la web",
        description: "Abre una búsqueda de Google en el navegador con el texto dado.",
        risk: Risk::Cambio,
        params: &[Param {
            name: "consulta",
            description: "Lo que se quiere buscar.",
            kind: ParamKind::Text,
            required: true,
        }],
    },
    ToolSpec {
        name: "cerrar_app",
        label: "Cerrar app",
        description: "Cierra todas las ventanas de un programa por el nombre de su proceso, por \
                      ejemplo 'chrome' o 'spotify'. Se puede perder trabajo sin guardar, por eso \
                      el usuario lo confirma.",
        risk: Risk::Peligrosa,
        params: &[Param {
            name: "proceso",
            description: "Nombre del proceso, con o sin .exe.",
            kind: ParamKind::Text,
            required: true,
        }],
    },
    ToolSpec {
        name: "volumen",
        label: "Volumen",
        description: "Consulta o cambia el volumen del altavoz predeterminado de Windows.",
        risk: Risk::Cambio,
        params: &[
            Param {
                name: "accion",
                description: "Qué hacer con el volumen.",
                kind: ParamKind::OneOf(&[
                    "consultar",
                    "subir",
                    "bajar",
                    "fijar",
                    "silenciar",
                    "activar_sonido",
                ]),
                required: true,
            },
            Param {
                name: "nivel",
                description: "Número de 0 a 100. Con 'fijar' es el volumen final; con 'subir' \
                              o 'bajar' es cuánto cambiarlo (10 si no se dice).",
                kind: ParamKind::Text,
                required: false,
            },
        ],
    },
];

pub struct Toolbox {
    tools: Vec<&'static ToolSpec>,
}

impl Default for Toolbox {
    fn default() -> Self {
        Self {
            tools: TOOLS
                .iter()
                .chain(crate::actions::ACTION_TOOLS)
                .chain(crate::smart_tools::SMART_TOOLS)
                .chain(crate::pc_tools::PC_TOOLS)
                .chain(crate::briefing::DAY_TOOLS)
                .collect(),
        }
    }
}

impl Toolbox {
    /// El mismo juego sin la herramienta `name`, para lo que el usuario apagó.
    pub fn without(mut self, name: &str) -> Self {
        self.tools.retain(|t| t.name != name);
        self
    }

    pub fn specs(&self) -> &[&'static ToolSpec] {
        &self.tools
    }

    pub fn get(&self, name: &str) -> Option<&'static ToolSpec> {
        self.tools.iter().copied().find(|t| t.name == name)
    }

    pub fn definitions(&self) -> Vec<Value> {
        self.tools.iter().map(|t| t.definition()).collect()
    }

    /// Revisa y normaliza los parámetros que mandó el modelo.
    pub fn validate(&self, name: &str, args: &Value) -> Result<Map<String, Value>> {
        let spec = self
            .get(name)
            .ok_or_else(|| NovaError::Tool(format!("no existe la herramienta {name}")))?;
        let empty = Map::new();
        let given = match args {
            Value::Object(map) => map,
            Value::Null => &empty,
            _ => return Err(NovaError::Tool("los parámetros deben ser un objeto".into())),
        };
        let mut clean = Map::new();
        for p in spec.params {
            let value = given.get(p.name).and_then(|v| match v {
                Value::String(s) => Some(s.trim().to_string()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            });
            let value = value.filter(|v| !v.is_empty());
            match (value, p.required) {
                (None, true) => {
                    return Err(NovaError::Tool(format!("falta el parámetro {}", p.name)))
                }
                (None, false) => {}
                (Some(v), _) => {
                    if v.chars().count() > 2000 {
                        return Err(NovaError::Tool(format!("{} es demasiado largo", p.name)));
                    }
                    let v = match p.kind {
                        ParamKind::Text => v,
                        ParamKind::OneOf(options) => {
                            let normal = v.to_lowercase().replace([' ', '-'], "_");
                            let normal = strip_accents(&normal);
                            if !options.contains(&normal.as_str()) {
                                return Err(NovaError::Tool(format!(
                                    "{} no es una opción válida para {}",
                                    v, p.name
                                )));
                            }
                            normal
                        }
                    };
                    clean.insert(p.name.to_string(), Value::String(v));
                }
            }
        }
        Ok(clean)
    }

    /// Ejecuta una herramienta con parámetros ya validados.
    /// Qué va a tocar una acción que pide permiso, en palabras del usuario.
    /// `Some(None)` quiere decir que no va a hacer nada y no hace falta preguntar.
    pub fn target(&self, name: &str, args: &Value, ctx: &ToolContext) -> Option<Option<String>> {
        crate::smart_tools::target(name, args, ctx)
    }

    pub fn execute(&self, name: &str, args: &Map<String, Value>, ctx: &ToolContext) -> ToolOutcome {
        let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
        let result = match name {
            "fecha_hora" => Ok(fecha_hora(ctx.host.now())),
            "info_sistema" => {
                let s = ctx.host.stats_summary();
                Ok(ToolOutcome::ok("Leí el estado del equipo", s))
            }
            "buscar_archivos" => buscar_archivos(text("consulta"), args.get("carpeta"), ctx),
            "abrir_archivo" => abrir_archivo(text("ruta"), ctx),
            "abrir_app" => abrir_app(text("app"), ctx),
            "abrir_web" => abrir_web(text("url"), ctx),
            "buscar_web" => buscar_web(text("consulta"), ctx),
            "poner_musica" => poner_musica(text("busqueda"), text("tipo"), text("donde"), ctx),
            "cerrar_app" => cerrar_app(text("proceso"), ctx),
            "volumen" => volumen(text("accion"), args.get("nivel"), ctx),
            other => crate::actions::execute(other, args, ctx)
                .or_else(|| crate::smart_tools::execute(other, args, ctx))
                .or_else(|| crate::pc_tools::execute(other, args, ctx))
                .or_else(|| crate::briefing::execute(other, args, ctx))
                .unwrap_or_else(|| {
                    Err(NovaError::Tool(format!("no existe la herramienta {other}")))
                }),
        };
        result.unwrap_or_else(|e| ToolOutcome::fail(e.to_string()))
    }
}

pub(crate) fn strip_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

pub(crate) const DAYS: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];
pub(crate) const MONTHS: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

/// Fecha y hora en español, por ejemplo "lunes 14 de diciembre de 2026, 3:05 p. m.".
pub fn spanish_datetime(now: DateTime<FixedOffset>) -> String {
    let (pm, hour) = now.hour12();
    format!(
        "{} {} de {} de {}, {}:{:02} {}",
        DAYS[now.weekday().num_days_from_monday() as usize],
        now.day(),
        MONTHS[now.month0() as usize],
        now.year(),
        hour,
        now.minute(),
        if pm { "p. m." } else { "a. m." }
    )
}

fn fecha_hora(now: DateTime<FixedOffset>) -> ToolOutcome {
    let text = spanish_datetime(now);
    ToolOutcome::ok(
        format!("Son las {}", text.rsplit(", ").next().unwrap_or("")),
        text,
    )
}

pub(crate) const SKIP_DIRS: &[&str] = &["node_modules", "target", "__pycache__", "$recycle.bin"];
const MAX_VISITED: usize = 25_000;
pub(crate) const MAX_DEPTH: usize = 6;
const MAX_RESULTS: usize = 20;

/// Busca por nombre sin salir de las carpetas permitidas.
pub fn search_files(query: &str, roots: &[PathBuf]) -> Vec<PathBuf> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| strip_accents(&w.to_lowercase()))
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut visited = 0;
    let mut queue: VecDeque<(PathBuf, usize)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_VISITED || found.len() >= MAX_RESULTS {
                return found;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let lower = strip_accents(&name.to_lowercase());
            if words.iter().all(|w| lower.contains(w.as_str())) {
                found.push(entry.path());
            }
            if kind.is_dir() && depth + 1 < MAX_DEPTH && !SKIP_DIRS.contains(&lower.as_str()) {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }
    found
}

fn buscar_archivos(query: &str, folder: Option<&Value>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let roots: Vec<PathBuf> = match folder.and_then(Value::as_str) {
        Some(f) => {
            let path = PathBuf::from(f);
            if !is_path_allowed(&path, ctx.allowed_folders) {
                return Err(NovaError::Tool(format!(
                    "{f} está fuera de las carpetas permitidas"
                )));
            }
            vec![path]
        }
        None => ctx.allowed_folders.to_vec(),
    };
    if roots.is_empty() {
        return Err(NovaError::Tool(
            "no hay carpetas permitidas; agrégalas en Configuración".into(),
        ));
    }
    let found = search_files(query, &roots);
    if found.is_empty() {
        return Ok(ToolOutcome::ok(
            format!("No encontré nada con «{query}»"),
            format!("No hay archivos cuyo nombre contenga «{query}»."),
        ));
    }
    let list = found
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let n = found.len();
    Ok(ToolOutcome::ok(
        format!(
            "Encontré {n} {}",
            if n == 1 { "resultado" } else { "resultados" }
        ),
        list,
    ))
}

fn abrir_archivo(ruta: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let path = Path::new(ruta);
    if !path.exists() {
        return Err(NovaError::Tool(format!("{ruta} no existe")));
    }
    if !is_path_allowed(path, ctx.allowed_folders) {
        return Err(NovaError::Tool(format!(
            "{ruta} está fuera de las carpetas permitidas"
        )));
    }
    ctx.host.open(&OpenTarget::Path(path.to_path_buf()))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| ruta.to_string());
    Ok(ToolOutcome::ok(
        format!("Abrí {name}"),
        format!("Se abrió {ruta}."),
    ))
}

fn abrir_app(app: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let target =
        app_target(app).ok_or_else(|| NovaError::Tool(format!("no conozco la app {app}")))?;
    ctx.host.open(&target)?;
    let pretty = app.replace('_', " ");
    Ok(ToolOutcome::ok(
        format!("Abrí {pretty}"),
        format!("Se abrió {pretty}."),
    ))
}

/// Solo direcciones http(s) sin espacios ni caracteres de control.
pub fn valid_web_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() > "https://".len()
        && url.len() <= 2000
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

fn abrir_web(url: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    if !valid_web_url(url) {
        return Err(NovaError::Tool(
            "solo abro direcciones que empiecen por http:// o https://".into(),
        ));
    }
    ctx.host.open(&OpenTarget::Uri(url.to_string()))?;
    Ok(ToolOutcome::ok(
        "Abrí la página en el navegador",
        format!("Se abrió {url}."),
    ))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Dirección que abre la búsqueda de música en la app o en la web.
pub fn music_search_target(query: &str, place: &str) -> OpenTarget {
    let encoded = percent_encode(query.trim());
    if place == "youtube" {
        OpenTarget::Uri(format!("https://music.youtube.com/search?q={encoded}"))
    } else {
        OpenTarget::Uri(format!("spotify:search:{}", encoded.replace('+', "%20")))
    }
}

/// Cuánto se espera a que Spotify aparezca después de abrirlo.
const SPOTIFY_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

fn poner_musica(query: &str, kind: &str, place: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    use crate::spotify::{PlayError, SearchKind};
    let query = query.trim();
    if query.is_empty() {
        return Err(NovaError::Tool("falta qué música poner".into()));
    }
    let search_only = |app: &str, why: &str| -> Result<ToolOutcome> {
        let place = if app == "YouTube Music" {
            "youtube"
        } else {
            "spotify"
        };
        ctx.host.open(&music_search_target(query, place))?;
        Ok(ToolOutcome::ok(
            format!("Busqué «{query}» en {app}"),
            format!(
                "Se abrió {app} con los resultados de «{query}», pero no suena todavía: {why} \
                 Dile que le dé play al que quiera."
            ),
        ))
    };
    if place == "youtube" {
        return search_only("YouTube Music", "en YouTube Music NOVA solo puede buscar.");
    }
    let Some(player) = ctx.music else {
        return search_only(
            "Spotify",
            "Spotify no está conectado en NOVA (se conecta en Integraciones).",
        );
    };
    let kind = SearchKind::parse(kind);
    let mut opened = false;
    let started = std::time::Instant::now();
    loop {
        match player.play(query, kind) {
            Ok(pick) => {
                return Ok(ToolOutcome::ok(
                    format!("Puse {} en Spotify", pick.name),
                    format!("Ya suena en Spotify: {} ({}).", pick.name, pick.kind),
                ))
            }
            Err(PlayError::NotFound) => {
                return Ok(ToolOutcome::fail(format!(
                    "Spotify no encontró nada con «{query}»"
                )))
            }
            Err(PlayError::NoDevice) if started.elapsed() < SPOTIFY_WAIT => {
                // Spotify cerrado: se abre y se espera a que aparezca.
                if !opened {
                    ctx.host.open(&OpenTarget::Uri("spotify:".into()))?;
                    opened = true;
                }
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            Err(PlayError::NoDevice) => {
                return search_only("Spotify", "Spotify no apareció como reproductor a tiempo.")
            }
            Err(PlayError::Other(e)) => return Err(e),
        }
    }
}

fn buscar_web(query: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let url = format!("https://www.google.com/search?q={}", percent_encode(query));
    ctx.host.open(&OpenTarget::Uri(url))?;
    Ok(ToolOutcome::ok(
        format!("Busqué «{query}» en Google"),
        "Se abrió la búsqueda en el navegador.",
    ))
}

/// Nombre de proceso sin `.exe` y en minúsculas.
pub fn process_stem(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    lower
        .strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(lower)
}

fn cerrar_app(proceso: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let stem = process_stem(proceso);
    if stem.is_empty() || stem.contains(['/', '\\']) {
        return Err(NovaError::Tool("nombre de proceso no válido".into()));
    }
    if PROTECTED_PROCESSES.contains(&stem.as_str()) {
        return Err(NovaError::Tool(format!(
            "{stem} es parte de Windows o de NOVA y no lo cierro"
        )));
    }
    let closed = ctx.host.kill_processes(&stem)?;
    if closed == 0 {
        return Err(NovaError::Tool(format!("no hay ningún {stem} abierto")));
    }
    Ok(ToolOutcome::ok(
        format!("Cerré {stem}"),
        format!("Se cerraron {closed} procesos de {stem}."),
    ))
}

fn volumen(accion: &str, nivel: Option<&Value>, ctx: &ToolContext) -> Result<ToolOutcome> {
    let amount = match nivel.and_then(Value::as_str) {
        None => None,
        Some(raw) => {
            let digits = raw.trim().trim_end_matches('%').trim();
            match digits.parse::<f64>() {
                Ok(n) if (0.0..=100.0).contains(&n) => Some(n.round() as u8),
                _ => {
                    return Err(NovaError::Tool(format!(
                        "el nivel debe ser un número de 0 a 100, no «{raw}»"
                    )))
                }
            }
        }
    };
    let current = ctx.host.volume()?;
    let describe = |v: Volume| {
        if v.muted {
            format!("silenciado (nivel {} %)", v.level)
        } else {
            format!("{} %", v.level)
        }
    };
    let (level, muted) = match accion {
        "consultar" => {
            let text = describe(current);
            return Ok(ToolOutcome::ok(
                format!("El volumen está en {text}"),
                format!("Volumen actual: {text}."),
            ));
        }
        "subir" => (
            Some(current.level.saturating_add(amount.unwrap_or(10)).min(100)),
            Some(false),
        ),
        "bajar" => (
            Some(current.level.saturating_sub(amount.unwrap_or(10))),
            None,
        ),
        "fijar" => {
            let Some(level) = amount else {
                return Err(NovaError::Tool(
                    "falta el nivel para fijar el volumen".into(),
                ));
            };
            (Some(level), Some(false))
        }
        "silenciar" => (None, Some(true)),
        "activar_sonido" => (None, Some(false)),
        other => {
            return Err(NovaError::Tool(format!(
                "acción de volumen desconocida: {other}"
            )))
        }
    };
    ctx.host.set_volume(level, muted)?;
    let after = Volume {
        level: level.unwrap_or(current.level),
        muted: muted.unwrap_or(current.muted),
    };
    let text = describe(after);
    Ok(ToolOutcome::ok(
        format!("Volumen en {text}"),
        format!("Listo. El volumen quedó en {text}."),
    ))
}

/// El sistema de verdad.
pub struct SystemHost {
    sys: std::sync::Mutex<sysinfo::System>,
}

impl SystemHost {
    pub fn new() -> Result<Self> {
        Ok(Self {
            sys: std::sync::Mutex::new(crate::diagnostics::new_system()?),
        })
    }
}

impl Host for SystemHost {
    fn open(&self, target: &OpenTarget) -> Result<()> {
        match target {
            OpenTarget::Program(exe) => {
                let mut cmd = std::process::Command::new(exe);
                cmd.spawn()
                    .map_err(|e| NovaError::Tool(format!("no se pudo abrir: {e}")))?;
                Ok(())
            }
            OpenTarget::Uri(uri) => shell_open(uri.as_ref()),
            OpenTarget::Path(path) => shell_open(path.as_os_str()),
        }
    }

    fn kill_processes(&self, stem: &str) -> Result<usize> {
        let mut sys = self.sys.lock().expect("bloqueo del sistema");
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let mut closed = 0;
        for process in sys.processes().values() {
            if process_stem(&process.name().to_string_lossy()) == stem && process.kill() {
                closed += 1;
            }
        }
        Ok(closed)
    }

    fn stats_summary(&self) -> String {
        let mut sys = self.sys.lock().expect("bloqueo del sistema");
        let stats = crate::diagnostics::live_stats(&mut sys, &[]);
        let mut text = format!(
            "CPU: {:.0} %. RAM: {:.1} de {:.1} GB.",
            stats.cpu_percent,
            stats.ram_used_mb as f64 / 1024.0,
            stats.ram_total_mb as f64 / 1024.0
        );
        if let Some(gpu) = stats.gpu {
            text.push_str(&format!(
                " GPU {}: {} %. VRAM: {:.1} de {:.1} GB.",
                gpu.name,
                gpu.utilization_percent
                    .map(|u| u.to_string())
                    .unwrap_or("?".into()),
                gpu.vram_used_mb as f64 / 1024.0,
                gpu.vram_total_mb as f64 / 1024.0
            ));
        }
        text
    }

    fn now(&self) -> DateTime<FixedOffset> {
        chrono::Local::now().fixed_offset()
    }

    fn volume(&self) -> Result<Volume> {
        crate::volume::get()
    }

    fn set_volume(&self, level: Option<u8>, muted: Option<bool>) -> Result<()> {
        crate::volume::set(level, muted)
    }

    #[cfg(windows)]
    fn media_key(&self, key: MediaKey) -> Result<()> {
        crate::volume::press_media_key(key)
    }
}

/// Abre con el programa predeterminado de Windows (navegador, Spotify,
/// carpeta…). Se le pasa la dirección entera al sistema, sin consola ni
/// explorer.exe: explorer corta las direcciones largas con `&` y termina
/// abriendo Documentos.
#[cfg(windows)]
fn shell_open(arg: &std::ffi::OsStr) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide: Vec<u16> = arg.encode_wide().chain(std::iter::once(0)).collect();
    // ShellExecute pide COM iniciado en el hilo que lo llama.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    // Windows devuelve un número mayor que 32 si pudo abrirlo.
    let code = result.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(NovaError::Tool(format!(
            "no se pudo abrir (código de Windows {code})"
        )))
    }
}

#[cfg(not(windows))]
fn shell_open(arg: &std::ffi::OsStr) -> Result<()> {
    std::process::Command::new("xdg-open")
        .arg(arg)
        .spawn()
        .map_err(|e| NovaError::Tool(format!("no se pudo abrir: {e}")))?;
    Ok(())
}

#[cfg(test)]
pub mod testing {
    use super::*;
    use std::sync::Mutex;

    /// Sistema falso que anota lo que le piden.
    #[derive(Default)]
    pub struct FakeHost {
        pub opened: Mutex<Vec<OpenTarget>>,
        pub killed: Mutex<Vec<String>>,
        pub running: Vec<&'static str>,
        pub volume: Mutex<Option<Volume>>,
        pub media: Mutex<Vec<MediaKey>>,
        /// Lo que devuelve una captura; `None` falla como fuera de Windows.
        pub screen: Option<crate::screen::Capture>,
        /// Cada captura pedida: `true` si fue la pantalla entera.
        pub captured: Mutex<Vec<bool>>,
        pub locked: Mutex<bool>,
        pub bright: Mutex<u8>,
        pub clipboard: Mutex<String>,
        pub windows: Vec<crate::winsys::WindowInfo>,
        /// La ventana activa, por su id.
        pub active: Option<isize>,
        pub placed: Mutex<Vec<(isize, crate::winsys::Placement)>>,
    }

    impl Host for FakeHost {
        fn open(&self, target: &OpenTarget) -> Result<()> {
            self.opened.lock().unwrap().push(target.clone());
            Ok(())
        }

        fn kill_processes(&self, stem: &str) -> Result<usize> {
            self.killed.lock().unwrap().push(stem.to_string());
            Ok(self.running.iter().filter(|p| **p == stem).count())
        }

        fn stats_summary(&self) -> String {
            "CPU: 5 %.".into()
        }

        fn now(&self) -> DateTime<FixedOffset> {
            DateTime::parse_from_rfc3339("2026-12-14T15:05:00-05:00").unwrap()
        }

        fn volume(&self) -> Result<Volume> {
            Ok(self.volume.lock().unwrap().unwrap_or(Volume {
                level: 50,
                muted: false,
            }))
        }

        fn set_volume(&self, level: Option<u8>, muted: Option<bool>) -> Result<()> {
            let mut current = self.volume()?;
            if let Some(level) = level {
                current.level = level;
            }
            if let Some(muted) = muted {
                current.muted = muted;
            }
            *self.volume.lock().unwrap() = Some(current);
            Ok(())
        }

        fn media_key(&self, key: MediaKey) -> Result<()> {
            self.media.lock().unwrap().push(key);
            Ok(())
        }

        fn capture(&self, whole: bool) -> Result<crate::screen::Capture> {
            self.captured.lock().unwrap().push(whole);
            self.screen
                .clone()
                .ok_or_else(|| NovaError::Tool("esto solo funciona en Windows".into()))
        }

        fn lock(&self) -> Result<()> {
            *self.locked.lock().unwrap() = true;
            Ok(())
        }

        fn brightness(&self) -> Result<u8> {
            Ok(*self.bright.lock().unwrap())
        }

        fn set_brightness(&self, level: u8) -> Result<u8> {
            *self.bright.lock().unwrap() = level.min(100);
            Ok(level.min(100))
        }

        fn clipboard_text(&self) -> Result<String> {
            Ok(self.clipboard.lock().unwrap().clone())
        }

        fn set_clipboard_text(&self, text: &str) -> Result<()> {
            *self.clipboard.lock().unwrap() = text.to_string();
            Ok(())
        }

        fn windows(&self) -> Result<Vec<crate::winsys::WindowInfo>> {
            Ok(self.windows.clone())
        }

        fn active_window(&self) -> Option<crate::winsys::WindowInfo> {
            let id = self.active?;
            self.windows.iter().find(|w| w.id == id).cloned()
        }

        fn place_window(&self, id: isize, placement: crate::winsys::Placement) -> Result<()> {
            self.placed.lock().unwrap().push((id, placement));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeHost;
    use super::*;
    use std::sync::Mutex;

    fn run(tool: &str, args: Value, host: &FakeHost, folders: &[PathBuf]) -> ToolOutcome {
        let tb = Toolbox::default();
        let ctx = ToolContext {
            allowed_folders: folders,
            host,
            db: None,
            notes_dir: None,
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

    /// Spotify falso: la primera vez puede no estar abierto.
    struct FakePlayer {
        closed_first: Mutex<bool>,
        asked: Mutex<Vec<(String, crate::spotify::SearchKind)>>,
    }

    impl crate::spotify::MusicPlayer for FakePlayer {
        fn play(
            &self,
            query: &str,
            kind: crate::spotify::SearchKind,
        ) -> std::result::Result<crate::spotify::Pick, crate::spotify::PlayError> {
            self.asked.lock().unwrap().push((query.to_string(), kind));
            if std::mem::take(&mut *self.closed_first.lock().unwrap()) {
                return Err(crate::spotify::PlayError::NoDevice);
            }
            if query == "nada" {
                return Err(crate::spotify::PlayError::NotFound);
            }
            Ok(crate::spotify::Pick {
                kind: "artista",
                name: "Francesc Limon".into(),
                body: json!({ "context_uri": "spotify:artist:fl" }),
            })
        }
    }

    fn play(args: Value, host: &FakeHost, player: Option<&FakePlayer>) -> ToolOutcome {
        let tb = Toolbox::default();
        let ctx = ToolContext {
            allowed_folders: &[],
            host,
            db: None,
            notes_dir: None,
            embedder: None,
            music: player.map(|p| p as &dyn crate::spotify::MusicPlayer),
            user_text: None,
            assist: None,
            captures_dir: None,
            weather: None,
        };
        let clean = tb.validate("poner_musica", &args).unwrap();
        tb.execute("poner_musica", &clean, &ctx)
    }

    #[test]
    fn plays_music_on_spotify_when_connected() {
        let host = FakeHost::default();
        let player = FakePlayer {
            closed_first: Mutex::new(true),
            asked: Mutex::default(),
        };
        let out = play(
            json!({ "busqueda": "Francesc Limon", "tipo": "artista" }),
            &host,
            Some(&player),
        );
        assert!(out.ok, "{}", out.summary);
        assert_eq!(out.summary, "Puse Francesc Limon en Spotify");
        // Spotify estaba cerrado: se abrió y se volvió a pedir.
        assert_eq!(
            host.opened.lock().unwrap().as_slice(),
            [OpenTarget::Uri("spotify:".into())]
        );
        let asked = player.asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0].1, crate::spotify::SearchKind::Artist);
        drop(asked);

        let missing = play(
            json!({ "busqueda": "nada" }),
            &FakeHost::default(),
            Some(&player),
        );
        assert!(!missing.ok);
    }

    #[test]
    fn opens_the_search_when_spotify_is_not_connected() {
        let host = FakeHost::default();
        let out = play(json!({ "busqueda": "Francesc Limon" }), &host, None);
        assert!(out.ok);
        assert!(out.content.contains("no suena todavía"));
        assert_eq!(
            host.opened.lock().unwrap()[0],
            OpenTarget::Uri("spotify:search:Francesc%20Limon".into())
        );
        let host = FakeHost::default();
        play(
            json!({ "busqueda": "Bad Bunny", "donde": "youtube" }),
            &host,
            None,
        );
        assert_eq!(
            host.opened.lock().unwrap()[0],
            OpenTarget::Uri("https://music.youtube.com/search?q=Bad+Bunny".into())
        );
    }

    #[test]
    fn definitions_have_ollama_shape() {
        let tb = Toolbox::default();
        let defs = tb.definitions();
        assert_eq!(defs.len(), tb.specs().len());
        let app = defs
            .iter()
            .find(|d| d["function"]["name"] == "abrir_app")
            .unwrap();
        assert_eq!(app["type"], "function");
        assert_eq!(app["function"]["parameters"]["required"][0], "app");
        assert!(app["function"]["parameters"]["properties"]["app"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("calculadora")));
        let names: std::collections::HashSet<_> = tb.specs().iter().map(|t| t.name).collect();
        assert_eq!(names.len(), tb.specs().len(), "nombres repetidos");
    }

    #[test]
    fn validation_rejects_bad_input() {
        let tb = Toolbox::default();
        assert!(tb.validate("borrar_todo", &json!({})).is_err());
        assert!(tb.validate("abrir_app", &json!({})).is_err());
        assert!(tb
            .validate("abrir_app", &json!({"app": "regedit"}))
            .is_err());
        assert!(tb.validate("abrir_app", &json!("calculadora")).is_err());
        let ok = tb
            .validate("abrir_app", &json!({"app": "Bloc de notas"}))
            .unwrap();
        assert_eq!(ok["app"], "bloc_de_notas");
        let ok = tb
            .validate("abrir_app", &json!({"app": "configuración"}))
            .unwrap();
        assert_eq!(ok["app"], "configuracion");
        assert!(tb.validate("fecha_hora", &Value::Null).is_ok());
    }

    #[test]
    fn says_date_in_spanish() {
        let host = FakeHost::default();
        let out = run("fecha_hora", json!({}), &host, &[]);
        assert!(out.ok);
        assert_eq!(out.content, "lunes 14 de diciembre de 2026, 3:05 p. m.");
        assert_eq!(out.summary, "Son las 3:05 p. m.");
    }

    #[test]
    fn searches_only_inside_allowed_folders() {
        let dir = tempfile::tempdir().unwrap();
        let allowed = dir.path().join("Descargas");
        let outside = dir.path().join("Privado");
        std::fs::create_dir_all(allowed.join("facturas")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(allowed.join("facturas").join("Factura Celular.pdf"), "x").unwrap();
        std::fs::write(allowed.join(".oculto factura.pdf"), "x").unwrap();
        std::fs::write(outside.join("factura secreta.pdf"), "x").unwrap();

        let found = search_files("factura .pdf", std::slice::from_ref(&allowed));
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("Factura Celular.pdf"));

        let host = FakeHost::default();
        let folders = vec![allowed.clone()];
        let out = run(
            "buscar_archivos",
            json!({"consulta": "factura", "carpeta": outside.display().to_string()}),
            &host,
            &folders,
        );
        assert!(!out.ok);
        assert!(out.summary.contains("fuera de las carpetas permitidas"));
    }

    #[test]
    fn opens_files_only_inside_allowed_folders() {
        let dir = tempfile::tempdir().unwrap();
        let allowed = dir.path().join("Documentos");
        std::fs::create_dir_all(&allowed).unwrap();
        let inside = allowed.join("notas.txt");
        std::fs::write(&inside, "x").unwrap();
        let outside = dir.path().join("secreto.txt");
        std::fs::write(&outside, "x").unwrap();
        let folders = vec![allowed];
        let host = FakeHost::default();

        let out = run(
            "abrir_archivo",
            json!({"ruta": inside.display().to_string()}),
            &host,
            &folders,
        );
        assert!(out.ok, "{}", out.summary);
        let out = run(
            "abrir_archivo",
            json!({"ruta": outside.display().to_string()}),
            &host,
            &folders,
        );
        assert!(!out.ok);
        let tricky = folders[0].join("..").join("secreto.txt");
        let out = run(
            "abrir_archivo",
            json!({"ruta": tricky.display().to_string()}),
            &host,
            &folders,
        );
        assert!(!out.ok);
        assert_eq!(host.opened.lock().unwrap().len(), 1);
    }

    #[test]
    fn opens_known_apps_and_safe_urls() {
        let host = FakeHost::default();
        assert!(run("abrir_app", json!({"app": "calculadora"}), &host, &[]).ok);
        assert!(
            run(
                "abrir_web",
                json!({"url": "https://github.com/samuelLicht"}),
                &host,
                &[]
            )
            .ok
        );
        assert!(
            !run(
                "abrir_web",
                json!({"url": "file:///C:/Windows"}),
                &host,
                &[]
            )
            .ok
        );
        assert!(
            !run(
                "abrir_web",
                json!({"url": "https://a.com\" & calc"}),
                &host,
                &[]
            )
            .ok
        );
        assert!(
            run(
                "buscar_web",
                json!({"consulta": "clima Tunja ñ"}),
                &host,
                &[]
            )
            .ok
        );
        let opened = host.opened.lock().unwrap();
        assert_eq!(opened[0], OpenTarget::Program("calc.exe"));
        assert_eq!(
            opened[2],
            OpenTarget::Uri("https://www.google.com/search?q=clima+Tunja+%C3%B1".into())
        );
        assert_eq!(opened.len(), 3);
    }

    #[test]
    fn never_closes_protected_processes() {
        let host = FakeHost {
            running: vec!["chrome", "chrome"],
            ..Default::default()
        };
        let out = run("cerrar_app", json!({"proceso": "Chrome.exe"}), &host, &[]);
        assert!(out.ok);
        assert!(out.content.contains("2 procesos"));
        assert!(!run("cerrar_app", json!({"proceso": "explorer.exe"}), &host, &[]).ok);
        assert!(!run("cerrar_app", json!({"proceso": "vgc"}), &host, &[]).ok);
        assert!(!run("cerrar_app", json!({"proceso": "spotify"}), &host, &[]).ok);
        assert_eq!(*host.killed.lock().unwrap(), vec!["chrome", "spotify"]);
    }

    #[test]
    fn risk_levels_are_what_the_ui_expects() {
        let tb = Toolbox::default();
        assert_eq!(tb.get("cerrar_app").unwrap().risk, Risk::Peligrosa);
        assert_eq!(tb.get("buscar_archivos").unwrap().risk, Risk::Lectura);
        assert_eq!(tb.get("abrir_app").unwrap().risk, Risk::Cambio);
    }

    #[test]
    fn volume_changes_stay_between_0_and_100() {
        let host = FakeHost::default();
        let level = |h: &FakeHost| h.volume().unwrap().level;
        assert!(run("volumen", json!({"accion": "subir"}), &host, &[]).ok);
        assert_eq!(level(&host), 60);
        run(
            "volumen",
            json!({"accion": "subir", "nivel": "80"}),
            &host,
            &[],
        );
        assert_eq!(level(&host), 100);
        run(
            "volumen",
            json!({"accion": "bajar", "nivel": 150}),
            &host,
            &[],
        );
        assert_eq!(level(&host), 100, "un nivel fuera de rango no cambia nada");
        let out = run(
            "volumen",
            json!({"accion": "fijar", "nivel": "30 %"}),
            &host,
            &[],
        );
        assert!(out.ok);
        assert_eq!(out.summary, "Volumen en 30 %");
        run(
            "volumen",
            json!({"accion": "bajar", "nivel": 50}),
            &host,
            &[],
        );
        assert_eq!(level(&host), 0);
        assert!(!run("volumen", json!({"accion": "fijar"}), &host, &[]).ok);
        assert!(
            !run(
                "volumen",
                json!({"accion": "fijar", "nivel": "mucho"}),
                &host,
                &[]
            )
            .ok
        );
    }

    #[test]
    fn volume_mute_and_query() {
        let host = FakeHost::default();
        run("volumen", json!({"accion": "silenciar"}), &host, &[]);
        assert!(host.volume().unwrap().muted);
        let out = run("volumen", json!({"accion": "consultar"}), &host, &[]);
        assert_eq!(out.summary, "El volumen está en silenciado (nivel 50 %)");
        run("volumen", json!({"accion": "activar sonido"}), &host, &[]);
        assert!(!host.volume().unwrap().muted);
        assert_eq!(
            Toolbox::default().get("volumen").unwrap().risk,
            Risk::Cambio
        );
    }
}
