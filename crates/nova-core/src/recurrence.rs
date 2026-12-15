//! Repeticiones de eventos y recordatorios.
//!
//! Se guardan como una regla RRULE (RFC 5545) reducida, la misma que entiende
//! Google Calendar: `FREQ=DAILY` o `FREQ=WEEKLY`, con `INTERVAL`, `BYDAY`,
//! `COUNT` y `UNTIL`. Las fechas se repiten en la hora local de Sam, así el
//! gimnasio de las seis sigue a las seis aunque cambie la semana.

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveDateTime, Weekday};

use crate::error::{NovaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: u32,
    /// Días de la semana; vacío = el mismo día del primer evento.
    pub by_day: Vec<Weekday>,
    pub count: Option<u32>,
    /// Último día en que puede caer, incluido.
    pub until: Option<NaiveDate>,
}

const DAYS: [(Weekday, &str); 7] = [
    (Weekday::Mon, "MO"),
    (Weekday::Tue, "TU"),
    (Weekday::Wed, "WE"),
    (Weekday::Thu, "TH"),
    (Weekday::Fri, "FR"),
    (Weekday::Sat, "SA"),
    (Weekday::Sun, "SU"),
];

/// Cuántos días se recorren como máximo al buscar repeticiones.
const MAX_SCAN_DAYS: i64 = 366 * 3;

impl Rule {
    pub fn parse(text: &str) -> Result<Self> {
        let bad = |why: &str| NovaError::Tool(format!("repetición no válida ({why})"));
        let text = text.trim().trim_start_matches("RRULE:");
        let mut freq = None;
        let mut rule = Rule {
            freq: Freq::Daily,
            interval: 1,
            by_day: Vec::new(),
            count: None,
            until: None,
        };
        for part in text.split(';').filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once('=').ok_or_else(|| bad(part))?;
            match key.to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match value.to_ascii_uppercase().as_str() {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        other => return Err(bad(other)),
                    })
                }
                "INTERVAL" => {
                    rule.interval = value
                        .parse()
                        .ok()
                        .filter(|n| (1..=52).contains(n))
                        .ok_or_else(|| bad("INTERVAL"))?
                }
                "BYDAY" => {
                    for code in value.split(',') {
                        let day = DAYS
                            .iter()
                            .find(|(_, c)| c.eq_ignore_ascii_case(code.trim()))
                            .map(|(d, _)| *d)
                            .ok_or_else(|| bad(code))?;
                        if !rule.by_day.contains(&day) {
                            rule.by_day.push(day);
                        }
                    }
                }
                "COUNT" => {
                    rule.count = Some(
                        value
                            .parse()
                            .ok()
                            .filter(|n| (1..=1000).contains(n))
                            .ok_or_else(|| bad("COUNT"))?,
                    )
                }
                "UNTIL" => {
                    let day = value.get(..8).ok_or_else(|| bad("UNTIL"))?;
                    rule.until =
                        Some(NaiveDate::parse_from_str(day, "%Y%m%d").map_err(|_| bad("UNTIL"))?)
                }
                other => return Err(bad(other)),
            }
        }
        rule.freq = freq.ok_or_else(|| bad("falta FREQ"))?;
        rule.by_day.sort_by_key(Weekday::num_days_from_monday);
        Ok(rule)
    }

    pub fn to_rrule(&self) -> String {
        let mut parts = vec![format!(
            "FREQ={}",
            match self.freq {
                Freq::Daily => "DAILY",
                Freq::Weekly => "WEEKLY",
            }
        )];
        if self.interval > 1 {
            parts.push(format!("INTERVAL={}", self.interval));
        }
        if !self.by_day.is_empty() {
            let codes: Vec<&str> = self
                .by_day
                .iter()
                .map(|d| DAYS.iter().find(|(x, _)| x == d).map(|(_, c)| *c).unwrap())
                .collect();
            parts.push(format!("BYDAY={}", codes.join(",")));
        }
        if let Some(n) = self.count {
            parts.push(format!("COUNT={n}"));
        }
        if let Some(day) = self.until {
            parts.push(format!("UNTIL={}T235959Z", day.format("%Y%m%d")));
        }
        parts.join(";")
    }

    fn matches(&self, anchor: NaiveDate, day: NaiveDate) -> bool {
        let days = (day - anchor).num_days();
        if days < 0 {
            return false;
        }
        let weekday_ok = |d: NaiveDate| {
            if self.by_day.is_empty() {
                self.freq == Freq::Daily || d.weekday() == anchor.weekday()
            } else {
                self.by_day.contains(&d.weekday())
            }
        };
        match self.freq {
            Freq::Daily => days % i64::from(self.interval) == 0 && weekday_ok(day),
            Freq::Weekly => {
                let week =
                    |d: NaiveDate| d.num_days_from_ce() - d.weekday().num_days_from_monday() as i32;
                let weeks = i64::from(week(day) - week(anchor)) / 7;
                weeks % i64::from(self.interval) == 0 && weekday_ok(day)
            }
        }
    }

    /// Repeticiones que empiezan en `[from, to)`, en orden. La primera es `anchor`.
    pub fn between(
        &self,
        anchor: DateTime<FixedOffset>,
        from: DateTime<FixedOffset>,
        to: DateTime<FixedOffset>,
    ) -> Vec<DateTime<FixedOffset>> {
        let mut out = Vec::new();
        self.walk(anchor, |when| {
            if when >= to {
                return false;
            }
            if when >= from {
                out.push(when);
            }
            true
        });
        out
    }

    /// La primera repetición estrictamente después de `after`.
    pub fn next_after(
        &self,
        anchor: DateTime<FixedOffset>,
        after: DateTime<FixedOffset>,
    ) -> Option<DateTime<FixedOffset>> {
        let mut found = None;
        self.walk(anchor, |when| {
            if when > after {
                found = Some(when);
                return false;
            }
            true
        });
        found
    }

    fn walk(
        &self,
        anchor: DateTime<FixedOffset>,
        mut visit: impl FnMut(DateTime<FixedOffset>) -> bool,
    ) {
        let offset = *anchor.offset();
        let start = anchor.naive_local();
        let time = start.time();
        let first = start.date();
        let mut seen = 0u32;
        for i in 0..MAX_SCAN_DAYS {
            let day = first + Duration::days(i);
            if self.until.is_some_and(|u| day > u) {
                return;
            }
            if !self.matches(first, day) {
                continue;
            }
            seen += 1;
            if self.count.is_some_and(|c| seen > c) {
                return;
            }
            let Some(when) = NaiveDateTime::new(day, time)
                .and_local_timezone(offset)
                .single()
            else {
                continue;
            };
            if !visit(when) {
                return;
            }
        }
    }
}

