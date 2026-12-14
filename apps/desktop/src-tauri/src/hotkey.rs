//! Atajo global de voz: funciona aunque NOVA esté en segundo plano.
//!
//! Usa RegisterHotKey de Windows por medio del plugin: no lee el teclado ni
//! toca otros programas, así no choca con los antitrampas de los juegos.

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Runtime, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::AppState;

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new()
        .with_handler(|app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                crate::voice::toggle(app);
            }
        })
        .build()
}

/// Revisa que el texto sea un atajo válido, por ejemplo `Ctrl+Shift+Space`.
pub fn parse(text: &str) -> Result<Shortcut, String> {
    let shortcut: Shortcut = text
        .trim()
        .parse()
        .map_err(|_| format!("«{text}» no es un atajo válido. Ejemplo: Ctrl+Shift+Space"))?;
    if shortcut.mods.is_empty() {
        return Err("El atajo necesita Ctrl, Alt, Shift o la tecla de Windows.".into());
    }
    Ok(shortcut)
}

/// Registra el atajo guardado en la configuración, reemplazando el anterior.
pub fn apply<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let text = app
        .state::<AppState>()
        .config
        .lock()
        .unwrap()
        .voice
        .hotkey
        .clone();
    let shortcut = parse(&text)?;
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    shortcuts.register(shortcut).map_err(|e| {
        format!("No pude registrar el atajo {text}: puede que otro programa ya lo use ({e}).")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_shortcuts() {
        assert!(parse("Ctrl+Shift+Space").is_ok());
        assert!(parse(" alt+n ").is_ok());
        assert!(parse("Space").is_err(), "sin modificador taparía la tecla");
        assert!(parse("Ctrl+Nada").is_err());
        assert!(parse("").is_err());
    }
}
