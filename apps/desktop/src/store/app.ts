import { create } from "zustand";
import { api } from "../lib/api";
import type { Config, EngineStatus, HardwareReport } from "../lib/types";

export type PageId =
  | "inicio"
  | "chat"
  | "agenda"
  | "recordatorios"
  | "memoria"
  | "automatizaciones"
  | "integraciones"
  | "historial"
  | "rendimiento"
  | "configuracion";

interface AppState {
  page: PageId;
  config: Config | null;
  engine: EngineStatus;
  hardware: HardwareReport | null;
  error: string | null;
  setPage: (page: PageId) => void;
  setEngine: (engine: EngineStatus) => void;
  load: () => Promise<void>;
  saveConfig: (config: Config) => Promise<void>;
  restartEngine: () => Promise<void>;
}

function message(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : "Error desconocido";
}

export const useApp = create<AppState>((set) => ({
  page: "inicio",
  config: null,
  engine: { state: "iniciando" },
  hardware: null,
  error: null,
  setPage: (page) => set({ page }),
  setEngine: (engine) => set({ engine }),
  load: async () => {
    try {
      const [config, engine] = await Promise.all([api.getConfig(), api.getEngineStatus()]);
      set({ config, engine, error: null });
      // El diagnóstico tarda un poco más: no bloquea la ventana.
      api.getHardware().then(
        (hardware) => set({ hardware }),
        (err) => set({ error: message(err) }),
      );
    } catch (err) {
      set({ error: message(err) });
    }
  },
  saveConfig: async (config) => {
    const saved = await api.saveConfig(config);
    set({ config: saved });
  },
  restartEngine: async () => {
    set({ engine: { state: "iniciando" } });
    await api.restartEngine();
  },
}));
