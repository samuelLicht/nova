//! Spotify: buscar y poner música con la Web API oficial.
//!
//! El usuario crea su propia app gratis en el panel de desarrolladores de
//! Spotify y pega aquí su id de cliente. La conexión usa OAuth con PKCE (sin
//! secreto) y vuelve a `http://127.0.0.1:43821/callback`. Solo se piden los
//! permisos para ver y manejar la reproducción. Controlar la reproducción
//! pide una cuenta Premium (la del usuario).

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::error::{NovaError, Result};
use crate::google::{
    agent, form, percent_decode, percent_encode, pkce_challenge, random_token, read_json,
};

pub const AUTH_URL: &str = "https://accounts.spotify.com/authorize";
pub const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
pub const API_URL: &str = "https://api.spotify.com/v1";
pub const SCOPE: &str = "user-modify-playback-state user-read-playback-state";
/// Puerto fijo: Spotify exige registrar la dirección de vuelta exacta.
pub const REDIRECT_PORT: u16 = 43821;
pub const REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";
/// Clave en el Administrador de credenciales.
pub const REFRESH_KEY: &str = "spotify_refresh_token";
/// Resultados por búsqueda (Spotify acepta hasta 10 en modo desarrollo).
const SEARCH_LIMIT: u32 = 5;

/// Qué se busca. `Auto` prueba artista y canción.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    Auto,
    Track,
    Artist,
    Album,
    Playlist,
}

impl SearchKind {
    pub fn parse(text: &str) -> Self {
        match text.trim() {
            "cancion" | "canción" => Self::Track,
            "artista" => Self::Artist,
            "album" | "álbum" => Self::Album,
            "playlist" | "lista" => Self::Playlist,
            _ => Self::Auto,
        }
    }

    fn api_types(self) -> &'static str {
        match self {
            Self::Auto => "artist,track",
            Self::Track => "track",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Playlist => "playlist",
        }
    }
}

/// Lo que se va a poner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// «canción», «artista», «álbum» o «playlist».
    pub kind: &'static str,
    /// Nombre para decirle al usuario («Nombre – Artista»).
    pub name: String,
    /// Cuerpo de `PUT /me/player/play`.
    pub body: Value,
}

/// Por qué no se pudo poner.
#[derive(Debug)]
pub enum PlayError {
    /// Spotify no está abierto en ningún equipo.
    NoDevice,
    /// No se encontró nada con esa búsqueda.
    NotFound,
    Other(NovaError),
}

impl From<NovaError> for PlayError {
    fn from(e: NovaError) -> Self {
        Self::Other(e)
    }
}

/// Lo que la herramienta de música necesita. La app usa [`Spotify`]; las
/// pruebas, uno falso.
pub trait MusicPlayer: Send + Sync {
    fn play(&self, query: &str, kind: SearchKind) -> std::result::Result<Pick, PlayError>;
}

