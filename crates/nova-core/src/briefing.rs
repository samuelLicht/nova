//! El resumen de la mañana y el clima.
//!
//! El clima viene de Open-Meteo: gratis, sin cuenta ni clave, para uso no
//! comercial (datos con licencia CC BY 4.0). Solo se manda el nombre de la
//! ciudad y sus coordenadas; nada del usuario.

use chrono::{DateTime, Datelike, FixedOffset, Timelike};
use serde_json::{Map, Value};

use crate::agenda::{short_time, Agenda};
use crate::db::Database;
use crate::error::{NovaError, Result};
use crate::tools::{Param, ParamKind, Risk, ToolContext, ToolOutcome, ToolSpec, DAYS, MONTHS};

const GEOCODING_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";

/// El clima de hoy en un lugar.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub place: String,
    pub now_c: f64,
    pub max_c: f64,
    pub min_c: f64,
    /// Probabilidad de lluvia más alta del día, si la hay.
    pub rain_pct: Option<u8>,
    /// Cómo está el cielo ahora, en palabras.
    pub sky: String,
}

impl Weather {
    /// «En Tunja hay 13 °C y está nublado. Hoy va de 7 a 18 °C, con 40 % de
    /// probabilidad de lluvia.»
    pub fn sentence(&self) -> String {
        let mut text = format!(
            "En {} hay {} °C y {}. Hoy va de {} a {} °C",
            self.place,
            self.now_c.round(),
            self.sky,
            self.min_c.round(),
            self.max_c.round()
        );
        match self.rain_pct {
            Some(p) if p >= 20 => text.push_str(&format!(", con {p} % de probabilidad de lluvia")),
            _ => text.push_str(", sin lluvia a la vista"),
        }
        text.push('.');
        if self.rain_pct.is_some_and(|p| p >= 50) {
            text.push_str(" Mejor lleva paraguas.");
        }
        text
    }
}

/// De dónde sale el clima. La app usa [`OpenMeteo`]; las pruebas, uno falso.
pub trait WeatherSource: Send + Sync {
    /// La ciudad del usuario, para cuando no se nombra otra.
    fn home(&self) -> &str;
    fn today(&self, city: &str) -> Result<Weather>;
}

pub struct OpenMeteo {
    home: String,
    agent: ureq::Agent,
}

impl OpenMeteo {
    pub fn new(home: &str) -> Self {
        Self {
            home: home.trim().to_string(),
            agent: crate::google::agent(),
        }
    }

    fn get(&self, url: &str, query: &[(&str, String)]) -> Result<Value> {
        let mut request = self.agent.get(url);
        for (key, value) in query {
            request = request.query(key, value);
        }
        let mut response = request
            .call()
            .map_err(|e| NovaError::Tool(format!("no pude revisar el clima: {e}")))?;
        let status = response.status().as_u16();
        let body: Value = response
            .body_mut()
            .read_json()
            .map_err(|e| NovaError::Tool(format!("el servicio del clima respondió raro: {e}")))?;
        if status != 200 {
            let reason = body["reason"].as_str().unwrap_or("sin detalle");
            return Err(NovaError::Tool(format!(
                "el servicio del clima respondió {status}: {reason}"
            )));
        }
        Ok(body)
    }
}

impl WeatherSource for OpenMeteo {
    fn home(&self) -> &str {
        &self.home
    }

    fn today(&self, city: &str) -> Result<Weather> {
        let places = self.get(
            GEOCODING_URL,
            &[
                ("name", city.trim().to_string()),
                ("count", "1".into()),
                ("language", "es".into()),
                ("format", "json".into()),
            ],
        )?;
        let (place, lat, lon) = parse_place(&places)
            .ok_or_else(|| NovaError::Tool(format!("no encontré la ciudad «{}»", city.trim())))?;
        let forecast = self.get(
            FORECAST_URL,
            &[
                ("latitude", lat.to_string()),
                ("longitude", lon.to_string()),
                ("current", "temperature_2m,weather_code".into()),
                (
                    "daily",
                    "temperature_2m_max,temperature_2m_min,precipitation_probability_max".into(),
                ),
                ("timezone", "auto".into()),
                ("forecast_days", "1".into()),
            ],
        )?;
        parse_forecast(&place, &forecast)
            .ok_or_else(|| NovaError::Tool("el servicio del clima no trajo el pronóstico".into()))
    }
}

fn parse_place(body: &Value) -> Option<(String, f64, f64)> {
    let first = body["results"].get(0)?;
    Some((
        first["name"].as_str()?.to_string(),
        first["latitude"].as_f64()?,
        first["longitude"].as_f64()?,
    ))
}

fn parse_forecast(place: &str, body: &Value) -> Option<Weather> {
    let daily = &body["daily"];
    let first = |key: &str| daily[key].get(0).and_then(Value::as_f64);
    Some(Weather {
        place: place.to_string(),
        now_c: body["current"]["temperature_2m"].as_f64()?,
        max_c: first("temperature_2m_max")?,
        min_c: first("temperature_2m_min")?,
        rain_pct: first("precipitation_probability_max").map(|p| p.clamp(0.0, 100.0) as u8),
        sky: sky(body["current"]["weather_code"].as_i64().unwrap_or(-1)).to_string(),
    })
}

