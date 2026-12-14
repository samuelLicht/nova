//! Arranque y supervisión del motor local de voz (servicio en Python).
//!
//! El motor escucha solo en 127.0.0.1, en un puerto libre elegido al azar,
//! y exige un token que cambia en cada arranque. El token nunca se escribe
//! en disco ni en los registros. Si NOVA se cierra, la tubería de entrada
//! del motor se cierra y el motor termina solo.

use std::fs::{self, OpenOptions};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::diagnostics::hide_console;
use crate::error::{NovaError, Result};

pub const SERVICE_NAME: &str = "nova-voice";

#[derive(Debug, Clone)]
pub struct EngineLaunch {
    pub python: PathBuf,
    /// Carpeta `src` del paquete `nova_voice`.
    pub package_dir: PathBuf,
    pub data_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Health {
    pub status: String,
    pub service: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EngineStatus {
    Detenido,
    Iniciando,
    Activo {
        port: u16,
        pid: u32,
        version: String,
    },
    Fallo {
        message: String,
    },
}

pub struct Engine {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    token: String,
    log_path: PathBuf,
    log_start: u64,
}

impl Engine {
    pub fn start(launch: &EngineLaunch) -> Result<Self> {
        if !launch.python.exists() {
            return Err(NovaError::Engine(format!(
                "no encontré Python en «{}»",
                launch.python.display()
            )));
        }
        let port = free_port()?;
        let token = generate_token()?;
        let logs = launch.data_dir.join("logs");
        fs::create_dir_all(&logs)?;
        let log_path = logs.join("engine.log");
        let log_start = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)?;

        let mut cmd = Command::new(&launch.python);
        cmd.args(["-m", "nova_voice"])
            .env("NOVA_PORT", port.to_string())
            .env("NOVA_TOKEN", &token)
            .env("NOVA_DATA_DIR", &launch.data_dir)
            .env("PYTHONPATH", &launch.package_dir)
            .env("PYTHONUNBUFFERED", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log));
        hide_console(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| NovaError::Engine(format!("no pude iniciar el motor: {e}")))?;
        let stdin = child.stdin.take();
        Ok(Self {
            child,
            stdin,
            port,
            token,
            log_path,
            log_start,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Espera a que el motor responda. Si el proceso muere antes, falla de una vez.
    pub fn wait_healthy(&mut self, timeout: Duration) -> Result<Health> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait()? {
                let tail = fs::read(&self.log_path)
                    .map(|bytes| {
                        let start = (self.log_start as usize).min(bytes.len());
                        String::from_utf8_lossy(&bytes[start..]).into_owned()
                    })
                    .unwrap_or_default();
                return Err(NovaError::Engine(crash_message(&status.to_string(), &tail)));
            }
            if let Ok(health) = health(self.port, &self.token) {
                return Ok(health);
            }
            if Instant::now() >= deadline {
                return Err(NovaError::Engine(
                    "el motor no respondió a tiempo; revisa logs/engine.log".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Cierra la entrada del motor para que termine solo; si no, lo detiene.
    pub fn stop(&mut self) {
        self.stdin.take();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Consulta `/health` del motor con su token.
pub fn health(port: u16, token: &str) -> Result<Health> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(800)))
        .build()
        .into();
    let mut response = agent
        .get(format!("http://127.0.0.1:{port}/health"))
        .header("Authorization", format!("Bearer {token}"))
        .call()
        .map_err(|e| NovaError::Engine(e.to_string()))?;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| NovaError::Engine(e.to_string()))?;
    let health: Health =
        serde_json::from_str(&body).map_err(|e| NovaError::Engine(e.to_string()))?;
    if health.service != SERVICE_NAME {
        return Err(NovaError::Engine(format!(
            "respondió otro servicio: {}",
            health.service
        )));
    }
    Ok(health)
}

/// Busca el Python del motor: primero el configurado, después el entorno
/// virtual del repositorio.
pub fn find_python(configured: Option<&Path>, service_root: &Path) -> Option<PathBuf> {
    if let Some(path) = configured {
        return path.exists().then(|| path.to_path_buf());
    }
    let venv = service_root.join(".venv");
    [
        venv.join("Scripts").join("python.exe"),
        venv.join("bin").join("python"),
    ]
    .into_iter()
    .find(|p| p.exists())
}

/// Token aleatorio de 256 bits en hexadecimal.
pub fn generate_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| NovaError::Engine(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_and_unique() {
        let a = generate_token().unwrap();
        let b = generate_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn free_port_is_usable() {
        // Otra prueba en paralelo puede tomar el mismo puerto justo después,
        // así que solo se revisa que sea un puerto de usuario.
        let port = free_port().unwrap();
        assert!(port >= 1024);
    }

    #[test]
    fn find_python_prefers_configured() {
        let dir = tempfile::tempdir().unwrap();
        let configured = dir.path().join("python.exe");
        assert_eq!(find_python(Some(&configured), dir.path()), None);
        fs::write(&configured, "").unwrap();
        assert_eq!(
            find_python(Some(&configured), dir.path()),
            Some(configured.clone())
        );
        let venv_python = dir.path().join(".venv").join("bin").join("python");
        fs::create_dir_all(venv_python.parent().unwrap()).unwrap();
        fs::write(&venv_python, "").unwrap();
        assert_eq!(find_python(None, dir.path()), Some(venv_python));
    }

    #[test]
    fn start_fails_cleanly_without_python() {
        let dir = tempfile::tempdir().unwrap();
        let launch = EngineLaunch {
            python: dir.path().join("no-existe"),
            package_dir: dir.path().to_path_buf(),
            data_dir: dir.path().to_path_buf(),
        };
        assert!(Engine::start(&launch).is_err());
    }

    #[test]
    fn health_fails_when_nothing_listens() {
        let port = free_port().unwrap();
        assert!(health(port, "x").is_err());
    }
}

/// Explica por qué el motor se cerró al arrancar a partir de lo que escribió en el registro.
fn crash_message(status: &str, output: &str) -> String {
    let missing = output.lines().rev().find_map(|line| {
        let rest = line.split("No module named ").nth(1)?;
        let name = rest.trim().trim_matches(['\'', '"']);
        Some(name.split('.').next().unwrap_or(name).to_string())
    });
    if let Some(module) = missing {
        return format!(
            "al motor le falta la biblioteca «{module}». Instala las dependencias del motor \
             (en services\\voice: .venv\\Scripts\\python -m pip install -e \".[cuda]\") \
             y vuelve a abrir NOVA"
        );
    }
    match output.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
        Some(last) => format!("el motor se cerró al arrancar ({status}): {last}"),
        None => format!("el motor se cerró al arrancar ({status}); revisa logs/engine.log"),
    }
}

#[cfg(test)]
mod crash_tests {
    use super::crash_message;

    #[test]
    fn a_missing_module_says_what_to_install() {
        let out = "Traceback (most recent call last):\n  File \"x\"\nModuleNotFoundError: No module named 'faster_whisper.audio'\n";
        let msg = crash_message("exit code: 1", out);
        assert!(msg.contains("«faster_whisper»"), "{msg}");
        assert!(msg.contains("pip install"), "{msg}");
    }

    #[test]
    fn other_crashes_show_the_last_line() {
        let msg = crash_message("exit code: 1", "algo\nOSError: puerto ocupado\n\n");
        assert!(msg.ends_with("OSError: puerto ocupado"), "{msg}");
        assert!(crash_message("exit code: 1", "").contains("logs/engine.log"));
    }
}
