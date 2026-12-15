//! Spotify en la app: conectar la cuenta y darle el reproductor al chat y a
//! las rutinas.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nova_core::spotify::{self, Spotify};
use nova_core::tools::{Host, OpenTarget};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

#[derive(Default)]
pub struct MusicRuntime {
    player: Mutex<Option<Arc<Spotify>>>,
    connecting: Mutex<Option<Arc<AtomicBool>>>,
    /// Página de permiso mientras se conecta, por si el navegador no abre.
    auth_url: Mutex<Option<String>>,
}

#[derive(Serialize)]
pub struct SpotifyStatus {
    pub client_id: String,
    pub connected: bool,
    pub connecting: bool,
    /// Dirección que hay que registrar en la app de Spotify.
    pub redirect_uri: &'static str,
    /// Página de permiso de Spotify mientras se está conectando, para
    /// abrirla a mano si el navegador no se abrió solo.
    pub auth_url: Option<String>,
}

/// El reproductor de Spotify si la cuenta está conectada.
pub fn player(app: &AppHandle) -> Option<Arc<Spotify>> {
    let state = app.state::<AppState>();
    let mut cached = state.music.player.lock().unwrap();
    if let Some(player) = cached.as_ref() {
        return Some(player.clone());
    }
    let client_id = state.config.lock().unwrap().spotify.client_id.clone();
    if client_id.trim().is_empty() {
        return None;
    }
    let refresh = state
        .agenda
        .secrets()
        .get(spotify::REFRESH_KEY)
        .ok()
        .flatten()?;
    let handle = app.clone();
    let player = Arc::new(Spotify::new(
        &client_id,
        &refresh,
        Box::new(move |next| {
            // Spotify cambió el token de renovación: se guarda el nuevo.
            let state = handle.state::<AppState>();
            if let Err(e) = state.agenda.secrets().set(spotify::REFRESH_KEY, next) {
                log::warn!("no pude guardar el permiso nuevo de Spotify: {e}");
            }
        }),
    ));
    *cached = Some(player.clone());
    Some(player)
}

#[tauri::command]
pub fn spotify_status(state: State<'_, AppState>) -> SpotifyStatus {
    SpotifyStatus {
        client_id: state.config.lock().unwrap().spotify.client_id.clone(),
        connected: state
            .agenda
            .secrets()
            .get(spotify::REFRESH_KEY)
            .ok()
            .flatten()
            .is_some(),
        connecting: state.music.connecting.lock().unwrap().is_some(),
        redirect_uri: spotify::REDIRECT_URI,
        auth_url: state.music.auth_url.lock().unwrap().clone(),
    }
}

/// Guarda el id de cliente, abre la página de permiso de Spotify y espera la
/// vuelta (hasta 5 minutos).
#[tauri::command]
pub async fn spotify_connect(app: AppHandle, client_id: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || connect(&app, client_id))
        .await
        .map_err(|e| e.to_string())?
}

fn connect(app: &AppHandle, client_id: String) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let client_id = client_id.trim().to_string();
    if !spotify::valid_client_id(&client_id) {
        return Err("El id de cliente de Spotify son 32 letras y números.".into());
    }
    {
        let mut config = state.config.lock().unwrap();
        let mut next = config.clone();
        next.spotify.client_id = client_id.clone();
        next.save(&state.data_dir).map_err(|e| e.to_string())?;
        *config = next;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut connecting = state.music.connecting.lock().unwrap();
        if connecting.is_some() {
            return Err("Ya hay una conexión con Spotify en curso.".into());
        }
        *connecting = Some(cancel.clone());
    }
    let _ = app.emit("spotify-status", ());
    let result = (|| {
        let request = spotify::begin_auth(&client_id).map_err(|e| e.to_string())?;
        *state.music.auth_url.lock().unwrap() = Some(request.url.clone());
        let _ = app.emit("spotify-status", ());
        // Si el navegador no abre, la página queda en el panel para copiarla.
        if let Err(e) = state
            .chat
            .host()
            .map_err(|e| e.to_string())
            .and_then(|host| {
                host.open(&OpenTarget::Uri(request.url.clone()))
                    .map_err(|e| e.to_string())
            })
        {
            log::warn!("no pude abrir el navegador para Spotify: {e}");
        }
        let code = request
            .wait_for_code(Duration::from_secs(300), &cancel)
            .map_err(|e| e.to_string())?;
        let refresh = request
            .finish(&client_id, &code)
            .map_err(|e| e.to_string())?;
        state
            .agenda
            .secrets()
            .set(spotify::REFRESH_KEY, &refresh)
            .map_err(|e| e.to_string())
    })();
    *state.music.connecting.lock().unwrap() = None;
    *state.music.auth_url.lock().unwrap() = None;
    *state.music.player.lock().unwrap() = None;
    let _ = state.db.log_action(
        "usuario",
        "spotify_conectar",
        &json!({}),
        if result.is_ok() { "ok" } else { "error" },
        result.as_ref().err().map(String::as_str),
    );
    let _ = app.emit("spotify-status", ());
    result
}

#[tauri::command]
pub fn spotify_cancel(state: State<'_, AppState>) {
    if let Some(cancel) = state.music.connecting.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// Borra el permiso guardado. En Spotify se quita del todo desde la cuenta
/// (Apps), porque Spotify no ofrece revocarlo desde fuera.
#[tauri::command]
pub fn spotify_disconnect(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    state
        .agenda
        .secrets()
        .delete(spotify::REFRESH_KEY)
        .map_err(|e| e.to_string())?;
    *state.music.player.lock().unwrap() = None;
    let _ = state
        .db
        .log_action("usuario", "spotify_desconectar", &json!({}), "ok", None);
    let _ = app.emit("spotify-status", ());
    Ok(())
}
