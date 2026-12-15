use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::state::AppState;

const TRAY_ID: &str = "nova";

/// La casilla «Pausar escucha» del menú, para marcarla cuando cambia.
struct PauseItem(CheckMenuItem<Wry>);

/// Texto de la casilla y del globo de la bandeja según la pausa.
fn labels(status: &crate::listening::ListeningStatus) -> (String, String) {
    match (&status.call, status.manual) {
        (_, true) => ("Pausar escucha".into(), "NOVA: escucha en pausa".into()),
        (Some(app), false) => (
            format!("Pausar escucha (en pausa por {app})"),
            format!("NOVA: escucha en pausa por la llamada en {app}"),
        ),
        (None, false) => ("Pausar escucha".into(), "NOVA".into()),
    }
}

/// Pone la casilla y el globo al día.
pub fn refresh(app: &AppHandle) {
    let status = crate::listening::status();
    let (text, tooltip) = labels(&status);
    if let Some(item) = app.try_state::<PauseItem>() {
        let _ = item.0.set_checked(status.manual);
        let _ = item.0.set_text(text);
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "abrir", "Abrir NOVA", true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(
        app,
        "pausar_escucha",
        "Pausar escucha",
        true,
        false,
        None::<&str>,
    )?;
    let restart = MenuItem::with_id(
        app,
        "reiniciar_motor",
        "Reiniciar motor",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &pause, &restart, &separator, &quit])?;
    app.manage(PauseItem(pause));

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("NOVA")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "abrir" => crate::show_main_window(app),
            "pausar_escucha" => crate::listening::toggle_manual(app),
            "reiniciar_motor" => crate::state::start_engine(app.clone()),
            "salir" => {
                if let Some(mut engine) = app.state::<AppState>().engine.lock().unwrap().take() {
                    engine.stop();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listening::ListeningStatus;

    #[test]
    fn tray_says_why_listening_is_paused() {
        let call = ListeningStatus {
            manual: false,
            call: Some("Discord".into()),
            paused: true,
        };
        let (text, tip) = labels(&call);
        assert_eq!(text, "Pausar escucha (en pausa por Discord)");
        assert!(tip.contains("Discord"));
        let idle = ListeningStatus {
            manual: false,
            call: None,
            paused: false,
        };
        assert_eq!(labels(&idle).1, "NOVA");
    }
}
