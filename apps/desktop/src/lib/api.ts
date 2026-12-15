import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActionEntry,
  AgendaAlert,
  AgendaEvent,
  AgendaView,
  EventInput,
  GoogleStatus,
  Priority,
  Reminder,
  Repeat,
  SavedEvent,
  Task,
  ChatEvent,
  Config,
  Conversation,
  EngineStatus,
  ExternalMessage,
  HardwareReport,
  LiveStats,
  LlmStatus,
  StoredMessage,
  VoiceDevices,
  VoiceEvent,
  VoiceModels,
  VoiceSnapshot,
} from "./types";

export const api = {
  getConfig: () => invoke<Config>("get_config"),
  saveConfig: (config: Config) => invoke<Config>("save_config", { config }),
  defaultFolders: () => invoke<string[]>("default_folders"),
  getHardware: () => invoke<HardwareReport>("get_hardware"),
  getLiveStats: () => invoke<LiveStats>("get_live_stats"),
  getEngineStatus: () => invoke<EngineStatus>("get_engine_status"),
  restartEngine: () => invoke<void>("restart_engine"),
  getActions: (limit = 100) => invoke<ActionEntry[]>("get_actions", { limit }),
  onEngineStatus: (handler: (status: EngineStatus) => void): Promise<UnlistenFn> =>
    listen<EngineStatus>("engine-status", (event) => handler(event.payload)),

  chatSend: (conversationId: number | null, text: string) =>
    invoke<void>("chat_send", { conversationId, text }),
  chatCancel: () => invoke<boolean>("chat_cancel"),
  chatRunning: () => invoke<boolean>("chat_running"),
  chatConfirm: (callId: string, approved: boolean) => invoke<boolean>("chat_confirm", { callId, approved }),
  listConversations: () => invoke<Conversation[]>("list_conversations"),
  getConversation: (id: number) => invoke<StoredMessage[]>("get_conversation", { id }),
  deleteConversation: (id: number) => invoke<void>("delete_conversation", { id }),
  llmStatus: () => invoke<LlmStatus>("llm_status"),
  onChatEvent: (handler: (event: ChatEvent) => void): Promise<UnlistenFn> =>
    listen<ChatEvent>("chat-event", (event) => handler(event.payload)),
  onChatIdle: (handler: () => void): Promise<UnlistenFn> => listen("chat-idle", () => handler()),
  onChatExternal: (handler: (message: ExternalMessage) => void): Promise<UnlistenFn> =>
    listen<ExternalMessage>("chat-external", (event) => handler(event.payload)),
  chatView: (conversationId: number | null) => invoke<void>("chat_view", { conversationId }),

  voiceState: () => invoke<VoiceSnapshot>("voice_state"),
  voiceToggle: () => invoke<void>("voice_toggle"),
  voiceStopSpeaking: () => invoke<void>("voice_stop_speaking"),
  voiceSpeak: (text: string) => invoke<void>("voice_speak", { text }),
  voicePreview: (voice: string) => invoke<void>("voice_preview", { voice }),
  voiceModels: () => invoke<VoiceModels>("voice_models"),
  voiceDownload: () => invoke<void>("voice_download"),
  voiceDevices: () => invoke<VoiceDevices>("voice_devices"),
  showMain: () => invoke<void>("show_main"),
  onVoiceEvent: (handler: (event: VoiceEvent) => void): Promise<UnlistenFn> =>
    listen<VoiceEvent>("voice-event", (event) => handler(event.payload)),

  agendaView: (days = 14) => invoke<AgendaView>("agenda_view", { days }),
  agendaEvent: (id: number) => invoke<AgendaEvent | null>("agenda_event", { id }),
  agendaSaveEvent: (e: EventInput) =>
    invoke<SavedEvent>("agenda_save_event", {
      id: e.id,
      title: e.title,
      start: e.start,
      duration: e.duration,
      repeat: e.repeat,
      days: e.days,
      remindMin: e.remindMin,
      priority: e.priority,
    }),
  agendaDeleteEvent: (id: number) => invoke<void>("agenda_delete_event", { id }),
  reminderSave: (text: string, when: string, repeat: Repeat, days: string | null, priority: Priority) =>
    invoke<Reminder>("reminder_save", { text, when, repeat, days, priority }),
  reminderSnooze: (id: number, minutes: number) => invoke<Reminder>("reminder_snooze", { id, minutes }),
  reminderDelete: (id: number) => invoke<void>("reminder_delete", { id }),
  taskSave: (title: string, priority: Priority, due: string | null) =>
    invoke<Task>("task_save", { title, priority, due }),
  taskDone: (id: number) => invoke<Task>("task_done", { id }),
  taskDelete: (id: number) => invoke<void>("task_delete", { id }),
  onAgendaChanged: (handler: () => void): Promise<UnlistenFn> => listen("agenda-changed", () => handler()),
  onAgendaAlert: (handler: (alert: AgendaAlert) => void): Promise<UnlistenFn> =>
    listen<AgendaAlert>("agenda-alert", (event) => handler(event.payload)),

  googleStatus: () => invoke<GoogleStatus>("google_status"),
  googleConnect: (clientId: string, clientSecret: string) =>
    invoke<void>("google_connect", { clientId, clientSecret }),
  googleCancel: () => invoke<void>("google_cancel"),
  googleDisconnect: () => invoke<void>("google_disconnect"),
  googleSyncNow: () => invoke<void>("google_sync_now"),
  onGoogleStatus: (handler: () => void): Promise<UnlistenFn> => listen("google-status", () => handler()),

  onNavigate: (handler: (page: string) => void): Promise<UnlistenFn> =>
    listen<string>("navigate", (event) => handler(event.payload)),
};
