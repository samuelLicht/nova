import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActionEntry,
  ChatEvent,
  Config,
  Conversation,
  EngineStatus,
  HardwareReport,
  LiveStats,
  LlmStatus,
  StoredMessage,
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
};