/// Solo letras y números en minúsculas, sin tildes, para comparar nombres.
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'Á' => 'a',
            'é' | 'è' | 'ë' | 'É' => 'e',
            'í' | 'ì' | 'ï' | 'Í' => 'i',
            'ó' | 'ò' | 'ö' | 'Ó' => 'o',
            'ú' | 'ù' | 'ü' | 'Ú' => 'u',
            'ñ' | 'Ñ' => 'n',
            c => c.to_ascii_lowercase(),
        })
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn artists_of(item: &Value) -> String {
    item["artists"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| a["name"].as_str())
                .take(2)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn first(results: &Value, key: &str) -> Option<Value> {
    results[key]["items"]
        .as_array()?
        .iter()
        .find(|item| !item.is_null() && item["uri"].is_string())
        .cloned()
}

fn track_pick(track: &Value) -> Option<Pick> {
    let uri = track["uri"].as_str()?;
    let name = track["name"].as_str().unwrap_or("la canción");
    let artists = artists_of(track);
    // Con el álbum de contexto, la música sigue después de la canción.
    let body = match track["album"]["uri"].as_str() {
        Some(album) => json!({ "context_uri": album, "offset": { "uri": uri } }),
        None => json!({ "uris": [uri] }),
    };
    Some(Pick {
        kind: "canción",
        name: if artists.is_empty() {
            name.to_string()
        } else {
            format!("{name} – {artists}")
        },
        body,
    })
}

fn context_pick(item: &Value, kind: &'static str) -> Option<Pick> {
    let uri = item["uri"].as_str()?;
    let name = item["name"].as_str().unwrap_or("sin nombre");
    let by = artists_of(item);
    Some(Pick {
        kind,
        name: if by.is_empty() {
            name.to_string()
        } else {
            format!("{name} – {by}")
        },
        body: json!({ "context_uri": uri }),
    })
}

/// Elige qué poner con la respuesta de `/search`. En automático, si el
/// primer artista se llama como lo pedido (o lo pedido lo nombra entero) se
/// pone el artista; si no, la primera canción.
pub fn choose(query: &str, kind: SearchKind, results: &Value) -> Option<Pick> {
    match kind {
        SearchKind::Track => first(results, "tracks").and_then(|t| track_pick(&t)),
        SearchKind::Artist => first(results, "artists").and_then(|a| context_pick(&a, "artista")),
        SearchKind::Album => first(results, "albums").and_then(|a| context_pick(&a, "álbum")),
        SearchKind::Playlist => {
            first(results, "playlists").and_then(|p| context_pick(&p, "playlist"))
        }
        SearchKind::Auto => {
            let wanted = fold(query);
            let artist = first(results, "artists").filter(|a| {
                let name = fold(a["name"].as_str().unwrap_or(""));
                !name.is_empty() && (name == wanted || wanted.contains(&name))
            });
            let track = first(results, "tracks");
            let track_named = track.as_ref().is_some_and(|t| {
                let name = fold(t["name"].as_str().unwrap_or(""));
                !name.is_empty() && wanted.contains(&name)
            });
            match (artist, track) {
                // «Bohemian Rhapsody Queen» nombra la canción: va la canción.
                (Some(_), Some(t)) if track_named => track_pick(&t),
                (Some(a), _) => context_pick(&a, "artista"),
                (None, Some(t)) => track_pick(&t),
                (None, None) => None,
            }
        }
    }
}

/// Elige el equipo donde sonar: el activo; si no hay, el computador; si no,
/// el primero. `None` si Spotify no está abierto en ninguna parte.
pub fn choose_device(devices: &Value) -> Option<(Option<String>, String)> {
    let list = devices["devices"].as_array()?;
    let usable: Vec<&Value> = list
        .iter()
        .filter(|d| !d["is_restricted"].as_bool().unwrap_or(false) && d["id"].is_string())
        .collect();
    let name = |d: &Value| d["name"].as_str().unwrap_or("Spotify").to_string();
    if let Some(active) = usable
        .iter()
        .find(|d| d["is_active"].as_bool() == Some(true))
    {
        return Some((None, name(active)));
    }
    let pick = usable
        .iter()
        .find(|d| d["type"].as_str() == Some("Computer"))
        .or_else(|| usable.first())?;
    Some((pick["id"].as_str().map(str::to_string), name(pick)))
}

fn spotify_error(status: u16, body: &Value) -> NovaError {
    let reason = body["error"]["reason"].as_str().unwrap_or("");
    let oauth = body["error"].as_str().unwrap_or("");
    if oauth == "invalid_grant" {
        return NovaError::Tool(
            "Spotify pidió volver a conectar la cuenta (el permiso venció o se quitó)".into(),
        );
    }
    if oauth == "invalid_client" {
        return NovaError::Tool("el id de cliente de Spotify no es válido".into());
    }
    if status == 403 && reason == "PREMIUM_REQUIRED" {
        return NovaError::Tool("Spotify pide una cuenta Premium para controlar la música".into());
    }
    if status == 403 {
        return NovaError::Tool(
            "Spotify no dejó usar tu cuenta con esta app: revisa que tu correo esté en \
             «User Management» de tu app de desarrollador"
                .into(),
        );
    }
    if status == 429 {
        return NovaError::Tool("Spotify pidió esperar un momento antes de seguir".into());
    }
    let detail = body["error"]["message"]
        .as_str()
        .or_else(|| body["error_description"].as_str())
        .unwrap_or(oauth);
    NovaError::Tool(format!("Spotify respondió {status}: {detail}"))
}

fn network(e: ureq::Error) -> NovaError {
    NovaError::Tool(format!("sin conexión con Spotify: {e}"))
}

/// Revisa un id de cliente de Spotify: 32 letras o números.
pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Una conexión a medias: la página de Spotify está abierta y NOVA espera
/// la vuelta en el puerto local.
pub struct AuthRequest {
    pub url: String,
    verifier: String,
    state: String,
    listener: TcpListener,
}

/// Prepara la página de permiso de Spotify.
pub fn begin_auth(client_id: &str) -> Result<AuthRequest> {
    let client_id = client_id.trim();
    if !valid_client_id(client_id) {
        return Err(NovaError::Config(
            "el id de cliente de Spotify son 32 letras y números".into(),
        ));
    }
    let listener = TcpListener::bind(("127.0.0.1", REDIRECT_PORT)).map_err(|e| {
        NovaError::System(format!(
            "el puerto {REDIRECT_PORT} está ocupado, cierra lo que lo use y prueba otra vez ({e})"
        ))
    })?;
    let verifier = random_token(48)?;
    let state = random_token(16)?;
    let query = form(&[
        ("client_id", client_id),
        ("response_type", "code"),
        ("redirect_uri", REDIRECT_URI),
        ("scope", SCOPE),
        ("code_challenge_method", "S256"),
        ("code_challenge", &pkce_challenge(&verifier)),
        ("state", &state),
    ]);
    Ok(AuthRequest {
        url: format!("{AUTH_URL}?{query}"),
        verifier,
        state,
        listener,
    })
}

/// Saca el código de la primera línea de la petición del navegador.
pub fn parse_redirect(request_line: &str, expected_state: &str) -> Result<String> {
    let target = request_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| NovaError::Tool("respuesta de Spotify no válida".into()))?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        return Err(NovaError::Tool("respuesta de Spotify no válida".into()));
    }
    let (mut code, mut state, mut error) = (None, None, None);
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "code" => code = Some(percent_decode(v)),
            "state" => state = Some(percent_decode(v)),
            "error" => error = Some(percent_decode(v)),
            _ => {}
        }
    }
    if let Some(e) = error {
        return Err(NovaError::Tool(if e == "access_denied" {
            "no diste permiso en Spotify".into()
        } else {
            format!("Spotify respondió con un error: {e}")
        }));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(NovaError::Tool(
            "la respuesta no venía de esta conexión".into(),
        ));
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| NovaError::Tool("Spotify no mandó el código".into()))
}

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>NOVA</title>\
<body style=\"font-family:system-ui;background:#0b0b10;color:#eee;display:grid;place-items:center;height:100vh;margin:0\">\
<div><h1>Listo</h1><p>NOVA ya está conectado a Spotify. Puedes cerrar esta pestaña.</p></div>";
const PAGE_FAIL: &str = "<!doctype html><meta charset=utf-8><title>NOVA</title>\
<body style=\"font-family:system-ui;background:#0b0b10;color:#eee;display:grid;place-items:center;height:100vh;margin:0\">\
<div><h1>No se conectó</h1><p>Vuelve a NOVA para ver qué pasó.</p></div>";

