//! Memoria, rutinas y avisos por iniciativa en la app.
//!
//! El hilo de la agenda llama a [`tick`] en cada vuelta: corre las rutinas
//! programadas, revisa las reglas de iniciativa y, de vez en cuando, indexa
//! los recuerdos nuevos con el modelo de embeddings local.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Timelike};
use nova_core::briefing::{self, OpenMeteo, WeatherSource};
use nova_core::config::{parse_clock, Config};
use nova_core::file_index::FileIndex;
use nova_core::llm::{has_model, Ollama};
use nova_core::memory::{Embedder, Memories, Memory, KINDS};
use nova_core::proactive::{self, Intervention, Outcome, Proactive, Situation};
use nova_core::routines::{self, allowed_in_routine, Routine, RoutineInput, Routines};
use nova_core::tools::{ParamKind, SystemHost, ToolContext, Toolbox};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

/// Vueltas del hilo (una cada ~15 s).
static TICKS: AtomicU64 = AtomicU64::new(0);
static INDEXING: AtomicBool = AtomicBool::new(false);
static BRIEFING: AtomicBool = AtomicBool::new(false);
/// Día del último resumen de la mañana, en la base.
const BRIEFING_KEY: &str = "resumen_manana";
/// Segundos sin tocar el PC que aún cuentan como «lo estás usando».
const ACTIVE_IDLE_SECS: u64 = 120;
/// Indexa recuerdos cada 4 vueltas (~1 minuto) y limpia el historial cada ~6 h.
const INDEX_EVERY: u64 = 4;
const PRUNE_EVERY: u64 = 1440;

fn now() -> DateTime<FixedOffset> {
    chrono::Local::now().fixed_offset()
}

fn err(e: nova_core::NovaError) -> String {
    e.to_string()
}

fn nickname(config: &Config) -> String {
    match config.user.nickname.trim() {
        "" => config.user.name.trim().to_string(),
        n => n.to_string(),
    }
}

pub fn tick(app: &AppHandle) {
    let n = TICKS.fetch_add(1, Ordering::Relaxed);
    let state = app.state::<AppState>();
    let config = state.config.lock().unwrap().clone();
    let now = now();
    if n.is_multiple_of(2) {
        crate::gaming::check(app);
    }
    run_due_routines(app, &state, &config, now);
    morning_summary(app, &state, &config, now);
    if let Err(e) = proactive_tick(app, &state, &config, now) {
        log::warn!("no pude revisar las reglas de iniciativa: {e}");
    }
    if n.is_multiple_of(INDEX_EVERY) {
        index_soon(app);
    }
    if n.is_multiple_of(PRUNE_EVERY) {
        let _ = Proactive::new(&state.db, *now.offset()).prune(now);
    }
}

/// La primera vez que usas el PC en la mañana, NOVA te cuenta el día: agenda,
/// recordatorios, tareas y clima. Una vez al día, desde la hora elegida
/// hasta el mediodía.
fn morning_summary(app: &AppHandle, state: &AppState, config: &Config, now: DateTime<FixedOffset>) {
    let p = &config.proactive;
    if !p.morning_summary || p.level == "apagada" {
        return;
    }
    let minute = now.hour() * 60 + now.minute();
    let from = parse_clock(&p.summary_from).unwrap_or(6 * 60);
    if minute < from || minute >= 12 * 60 || config.agenda.is_quiet(minute) {
        return;
    }
    let today = now.date_naive().to_string();
    if state.db.kv_get(BRIEFING_KEY).ok().flatten().as_deref() == Some(today.as_str()) {
        return;
    }
    // Solo si estás frente al PC; si no, espera a que vuelvas.
    if nova_core::presence::idle_seconds().is_some_and(|idle| idle > ACTIVE_IDLE_SECS) {
        return;
    }
    // Se marca antes: si algo falla no se repite cada 15 segundos.
    if let Err(e) = state.db.kv_set(BRIEFING_KEY, Some(&today)) {
        log::warn!("no pude guardar el resumen de la mañana: {e}");
        return;
    }
    speak_summary(app, config, now);
}

