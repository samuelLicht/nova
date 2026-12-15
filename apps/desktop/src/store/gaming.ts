import { create } from "zustand";
import { api } from "../lib/api";
import type { GamingStatus } from "../lib/types";

interface GamingStore {
  status: GamingStatus;
  /** Hay un juego abierto o el modo juego está puesto a mano. */
  active: boolean;
  init: () => Promise<void>;
}

let listening = false;

const isActive = (s: GamingStatus) => s.process !== null || s.manual;

export const useGaming = create<GamingStore>((set) => ({
  status: { process: null, game: null, manual: false },
  active: false,
  init: async () => {
    const apply = (status: GamingStatus) => set({ status, active: isActive(status) });
    if (!listening) {
      listening = true;
      void api.onGamingChanged(apply);
    }
    try {
      apply(await api.gamingStatus());
    } catch {
      // Sin la app de escritorio (pruebas en el navegador) no hay modo juego.
    }
  },
}));
