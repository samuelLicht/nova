//! Modo juego: reconoce un juego abierto solo por el nombre de su proceso.
//!
//! NOVA no lee la memoria de ningún juego ni toca el antitrampas: solo mira la
//! lista de procesos de Windows, la misma que muestra el Administrador de tareas.

/// Nombre comparable: minúsculas, sin `.exe` ni espacios a los lados.
pub fn normalize(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    lower
        .strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(lower)
}

/// El primer juego de la lista que está corriendo, tal como está escrito en
/// la configuración.
pub fn detect<'a, I>(running: I, games: &[String]) -> Option<String>
where
    I: IntoIterator<Item = &'a str>,
{
    let wanted: Vec<(String, &String)> = games
        .iter()
        .filter(|g| !g.trim().is_empty())
        .map(|g| (normalize(g), g))
        .collect();
    if wanted.is_empty() {
        return None;
    }
    let running: std::collections::HashSet<String> = running.into_iter().map(normalize).collect();
    wanted
        .into_iter()
        .find(|(n, _)| running.contains(n))
        .map(|(_, g)| g.trim().to_string())
}

/// Nombre para mostrar: sin `.exe` ni el sufijo de Unreal.
pub fn display_name(process: &str) -> String {
    let name = process.trim();
    let name = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    let name = name.strip_suffix("-Win64-Shipping").unwrap_or(name);
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if name.chars().all(|c| c.is_uppercase() || !c.is_alphabetic()) => {
            c.to_string() + &chars.as_str().to_lowercase()
        }
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_games_by_process_name() {
        let games = vec![
            "VALORANT-Win64-Shipping.exe".to_string(),
            "League of Legends.exe".into(),
        ];
        let running = ["explorer.exe", "league of legends.exe", "Discord.exe"];
        assert_eq!(
            detect(running, &games).as_deref(),
            Some("League of Legends.exe")
        );
        assert_eq!(
            detect(["VALORANT-Win64-Shipping"], &games).as_deref(),
            Some("VALORANT-Win64-Shipping.exe")
        );
        assert_eq!(detect(["chrome.exe"], &games), None);
        assert_eq!(detect(["chrome.exe"], &[]), None);
        assert_eq!(detect(["x.exe"], &["  ".to_string()]), None);
    }

    #[test]
    fn readable_names() {
        assert_eq!(display_name("VALORANT-Win64-Shipping.exe"), "Valorant");
        assert_eq!(display_name("League of Legends.exe"), "League of Legends");
        assert_eq!(display_name("cs2.exe"), "cs2");
    }
}