impl AuthRequest {
    /// Espera a que el navegador vuelva con el código.
    pub fn wait_for_code(&self, timeout: Duration, cancel: &AtomicBool) -> Result<String> {
        self.listener.set_nonblocking(true)?;
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(NovaError::Cancelled);
            }
            if Instant::now() > deadline {
                return Err(NovaError::Tool(
                    "se acabó el tiempo para dar permiso en Spotify".into(),
                ));
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line)?;
                    if !line.contains("code=") && !line.contains("error=") {
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        continue;
                    }
                    let result = parse_redirect(&line, &self.state);
                    let page = if result.is_ok() { PAGE_OK } else { PAGE_FAIL };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                        page.len()
                    );
                    return result;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(150));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Cambia el código por los tokens. Devuelve el token de renovación.
    pub fn finish(&self, client_id: &str, code: &str) -> Result<String> {
        let body = form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id.trim()),
            ("code_verifier", &self.verifier),
        ]);
        let reply = post_form(&agent(), &body)?;
        reply["refresh_token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| NovaError::Tool("Spotify no devolvió el permiso de largo plazo".into()))
    }
}

fn post_form(agent: &ureq::Agent, body: &str) -> Result<Value> {
    let response = agent
        .post(TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body)
        .map_err(network)?;
    let (status, value) = read_json(response)?;
    if status >= 400 {
        return Err(spotify_error(status, &value));
    }
    Ok(value)
}