/// Cómo dice el modelo que se repite algo, en palabras sencillas.
pub const REPEAT_OPTIONS: &[&str] = &[
    "no",
    "diario",
    "lunes_a_viernes",
    "fines_de_semana",
    "semanal",
    "dias",
];

/// Convierte la opción de repetición (y los días, si es `dias`) en regla.
pub fn from_words(repeat: &str, days: Option<&str>) -> Result<Option<Rule>> {
    let weekly = |by_day: Vec<Weekday>| Rule {
        freq: Freq::Weekly,
        interval: 1,
        by_day,
        count: None,
        until: None,
    };
    Ok(match repeat {
        "" | "no" => None,
        "diario" => Some(Rule {
            freq: Freq::Daily,
            ..weekly(Vec::new())
        }),
        "lunes_a_viernes" => Some(weekly(vec![
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
        ])),
        "fines_de_semana" => Some(weekly(vec![Weekday::Sat, Weekday::Sun])),
        "semanal" => Some(weekly(Vec::new())),
        "dias" => {
            let list = parse_days(days.unwrap_or_default());
            if list.is_empty() {
                return Err(NovaError::Tool(
                    "con repetir=dias hay que decir qué días, por ejemplo 'lunes, miércoles'"
                        .into(),
                ));
            }
            Some(weekly(list))
        }
        other => return Err(NovaError::Tool(format!("repetición desconocida: {other}"))),
    })
}

/// «lunes, miércoles y viernes» → días de la semana.
pub fn parse_days(text: &str) -> Vec<Weekday> {
    let names = [
        ("lun", Weekday::Mon),
        ("mar", Weekday::Tue),
        ("mie", Weekday::Wed),
        ("jue", Weekday::Thu),
        ("vie", Weekday::Fri),
        ("sab", Weekday::Sat),
        ("dom", Weekday::Sun),
    ];
    let normal: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            c if c.is_alphabetic() => c,
            _ => ' ',
        })
        .collect();
    let mut out = Vec::new();
    for word in normal.split_whitespace() {
        if let Some((_, day)) = names.iter().find(|(p, _)| word.starts_with(p)) {
            if !out.contains(day) {
                out.push(*day);
            }
        }
    }
    out.sort_by_key(Weekday::num_days_from_monday);
    out
}