/// Arma el resumen (con el clima, que tarda un poco) en otro hilo y lo dice.
fn speak_summary(app: &AppHandle, config: &Config, now: DateTime<FixedOffset>) {
    if BRIEFING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    let config = config.clone();
    let spawned = std::thread::Builder::new()
        .name("nova-resumen".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            // Sin ubicación, el resumen va sin clima.
            let weather = OpenMeteo::new(config.proactive.weather_here)
                .here()
                .map_err(|e| log::info!("resumen sin clima: {e}"))
                .ok();
            match briefing::compose(&state.db, now, &nickname(&config), weather.as_ref()) {
                Ok(text) => {
                    let speak = !crate::gaming::is_on(&app) && !config.proactive.focus;
                    crate::agenda::notify(&app, "Resumen del día", &text, speak, "resumen");
                }
                Err(e) => log::warn!("no pude armar el resumen de la mañana: {e}"),
            }
            BRIEFING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        BRIEFING.store(false, Ordering::Release);
    }
}

/// Crea los vectores que falten, en otro hilo para no frenar los avisos.
fn index_soon(app: &AppHandle) {
    if INDEXING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("nova-memoria".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let config = state.config.lock().unwrap().clone();
            if let Some(embedder) = crate::chat::embedder_for(&config) {
                let memories = Memories::new(&state.db);
                match memories.index_missing(&embedder, 16) {
                    Ok(0) => {}
                    Ok(_) => {
                        let _ = app.emit("memory-changed", ());
                    }
                    // Sin el modelo descargado se busca por palabras: no es un error grave.
                    Err(e) => log::debug!("no pude indexar recuerdos: {e}"),
                }
            }
            refresh_files(&app, &state, &config);
            INDEXING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        INDEXING.store(false, Ordering::Release);
    }
}

/// Cuánto lee de documentos cada vuelta en segundo plano.
const FILE_INDEX_BUDGET: Duration = Duration::from_secs(45);

/// Pone al día el índice de documentos, sin estorbar mientras juegas.
fn refresh_files(app: &AppHandle, state: &AppState, config: &Config) {
    let index = FileIndex::new(&state.db);
    let folders = &config.permissions.allowed_folders;
    if !config.permissions.search_contents || folders.is_empty() {
        if let Err(e) = index.clear() {
            log::debug!("no pude borrar el índice de documentos: {e}");
        }
        return;
    }
    if crate::gaming::is_on(app) {
        return;
    }
    let embedder = crate::chat::embedder_for(config);
    let embedder = embedder.as_ref().map(|e| e as &dyn Embedder);
    match index.refresh(folders, embedder, FILE_INDEX_BUDGET) {
        Ok(p) if p.pending > 0 => log::debug!("índice de documentos: faltan {}", p.pending),
        Ok(_) => {}
        Err(e) => log::debug!("no pude poner al día el índice de documentos: {e}"),
    }
}

fn host(state: &AppState) -> Option<Arc<SystemHost>> {
    state.chat.host().ok()
}

fn run_routine(app: &AppHandle, state: &AppState, routine: &Routine) -> CmdResult<String> {
    let config = state.config.lock().unwrap().clone();
    let host = host(state).ok_or("no pude leer el sistema")?;
    let notes_dir = app
        .path()
        .document_dir()
        .ok()
        .map(|d| d.join("NOVA").join("Notas"));
    let music = crate::music::player(app);
    let captures_dir = crate::chat::captures_dir(app);
    let weather = OpenMeteo::new(config.proactive.weather_here);
    let ctx = ToolContext {
        allowed_folders: &config.permissions.allowed_folders,
        host: host.as_ref(),
        db: Some(&state.db),
        notes_dir: notes_dir.as_deref(),
        embedder: None,
        music: music
            .as_deref()
            .map(|m| m as &dyn nova_core::spotify::MusicPlayer),
        user_text: None,
        assist: None,
        captures_dir: captures_dir.as_deref(),
        weather: Some(&weather),
    };
    let results = routines::run(routine, &Toolbox::default(), &ctx);
    let summary = routines::summary(&routine.name, &results);
    crate::agenda::changed(app);
    let _ = app.emit("memory-changed", ());
    Ok(summary)
}

