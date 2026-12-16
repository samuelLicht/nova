//! Configuración persistente de NOVA.
//!
//! Se guarda como TOML en la carpeta de datos de la aplicación. Cualquier
//! campo que falte en el archivo toma su valor por defecto, así un archivo
//! de una versión anterior sigue funcionando.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{NovaError, Result};

pub const CONFIG_FILE: &str = "config.toml";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub user: UserConfig,
    pub appearance: AppearanceConfig,
    pub voice: VoiceConfig,
    pub ai: AiConfig,
    pub permissions: PermissionsConfig,
    pub performance: PerformanceConfig,
    pub startup: StartupConfig,
    pub engine: EngineConfig,
    pub agenda: AgendaConfig,
    pub proactive: ProactiveConfig,
    pub gaming: GamingConfig,
    pub spotify: SpotifyConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SpotifyConfig {
    /// Id de cliente de la app de desarrollador de Spotify del usuario.
    pub client_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserConfig {
    pub name: String,
    pub nickname: String,
    pub timezone: String,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            name: "Samuel".into(),
            nickname: "Sam".into(),
            timezone: "America/Bogota".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// Color de acento en formato `#RRGGBB`.
    pub accent: String,
    /// `None` sigue la preferencia del sistema operativo.
    pub reduce_motion: Option<bool>,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            accent: "#D0213B".into(),
            reduce_motion: None,
        }
    }
}

/// Frase de activación de fábrica. Larga y rara a propósito: «Hey Nova» salía
/// sola en videos y canciones.
pub const DEFAULT_WAKE_PHRASE: &str = "activación nova";

/// Las frases de fábrica de versiones anteriores.
const OLD_WAKE_PHRASES: [&str; 2] = ["hey nova", "oye nova"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    pub passive_listening: bool,
    pub wake_phrases: Vec<String>,
    /// Activación estricta: la frase tiene que abrir lo que se dijo y sonar
    /// clara, y se ignora lo que Whisper marca como música o video.
    pub wake_strict: bool,
    /// Detector propio: un modelo pequeño y local (Vosk) revisa primero si
    /// sonó la frase, y solo entonces se despierta Whisper.
    pub own_wake_detector: bool,
    /// «chatterbox» (voz natural en la GPU) o «kokoro» (voz ligera).
    pub tts_engine: String,
    pub tts_voice: String,
    /// Velocidad de la voz: 1.0 es normal.
    pub tts_speed: f32,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub activation_sound: bool,
    /// Leer en voz alta las respuestas a lo que se dijo por voz.
    pub speak_replies: bool,
    /// Modo conversación: segundos que sigue escuchando después de responder,
    /// sin repetir la frase de activación. 0 lo apaga.
    pub conversation_secs: u32,
    /// Atajo global para hablar sin frase de activación.
    pub hotkey: String,
    /// Atajo global para pausar o reanudar la escucha de la frase de
    /// activación. Vacío: sin atajo.
    pub pause_hotkey: String,
    /// Atajo global para dictar: lo que digas se escribe en la ventana que
    /// estás usando. Vacío: sin atajo.
    pub dictation_hotkey: String,
    /// No escuchar la frase de activación mientras una app de llamadas usa
    /// el micrófono, para no despertarse con las voces de la llamada.
    pub pause_in_calls: bool,
    /// Apps de llamadas que pausan la escucha.
    pub call_apps: Vec<String>,
    /// Núcleo pequeño sobre las demás ventanas mientras NOVA escucha o habla.
    pub floating_core: bool,
    /// Whisper que reconoce la frase de activación (en la CPU).
    pub wake_model: String,
    /// Whisper que transcribe las órdenes (en la GPU si se puede).
    pub stt_model: String,
}

pub const VOICES: &[&str] = &["ef_dora", "em_alex", "em_santa"];
pub const TTS_ENGINES: &[&str] = &["chatterbox", "kokoro"];
pub const WHISPER_MODELS: &[&str] = &["tiny", "base", "small", "large-v3-turbo"];

