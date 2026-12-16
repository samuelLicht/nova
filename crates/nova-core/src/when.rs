//! Fechas y horas dichas en español.
//!
//! El modelo puede mandar una fecha exacta (`2026-12-18T18:00`) o la frase tal
//! cual la dijo Sam («mañana a las 6», «el viernes a las 7 de la noche»,
//! «en 20 minutos»). Las dos se resuelven aquí con la hora local del equipo,
//! así un modelo pequeño no tiene que hacer cuentas de calendario.

use chrono::{
    DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, Timelike,
    Weekday,
};

use crate::error::{NovaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    pub at: DateTime<FixedOffset>,
    /// Falso si solo se dijo el día («el viernes»).
    pub has_time: bool,
}

fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        out.push(match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            ',' | ';' | '¿' | '?' | '!' | '¡' => ' ',
            c => c,
        });
    }
    out.replace("p. m.", "pm")
        .replace("a. m.", "am")
        .replace("p.m.", "pm")
        .replace("a.m.", "am")
}

fn number(word: &str) -> Option<u32> {
    if let Ok(n) = word.parse() {
        return Some(n);
    }
    const WORDS: [&str; 31] = [
        "cero",
        "una",
        "dos",
        "tres",
        "cuatro",
        "cinco",
        "seis",
        "siete",
        "ocho",
        "nueve",
        "diez",
        "once",
        "doce",
        "trece",
        "catorce",
        "quince",
        "dieciseis",
        "diecisiete",
        "dieciocho",
        "diecinueve",
        "veinte",
        "veintiuno",
        "veintidos",
        "veintitres",
        "veinticuatro",
        "veinticinco",
        "veintiseis",
        "veintisiete",
        "veintiocho",
        "veintinueve",
        "treinta",
    ];
    match word {
        "un" | "uno" => Some(1),
        "media" => None,
        _ => WORDS.iter().position(|w| *w == word).map(|n| n as u32),
    }
}

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("lunes", Weekday::Mon),
    ("martes", Weekday::Tue),
    ("miercoles", Weekday::Wed),
    ("jueves", Weekday::Thu),
    ("viernes", Weekday::Fri),
    ("sabado", Weekday::Sat),
    ("domingo", Weekday::Sun),
];

const MONTHS: [&str; 12] = [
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

/// Parte del día que acompaña a la hora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meridiem {
    Am,
    Pm,
}

fn exact(text: &str, offset: FixedOffset) -> Option<When> {
    let t = text.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(t) {
        return Some(When {
            at: dt.with_timezone(&offset),
            has_time: true,
        });
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(t, fmt) {
            return naive
                .and_local_timezone(offset)
                .single()
                .map(|at| When { at, has_time: true });
        }
    }
    let day = NaiveDate::parse_from_str(t, "%Y-%m-%d").ok()?;
    let at = day.and_time(NaiveTime::from_hms_opt(9, 0, 0)?);
    at.and_local_timezone(offset).single().map(|at| When {
        at,
        has_time: false,
    })
}

/// Si `text` es una fecha exacta (`2026-12-18T13:30`), revisa que el usuario
/// haya dicho ese día en `said`. Los modelos pequeños a veces copian la fecha
/// de un ejemplo: con «hoy a la 1:30» mandaban el 18 de diciembre.
pub fn check_exact_was_said(text: &str, said: &str, when: &When) -> Result<()> {
    if said.trim().is_empty() || exact(text, *when.at.offset()).is_none() {
        return Ok(());
    }
    let day = when.at.day();
    let norm = normalize(said);
    let says_day = norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|w| number(w) == Some(day) || w.parse::<u32>() == Ok(day));
    // También vale si escribió la fecha completa, como 18/12 o 2026-12-18.
    let date = when.at.date_naive();
    let written = [
        date.format("%Y-%m-%d").to_string(),
        date.format("%d/%m").to_string(),
        date.format("%-d/%-m").to_string(),
    ];
    if says_day || written.iter().any(|d| norm.contains(d.as_str())) {
        return Ok(());
    }
    Err(NovaError::Tool(
        "el usuario no dijo esa fecha. Vuelve a llamar la herramienta con la fecha y hora \
         tal como las dijo el usuario (por ejemplo 'hoy a la 1:30'), sin convertirlas"
            .into(),
    ))
}