type Rotated = Box<dyn Fn(&str) + Send + Sync>;

/// Cliente de la Web API con un token de renovación guardado.
pub struct Spotify {
    client_id: String,
    refresh: Mutex<String>,
    /// Spotify puede mandar un token de renovación nuevo: se guarda aquí.
    on_rotated: Rotated,
    agent: ureq::Agent,
    access: Mutex<Option<(String, Instant)>>,
}

impl Spotify {
    pub fn new(client_id: &str, refresh_token: &str, on_rotated: Rotated) -> Self {
        Self {
            client_id: client_id.trim().to_string(),
            refresh: Mutex::new(refresh_token.to_string()),
            on_rotated,
            agent: agent(),
            access: Mutex::new(None),
        }
    }

    fn access_token(&self) -> Result<String> {
        let mut cached = self.access.lock().unwrap();
        if let Some((token, until)) = cached.as_ref() {
            if Instant::now() < *until {
                return Ok(token.clone());
            }
        }
        let refresh = self.refresh.lock().unwrap().clone();
        let body = form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &self.client_id),
        ]);
        let reply = post_form(&self.agent, &body)?;
        if let Some(next) = reply["refresh_token"].as_str() {
            if next != refresh {
                *self.refresh.lock().unwrap() = next.to_string();
                (self.on_rotated)(next);
            }
        }
        let token = reply["access_token"]
            .as_str()
            .ok_or_else(|| NovaError::Tool("Spotify no devolvió un token".into()))?
            .to_string();
        let secs = reply["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .saturating_sub(120);
        *cached = Some((token.clone(), Instant::now() + Duration::from_secs(secs)));
        Ok(token)
    }

    fn call(&self, method: &str, url: &str, body: Option<&Value>) -> Result<(u16, Value)> {
        for attempt in 0..2 {
            let auth = format!("Bearer {}", self.access_token()?);
            let response = match (method, body) {
                ("GET", _) => self.agent.get(url).header("Authorization", &auth).call(),
                ("PUT", Some(b)) => self
                    .agent
                    .put(url)
                    .header("Authorization", &auth)
                    .send_json(b),
                _ => return Err(NovaError::Tool("petición no válida".into())),
            }
            .map_err(network)?;
            let (status, value) = read_json(response)?;
            if status == 401 && attempt == 0 {
                *self.access.lock().unwrap() = None;
                continue;
            }
            return Ok((status, value));
        }
        unreachable!("el ciclo siempre devuelve")
    }

    pub fn search(&self, query: &str, kind: SearchKind) -> Result<Value> {
        let url = format!(
            "{API_URL}/search?q={}&type={}&limit={SEARCH_LIMIT}",
            percent_encode(query.trim()),
            kind.api_types()
        );
        let (status, value) = self.call("GET", &url, None)?;
        if status >= 400 {
            return Err(spotify_error(status, &value));
        }
        Ok(value)
    }

    pub fn devices(&self) -> Result<Value> {
        let (status, value) = self.call("GET", &format!("{API_URL}/me/player/devices"), None)?;
        if status >= 400 {
            return Err(spotify_error(status, &value));
        }
        Ok(value)
    }
}

