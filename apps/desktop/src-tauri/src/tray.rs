use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "abrir", "Abrir NOVA", true, None::<&str>)?;
    let restart = MenuItem::with_id(
        app,
        "reiniciar_motor",
        "Reiniciar motor",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &restart, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("nova")
        .tooltip("NOVA")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "abrir" => crate::show_main_window(app),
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
