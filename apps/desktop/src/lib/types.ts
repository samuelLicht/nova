// Tipos que reflejan las estructuras del núcleo en Rust (serde).

export type PerformanceProfile = "bajo" | "equilibrado" | "rendimiento";

export interface Config {
  user: { name: string; nickname: string; timezone: string };
  appearance: { accent: string; reduce_motion: boolean | null };
  voice: {
    passive_listening: boolean;
    wake_phrases: string[];
    tts_engine: string;
    tts_voice: string;
    input_device: string | null;
    output_device: string | null;
    activation_sound: boolean;
  };
  ai: { ollama_url: string; model: string; keep_alive_secs: number };
  permissions: { allowed_folders: string[] };
  performance: { profile: PerformanceProfile };
  startup: { autostart: boolean; start_minimized: boolean };
  engine: { python_path: string | null };
}

export interface GpuInfo {
  name: string;
  vram_total_mb: number;
  vram_used_mb: number;
  utilization_percent: number | null;
}

export interface Recommendation {
  llm_model: string;
  stt_model: string;
  stt_device: string;
  tts_engine: string;
  estimated_vram_mb: number;
  reason: string;
}

export interface HardwareReport {
  os: string;
  cpu_name: string;
  cpu_cores: number;
  cpu_threads: number;
  ram_total_mb: number;
  gpus: GpuInfo[];
  recommendation: Recommendation;
}

export interface LiveStats {
  cpu_percent: number;
  ram_used_mb: number;
  ram_total_mb: number;
  gpu: GpuInfo | null;
  nova_ram_mb: number;
  nova_cpu_percent: number;
}

export type EngineStatus =
  | { state: "detenido" }
  | { state: "iniciando" }
  | { state: "activo"; port: number; pid: number; version: string }
  | { state: "fallo"; message: string };

export interface ActionEntry {
  id: number;
  created_at: string;
  source: string;
  action: string;
  params: unknown;
  status: "ok" | "error" | "cancelada" | "pendiente";
  detail: string | null;
}