/// Los códigos del tiempo de la OMM (WMO) en palabras.
fn sky(code: i64) -> &'static str {
    match code {
        0 => "está despejado",
        1 => "está casi despejado",
        2 => "está parcialmente nublado",
        3 => "está nublado",
        45 | 48 => "hay niebla",
        51 | 53 | 55 | 56 | 57 => "está lloviznando",
        61 | 63 | 80 | 81 => "está lloviendo",
        65 | 82 => "está lloviendo fuerte",
        66 | 67 => "cae lluvia helada",
        71 | 73 | 75 | 77 | 85 | 86 => "está nevando",
        95 | 96 | 99 => "hay tormenta",
        _ => "el cielo está variable",
    }
}

fn join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} y {last}", init.join(", ")),
    }
}

/// El resumen del día para decirlo en voz alta: saludo, fecha, agenda,
/// recordatorios, tareas y clima.
pub fn compose(
    db: &Database,
    now: DateTime<FixedOffset>,
    nickname: &str,
    weather: Option<&Weather>,
) -> Result<String> {
    let agenda = Agenda::new(db, *now.offset());
    let hello = match now.hour() {
        0..=11 => "Buenos días",
        12..=18 => "Buenas tardes",
        _ => "Buenas noches",
    };
    let mut parts = vec![match nickname.trim() {
        "" => format!("{hello}."),
        name => format!("{hello}, {name}."),
    }];
    parts.push(format!(
        "Hoy es {} {} de {}.",
        DAYS[now.weekday().num_days_from_monday() as usize],
        now.day(),
        MONTHS[now.month0() as usize]
    ));

    let end_of_day = now
        .with_hour(23)
        .and_then(|t| t.with_minute(59))
        .unwrap_or(now);
    let events: Vec<String> = agenda
        .occurrences(now, end_of_day)?
        .into_iter()
        .map(|o| {
            if o.start <= now {
                format!("{} (ya empezó)", o.title)
            } else {
                format!("{} a las {}", o.title, short_time(o.start))
            }
        })
        .collect();
    parts.push(if events.is_empty() {
        "No tienes nada más en la agenda hoy.".to_string()
    } else {
        format!("En tu agenda: {}.", join(&events))
    });

    let reminders: Vec<String> = agenda
        .pending_reminders()?
        .into_iter()
        .filter_map(|r| {
            let next = r.next?;
            (next >= now && next <= end_of_day)
                .then(|| format!("{} a las {}", r.text, short_time(next)))
        })
        .take(5)
        .collect();
    if !reminders.is_empty() {
        parts.push(format!("Te recuerdo {}.", join(&reminders)));
    }

    let today = now.date_naive();
    let tasks: Vec<String> = agenda
        .open_tasks()?
        .into_iter()
        .filter(|t| t.due_on.is_some_and(|d| d <= today))
        .map(|t| t.title)
        .collect();
    match tasks.len() {
        0 => {}
        1 => parts.push(format!("Tienes una tarea para hoy: {}.", tasks[0])),
        n if n <= 4 => parts.push(format!("Tienes {n} tareas para hoy: {}.", join(&tasks))),
        n => parts.push(format!(
            "Tienes {n} tareas para hoy; las primeras son {}.",
            join(&tasks[..3])
        )),
    }

    if let Some(weather) = weather {
        parts.push(weather.sentence());
    }
    Ok(parts.join(" "))
}

pub(crate) static DAY_TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "clima",
        label: "Clima",
        description: "El clima de hoy: temperatura ahora, mínima y máxima, y si va a llover. \
                      Sin ciudad usa la del usuario.",
        risk: Risk::Lectura,
        params: &[Param {
            name: "ciudad",
            description: "La ciudad que nombra el usuario; vacío para la suya.",
            kind: ParamKind::Text,
            required: false,
        }],
    },
    ToolSpec {
        name: "resumen_dia",
        label: "Resumen del día",
        description: "Lo que tiene hoy el usuario: agenda, recordatorios, tareas que vencen y el \
                      clima. Úsala para «¿qué tengo hoy?» o «dame el resumen del día».",
        risk: Risk::Lectura,
        params: &[],
    },
];

pub(crate) fn execute(
    name: &str,
    args: &Map<String, Value>,
    ctx: &ToolContext,
) -> Option<Result<ToolOutcome>> {
    let result = match name {
        "clima" => clima(
            args.get("ciudad")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            ctx,
        ),
        "resumen_dia" => resumen(ctx),
        _ => return None,
    };
    Some(result)
}

