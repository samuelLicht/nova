use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use nova_core::config::Config;
use nova_core::db::Database;
use nova_core::diagnostics::HardwareReport;
use nova_core::engine::{find_python, Engine, EngineLaunch, EngineStatus};
use serde_json::json;
use sysinfo::System;
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub data_dir: PathBuf,
    pub service_root: PathBuf,
    pub config: Mutex<Config>,
    pub db: Database,
    pub engine: Mutex<Option<Engine>>,
    pub engine_status: Mutex<EngineStatus>,
    pub hardware: Mutex<Option<HardwareReport>>,
    /// `None` si el sistema no se pudo leer al arrancar.
    pub sys: Mutex<Option<System>>,
    pub chat: crate::chat::ChatRuntime,
    pub voice: crate::voice::VoiceRuntime,
    pub agenda: crate::agenda::AgendaRuntime,
    pub music: crate::music::MusicRuntime,
    pub update: crate::update::UpdateRuntime,
}

impl AppState {
    pub fn new(data_dir: PathBuf, service_root: PathBuf, config: Config, db: Database) -> Self {
        Self {
            data_dir,
            service_root,
            config: Mutex::new(config),
            db,
            engine: Mutex::new(None),
            engine_status: Mutex::new(EngineStatus::Detenido),
            hardware: Mutex::new(None),
            sys: Mutex::new(nova_core::diagnostics::new_system().ok()),
            chat: crate::chat::ChatRuntime::default(),
            voice: crate::voice::VoiceRuntime::default(),
            agenda: crate::agenda::AgendaRuntime::default(),
            music: crate::music::MusicRuntime::default(),
            update: crate::update::UpdateRuntime::default(),
        }
    }

    /// Procesos que cuentan como consumo de NOVA.
    pub fn nova_pids(&self) -> Vec<u32> {
        let mut pids = vec![std::process::id()];
        if let Some(engine) = self.engine.lock().unwrap().as_ref() {
            pids.push(engine.pid());
        }
        pids
    }
}

/// Carpeta del servicio de voz: la del repositorio si la app se compiló en
/// este equipo (desarrollo, o instalador hecho en tu PC), o la copia que trae
/// el instalador junto a la app.
pub fn service_root(resource_dir: Option<PathBuf>) -> PathBuf {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("services")
        .join("voice");
    pick_service_root(repo, resource_dir.map(|d| d.join("voice")))
}

fn pick_service_root(repo: PathBuf, bundled: Option<PathBuf>) -> PathBuf {
    let has_package = |dir: &PathBuf| dir.join("src").join("nova_voice").is_dir();
    match bundled {
        Some(bundled) if !has_package(&repo) && has_package(&bundled) => bundled,
        _ => repo,
    }
}

fn set_status(app: &AppHandle, status: EngineStatus) {
    let state = app.state::<AppState>();
    *state.engine_status.lock().unwrap() = status.clone();
    let _ = app.emit("engine-status", status);
}

/// Arranca (o reinicia) el motor local en un hilo aparte para no trabar la ventana.
pub fn start_engine(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if let Some(mut old) = state.engine.lock().unwrap().take() {
            old.stop();
        }
        set_status(&app, EngineStatus::Iniciando);

        let configured = state.config.lock().unwrap().engine.python_path.clone();
        let Some(python) = find_python(configured.as_deref(), &state.service_root) else {
            let message =
                "No encontré el entorno de Python del motor. Sigue los pasos de INSTALLATION.md."
                    .to_string();
            log_engine(&state, "error", Some(&message));
            set_status(&app, EngineStatus::Fallo { message });
            return;
        };
        let launch = EngineLaunch {
            python,
            package_dir: state.service_root.join("src"),
            data_dir: state.data_dir.clone(),
        };
        let result = Engine::start(&launch).and_then(|mut engine| {
            let health = engine.wait_healthy(Duration::from_secs(20))?;
            Ok((engine, health))
        });
        match result {
            Ok((engine, health)) => {
                let status = EngineStatus::Activo {
                    port: engine.port(),
                    pid: engine.pid(),
                    version: health.version,
                };
                let (port, token) = (engine.port(), engine.token().to_string());
                *state.engine.lock().unwrap() = Some(engine);
                crate::voice::connect(&app, port, &token);
                log_engine(&state, "ok", None);
                set_status(&app, status);
            }
            Err(err) => {
                let message = err.to_string();
                log_engine(&state, "error", Some(&message));
                set_status(&app, EngineStatus::Fallo { message });
            }
        }
    });
}

fn log_engine(state: &AppState, status: &str, detail: Option<&str>) {
    if let Err(err) = state
        .db
        .log_action("sistema", "iniciar_motor", &json!({}), status, detail)
    {
        log::warn!("no pude registrar el arranque del motor: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_repo_and_falls_back_to_the_bundled_copy() {
        let dir = std::env::temp_dir().join(format!("nova-root-{}", std::process::id()));
        let repo = dir.join("repo");
        let bundled = dir.join("bundled");
        std::fs::create_dir_all(bundled.join("src").join("nova_voice")).unwrap();
        assert_eq!(
            pick_service_root(repo.clone(), Some(bundled.clone())),
            bundled
        );
        std::fs::create_dir_all(repo.join("src").join("nova_voice")).unwrap();
        assert_eq!(pick_service_root(repo.clone(), Some(bundled)), repo);
        assert_eq!(pick_service_root(repo.clone(), None), repo);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
