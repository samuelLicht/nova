//! Diagnóstico de hardware y consumo en vivo.
//!
//! La GPU se lee con `nvidia-smi` si existe. No se carga ningún controlador
//! ni se toca ningún proceso ajeno: solo se leen datos públicos del sistema.

use std::process::Command;

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::error::{NovaError, Result};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GpuInfo {
    pub name: String,
    pub vram_total_mb: u64,
    pub vram_used_mb: u64,
    pub utilization_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HardwareReport {
    pub os: String,
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub cpu_threads: usize,
    pub ram_total_mb: u64,
    pub gpus: Vec<GpuInfo>,
    pub recommendation: Recommendation,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Recommendation {
    /// Modelo de lenguaje para Ollama.
    pub llm_model: String,
    /// Modelo de faster-whisper.
    pub stt_model: String,
    /// `cuda` o `cpu`.
    pub stt_device: String,
    pub tts_engine: String,
    /// VRAM aproximada que usa NOVA con todo cargado.
    pub estimated_vram_mb: u64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveStats {
    pub cpu_percent: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub gpu: Option<GpuInfo>,
    /// Lo que consume NOVA (la app y su motor local).
    pub nova_ram_mb: u64,
    pub nova_cpu_percent: f32,
}

const MB: u64 = 1024 * 1024;

/// Crea el lector del sistema que usan las mediciones.
pub fn new_system() -> Result<System> {
    System::new().map_err(|e| NovaError::System(e.to_string()))
}

pub fn hardware_report() -> Result<HardwareReport> {
    let mut sys = new_system()?;
    sys.refresh_cpu_all();
    sys.refresh_memory();
    let gpus = query_nvidia_gpus();
    let ram_total_mb = sys.total_memory() / MB;
    let vram = gpus.iter().map(|g| g.vram_total_mb).max().unwrap_or(0);
    Ok(HardwareReport {
        os: System::long_os_version().unwrap_or_else(|_| "desconocido".into()),
        cpu_name: sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_else(|| "desconocido".into()),
        cpu_cores: System::physical_core_count().unwrap_or(0),
        cpu_threads: sys.cpus().len(),
        ram_total_mb,
        recommendation: recommend(vram, ram_total_mb),
        gpus,
    })
}

/// Mide el consumo. `sys` se reutiliza entre llamadas porque el uso de CPU
/// se calcula como diferencia entre dos lecturas.
///
/// Cuenta también los procesos hijos: la vista web de la ventana (WebView2) y
/// el proceso de la voz natural.
pub fn live_stats(sys: &mut System, nova_pids: &[u32]) -> LiveStats {
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let pids = if nova_pids.is_empty() {
        Vec::new()
    } else {
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let pairs: Vec<(u32, Option<u32>)> = sys
            .processes()
            .iter()
            .map(|(pid, p)| (pid.as_u32(), p.parent().map(Pid::as_u32)))
            .collect();
        family(nova_pids, &pairs)
            .into_iter()
            .map(Pid::from_u32)
            .collect::<Vec<_>>()
    };
    let (nova_ram, nova_cpu) = pids
        .iter()
        .filter_map(|pid| sys.process(*pid))
        .fold((0u64, 0f32), |(ram, cpu), p| {
            (ram + p.memory(), cpu + p.cpu_usage())
        });
    let threads = sys.cpus().len().max(1) as f32;
    LiveStats {
        cpu_percent: sys.global_cpu_usage(),
        ram_used_mb: sys.used_memory() / MB,
        ram_total_mb: sys.total_memory() / MB,
        gpu: query_nvidia_gpus().into_iter().next(),
        nova_ram_mb: nova_ram / MB,
        // sysinfo suma todos los núcleos; se normaliza a 0-100 % del equipo.
        nova_cpu_percent: nova_cpu / threads,
    }
}

/// Los procesos de `roots` y todos sus descendientes, a partir de pares
/// (proceso, padre).
pub fn family(roots: &[u32], pairs: &[(u32, Option<u32>)]) -> Vec<u32> {
    let mut found: Vec<u32> = roots.to_vec();
    loop {
        let before = found.len();
        for (pid, parent) in pairs {
            if let Some(parent) = parent {
                if found.contains(parent) && !found.contains(pid) {
                    found.push(*pid);
                }
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// Elige modelos según la VRAM y la RAM, dejando margen para el resto del equipo.
pub fn recommend(vram_mb: u64, ram_mb: u64) -> Recommendation {
    if vram_mb >= 10_000 {
        Recommendation {
            llm_model: "qwen3.5:9b".into(),
            stt_model: "large-v3-turbo".into(),
            stt_device: "cuda".into(),
            tts_engine: "kokoro".into(),
            estimated_vram_mb: 8_200,
            reason: "La GPU tiene VRAM de sobra para el modelo 9B y el oído en GPU, con margen para otras apps.".into(),
        }
    } else if vram_mb >= 6_000 {
        Recommendation {
            llm_model: "qwen3.5:4b".into(),
            stt_model: "small".into(),
            stt_device: "cuda".into(),
            tts_engine: "kokoro".into(),
            estimated_vram_mb: 4_400,
            reason: "La GPU alcanza para el modelo 4B; el 9B la dejaría sin margen.".into(),
        }
    } else if ram_mb >= 16_000 {
        Recommendation {
            llm_model: "qwen3.5:2b".into(),
            stt_model: "base".into(),
            stt_device: "cpu".into(),
            tts_engine: "piper".into(),
            estimated_vram_mb: 0,
            reason: "No hay GPU NVIDIA compatible; se usa un modelo pequeño en CPU.".into(),
        }
    } else {
        Recommendation {
            llm_model: "qwen3.5:0.8b".into(),
            stt_model: "base".into(),
            stt_device: "cpu".into(),
            tts_engine: "piper".into(),
            estimated_vram_mb: 0,
            reason: "Poca memoria disponible; se usa el modelo más liviano.".into(),
        }
    }
}

fn query_nvidia_gpus() -> Vec<GpuInfo> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.total,memory.used,utilization.gpu",
        "--format=csv,noheader,nounits",
    ]);
    hide_console(&mut cmd);
    match cmd.output() {
        Ok(out) if out.status.success() => parse_nvidia_smi(&String::from_utf8_lossy(&out.stdout)),
        _ => Vec::new(),
    }
}

/// Convierte la salida CSV de `nvidia-smi` en datos.
pub fn parse_nvidia_smi(csv: &str) -> Vec<GpuInfo> {
    csv.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split(',').map(str::trim).collect();
            if cols.len() < 3 || cols[0].is_empty() {
                return None;
            }
            Some(GpuInfo {
                name: cols[0].to_string(),
                vram_total_mb: cols[1].parse().ok()?,
                vram_used_mb: cols[2].parse().unwrap_or(0),
                utilization_percent: cols.get(3).and_then(|v| v.parse().ok()),
            })
        })
        .collect()
}

/// En Windows evita que se abra una ventana de consola al lanzar procesos.
pub fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

#[cfg(test)]
mod tests {

    #[test]
    fn counts_child_processes() {
        let pairs = [
            (10, Some(1)),
            (20, Some(10)),
            (21, Some(20)),
            (30, Some(2)),
            (40, None),
        ];
        let mut family = family(&[10], &pairs);
        family.sort_unstable();
        assert_eq!(family, vec![10, 20, 21]);
        assert_eq!(super::family(&[], &pairs), Vec::<u32>::new());
    }

    use super::*;

    #[test]
    fn parses_nvidia_smi_output() {
        let gpus = parse_nvidia_smi("NVIDIA GeForce RTX 4070 SUPER, 12282, 1034, 7\n");
        assert_eq!(
            gpus,
            vec![GpuInfo {
                name: "NVIDIA GeForce RTX 4070 SUPER".into(),
                vram_total_mb: 12282,
                vram_used_mb: 1034,
                utilization_percent: Some(7),
            }]
        );
    }

    #[test]
    fn ignores_garbage_lines() {
        assert!(parse_nvidia_smi("").is_empty());
        assert!(parse_nvidia_smi("No devices were found\n").is_empty());
        let gpus = parse_nvidia_smi("GPU A, 8192, 0, [N/A]\n, 1, 2, 3\n");
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].utilization_percent, None);
    }

    #[test]
    fn recommends_by_vram() {
        // RTX 4070 SUPER con 12 GB y 32 GB de RAM.
        let rec = recommend(12_282, 32_400);
        assert_eq!(rec.llm_model, "qwen3.5:9b");
        assert_eq!(rec.stt_device, "cuda");
        assert!(rec.estimated_vram_mb + 3_000 < 12_282, "debe quedar margen");

        assert_eq!(recommend(8_192, 16_000).llm_model, "qwen3.5:4b");
        assert_eq!(recommend(0, 32_000).stt_device, "cpu");
        assert_eq!(recommend(0, 8_000).llm_model, "qwen3.5:0.8b");
    }

    #[test]
    fn report_runs_on_this_machine() {
        let report = hardware_report().unwrap();
        assert!(report.cpu_threads > 0);
        assert!(report.ram_total_mb > 0);
    }

    #[test]
    fn live_stats_measure_this_process() {
        let mut sys = new_system().unwrap();
        let stats = live_stats(&mut sys, &[std::process::id()]);
        assert!(stats.ram_total_mb > 0);
        assert!(stats.nova_ram_mb > 0);
    }
}