fn clima(ciudad: &str, ctx: &ToolContext) -> Result<ToolOutcome> {
    let source = ctx
        .weather
        .ok_or_else(|| NovaError::Tool("ahora no puedo revisar el clima".into()))?;
    let city = match ciudad.trim() {
        "" => source.home(),
        c => c,
    };
    if city.is_empty() {
        return Err(NovaError::Tool(
            "no sé de qué ciudad; pregúntale al usuario o que la ponga en Automatizaciones".into(),
        ));
    }
    let weather = source.today(city)?;
    Ok(ToolOutcome::ok(
        format!("Clima en {}", weather.place),
        weather.sentence(),
    ))
}

fn resumen(ctx: &ToolContext) -> Result<ToolOutcome> {
    let db = ctx
        .db
        .ok_or_else(|| NovaError::Tool("la agenda no está disponible".into()))?;
    let mut note = String::new();
    let weather = match ctx.weather {
        Some(source) if !source.home().is_empty() => match source.today(source.home()) {
            Ok(w) => Some(w),
            Err(e) => {
                note = format!(" (No pude ver el clima: {e}.)");
                None
            }
        },
        _ => None,
    };
    let text = compose(db, ctx.host.now(), "", weather.as_ref())?;
    // El saludo lo pone el modelo a su manera.
    let body = text.split_once(". ").map(|(_, rest)| rest).unwrap_or(&text);
    Ok(ToolOutcome::ok("Resumen del día", format!("{body}{note}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agenda::NewEvent;
    use chrono::{Duration as Span, TimeZone};
    use serde_json::json;

    fn tz() -> FixedOffset {
        FixedOffset::west_opt(5 * 3600).unwrap()
    }

    fn sunny() -> Weather {
        Weather {
            place: "Tunja".into(),
            now_c: 12.6,
            max_c: 18.2,
            min_c: 6.8,
            rain_pct: Some(60),
            sky: "está nublado".into(),
        }
    }

    #[test]
    fn reads_open_meteo_answers() {
        let places = json!({ "results": [{ "name": "Tunja", "latitude": 5.53528, "longitude": -73.36778, "country": "Colombia" }] });
        assert_eq!(
            parse_place(&places),
            Some(("Tunja".into(), 5.53528, -73.36778))
        );
        assert_eq!(parse_place(&json!({})), None);
        let forecast = json!({
            "current": { "time": "2026-12-16T07:00", "temperature_2m": 12.6, "weather_code": 3 },
            "daily": {
                "time": ["2026-12-16"],
                "temperature_2m_max": [18.2],
                "temperature_2m_min": [6.8],
                "precipitation_probability_max": [60]
            }
        });
        assert_eq!(parse_forecast("Tunja", &forecast), Some(sunny()));
        assert_eq!(parse_forecast("Tunja", &json!({ "current": {} })), None);
    }

    #[test]
    fn weather_reads_well_aloud() {
        assert_eq!(
            sunny().sentence(),
            "En Tunja hay 13 °C y está nublado. Hoy va de 7 a 18 °C, con 60 % de probabilidad \
             de lluvia. Mejor lleva paraguas."
        );
        let dry = Weather {
            rain_pct: Some(5),
            ..sunny()
        };
        assert!(dry.sentence().ends_with("sin lluvia a la vista."));
    }

    #[test]
    fn morning_summary_tells_the_day() {
        let db = Database::open_in_memory().unwrap();
        let agenda = Agenda::new(&db, tz());
        let now = tz().with_ymd_and_hms(2026, 12, 16, 7, 0, 0).unwrap();
        let start = tz().with_ymd_and_hms(2026, 12, 16, 15, 0, 0).unwrap();
        agenda
            .create_event(NewEvent {
                title: "reunión de prácticas".into(),
                start,
                end: start + Span::hours(1),
                rule: None,
                remind_min: None,
                priority: "normal".into(),
            })
            .unwrap();
        agenda
            .create_reminder("tomar agua", now + Span::hours(3), None, "normal")
            .unwrap();
        agenda
            .create_task("enviar informe", "normal", Some(now.date_naive()))
            .unwrap();
        let tomorrow = start + Span::days(1);
        agenda
            .create_event(NewEvent {
                title: "dentista".into(),
                start: tomorrow,
                end: tomorrow + Span::hours(1),
                rule: None,
                remind_min: None,
                priority: "normal".into(),
            })
            .unwrap();
        let text = compose(&db, now, "Sam", Some(&sunny())).unwrap();
        assert!(text.starts_with("Buenos días, Sam. Hoy es miércoles 16 de diciembre."));
        assert!(text.contains("reunión de prácticas a las 3:00 p. m."));
        assert!(!text.contains("dentista"));
        assert!(text.contains("Te recuerdo tomar agua a las 10:00 a. m."));
        assert!(text.contains("Tienes una tarea para hoy: enviar informe."));
        assert!(text.ends_with("Mejor lleva paraguas."));

        let empty = Database::open_in_memory().unwrap();
        let quiet = compose(&empty, now, "", None).unwrap();
        assert_eq!(
            quiet,
            "Buenos días. Hoy es miércoles 16 de diciembre. No tienes nada más en la agenda hoy."
        );
    }
}
