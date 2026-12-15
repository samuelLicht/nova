//! «Buscar actualización»: NOVA se actualiza desde la carpeta del proyecto en
//! tu PC. Baja los cambios de GitHub con tu git, compila el instalador y lo
//! abre. Todo queda en tu PC y en tu repo privado.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

/// Lo más largo que se muestra de una línea del registro.
const LINE_MAX: usize = 160;

#[derive(Default)]
pub struct UpdateRuntime {
    busy: AtomicBool,
    progress: Mutex<UpdateProgress>,
}

#[derive(Serialize, Clone, Default)]
pub struct UpdateCheck {
    /// Cambios en GitHub que tu carpeta todavía no tiene.
    pub behind: usize,
    /// Resumen en palabras: «2 novedades y 1 arreglo».
    pub summary: String,
    /// Tu carpeta tiene cambios sin guardar en git: no se actualiza encima.
    pub dirty: bool,
    /// NOVA corre con `pnpm dev`: se bajan los cambios, pero no se instala.
    pub dev: bool,
}

#[derive(Serialize, Clone, Default)]
pub struct UpdateProgress {
    pub running: bool,
    /// Paso actual, dicho para personas.
    pub step: String,
    /// Última línea de lo que está haciendo, para ver que avanza.
    pub line: String,
    pub done: bool,
    pub error: Option<String>,
}

/// Carpeta del proyecto donde se compiló esta copia de NOVA.
fn repo_root() -> CmdResult<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..");
    let root = root.canonicalize().map_err(|_| no_repo())?;
    if !root.join(".git").exists() {
        return Err(no_repo());
    }
    Ok(simplify(root))
}

fn no_repo() -> String {
    "Esta copia de NOVA no se hizo desde tu carpeta del proyecto, así que no puedo actualizarla desde aquí.".into()
}

/// En Windows, canonicalize deja `\\?\C:\…`, que git y pnpm no siempre aceptan.
fn simplify(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

fn tool(name: &str) -> Command {
    // pnpm en Windows es un .cmd.
    let program = if cfg!(windows) && name == "pnpm" {
        "pnpm.cmd"
    } else {
        name
    };
    let mut cmd = Command::new(program);
    nova_core::diagnostics::hide_console(&mut cmd);
    // Que git nunca se quede esperando una contraseña en una ventana oculta.
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("CARGO_TERM_COLOR", "never");
    cmd
}

fn missing(name: &str, err: std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        format!("No encontré {name} en tu PC. Revisa que esté instalado y en el PATH.")
    } else {
        format!("No pude ejecutar {name}: {err}")
    }
}

/// Ejecuta y devuelve lo que escribió, o el error con su última línea.
fn output(name: &str, args: &[&str], dir: &Path) -> CmdResult<String> {
    let out = tool(name)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| missing(name, e))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("{name} falló: {}", last_line(&err)))
    }
}

fn last_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("");
    let mut cut: String = line.chars().take(LINE_MAX).collect();
    if line.chars().count() > LINE_MAX {
        cut.push('…');
    }
    cut
}

/// «2 novedades y 1 arreglo» a partir de los títulos de los cambios.
pub fn summarize(subjects: &[&str]) -> String {
    let (mut feats, mut fixes, mut others) = (0, 0, 0);
    for subject in subjects {
        let kind = subject
            .split([':', '(', '!'])
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        match kind.as_str() {
            "feat" => feats += 1,
            "fix" => fixes += 1,
            _ => others += 1,
        }
    }
    let part = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let parts: Vec<String> = [
        part(feats, "novedad", "novedades"),
        part(fixes, "arreglo", "arreglos"),
        part(others, "mejora interna", "mejoras internas"),
    ]
    .into_iter()
    .flatten()
    .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} y {last}", rest.join(", ")),
    }
}

/// ¿Alguno de los archivos cambiados es este?
fn touched(changed: &str, paths: &[&str]) -> bool {
    changed
        .lines()
        .map(str::trim)
        .any(|line| paths.contains(&line))
}

/// Opciones de `uv sync` según lo que ya tienes instalado. `--inexact` no
/// quita nada (por ejemplo, el PyTorch con CUDA que instalaste aparte).
pub fn uv_args(cuda: bool, natural: bool) -> Vec<&'static str> {
    let mut args = vec!["sync", "--inexact"];
    if cuda {
        args.extend(["--extra", "cuda"]);
    }
    if natural {
        args.extend(["--extra", "natural"]);
    }
    args
}

fn site_packages(voice: &Path) -> PathBuf {
    if cfg!(windows) {
        voice.join(".venv").join("Lib").join("site-packages")
    } else {
        voice.join(".venv").join("lib")
    }
}