impl MusicPlayer for Spotify {
    fn play(&self, query: &str, kind: SearchKind) -> std::result::Result<Pick, PlayError> {
        let results = self.search(query, kind)?;
        let pick = choose(query, kind, &results).ok_or(PlayError::NotFound)?;
        let (device, _) = choose_device(&self.devices()?).ok_or(PlayError::NoDevice)?;
        let url = match device {
            Some(id) => format!("{API_URL}/me/player/play?device_id={}", percent_encode(&id)),
            None => format!("{API_URL}/me/player/play"),
        };
        let (status, value) = self.call("PUT", &url, Some(&pick.body))?;
        match status {
            200..=299 => Ok(pick),
            404 => Err(PlayError::NoDevice),
            _ => Err(PlayError::Other(spotify_error(status, &value))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn results() -> Value {
        json!({
            "artists": { "items": [
                { "name": "Francesc Limon", "uri": "spotify:artist:fl" }
            ]},
            "tracks": { "items": [
                {
                    "name": "Bohemian Rhapsody",
                    "uri": "spotify:track:br",
                    "artists": [{ "name": "Queen" }],
                    "album": { "uri": "spotify:album:ano" }
                }
            ]}
        })
    }

    #[test]
    fn plays_the_artist_when_the_name_matches() {
        let pick = choose("francesc limón", SearchKind::Auto, &results()).unwrap();
        assert_eq!(pick.kind, "artista");
        assert_eq!(pick.body, json!({ "context_uri": "spotify:artist:fl" }));
    }

    #[test]
    fn plays_the_song_with_its_album_after_it() {
        let pick = choose("bohemian rhapsody", SearchKind::Auto, &results()).unwrap();
        assert_eq!(pick.kind, "canción");
        assert_eq!(pick.name, "Bohemian Rhapsody – Queen");
        assert_eq!(
            pick.body,
            json!({ "context_uri": "spotify:album:ano", "offset": { "uri": "spotify:track:br" } })
        );
        let by_type = choose("algo", SearchKind::Track, &results()).unwrap();
        assert_eq!(by_type.kind, "canción");
        assert!(choose("algo", SearchKind::Playlist, &results()).is_none());
        assert!(choose("algo", SearchKind::Auto, &json!({})).is_none());
    }

    #[test]
    fn picks_where_to_play() {
        let none = json!({ "devices": [] });
        assert_eq!(choose_device(&none), None);
        let list = json!({ "devices": [
            { "id": "tel", "name": "Teléfono", "type": "Smartphone", "is_active": false },
            { "id": "pc", "name": "SAM-PC", "type": "Computer", "is_active": false }
        ]});
        assert_eq!(
            choose_device(&list),
            Some((Some("pc".into()), "SAM-PC".into()))
        );
        let active = json!({ "devices": [
            { "id": "pc", "name": "SAM-PC", "type": "Computer", "is_active": false },
            { "id": "tel", "name": "Teléfono", "type": "Smartphone", "is_active": true }
        ]});
        assert_eq!(choose_device(&active), Some((None, "Teléfono".into())));
    }

    #[test]
    fn reads_the_redirect() {
        assert_eq!(
            parse_redirect("GET /callback?code=abc&state=xyz HTTP/1.1", "xyz").unwrap(),
            "abc"
        );
        assert!(parse_redirect("GET /callback?code=abc&state=otro HTTP/1.1", "xyz").is_err());
        assert!(parse_redirect("GET /otra?code=abc&state=xyz HTTP/1.1", "xyz").is_err());
        assert!(parse_redirect(
            "GET /callback?error=access_denied&state=xyz HTTP/1.1",
            "xyz"
        )
        .is_err());
    }

    #[test]
    fn explains_spotify_errors() {
        let premium = spotify_error(403, &json!({ "error": { "reason": "PREMIUM_REQUIRED" } }));
        assert!(premium.to_string().contains("Premium"));
        let grant = spotify_error(400, &json!({ "error": "invalid_grant" }));
        assert!(grant.to_string().contains("volver a conectar"));
    }

    #[test]
    fn checks_client_ids() {
        assert!(valid_client_id("0123456789abcdef0123456789abcdef"));
        assert!(!valid_client_id("corto"));
        assert!(!valid_client_id("0123456789abcdef0123456789abcde!"));
        assert_eq!(SearchKind::parse("canción"), SearchKind::Track);
        assert_eq!(SearchKind::parse(""), SearchKind::Auto);
    }
}