/// La regla en palabras para la interfaz y para NOVA.
pub fn describe(rule: &Rule) -> String {
    const NAMES: [&str; 7] = [
        "lunes",
        "martes",
        "miércoles",
        "jueves",
        "viernes",
        "sábado",
        "domingo",
    ];
    let days: Vec<&str> = rule
        .by_day
        .iter()
        .map(|d| NAMES[d.num_days_from_monday() as usize])
        .collect();
    let base = match (rule.freq, days.len()) {
        (Freq::Daily, 0) if rule.interval == 1 => "todos los días".to_string(),
        (Freq::Daily, 0) => format!("cada {} días", rule.interval),
        (_, 5) if days == NAMES[..5] => "de lunes a viernes".to_string(),
        (_, 2) if days == NAMES[5..] => "los fines de semana".to_string(),
        (Freq::Weekly, 0) if rule.interval == 1 => "cada semana".to_string(),
        (Freq::Weekly, 0) => format!("cada {} semanas", rule.interval),
        (_, _) => {
            let list = match days.split_last() {
                Some((last, rest)) if !rest.is_empty() => format!("{} y {last}", rest.join(", ")),
                _ => days.join(""),
            };
            format!("los {list}")
        }
    };
    match (rule.count, rule.until) {
        (Some(n), _) => format!("{base}, {n} veces"),
        (_, Some(d)) => format!("{base} hasta el {}", d.format("%d/%m/%Y")),
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(s).unwrap()
    }

    #[test]
    fn parses_and_writes_the_google_subset() {
        let rule = Rule::parse("RRULE:FREQ=WEEKLY;BYDAY=FR,MO,WE;UNTIL=20270131T235959Z").unwrap();
        assert_eq!(rule.by_day, vec![Weekday::Mon, Weekday::Wed, Weekday::Fri]);
        assert_eq!(
            rule.to_rrule(),
            "FREQ=WEEKLY;BYDAY=MO,WE,FR;UNTIL=20270131T235959Z"
        );
        for bad in [
            "FREQ=MONTHLY",
            "BYDAY=MO",
            "FREQ=DAILY;INTERVAL=0",
            "FREQ=DAILY;X=1",
        ] {
            assert!(Rule::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn weekdays_at_six_skip_the_weekend() {
        let rule = from_words("lunes_a_viernes", None).unwrap().unwrap();
        // Viernes 18 de diciembre de 2026 a las seis de la tarde.
        let anchor = at("2026-12-18T18:00:00-05:00");
        let got = rule.between(anchor, anchor, at("2026-12-23T00:00:00-05:00"));
        let days: Vec<u32> = got.iter().map(|d| d.day()).collect();
        assert_eq!(days, vec![18, 21, 22]);
        assert!(got.iter().all(|d| d.format("%H:%M").to_string() == "18:00"));
        assert_eq!(
            rule.next_after(anchor, at("2026-12-18T18:00:00-05:00")),
            Some(at("2026-12-21T18:00:00-05:00"))
        );
    }

    #[test]
    fn count_until_and_intervals_stop_the_series() {
        let anchor = at("2026-12-15T08:00:00-05:00");
        let far = at("2027-12-31T00:00:00-05:00");
        let three = Rule::parse("FREQ=DAILY;COUNT=3").unwrap();
        assert_eq!(three.between(anchor, anchor, far).len(), 3);
        let until = Rule::parse("FREQ=DAILY;UNTIL=20261217").unwrap();
        assert_eq!(until.between(anchor, anchor, far).len(), 3);
        let fortnight = Rule::parse("FREQ=WEEKLY;INTERVAL=2").unwrap();
        let got = fortnight.between(anchor, anchor, at("2027-01-15T00:00:00-05:00"));
        let days: Vec<u32> = got.iter().map(|d| d.day()).collect();
        assert_eq!(days, vec![15, 29, 12]);
    }

    #[test]
    fn reads_spanish_day_lists_and_describes_them() {
        assert_eq!(
            parse_days("Lunes, miércoles y viernes"),
            vec![Weekday::Mon, Weekday::Wed, Weekday::Fri]
        );
        let rule = from_words("dias", Some("martes y jueves"))
            .unwrap()
            .unwrap();
        assert_eq!(describe(&rule), "los martes y jueves");
        assert_eq!(
            describe(&from_words("lunes_a_viernes", None).unwrap().unwrap()),
            "de lunes a viernes"
        );
        assert_eq!(
            describe(&from_words("diario", None).unwrap().unwrap()),
            "todos los días"
        );
        assert!(from_words("dias", Some("")).is_err());
        assert!(from_words("no", None).unwrap().is_none());
    }
}