fn run_due_routines(
    app: &AppHandle,
    state: &AppState,
    config: &Config,
    now: DateTime<FixedOffset>,
) {
    let store = Routines::new(&state.db);
    let due = match store.due(now) {
        Ok(d) => d,
        Err(e) => {
            log::warn!("no pude revisar las rutinas: {e}");
            return;
        }
    };
    for routine in due {
        // Se marca antes de correr: si algo falla no se repite cada 15 segundos.
        if let Err(e) = store.mark_run(routine.id, now) {
            log::warn!("no pude marcar la rutina {}: {e}", routine.name);
            continue;
        }
        match run_routine(app, state, &routine) {
            Ok(summary) => {
                let quiet = config.agenda.is_quiet(now.hour() * 60 + now.minute());
                let speak = !quiet && !crate::gaming::is_on(app) && !config.proactive.focus;
                crate::agenda::notify(app, "Rutina", &summary, speak, "rutina");
            }
            Err(e) => log::warn!("la rutina {} no corrió: {e}", routine.name),
        }
        let _ = app.emit("routines-changed", ());
    }
}

fn proactive_tick(
    app: &AppHandle,
    state: &AppState,
    config: &Config,
    now: DateTime<FixedOffset>,
) -> nova_core::Result<()> {
    if config.proactive.level == "apagada" {
        return Ok(());
    }
    let p = Proactive::new(&state.db, *now.offset());
    let active =
        nova_core::presence::idle_seconds().and_then(|idle| p.track_activity(idle, now).ok());
    let candidates = p.evaluate(now, &nickname(config), active)?;
    if candidates.is_empty() {
        return Ok(());
    }
    let situation = Situation {
        quiet: config.agenda.is_quiet(now.hour() * 60 + now.minute()),
        gaming: crate::gaming::current().is_some(),
    };
    for (candidate, outcome) in p.decide(candidates, &config.proactive, &situation, now)? {
        match outcome {
            Outcome::Speak => {
                crate::agenda::notify(app, "NOVA", &candidate.message, true, "iniciativa")
            }
            Outcome::Notify { .. } => {
                crate::agenda::notify(app, "NOVA", &candidate.message, false, "iniciativa")
            }
            Outcome::Skip { .. } => {}
        }
    }
    let _ = app.emit("proactive-changed", ());
    Ok(())
}

/// «Probar ahora» en Automatizaciones.
#[tauri::command]
pub fn morning_summary_now(app: AppHandle, state: State<'_, AppState>) {
    let config = state.config.lock().unwrap().clone();
    speak_summary(&app, &config, now());
}

// ---------- Memoria ----------

#[derive(Serialize)]
pub struct MemoryView {
    pub memories: Vec<Memory>,
    pub kinds: Vec<&'static str>,
    pub model: String,
}

#[tauri::command]
pub fn memory_list(state: State<'_, AppState>) -> CmdResult<MemoryView> {
    let model = state.config.lock().unwrap().ai.embed_model.clone();
    Ok(MemoryView {
        memories: Memories::new(&state.db).list().map_err(err)?,
        kinds: KINDS.to_vec(),
        model,
    })
}

#[derive(Serialize)]
pub struct EmbedStatus {
    pub available: bool,
    pub model: String,
    pub ready: bool,
}

/// Si Ollama tiene descargado el modelo de embeddings.
#[tauri::command]
pub async fn memory_status(app: AppHandle) -> CmdResult<EmbedStatus> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let config = state.config.lock().unwrap().clone();
        let status = Ollama::new(&config.ai.ollama_url).status();
        let model = config.ai.embed_model.trim().to_string();
        Ok(EmbedStatus {
            available: status.available,
            ready: !model.is_empty() && has_model(&status.models, &model),
            model,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn memory_save(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<i64>,
    text: String,
    kind: String,
) -> CmdResult<Memory> {
    let memories = Memories::new(&state.db);
    let saved = match id {
        Some(id) => memories.update(id, &text, &kind),
        None => memories.add(&text, &kind).map(|(m, _)| m),
    }
    .map_err(err)?;
    index_soon(&app);
    Ok(saved)
}

#[tauri::command]
pub fn memory_delete(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    Memories::new(&state.db).delete(id).map(|_| ()).map_err(err)
}

/// Guarda los recuerdos en `Documentos\NOVA` y devuelve la ruta del archivo.
#[tauri::command]
pub fn memory_export(app: AppHandle, state: State<'_, AppState>) -> CmdResult<String> {
    let data = Memories::new(&state.db).export().map_err(err)?;
    let dir = app
        .path()
        .document_dir()
        .map_err(|e| e.to_string())?
        .join("NOVA");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut path = dir.join(format!("memoria-{}.json", now().format("%Y-%m-%d")));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("memoria-{} ({n}).json", now().format("%Y-%m-%d")));
        n += 1;
    }
    let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
pub fn memory_import(app: AppHandle, state: State<'_, AppState>, data: Value) -> CmdResult<usize> {
    let added = Memories::new(&state.db).import(&data).map_err(err)?;
    index_soon(&app);
    Ok(added)
}

// ---------- Rutinas ----------

#[derive(Serialize)]
pub struct ParamInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub required: bool,
    pub options: Option<Vec<&'static str>>,
}

