import { create } from "zustand";
import { api } from "../lib/api";
import type { VoiceDevices, VoiceEvent, VoiceModels, VoiceSnapshot, VoiceState } from "../lib/types";

export interface DownloadProgress {
  file: string;
  done: number;
  total: number;
}

interface VoiceStore {
  connected: boolean;
  state: VoiceState;
  device: string;
  models: VoiceModels | null;
  devices: VoiceDevices | null;
  download: DownloadProgress | null;
  /** Marca de tiempo de la última frase de activación. */
  wokeAt: number;
  error: { kind: string; message: string; at: number } | null;
  heard: string | null;
  init: () => Promise<void>;
  refreshModels: () => Promise<void>;
  refreshDevices: () => Promise<void>;
  startDownload: () => Promise<void>;
  handle: (event: VoiceEvent) => void;
  apply: (snapshot: VoiceSnapshot) => void;
}

let listening = false;

export const useVoice = create<VoiceStore>((set, get) => ({
  connected: false,
  state: "apagado",
  device: "sin cargar",
  models: null,
  devices: null,
  download: null,
  wokeAt: 0,
  error: null,
  heard: null,

  init: async () => {
    if (!listening) {
      listening = true;
      void api.onVoiceEvent((event) => get().handle(event));
    }
    try {
      get().apply(await api.voiceState());
    } catch {
      // Sin motor todavía: llega con el primer evento.
    }
  },

  apply: (snapshot) => set({ connected: snapshot.connected, state: snapshot.state, device: snapshot.device }),

  refreshModels: async () => {
    try {
      set({ models: await api.voiceModels() });
    } catch {
      set({ models: null });
    }
  },

  refreshDevices: async () => {
    try {
      set({ devices: await api.voiceDevices() });
    } catch {
      set({ devices: null });
    }
  },

  startDownload: async () => {
    set({ download: { file: "", done: 0, total: 0 }, error: null });
    try {
      await api.voiceDownload();
    } catch (err) {
      set({ download: null, error: { kind: "descarga", message: String(err), at: Date.now() } });
    }
  },

  handle: (event) => {
    switch (event.type) {
      case "voice_state":
        set({
          state: event.state,
          connected: event.state !== "apagado" || get().connected,
          ...(event.device ? { device: event.device } : {}),
        });
        break;
      case "wake":
        set({ wokeAt: Date.now(), error: null });
        break;
      case "transcript":
        set({ heard: event.text });
        break;
      case "download":
        set({ download: { file: event.file, done: event.done, total: event.total } });
        break;
      case "models": {
        const { type: _type, ...models } = event;
        set({ models, download: null });
        break;
      }
      case "natural": {
        const models = get().models;
        if (models) set({ models: { ...models, natural_state: event.state } });
        break;
      }
      case "voice_error":
        set({
          error: { kind: event.kind, message: event.message, at: Date.now() },
          ...(event.kind === "descarga" ? { download: null } : {}),
        });
        break;
      default:
        break;
    }
  },
}));