/// El instalador más nuevo, hecho después de `since`.
pub fn pick_installer(found: Vec<(PathBuf, SystemTime)>, since: SystemTime) -> Option<PathBuf> {
    found
        .into_iter()
        .filter(|(path, when)| {
            *when >= since
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with("-setup.exe"))
        })
        .max_by_key(|(_, when)| *when)
        .map(|(path, _)| path)
}

fn installers(root: &Path) -> Vec<(PathBuf, SystemTime)> {
    let dir = root
        .join("target")
        .join("release")
        .join("bundle")
        .join("nsis");
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let when = e.metadata().ok()?.modified().ok()?;
                    Some((e.path(), when))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
pub async fn update_check() -> CmdResult<UpdateCheck> {
    tauri::async_runtime::spawn_blocking(check)
        .await
        .map_err(|e| e.to_string())?
}

fn check() -> CmdResult<UpdateCheck> {
    let root = repo_root()?;
    output("git", &["fetch", "--quiet", "origin"], &root).map_err(|e| {
        format!("No pude revisar GitHub ({e}). Revisa tu internet y que `git pull` funcione en tu carpeta nova.")
    })?;
    let behind = output("git", &["rev-list", "--count", "HEAD..@{u}"], &root)?
        .trim()
        .parse()
        .unwrap_or(0);
    let log = output("git", &["log", "--format=%s", "HEAD..@{u}"], &root)?;
    let subjects: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    let dirty = !output(
        "git",
        &["status", "--porcelain", "--untracked-files=no"],
        &root,
    )?
    .trim()
    .is_empty();
    Ok(UpdateCheck {
        behind,
        summary: summarize(&subjects),
        dirty,
        dev: cfg!(debug_assertions),
    })
}

#[tauri::command]
pub fn update_status(state: State<'_, AppState>) -> UpdateProgress {
    state.update.progress.lock().unwrap().clone()
}

#[tauri::command]
pub fn update_start(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    if state.update.busy.swap(true, Ordering::SeqCst) {
        return Err("Ya se está actualizando.".into());
    }
    let handle = app.clone();
    std::thread::Builder::new()
        .name("nova-actualizar".into())
        .spawn(move || {
            let result = run(&handle);
            let state = handle.state::<AppState>();
            let (status, error) = match &result {
                Ok(_) => ("ok", None),
                Err(e) => ("error", Some(e.as_str())),
            };
            let _ = state
                .db
                .log_action("usuario", "actualizar_nova", &json!({}), status, error);
            set(&handle, |p| {
                p.running = false;
                p.done = result.is_ok();
                p.error = result.as_ref().err().cloned();
                if let Ok((step, _)) = &result {
                    p.step = step.clone();
                }
            });
            state.update.busy.store(false, Ordering::SeqCst);
            if let Ok((_, Some(installer))) = result {
                open_installer(&handle, &installer);
            }
        })
        .map_err(|e| {
            state.update.busy.store(false, Ordering::SeqCst);
            e.to_string()
        })?;
    Ok(())
}

/// Abre el instalador y cierra NOVA para que pueda reemplazarla.
fn open_installer(app: &AppHandle, installer: &Path) {
    match Command::new(installer).spawn() {
        Ok(_) => {
            let handle = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                handle.exit(0);
            });
        }
        Err(e) => set(app, |p| {
            p.done = false;
            p.error = Some(format!(
                "No pude abrir el instalador ({e}). Está en {}",
                installer.display()
            ));
        }),
    }
}

fn set(app: &AppHandle, change: impl FnOnce(&mut UpdateProgress)) {
    let state = app.state::<AppState>();
    let snapshot = {
        let mut progress = state.update.progress.lock().unwrap();
        change(&mut progress);
        progress.clone()
    };
    let _ = app.emit("update-progress", snapshot);
}

fn step(app: &AppHandle, text: &str) {
    set(app, |p| {
        p.step = text.into();
        p.line.clear();
    });
}

