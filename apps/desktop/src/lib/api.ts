import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActionEntry,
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
  onNavigate: (handler: (page: string) => void): Promise<UnlistenFn> =>
    listen<string>("navigate", (event) => handler(event.payload)),
};
