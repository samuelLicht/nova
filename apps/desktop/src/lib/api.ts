import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ActionEntry, Config, EngineStatus, HardwareReport, LiveStats } from "./types";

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
};