/// Los pasos de la actualización. Devuelve el texto final y el instalador.
fn run(app: &AppHandle) -> CmdResult<(String, Option<PathBuf>)> {
    set(app, |p| {
        *p = UpdateProgress {
            running: true,
            ..Default::default()
        }
    });
    let root = repo_root()?;
    let log_path = app.state::<AppState>().data_dir.join("actualizacion.log");
    let log = Arc::new(Mutex::new(
        std::fs::File::create(&log_path).map_err(|e| e.to_string())?,
    ));

    step(app, "Bajando los cambios de GitHub");
    let before = output("git", &["rev-parse", "HEAD"], &root)?;
    let before = before.trim();
    stream(app, &log, "git", &["pull", "--ff-only"], &root).map_err(|e| {
        format!("{e}. Si cambiaste archivos en tu carpeta nova, guárdalos con git o descártalos y vuelve a intentar.")
    })?;
    let changed = output(
        "git",
        &["diff", "--name-only", &format!("{before}..HEAD")],
        &root,
    )?;

    if touched(&changed, &["pnpm-lock.yaml"]) {
        step(app, "Instalando las dependencias de la interfaz");
        stream(app, &log, "pnpm", &["install", "--frozen-lockfile"], &root)?;
    }

    if touched(
        &changed,
        &["services/voice/pyproject.toml", "services/voice/uv.lock"],
    ) {
        step(app, "Actualizando el motor de voz");
        let voice = root.join("services").join("voice");
        let site = site_packages(&voice);
        let cuda = site.join("nvidia").exists();
        let natural = site.join("chatterbox").exists();
        // Windows no deja cambiar archivos que el motor tiene abiertos.
        let state = app.state::<AppState>();
        if let Some(mut engine) = state.engine.lock().unwrap().take() {
            engine.stop();
        }
        let synced = stream(app, &log, "uv", &uv_args(cuda, natural), &voice);
        crate::state::start_engine(app.clone());
        synced?;
    }

    if cfg!(debug_assertions) {
        return Ok((
            "Cambios bajados. Cierra `pnpm dev` y ábrelo de nuevo para verlos.".into(),
            None,
        ));
    }

    step(app, "Compilando la versión nueva (tarda unos minutos)");
    let started = SystemTime::now() - Duration::from_secs(5);
    stream(app, &log, "pnpm", &["build"], &root)?;

    let installer = pick_installer(installers(&root), started).ok_or_else(|| {
        "Compiló, pero no encontré el instalador nuevo en target\\release\\bundle\\nsis."
            .to_string()
    })?;
    Ok((
        "Listo. Se abre el instalador y NOVA se cierra para que la actualice.".into(),
        Some(installer),
    ))
}

/// Ejecuta mostrando su última línea en la app y guardándolo todo en el registro.
fn stream(
    app: &AppHandle,
    log: &Arc<Mutex<std::fs::File>>,
    name: &str,
    args: &[&str],
    dir: &Path,
) -> CmdResult<()> {
    let _ = writeln!(log.lock().unwrap(), "\n> {name} {}", args.join(" "));
    let mut child = tool(name)
        .args(args)
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| missing(name, e))?;
    let last = Arc::new(Mutex::new(String::new()));
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|pipe| {
        let (app, log, last) = (app.clone(), log.clone(), last.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = writeln!(log.lock().unwrap(), "{line}");
                let shown = last_line(&line);
                if shown.is_empty() {
                    continue;
                }
                *last.lock().unwrap() = shown.clone();
                set(&app, |p| p.line = shown);
            }
        })
    })
    .collect();
    let status = child.wait().map_err(|e| e.to_string())?;
    for reader in readers {
        let _ = reader.join();
    }
    if status.success() {
        Ok(())
    } else {
        let line = last.lock().unwrap().clone();
        Err(if line.is_empty() {
            format!("{name} falló")
        } else {
            format!("{name} falló: {line}")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_up_the_changes_in_spanish() {
        assert_eq!(
            summarize(&["feat(voice): x", "fix(windows): y", "feat: z", "docs: w"]),
            "2 novedades, 1 arreglo y 1 mejora interna"
        );
        assert_eq!(summarize(&["fix: a"]), "1 arreglo");
        assert_eq!(summarize(&[]), "");
    }

    #[test]
    fn keeps_the_voice_extras_you_have() {
        assert_eq!(uv_args(false, false), ["sync", "--inexact"]);
        assert_eq!(
            uv_args(true, true),
            ["sync", "--inexact", "--extra", "cuda", "--extra", "natural"]
        );
    }

    #[test]
    fn picks_the_newest_installer_after_the_build() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let old = (
            PathBuf::from("NOVA_0.1.0_x64-setup.exe"),
            start - Duration::from_secs(10),
        );
        let new = (
            PathBuf::from("NOVA_0.2.0_x64-setup.exe"),
            start + Duration::from_secs(10),
        );
        let other = (PathBuf::from("notas.txt"), start + Duration::from_secs(20));
        assert_eq!(
            pick_installer(vec![old.clone(), new.clone(), other], start),
            Some(new.0)
        );
        assert_eq!(pick_installer(vec![old], start), None);
    }

    #[test]
    fn finds_changed_lock_files() {
        let changed = "apps/desktop/src/App.tsx\npnpm-lock.yaml\n";
        assert!(touched(changed, &["pnpm-lock.yaml"]));
        assert!(!touched(changed, &["services/voice/uv.lock"]));
    }

    #[test]
    fn shortens_long_lines() {
        let long = "a".repeat(200);
        assert_eq!(
            last_line(&format!("x\n{long}\n\n")).chars().count(),
            LINE_MAX + 1
        );
        assert_eq!(last_line("  hola  "), "hola");
    }
}