/// Interpreta una fecha y hora. `now` da el día de hoy y la zona horaria.
pub fn parse_when(text: &str, now: DateTime<FixedOffset>) -> Result<When> {
    parse_when_near(text, now, None)
}

/// Igual que [`parse_when`], pero para cambiar algo que ya estaba en
/// `base`: «mejor a las siete» deja el mismo día y, si no se dice mañana o
/// tarde, escoge la hora más cercana a la que ya tenía.
pub fn parse_when_near(
    text: &str,
    now: DateTime<FixedOffset>,
    base: Option<DateTime<FixedOffset>>,
) -> Result<When> {
    let offset = *now.offset();
    if let Some(w) = exact(text, offset) {
        return Ok(w);
    }
    let unknown = || {
        NovaError::Tool(format!(
            "no entendí la fecha «{text}»; pásala con las palabras del usuario, por ejemplo 'mañana a las 6 pm'"
        ))
    };
    let norm = normalize(text);
    let words: Vec<&str> = norm.split_whitespace().collect();
    if words.is_empty() {
        return Err(unknown());
    }

    // «en 20 minutos», «dentro de 2 horas».
    if let Some(i) = words.iter().position(|w| *w == "en" || *w == "dentro") {
        let rest = &words[i + 1..];
        let rest = if rest.first() == Some(&"de") {
            &rest[1..]
        } else {
            rest
        };
        if let Some(d) = parse_duration_words(rest) {
            return Ok(When {
                at: now + d,
                has_time: true,
            });
        }
    }

    let today = now.date_naive();
    let mut day: Option<NaiveDate> = None;
    let mut explicit_day = false;

    // Día relativo. «mañana» como día solo si no viene tras «de la».
    for (i, w) in words.iter().enumerate() {
        let after_de_la = i >= 2 && words[i - 1] == "la" && words[i - 2] == "de";
        match *w {
            "hoy" => {
                day = Some(today);
                explicit_day = true;
            }
            "pasado" if words.get(i + 1) == Some(&"manana") => {
                day = Some(today + Duration::days(2));
                explicit_day = true;
            }
            "manana" if !after_de_la && !(i >= 1 && words[i - 1] == "pasado") && day.is_none() => {
                day = Some(today + Duration::days(1));
                explicit_day = true;
            }
            _ => {}
        }
    }

    // Día de la semana.
    let next_week = words
        .iter()
        .any(|w| *w == "proximo" || *w == "proxima" || *w == "siguiente");
    if day.is_none() {
        if let Some((_, wd)) = WEEKDAYS.iter().find(|(name, _)| words.contains(name)) {
            let mut ahead =
                (wd.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7;
            if next_week && ahead == 0 {
                ahead = 7;
            }
            day = Some(today + Duration::days(i64::from(ahead)));
            explicit_day = true;
        }
    }

    // «15 de enero», «el 15», «15/01».
    if day.is_none() {
        for (i, w) in words.iter().enumerate() {
            if let Some((d, m)) = w.split_once('/') {
                if let (Ok(d), Ok(m)) = (
                    d.parse::<u32>(),
                    m.split('/').next().unwrap_or("").parse::<u32>(),
                ) {
                    day = month_day(today, m, d);
                    explicit_day = day.is_some();
                    break;
                }
            }
            if let Some(m) = MONTHS.iter().position(|m| m == w) {
                let d = i
                    .checked_sub(2)
                    .filter(|_| words[i - 1] == "de")
                    .and_then(|j| number(words[j]))
                    .unwrap_or(1);
                day = month_day(today, m as u32 + 1, d);
                explicit_day = day.is_some();
                break;
            }
        }
        if day.is_none() {
            if let Some(i) = words.iter().position(|w| *w == "el") {
                if let Some(d) = words.get(i + 1).and_then(|w| number(w)) {
                    if (1..=31).contains(&d) && words.get(i + 2) != Some(&"de") {
                        let mut m = today.month();
                        let mut y = today.year();
                        if d < today.day() {
                            m += 1;
                            if m == 13 {
                                m = 1;
                                y += 1;
                            }
                        }
                        day = NaiveDate::from_ymd_opt(y, m, d);
                        explicit_day = day.is_some();
                    }
                }
            }
        }
    }

    let time = parse_time(&words);
    if time.is_none() && !explicit_day {
        return Err(unknown());
    }

    let Some((hour, minute, meridiem)) = time else {
        let at = day
            .unwrap_or(today)
            .and_time(NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        return Ok(When {
            at: at.and_local_timezone(offset).single().ok_or_else(unknown)?,
            has_time: false,
        });
    };

    let build = |d: NaiveDate, h: u32| -> Option<DateTime<FixedOffset>> {
        d.and_time(NaiveTime::from_hms_opt(h, minute, 0)?)
            .and_local_timezone(offset)
            .single()
    };
    let hour24 = |h: u32, m: Option<Meridiem>| match m {
        Some(Meridiem::Pm) if h < 12 => h + 12,
        Some(Meridiem::Am) if h == 12 => 0,
        _ => h,
    };

    if let (None, Some(b), false) = (day, base, explicit_day) {
        let d = b.with_timezone(&offset).date_naive();
        let at = match meridiem {
            Some(m) => build(d, hour24(hour, Some(m))),
            None if hour < 12 => [build(d, hour), build(d, hour + 12)]
                .into_iter()
                .flatten()
                .min_by_key(|t| (*t - b).num_minutes().abs()),
            None => build(d, hour),
        };
        return Ok(When {
            at: at.ok_or_else(unknown)?,
            has_time: true,
        });
    }

    if let (Some(d), Some(b), None, true) = (day, base, meridiem, hour < 12) {
        let base_minutes =
            i64::from(b.with_timezone(&offset).time().num_seconds_from_midnight() / 60);
        let h = [hour, hour + 12]
            .into_iter()
            .min_by_key(|h| (i64::from(h * 60 + minute) - base_minutes).abs())
            .unwrap_or(hour);
        return Ok(When {
            at: build(d, h).ok_or_else(unknown)?,
            has_time: true,
        });
    }

    let at = match (day, meridiem) {
        (Some(d), Some(m)) => build(d, hour24(hour, Some(m))),
        // Sin «de la tarde»: de 1 a 6 se entiende de la tarde.
        (Some(d), None) if (1..=6).contains(&hour) => build(d, hour + 12),
        (Some(d), None) => build(d, hour),
        (None, Some(m)) => {
            let first = build(today, hour24(hour, Some(m)));
            match first {
                Some(t) if t > now => Some(t),
                _ => build(today + Duration::days(1), hour24(hour, Some(m))),
            }
        }
        (None, None) => {
            // La próxima vez que sea esa hora: hoy o mañana, de mañana o de tarde.
            let mut options = vec![build(today, hour)];
            if hour < 12 {
                options.push(build(today, hour + 12));
            }
            options.push(build(today + Duration::days(1), hour));
            options.into_iter().flatten().find(|t| *t > now)
        }
    };
    Ok(When {
        at: at.ok_or_else(unknown)?,
        has_time: true,
    })
}

fn month_day(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    let this = NaiveDate::from_ymd_opt(today.year(), month, day)?;
    if this < today {
        NaiveDate::from_ymd_opt(today.year() + 1, month, day)
    } else {
        Some(this)
    }
}

fn parse_time(words: &[&str]) -> Option<(u32, u32, Option<Meridiem>)> {
    let meridiem = {
        let joined = words.join(" ");
        if joined.contains("de la tarde") || joined.contains("de la noche") || words.contains(&"pm")
        {
            Some(Meridiem::Pm)
        } else if joined.contains("de la manana")
            || joined.contains("de la madrugada")
            || words.contains(&"am")
        {
            Some(Meridiem::Am)
        } else {
            None
        }
    };
    if words.contains(&"mediodia") {
        return Some((12, 0, None));
    }
    if words.contains(&"medianoche") {
        return Some((0, 0, None));
    }

    // Busca la hora: «a las 6», «6:30», «18h», «6pm».
    let mut found: Option<(usize, u32, u32)> = None;
    for (i, w) in words.iter().enumerate() {
        let w = w
            .trim_end_matches("pm")
            .trim_end_matches("am")
            .trim_end_matches('h');
        if let Some((h, m)) = w.split_once(':') {
            if let (Ok(h), Ok(m)) = (h.parse::<u32>(), m.parse::<u32>()) {
                if h < 24 && m < 60 {
                    found = Some((i, h, m));
                    break;
                }
            }
        }
        let prev = i.checked_sub(1).map(|j| words[j]);
        let after_las = matches!(prev, Some("las" | "la"));
        let has_suffix =
            words[i].ends_with("pm") || words[i].ends_with("am") || words[i].ends_with('h');
        let next_meridiem = matches!(words.get(i + 1), Some(&"pm" | &"am"))
            || (words.get(i + 1) == Some(&"de") && words.get(i + 2) == Some(&"la"));
        if after_las || has_suffix || next_meridiem {
            if let Some(h) = number(w).filter(|h| *h < 24) {
                found = Some((i, h, 0));
                break;
            }
        }
    }
    let (i, hour, mut minute) = found?;
    // «y media», «y cuarto», «y 15», «menos cuarto».
    match (words.get(i + 1), words.get(i + 2)) {
        (Some(&"y"), Some(&"media")) => minute = 30,
        (Some(&"y"), Some(&"cuarto")) => minute = 15,
        (Some(&"y"), Some(n)) => {
            if let Some(m) = number(n).filter(|m| *m < 60) {
                minute = m;
            }
        }
        (Some(&"menos"), Some(&"cuarto")) => {
            return Some(((hour + 23) % 24, 45, meridiem));
        }
        _ => {}
    }
    Some((hour, minute, meridiem))
}

fn parse_duration_words(words: &[&str]) -> Option<Duration> {
    let mut total = Duration::zero();
    let mut pending: Option<i64> = None;
    let mut any = false;
    for w in words {
        let unit = |s: &str| -> Option<i64> {
            match s {
                "segundo" | "segundos" | "s" => Some(1),
                "minuto" | "minutos" | "min" | "mins" | "m" => Some(60),
                "hora" | "horas" | "h" => Some(3600),
                "dia" | "dias" => Some(86_400),
                "semana" | "semanas" => Some(604_800),
                _ => None,
            }
        };
        // «1h30», «90min», «2h».
        if let Some(pos) = w.find(|c: char| c.is_alphabetic()) {
            let (num, rest) = w.split_at(pos);
            if let (Ok(n), Some(u)) = (
                num.parse::<i64>(),
                unit(rest.trim_end_matches(|c: char| c.is_ascii_digit())),
            ) {
                total += Duration::seconds(n * u);
                any = true;
                if u == 3600 {
                    let tail: String = rest.chars().filter(char::is_ascii_digit).collect();
                    if let Ok(m) = tail.parse::<i64>() {
                        total += Duration::minutes(m);
                    }
                }
                continue;
            }
        }
        if let Some(n) = number(w) {
            pending = Some(i64::from(n));
            continue;
        }
        if let Some(u) = unit(w) {
            total += Duration::seconds(pending.take().unwrap_or(1) * u);
            any = true;
            continue;
        }
        if *w == "media" && any {
            // «hora y media»
            total += Duration::minutes(30);
        }
    }
    if let (Some(n), false, 1) = (pending, any, words.len()) {
        // Un número solo se entiende como minutos.
        return Some(Duration::minutes(n));
    }
    (any && total > Duration::zero()).then_some(total)
}

/// «30 minutos», «hora y media», «1h30», «90». Máximo una semana.
pub fn parse_duration(text: &str) -> Result<Duration> {
    let norm = normalize(text);
    let words: Vec<&str> = norm.split_whitespace().collect();
    parse_duration_words(&words)
        .filter(|d| *d <= Duration::weeks(1))
        .ok_or_else(|| NovaError::Tool(format!("no entendí la duración «{text}»")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Martes 15 de diciembre de 2026, 3:00 p. m. en Bogotá.
    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-12-15T15:00:00-05:00").unwrap()
    }

    fn check(model_text: &str, said: &str) -> bool {
        let parsed = parse_when(model_text, now()).unwrap();
        check_exact_was_said(model_text, said, &parsed).is_ok()
    }

    #[test]
    fn exact_dates_must_come_from_the_user() {
        // El modelo copió una fecha que nadie dijo.
        assert!(!check(
            "2026-12-18T18:00",
            "agenda reunión prueba hoy a la 1:30"
        ));
        // Las palabras del usuario siempre pasan.
        assert!(check(
            "hoy a la 1:30",
            "agenda reunión prueba hoy a la 1:30"
        ));
        // Si el usuario dijo el día, la fecha exacta vale.
        assert!(check("2026-12-18T18:00", "agéndame el 18 a las 6 pm"));
        assert!(check("2026-12-18T18:00", "ponlo el dieciocho a las seis"));
        assert!(check("2026-12-18T18:00", "cita el 18/12 a las 6"));
        // Sin texto del usuario (rutinas) no se revisa.
        assert!(check("2026-12-18T18:00", ""));
    }

    fn at(text: &str) -> String {
        parse_when(text, now())
            .unwrap()
            .at
            .format("%Y-%m-%d %H:%M")
            .to_string()
    }

    #[test]
    fn exact_dates_pass_through() {
        assert_eq!(at("2026-12-18T18:00"), "2026-12-18 18:00");
        assert_eq!(at("2026-12-18T23:00:00Z"), "2026-12-18 18:00");
        let only_day = parse_when("2026-12-20", now()).unwrap();
        assert!(!only_day.has_time);
    }

    #[test]
    fn relative_days_and_times() {
        assert_eq!(at("mañana a las 6"), "2026-12-16 18:00");
        assert_eq!(at("mañana a las 7 de la mañana"), "2026-12-16 07:00");
        assert_eq!(at("hoy a las 8 de la noche"), "2026-12-15 20:00");
        assert_eq!(at("pasado mañana a las 10:30"), "2026-12-17 10:30");
        assert_eq!(at("el viernes a las 7 pm"), "2026-12-18 19:00");
        assert_eq!(at("el próximo martes a las 9"), "2026-12-22 09:00");
        assert_eq!(at("el 3 de enero a las 4 y media"), "2027-01-03 16:30");
        assert_eq!(
            at("mañana a las seis y cuarto de la tarde"),
            "2026-12-16 18:15"
        );
        assert_eq!(at("mañana a mediodía"), "2026-12-16 12:00");
    }

    #[test]
    fn a_bare_time_means_the_next_one() {
        // Son las 3 p. m.: «a las 7» es esta noche; «a las 2» es mañana a las 2 a. m.
        assert_eq!(at("a las 7"), "2026-12-15 19:00");
        assert_eq!(at("a las 18:30"), "2026-12-15 18:30");
        assert_eq!(at("6pm"), "2026-12-15 18:00");
        assert_eq!(at("a las 9 de la mañana"), "2026-12-16 09:00");
    }

    #[test]
    fn in_some_minutes() {
        assert_eq!(at("en 20 minutos"), "2026-12-15 15:20");
        assert_eq!(at("dentro de 2 horas"), "2026-12-15 17:00");
        assert_eq!(at("en una hora y media"), "2026-12-15 16:30");
    }

    #[test]
    fn changing_only_the_time_keeps_the_day() {
        let base = DateTime::parse_from_rfc3339("2026-12-18T18:00:00-05:00").unwrap();
        let near = |t: &str| {
            parse_when_near(t, now(), Some(base))
                .unwrap()
                .at
                .format("%Y-%m-%d %H:%M")
                .to_string()
        };
        assert_eq!(near("mejor a las siete"), "2026-12-18 19:00");
        assert_eq!(near("a las 9 de la mañana"), "2026-12-18 09:00");
        assert_eq!(near("mejor el sábado a las 7"), "2026-12-19 19:00");
    }

    #[test]
    fn day_without_time_is_flagged() {
        let w = parse_when("el sábado", now()).unwrap();
        assert!(!w.has_time);
        assert_eq!(w.at.format("%Y-%m-%d").to_string(), "2026-12-19");
    }

    #[test]
    fn rejects_nonsense() {
        assert!(parse_when("cuando pueda", now()).is_err());
        assert!(parse_when("", now()).is_err());
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("30 minutos").unwrap(), Duration::minutes(30));
        assert_eq!(
            parse_duration("una hora y media").unwrap(),
            Duration::minutes(90)
        );
        assert_eq!(parse_duration("1h30").unwrap(), Duration::minutes(90));
        assert_eq!(parse_duration("90").unwrap(), Duration::minutes(90));
        assert_eq!(parse_duration("2 horas").unwrap(), Duration::hours(2));
        assert!(parse_duration("un rato").is_err());
        assert!(parse_duration("30 semanas").is_err());
    }
}