#[derive(Serialize)]
pub struct ToolInfo {
    pub name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub params: Vec<ParamInfo>,
}

/// Herramientas que pueden ir en una rutina, para el editor.
#[tauri::command]
pub fn routine_tools() -> Vec<ToolInfo> {
    Toolbox::default()
        .specs()
        .iter()
        .filter(|s| allowed_in_routine(s))
        .map(|s| ToolInfo {
            name: s.name,
            label: s.label,
            description: s.description,
            params: s
                .params
                .iter()
                .map(|p| ParamInfo {
                    name: p.name,
                    description: p.description,
                    required: p.required,
                    options: match p.kind {
                        ParamKind::OneOf(options) => Some(options.to_vec()),
                        ParamKind::Text => None,
                    },
                })
                .collect(),
        })
        .collect()
}

#[tauri::command]
pub fn routines_list(state: State<'_, AppState>) -> CmdResult<Vec<Routine>> {
    Routines::new(&state.db).list().map_err(err)
}

#[tauri::command]
pub fn routine_save(
    state: State<'_, AppState>,
    id: Option<i64>,
    input: RoutineInput,
) -> CmdResult<Routine> {
    Routines::new(&state.db)
        .save(id, &input, &Toolbox::default())
        .map_err(err)
}

#[tauri::command]
pub fn routine_delete(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    Routines::new(&state.db).delete(id).map_err(err)
}

/// Corre una rutina ya, desde la página.
#[tauri::command]
pub async fn routine_run(app: AppHandle, id: i64) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = Routines::new(&state.db);
        let routine = store
            .get(id)
            .map_err(err)?
            .ok_or("esa rutina ya no existe")?;
        let summary = run_routine(&app, &state, &routine)?;
        let _ = store.mark_run(routine.id, now());
        let _ = state.db.log_action(
            "usuario",
            "rutina",
            &serde_json::json!({ "nombre": routine.name }),
            "ok",
            Some(&summary),
        );
        Ok(summary)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------- Reglas e historial ----------

#[derive(Serialize)]
pub struct RuleView {
    pub id: i64,
    pub kind: String,
    pub label: &'static str,
    pub params: Value,
    pub enabled: bool,
    pub custom: bool,
}

fn rule_view(r: proactive::Rule) -> RuleView {
    RuleView {
        label: proactive::label(&r.kind),
        custom: r.kind == proactive::CUSTOM,
        id: r.id,
        kind: r.kind,
        params: r.params,
        enabled: r.enabled,
    }
}

fn store(state: &AppState) -> Proactive<'_> {
    Proactive::new(&state.db, *now().offset())
}

#[tauri::command]
pub fn rules_list(state: State<'_, AppState>) -> CmdResult<Vec<RuleView>> {
    Ok(store(&state)
        .rules()
        .map_err(err)?
        .into_iter()
        .map(rule_view)
        .collect())
}

#[tauri::command]
pub fn rule_update(
    state: State<'_, AppState>,
    id: i64,
    enabled: bool,
    params: Value,
) -> CmdResult<RuleView> {
    store(&state)
        .update_rule(id, enabled, &params)
        .map(rule_view)
        .map_err(err)
}

#[tauri::command]
pub fn rule_add_message(state: State<'_, AppState>, params: Value) -> CmdResult<RuleView> {
    store(&state)
        .add_message(&params)
        .map(rule_view)
        .map_err(err)
}

#[tauri::command]
pub fn rule_delete(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    store(&state).delete_rule(id).map_err(err)
}

#[tauri::command]
pub fn interventions_list(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> CmdResult<Vec<Intervention>> {
    store(&state)
        .interventions(limit.unwrap_or(50).clamp(1, 200))
        .map_err(err)
}
