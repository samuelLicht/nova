//! Llamadas: saber si una app de llamadas (Discord, Teams, Zoom…) está
//! usando el micrófono, para que NOVA no se despierte con las voces de la
//! llamada.
//!
//! Windows anota qué programas usan el micrófono en el registro, en
//! `CapabilityAccessManager\ConsentStore\microphone` (es lo mismo que muestra
//! el icono del micrófono de la barra de tareas). Mientras un programa lo
//! tiene abierto, su `LastUsedTimeStop` vale 0. Solo se lee: no se escucha
//! el audio de nadie ni se toca la app de llamadas.

/// Apps de llamadas de fábrica. Se comparan sin mayúsculas ni signos con el
/// nombre del programa o del paquete de la Tienda de Microsoft.
pub const DEFAULT_CALL_APPS: &[&str] = &[
    "discord", "teams", "zoom", "whatsapp", "slack", "telegram", "skype", "signal",
];

/// Lo máximo que se acepta en la lista de apps de llamadas.
pub const MAX_CALL_APPS: usize = 20;

/// Solo letras y números, en minúsculas.
fn squash(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// El programa de una clave del registro: la ruta viene con `#` en vez de
/// `\` (`C:#Users#sam#…#Discord.exe`) y los paquetes de la Tienda vienen con
/// su nombre (`MSTeams_8wekyb3d8bbwe`).
pub fn program_of(key: &str) -> String {
    let last = key.rsplit(['#', '\\', '/']).next().unwrap_or(key);
    let last = last
        .strip_suffix(".exe")
        .or_else(|| last.strip_suffix(".EXE"))
        .unwrap_or(last);
    squash(last)
}

/// Nombre para mostrar de una app de la lista.
pub fn display_name(app: &str) -> String {
    match squash(app).as_str() {
        "discord" => "Discord".into(),
        "teams" | "msteams" => "Teams".into(),
        "zoom" => "Zoom".into(),
        "whatsapp" => "WhatsApp".into(),
        "slack" => "Slack".into(),
        "telegram" => "Telegram".into(),
        "skype" => "Skype".into(),
        "signal" => "Signal".into(),
        _ => {
            let mut chars = app.trim().chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
    }
}

/// La primera app de llamadas que está usando el micrófono, si hay una.
/// `programs` son los programas con el micrófono abierto, ya pasados por
/// [`program_of`].
pub fn find_call(programs: &[String], call_apps: &[String]) -> Option<String> {
    call_apps.iter().find_map(|app| {
        let wanted = squash(app);
        (!wanted.is_empty() && programs.iter().any(|p| p.contains(&wanted)))
            .then(|| display_name(app))
    })
}

/// Revisa un nombre de la lista de apps de llamadas.
pub fn valid_app_name(app: &str) -> bool {
    let app = app.trim();
    (2..=40).contains(&app.len())
        && app
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        && squash(app).len() >= 2
}

/// Los programas que tienen el micrófono abierto ahora.
#[cfg(windows)]
pub fn microphone_users() -> Vec<String> {
    windows_mic::users()
}

/// Fuera de Windows no hay cómo saberlo: nunca hay llamada.
#[cfg(not(windows))]
pub fn microphone_users() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
mod windows_mic {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        RRF_RT_REG_QWORD,
    };

    const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

    pub fn users() -> Vec<String> {
        let mut found = Vec::new();
        for path in [ROOT.to_string(), format!(r"{ROOT}\NonPackaged")] {
            collect(&path, &mut found);
        }
        found
    }

    fn collect(path: &str, found: &mut Vec<String>) {
        let mut key = HKEY::default();
        // SAFETY: la ruta es un HSTRING válido y `key` se cierra abajo.
        let opened = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                Some(0),
                KEY_READ,
                &mut key,
            )
        };
        if opened != ERROR_SUCCESS {
            return;
        }
        let mut index = 0u32;
        loop {
            let mut name = [0u16; 512];
            let mut len = name.len() as u32;
            // SAFETY: `name` tiene `len` posiciones; la función no escribe más.
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            index += 1;
            let sub = String::from_utf16_lossy(&name[..len as usize]);
            if sub == "NonPackaged" {
                continue;
            }
            if in_use(key, &sub) {
                found.push(super::program_of(&sub));
            }
        }
        // SAFETY: `key` se abrió arriba con éxito.
        unsafe {
            let _ = RegCloseKey(key);
        }
    }

    fn qword(key: HKEY, sub: &str, value: &str) -> Option<u64> {
        let mut data = 0u64;
        let mut size = std::mem::size_of::<u64>() as u32;
        // SAFETY: `data` tiene el tamaño de un QWORD, el único tipo aceptado.
        let status = unsafe {
            RegGetValueW(
                key,
                &HSTRING::from(sub),
                &HSTRING::from(value),
                RRF_RT_REG_QWORD,
                None,
                Some(std::ptr::addr_of_mut!(data).cast()),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS).then_some(data)
    }

    /// Empezó a usar el micrófono y todavía no lo suelta.
    fn in_use(key: HKEY, sub: &str) -> bool {
        qword(key, sub, "LastUsedTimeStart").is_some_and(|start| start != 0)
            && qword(key, sub, "LastUsedTimeStop") == Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<String> {
        DEFAULT_CALL_APPS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_program_names_from_registry_keys() {
        assert_eq!(
            program_of(r"C:#Users#sam#AppData#Local#Discord#app-1.0.9200#Discord.exe"),
            "discord"
        );
        assert_eq!(program_of("MSTeams_8wekyb3d8bbwe"), "msteams8wekyb3d8bbwe");
        assert_eq!(
            program_of("5319275A.WhatsAppDesktop_cv1g1gvanyjgm"),
            "5319275awhatsappdesktopcv1g1gvanyjgm"
        );
    }

    #[test]
    fn finds_a_call_app_using_the_microphone() {
        let discord = vec![program_of(r"C:#Program Files#Discord#Discord.exe")];
        assert_eq!(find_call(&discord, &apps()).as_deref(), Some("Discord"));
        let teams = vec![program_of("MSTeams_8wekyb3d8bbwe")];
        assert_eq!(find_call(&teams, &apps()).as_deref(), Some("Teams"));
        let whatsapp = vec![program_of("5319275A.WhatsAppDesktop_cv1g1gvanyjgm")];
        assert_eq!(find_call(&whatsapp, &apps()).as_deref(), Some("WhatsApp"));
    }

    #[test]
    fn other_programs_with_the_microphone_are_not_calls() {
        let others = vec![
            program_of(r"C:#Users#sam#nova#.venv#Scripts#python.exe"),
            program_of(r"C:#Program Files (x86)#Steam#steamwebhelper.exe"),
            program_of(r"C:#Program Files#OBS#obs64.exe"),
        ];
        assert_eq!(find_call(&others, &apps()), None);
        assert_eq!(find_call(&[], &apps()), None);
        assert_eq!(find_call(&others, &[]), None);
    }

    #[test]
    fn checks_app_names() {
        assert!(valid_app_name("discord"));
        assert!(valid_app_name("Guilded"));
        assert!(!valid_app_name("x"));
        assert!(!valid_app_name(r"C:\evil"));
        assert!(!valid_app_name(""));
        assert_eq!(display_name("guilded"), "Guilded");
    }
}
