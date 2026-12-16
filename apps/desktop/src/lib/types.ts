// Tipos que reflejan las estructuras del núcleo en Rust (serde).

export type PerformanceProfile = "bajo" | "equilibrado" | "rendimiento";

export interface Config {
  user: { name: string; nickname: string; timezone: string };
  appearance: { accent: string; reduce_motion: boolean | null };
  voice: {
    passive_listening: boolean;
    wake_phrases: string[];
    wake_strict: boolean;
    own_wake_detector: boolean;
    tts_engine: "chatterbox" | "kokoro";
    tts_voice: string;
    input_device: string | null;
    output_device: string | null;
    activation_sound: boolean;
    tts_speed: number;
    speak_replies: boolean;
    /** Segundos que sigue escuchando después de responder; 0 lo apaga. */
    conversation_secs: number;
    hotkey: string;
    /** Atajo para pausar o reanudar la escucha; vacío: sin atajo. */
    pause_hotkey: string;
    /** Atajo para dictar en la ventana que estás usando; vacío: sin atajo. */
    dictation_hotkey: string;
    /** No escuchar la frase mientras una app de llamadas usa el micrófono. */
    pause_in_calls: boolean;
    call_apps: string[];
    floating_core: boolean;
    wake_model: string;
    stt_model: string;
  };
  ai: {
    ollama_url: string;
    model: string;
    keep_alive_secs: number;
    think: boolean;
    context_tokens: number;
    /** Modelo de Ollama para buscar recuerdos por significado; vacío solo busca por palabras. */
    embed_model: string;
    /** Modelo de Ollama para mirar la pantalla; vacío usa el de la conversación. */
    vision_model: string;
  };
  permissions: { allowed_folders: string[]; search_contents: boolean };
  performance: { profile: PerformanceProfile };
  startup: { autostart: boolean; start_minimized: boolean };
  engine: { python_path: string | null };
  agenda: AgendaConfig;
  proactive: ProactiveConfig;
  gaming: GamingConfig;
  spotify: { client_id: string };
}

export interface GamingConfig {
  auto_detect: boolean;
  processes: string[];
  free_gpu: boolean;
}

export interface GamingStatus {
  process: string | null;
  game: string | null;
  manual: boolean;
}

export interface SpotifyStatus {
  client_id: string;
  connected: boolean;
  connecting: boolean;
  /** Dirección que hay que registrar en la app de Spotify. */
  redirect_uri: string;
  /** Página de permiso mientras se conecta, por si el navegador no abre. */
  auth_url: string | null;
}

export interface ListeningStatus {
  /** Pausada a mano. */
  manual: boolean;
  /** App de llamadas con el micrófono, si pausó la escucha. */
  call: string | null;
  paused: boolean;
}

export type InitiativeLevel = "apagada" | "baja" | "normal" | "alta";

export interface ProactiveConfig {
  level: InitiativeLevel;
  max_per_hour: number;
  focus: boolean;
  gaming: boolean;
  /** Decir el resumen del día la primera vez que usas el PC en la mañana. */
  morning_summary: boolean;
  /** Desde qué hora (HH:MM) vale el resumen; hasta el mediodía. */
  summary_from: string;
  /** Ciudad para el clima; vacío: sin clima. */
  weather_here: boolean;
}

export interface Memory {
  id: number;
  text: string;
  kind: string;
  indexed: boolean;
  created_at: string;
  updated_at: string;
}

export interface MemoryView {
  memories: Memory[];
  kinds: string[];
  model: string;
}

export interface EmbedStatus {
  available: boolean;
  model: string;
  ready: boolean;
}

export interface RoutineStep {
  tool: string;
  args: Record<string, string>;
}

export interface Routine {
  id: number;
  name: string;
  phrase: string;
  steps: RoutineStep[];
  at_time: string | null;
  days: string[];
  enabled: boolean;
  last_run: string | null;
}

export interface RoutineInput {
  name: string;
  phrase: string;
  steps: RoutineStep[];
  at_time: string | null;
  days: string;
  enabled: boolean;
}

export interface ToolParamInfo {
  name: string;
  description: string;
  required: boolean;
  options: string[] | null;
}

export interface ToolInfo {
  name: string;
  label: string;
  description: string;
  params: ToolParamInfo[];
}

export interface RuleView {
  id: number;
  kind: string;
  label: string;
  params: Record<string, string | number>;
  enabled: boolean;
  custom: boolean;
}

export interface Intervention {
  id: number;
  at: string;
  rule: string;
  message: string;
  status: "dicha" | "notificada" | "omitida";
  reason: string | null;
}

