//! Atajos globales: hablarle a NOVA, dictar y pausar la escucha. Funcionan aunque
//! NOVA esté en segundo plano.
//!
//! Usa RegisterHotKey de Windows por medio del plugin: no lee el teclado ni
//! toca otros programas, así no choca con los antitrampas de los juegos.

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Runtime, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, Shortcut, ShortcutState};

use nova_core::config::VoiceConfig;

use crate::state::AppState;

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let is = |pick: fn(&VoiceConfig) -> &String| {
                configured(app, pick).is_some_and(|s| s.id() == shortcut.id())
            };
            if is(|v| &v.pause_hotkey) {
                crate::listening::toggle_manual(app);
            } else if is(|v| &v.dictation_hotkey) {
                crate::voice::dictate(app);
            } else {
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

/// Un atajo opcional de la configuración, si hay uno válido.
fn configured<R: Runtime>(
    app: &AppHandle<R>,
    pick: fn(&VoiceConfig) -> &String,
) -> Option<Shortcut> {
    let text = pick(&app.state::<AppState>().config.lock().unwrap().voice).clone();
    if text.trim().is_empty() {
        return None;
    }
    parse(&text).ok()
}

/// Registra los atajos guardados en la configuración, reemplazando los
/// anteriores. Si uno no se puede, los otros igual quedan.
pub fn apply<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let (talk, pause, dictation) = {
        let state = app.state::<AppState>();
        let config = state.config.lock().unwrap();
        (
            config.voice.hotkey.clone(),
            config.voice.pause_hotkey.clone(),
            config.voice.dictation_hotkey.clone(),
        )
    };
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let mut errors = Vec::new();
    for text in [talk, pause, dictation] {
        if text.trim().is_empty() {
            continue;
        }
        let registered = parse(&text).and_then(|shortcut| {
            shortcuts.register(shortcut).map_err(|e| {
                format!(
                    "No pude registrar el atajo {text}: puede que otro programa ya lo use ({e})."
                )
            })
        });
        if let Err(e) = registered {
            errors.push(e);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" "))
    }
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