impl VoiceConfig {
    /// Si sigue con las frases de fábrica viejas, pasa a la nueva. Las que
    /// eligió el usuario se quedan como están.
    pub fn upgrade_wake_phrases(&mut self) {
        let phrases: Vec<String> = self
            .wake_phrases
            .iter()
            .map(|p| p.trim().to_lowercase())
            .collect();
        if phrases == OLD_WAKE_PHRASES {
            self.wake_phrases = vec![DEFAULT_WAKE_PHRASE.into()];
        }
    }
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            passive_listening: true,
            wake_phrases: vec![DEFAULT_WAKE_PHRASE.into()],
            wake_strict: true,
            own_wake_detector: true,
            tts_engine: "kokoro".into(),
            tts_voice: "ef_dora".into(),
            tts_speed: 1.0,
            input_device: None,
            output_device: None,
            activation_sound: true,
            speak_replies: true,
            conversation_secs: 8,
            hotkey: "Ctrl+Shift+Space".into(),
            pause_hotkey: "Ctrl+Alt+N".into(),
            dictation_hotkey: "Ctrl+Alt+D".into(),
            pause_in_calls: true,
            call_apps: crate::calls::DEFAULT_CALL_APPS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            floating_core: true,
            wake_model: "base".into(),
            stt_model: "large-v3-turbo".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub ollama_url: String,
    /// Vacío significa "elegir según el hardware".
    pub model: String,
    /// Segundos que el modelo queda cargado después de usarlo.
    pub keep_alive_secs: u32,
    /// Razonamiento paso a paso antes de responder: más lento, a veces mejor.
    pub think: bool,
    /// Tamaño de la ventana de contexto en tokens.
    pub context_tokens: u32,
    /// Modelo de Ollama para buscar recuerdos por significado. Vacío lo apaga.
    pub embed_model: String,
    /// Modelo de Ollama para mirar la pantalla. Vacío usa el de la conversación.
    pub vision_model: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            ollama_url: "http://127.0.0.1:11434".into(),
            model: String::new(),
            keep_alive_secs: 300,
            think: false,
            context_tokens: 8192,
            embed_model: crate::memory::DEFAULT_EMBED_MODEL.into(),
            vision_model: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionsConfig {
    /// Carpetas a las que NOVA puede acceder. Fuera de ellas no lee ni escribe.
    pub allowed_folders: Vec<PathBuf>,
    /// Guardar un índice local de lo que dicen los documentos de esas carpetas,
    /// para buscarlos por tema.
    pub search_contents: bool,
}

impl Default for PermissionsConfig {
    fn default() -> Self {
        Self {
            allowed_folders: Vec::new(),
            search_contents: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    Bajo,
    #[default]
    Equilibrado,
    Rendimiento,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PerformanceConfig {
    pub profile: PerformanceProfile,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StartupConfig {
    pub autostart: bool,
    pub start_minimized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EngineConfig {
    /// Ejecutable de Python del servicio local. Vacío: se busca solo.
    pub python_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgendaConfig {
    /// Notificación de Windows para avisos y recordatorios.
    pub notify: bool,
    /// Decir los avisos en voz alta (si el motor de voz está activo).
    pub speak_alerts: bool,
    /// Hora del resumen del día, "HH:MM"; vacío lo apaga.
    pub daily_summary: String,
    /// Horas de silencio, "HH:MM": los avisos llegan sin voz. Vacío: sin silencio.
    pub quiet_start: String,
    pub quiet_end: String,
    /// Id de cliente OAuth de Google Calendar (tipo "App de escritorio").
    pub google_client_id: String,
}

impl Default for AgendaConfig {
    fn default() -> Self {
        Self {
            notify: true,
            speak_alerts: true,
            daily_summary: "07:00".into(),
            quiet_start: String::new(),
            quiet_end: String::new(),
            google_client_id: String::new(),
        }
    }
}

pub const INITIATIVE_LEVELS: &[&str] = &["apagada", "baja", "normal", "alta"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProactiveConfig {
    /// Cuánta iniciativa toma NOVA: apagada, baja, normal o alta.
    pub level: String,
    /// Intervenciones como máximo por hora (las de prioridad alta no cuentan).
    pub max_per_hour: u32,
    /// Modo concentración: solo lo de prioridad alta.
    pub focus: bool,
    /// Modo juego puesto a mano: solo lo de prioridad alta y sin voz.
    pub gaming: bool,
    /// Decir el resumen del día la primera vez que usas el PC en la mañana.
    pub morning_summary: bool,
    /// Desde qué hora ("HH:MM") vale el resumen de la mañana; hasta el mediodía.
    pub summary_from: String,
    /// Decir el clima de donde estás, con la ubicación de Windows. Sin
    /// ubicación, el resumen va sin clima.
    pub weather_here: bool,
}

impl Default for ProactiveConfig {
    fn default() -> Self {
        Self {
            level: "normal".into(),
            max_per_hour: 3,
            focus: false,
            gaming: false,
            morning_summary: true,
            summary_from: "06:00".into(),
            weather_here: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamingConfig {
    /// Detecta los juegos de la lista por el nombre de su proceso.
    pub auto_detect: bool,
    /// Nombres de proceso de los juegos, como `VALORANT-Win64-Shipping.exe`.
    pub processes: Vec<String>,
    /// Al empezar a jugar, suelta el modelo de IA de la GPU y pasa a la voz ligera.
    pub free_gpu: bool,
}

impl Default for GamingConfig {
    fn default() -> Self {
        Self {
            auto_detect: true,
            processes: vec![
                "VALORANT-Win64-Shipping.exe".into(),
                "League of Legends.exe".into(),
            ],
            free_gpu: true,
        }
    }
}

/// "HH:MM" en minutos desde medianoche.
pub fn parse_clock(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl AgendaConfig {
    /// `true` si `minute` (desde medianoche) cae en las horas de silencio.
    pub fn is_quiet(&self, minute: u32) -> bool {
        match (parse_clock(&self.quiet_start), parse_clock(&self.quiet_end)) {
            (Some(start), Some(end)) if start <= end => minute >= start && minute < end,
            // Cruza la medianoche, como 22:00 a 07:00.
            (Some(start), Some(end)) => minute >= start || minute < end,
            _ => false,
        }
    }
}

impl Config {
    /// Lee la configuración. Si el archivo no existe devuelve los valores
    /// por defecto sin crear nada.
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(CONFIG_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&path)?;
        let mut config: Self =
            toml::from_str(&text).map_err(|e| NovaError::Config(e.to_string()))?;
        config.voice.upgrade_wake_phrases();
        config.validate()?;
        Ok(config)
    }

    /// Guarda la configuración de forma atómica: escribe un temporal y lo renombra.
    pub fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        fs::create_dir_all(dir)?;
        let text = toml::to_string_pretty(self).map_err(|e| NovaError::Config(e.to_string()))?;
        let tmp = dir.join(format!("{CONFIG_FILE}.tmp"));
        fs::write(&tmp, text)?;
        fs::rename(&tmp, dir.join(CONFIG_FILE))?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        if !is_hex_color(&self.appearance.accent) {
            return Err(NovaError::Config(format!(
                "el color de acento «{}» no tiene el formato #RRGGBB",
                self.appearance.accent
            )));
        }
        if self.user.nickname.trim().is_empty() {
            return Err(NovaError::Config("el apodo no puede estar vacío".into()));
        }
        if self.voice.wake_phrases.iter().all(|p| p.trim().is_empty()) {
            return Err(NovaError::Config(
                "debe haber al menos una frase de activación".into(),
            ));
        }
        if !VOICES.contains(&self.voice.tts_voice.as_str()) {
            return Err(NovaError::Config(format!(
                "la voz «{}» no existe",
                self.voice.tts_voice
            )));
        }
        if !TTS_ENGINES.contains(&self.voice.tts_engine.as_str()) {
            return Err(NovaError::Config(format!(
                "el motor de voz «{}» no existe",
                self.voice.tts_engine
            )));
        }
        let secs = self.voice.conversation_secs;
        if secs != 0 && !(3..=30).contains(&secs) {
            return Err(NovaError::Config(
                "el modo conversación espera entre 3 y 30 segundos".into(),
            ));
        }
        if !(0.6..=1.6).contains(&self.voice.tts_speed) {
            return Err(NovaError::Config(
                "la velocidad de la voz debe estar entre 0,6 y 1,6".into(),
            ));
        }
        if self.voice.call_apps.len() > crate::calls::MAX_CALL_APPS {
            return Err(NovaError::Config(format!(
                "la lista de apps de llamadas acepta hasta {} nombres",
                crate::calls::MAX_CALL_APPS
            )));
        }
        if let Some(bad) = self
            .voice
            .call_apps
            .iter()
            .find(|a| !crate::calls::valid_app_name(a))
        {
            return Err(NovaError::Config(format!(
                "«{bad}» no es un nombre de app válido: usa solo letras, números o guiones"
            )));
        }
        for model in [&self.voice.wake_model, &self.voice.stt_model] {
            if !WHISPER_MODELS.contains(&model.as_str()) {
                return Err(NovaError::Config(format!(
                    "«{model}» no es un modelo de Whisper"
                )));
            }
        }
        for (label, value) in [
            ("la hora del resumen", &self.agenda.daily_summary),
            ("el inicio del silencio", &self.agenda.quiet_start),
            ("el fin del silencio", &self.agenda.quiet_end),
        ] {
            if !value.trim().is_empty() && parse_clock(value).is_none() {
                return Err(NovaError::Config(format!(
                    "{label} debe tener el formato HH:MM"
                )));
            }
        }
        let client = self.agenda.google_client_id.trim();
        if !client.is_empty()
            && (!client.ends_with(".apps.googleusercontent.com") || client.len() > 200)
        {
            return Err(NovaError::Config(
                "el id de cliente de Google debe terminar en .apps.googleusercontent.com".into(),
            ));
        }
        let spotify = self.spotify.client_id.trim();
        if !spotify.is_empty() && !crate::spotify::valid_client_id(spotify) {
            return Err(NovaError::Config(
                "el id de cliente de Spotify son 32 letras y números".into(),
            ));
        }
        let hotkey = self.voice.hotkey.trim();
        if hotkey.is_empty() || hotkey.len() > 40 {
            return Err(NovaError::Config("el atajo de voz no es válido".into()));
        }
        let pause = self.voice.pause_hotkey.trim();
        if pause.len() > 40 {
            return Err(NovaError::Config(
                "el atajo para pausar no es válido".into(),
            ));
        }
        if !pause.is_empty() && pause.eq_ignore_ascii_case(hotkey) {
            return Err(NovaError::Config(
                "el atajo para pausar tiene que ser distinto al de hablar".into(),
            ));
        }
        match parse_clock(&self.proactive.summary_from) {
            Some(m) if m < 12 * 60 => {}
            _ => {
                return Err(NovaError::Config(
                    "la hora del resumen de la mañana debe ser antes del mediodía (HH:MM)".into(),
                ))
            }
        }
        let dictation = self.voice.dictation_hotkey.trim();
        if dictation.len() > 40 {
            return Err(NovaError::Config(
                "el atajo para dictar no es válido".into(),
            ));
        }
        if !dictation.is_empty()
            && (dictation.eq_ignore_ascii_case(hotkey) || dictation.eq_ignore_ascii_case(pause))
        {
            return Err(NovaError::Config(
                "el atajo para dictar tiene que ser distinto a los otros".into(),
            ));
        }
        for folder in &self.permissions.allowed_folders {
            if !folder.is_absolute() {
                return Err(NovaError::Config(format!(
                    "la carpeta «{}» debe ser una ruta completa",
                    folder.display()
                )));
            }
        }
        if !self.ai.ollama_url.starts_with("http://127.0.0.1")
            && !self.ai.ollama_url.starts_with("http://localhost")
        {
            return Err(NovaError::Config(
                "Ollama debe estar en este mismo equipo (127.0.0.1 o localhost)".into(),
            ));
        }
        let model = self.ai.model.trim();
        if model.len() > 100
            || !model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-:/".contains(c))
        {
            return Err(NovaError::Config(format!(
                "«{model}» no parece un nombre de modelo de Ollama"
            )));
        }
        if !(2048..=65536).contains(&self.ai.context_tokens) {
            return Err(NovaError::Config(
                "el contexto debe estar entre 2048 y 65536 tokens".into(),
            ));
        }
        for extra in [&self.ai.embed_model, &self.ai.vision_model] {
            let name = extra.trim();
            if name.len() > 100
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-:/".contains(c))
            {
                return Err(NovaError::Config(format!(
                    "«{name}» no parece un nombre de modelo de Ollama"
                )));
            }
        }
        if !INITIATIVE_LEVELS.contains(&self.proactive.level.as_str()) {
            return Err(NovaError::Config(
                "la iniciativa debe ser apagada, baja, normal o alta".into(),
            ));
        }
        if !(1..=20).contains(&self.proactive.max_per_hour) {
            return Err(NovaError::Config(
                "las intervenciones por hora deben estar entre 1 y 20".into(),
            ));
        }
        if self.gaming.processes.len() > 50 {
            return Err(NovaError::Config(
                "la lista de juegos admite 50 como máximo".into(),
            ));
        }
        if let Some(bad) = self.gaming.processes.iter().find(|p| {
            let p = p.trim();
            p.is_empty() || p.chars().count() > 80 || p.contains(['/', '\\', ':'])
        }) {
            return Err(NovaError::Config(format!(
                "«{bad}» no es un nombre de proceso (solo el nombre, como juego.exe)"
            )));
        }
        Ok(())
    }

    /// Carpetas por defecto a partir de la carpeta personal del usuario.
    pub fn default_folders(home: &Path) -> Vec<PathBuf> {
        ["Desktop", "Downloads", "Documents"]
            .iter()
            .map(|name| home.join(name))
            .collect()
    }
}

/// ¿Está `path` dentro de alguna carpeta permitida?
///
/// Compara rutas ya normalizadas, así `..` no sirve para salir de la carpeta.
pub fn is_path_allowed(path: &Path, allowed: &[PathBuf]) -> bool {
    let Ok(target) = path.canonicalize() else {
        return false;
    };
    allowed.iter().any(|root| {
        root.canonicalize()
            .map(|root| target.starts_with(root))
            .unwrap_or(false)
    })
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let config = Config::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.user.nickname, "Sam");
        assert_eq!(config.user.timezone, "America/Bogota");
        assert_eq!(config.voice.wake_phrases, vec!["activación nova"]);
        assert!(config.voice.wake_strict);
        assert!(config.voice.own_wake_detector);
        assert!(config.voice.pause_in_calls);
        assert!(config.voice.call_apps.iter().any(|a| a == "discord"));
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), Config::default());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.appearance.accent = "#7A0F1F".into();
        config.performance.profile = PerformanceProfile::Bajo;
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        assert!(!dir.path().join("config.toml.tmp").exists());
    }

    #[test]
    fn partial_file_fills_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(CONFIG_FILE),
            "[user]\nnickname = \"Samu\"\n",
        )
        .unwrap();
        let config = Config::load(dir.path()).unwrap();
        assert_eq!(config.user.nickname, "Samu");
        assert_eq!(config.user.name, "Samuel");
        assert_eq!(config.voice.tts_engine, "kokoro");
    }

    #[test]
    fn rejects_bad_values() {
        let mut config = Config::default();
        config.appearance.accent = "rojo".into();
        assert!(config.validate().is_err());

        let mut config = Config::default();
        config.permissions.allowed_folders = vec![PathBuf::from("relativa")];
        assert!(config.validate().is_err());

        let mut config = Config::default();
        config.ai.ollama_url = "http://192.168.1.10:11434".into();
        assert!(config.validate().is_err());

        let mut config = Config::default();
        config.ai.model = "qwen3.5:9b".into();
        assert!(config.validate().is_ok());
        config.ai.model = "qwen3.5:9b; rm -rf".into();
        assert!(config.validate().is_err());
        config.ai.model = String::new();
        config.ai.context_tokens = 512;
        assert!(config.validate().is_err());

        let mut config = Config::default();
        config.spotify.client_id = "no-es-un-id".into();
        assert!(config.validate().is_err());
        config.spotify.client_id = "0123456789abcdef0123456789abcdef".into();
        assert!(config.validate().is_ok());

        let mut config = Config::default();
        config.voice.wake_phrases = vec!["  ".into()];
        assert!(config.validate().is_err());

        let bad_voice: [fn(&mut VoiceConfig); 10] = [
            |v| v.pause_hotkey = "ctrl+shift+space".into(),
            |v| v.call_apps = vec![r"C:\discord.exe".into()],
            |v| v.call_apps = vec!["app".into(); 21],
            |v| v.tts_voice = "af_heart".into(),
            |v| v.tts_engine = "piper".into(),
            |v| v.tts_speed = 3.0,
            |v| v.conversation_secs = 90,
            |v| v.stt_model = "large-v9".into(),
            |v| v.wake_model = String::new(),
            |v| v.hotkey = " ".into(),
        ];
        for change in bad_voice {
            let mut config = Config::default();
            change(&mut config.voice);
            assert!(config.validate().is_err());
        }
    }

    #[test]
    fn agenda_times_and_quiet_hours() {
        let mut config = Config::default();
        assert_eq!(config.agenda.daily_summary, "07:00");
        config.agenda.quiet_start = "22:00".into();
        config.agenda.quiet_end = "07:00".into();
        assert!(config.validate().is_ok());
        assert!(config.agenda.is_quiet(23 * 60));
        assert!(config.agenda.is_quiet(6 * 60 + 59));
        assert!(!config.agenda.is_quiet(7 * 60));
        assert!(!config.agenda.is_quiet(15 * 60));
        config.agenda.quiet_end = "7 am".into();
        assert!(config.validate().is_err());
        let mut config = Config::default();
        config.agenda.google_client_id = "123-abc.apps.googleusercontent.com".into();
        assert!(config.validate().is_ok());
        config.agenda.google_client_id = "https://evil.example".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn path_guard_blocks_escapes() {
        let root = tempfile::tempdir().unwrap();
        let allowed_dir = root.path().join("permitida");
        let other_dir = root.path().join("otra");
        fs::create_dir_all(&allowed_dir).unwrap();
        fs::create_dir_all(&other_dir).unwrap();
        let inside = allowed_dir.join("nota.txt");
        let outside = other_dir.join("secreto.txt");
        fs::write(&inside, "a").unwrap();
        fs::write(&outside, "b").unwrap();
        let allowed = vec![allowed_dir.clone()];

        assert!(is_path_allowed(&inside, &allowed));
        assert!(!is_path_allowed(&outside, &allowed));
        assert!(!is_path_allowed(
            &allowed_dir.join("..").join("otra").join("secreto.txt"),
            &allowed
        ));
        assert!(!is_path_allowed(
            &allowed_dir.join("no-existe.txt"),
            &allowed
        ));
    }

    #[test]
    fn old_default_wake_phrases_move_to_the_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.voice.wake_phrases = vec!["hey nova".into(), "oye nova".into()];
        config.save(dir.path()).unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.voice.wake_phrases, vec!["activación nova"]);

        config.voice.wake_phrases = vec!["hey nova".into(), "jarvis".into()];
        config.save(dir.path()).unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.voice.wake_phrases, vec!["hey nova", "jarvis"]);
    }
}