export interface AgendaConfig {
  /** Notificaciones de Windows para avisos y recordatorios. */
  notify: boolean;
  /** NOVA dice el aviso en voz alta (fuera de las horas de silencio). */
  speak_alerts: boolean;
  /** Hora del resumen del día ("HH:MM"); vacío lo apaga. */
  daily_summary: string;
  quiet_start: string;
  quiet_end: string;
  google_client_id: string;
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

export type Risk = "lectura" | "cambio" | "peligrosa";

export interface ToolCall {
  function: { name: string; arguments: unknown };
}

export interface Conversation {
  id: number;
  title: string;
  created_at: string;
  updated_at: string;
}

export interface StoredMessage {
  id: number;
  role: "user" | "assistant" | "tool";
  content: string;
  tool_calls: ToolCall[];
  tool_name: string | null;
  created_at: string;
}

export interface LlmStatus {
  available: boolean;
  version: string | null;
  model: string;
  model_ready: boolean;
  models: string[];
}

export type ChatEvent =
  | { type: "start"; conversation_id: number; title: string }
  | { type: "delta"; text: string }
  | { type: "round" }
  | { type: "retract"; text: string }
  | {
      type: "tool_start";
      id: string;
      name: string;
      label: string;
      args: unknown;
      risk: Risk;
      needs_confirmation: boolean;
      target?: string;
    }
  | { type: "tool_result"; id: string; ok: boolean; summary: string }
  | { type: "done"; content: string; stopped: boolean }
  | { type: "error"; kind: "sin_ollama" | "sin_modelo" | "otro"; message: string };

/** Estados del motor de voz. */
export type VoiceState = "apagado" | "pasivo" | "escuchando" | "cargando" | "transcribiendo" | "hablando";

export interface VoiceSnapshot {
  connected: boolean;
  state: VoiceState;
  /** "cuda", "cpu" o "sin cargar". */
  device: string;
}

export type NaturalState = "cargando" | "lista" | "apagada";

export interface VoiceModels {
  dir: string;
  kokoro: boolean;
  whisper: Record<string, boolean>;
  /** Modelos de la voz natural (Chatterbox) descargados. */
  natural: boolean;
  /** Chatterbox y PyTorch están instalados en el motor. */
  natural_installed: boolean;
  /** Cómo va la voz natural en el motor; `apagada` si se usa la ligera. */
  natural_state: NaturalState;
  ready: boolean;
  missing_mb: number;
}

export interface VoiceDevices {
  inputs: string[];
  outputs: string[];
  error?: string;
}

export type VoiceEvent =
  | { type: "voice_state"; state: VoiceState; device?: string }
  | { type: "wake" }
  | { type: "transcript"; text: string; wake: boolean }
  | { type: "no_speech" }
  | { type: "conversation_end" }
  | { type: "speak_start"; id: string }
  | { type: "speak_done"; id: string; ok: boolean; interrupted: boolean }
  | { type: "download"; file: string; done: number; total: number }
  | ({ type: "models" } & VoiceModels)
  | { type: "natural"; state: NaturalState }
  | { type: "voice_error"; kind: string; message: string };

/** Mensaje que llegó por voz y empieza un turno de chat. */
export interface ExternalMessage {
  text: string;
  source: "texto" | "voz";
  conversation_id: number | null;
}

// ---------- Agenda (fase 4) ----------

export type Priority = "baja" | "normal" | "alta";
export type Repeat = "no" | "diario" | "lunes_a_viernes" | "fines_de_semana" | "semanal" | "dias";

export interface Occurrence {
  event_id: number;
  title: string;
  start: string;
  end: string;
  priority: Priority;
  /** Texto como "de lunes a viernes"; null si no se repite. */
  repeat: string | null;
}

export interface AgendaEvent {
  id: number;
  title: string;
  start: string;
  end: string;
  rrule: string | null;
  repeat: string | null;
  remind_min: number | null;
  priority: Priority;
  google_id: string | null;
}

export interface Reminder {
  id: number;
  text: string;
  anchor: string;
  next: string | null;
  rrule: string | null;
  repeat: string | null;
  priority: Priority;
  google_id: string | null;
}

export interface Task {
  id: number;
  title: string;
  priority: Priority;
  due_on: string | null;
  done_at: string | null;
}

export interface AgendaView {
  events: Occurrence[];
  reminders: Reminder[];
  tasks: Task[];
  now: string;
}

export interface SavedEvent {
  event: AgendaEvent;
  conflicts: Occurrence[];
}

export type AgendaAlert =
  | { kind: "event"; event_id: number; title: string; start: string; minutes_before: number }
  | { kind: "reminder"; reminder_id: number; text: string; priority: Priority };

export interface GoogleStatus {
  client_id: string;
  has_secret: boolean;
  connected: boolean;
  connecting: boolean;
  pending: number;
  last_sync: string | null;
  last_error: string | null;
}

export interface EventInput {
  id: number | null;
  title: string;
  start: string;
  duration: string;
  repeat: Repeat;
  days: string | null;
  remindMin: number | null;
  priority: Priority;
}

/** Resultado de buscar una actualización en la carpeta del proyecto. */
export interface UpdateCheck {
  behind: number;
  summary: string;
  dirty: boolean;
  dev: boolean;
}

/** Cómo va la actualización. */
export interface UpdateProgress {
  running: boolean;
  step: string;
  line: string;
  done: boolean;
  error: string | null;
}
