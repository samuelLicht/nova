// Qué muestra el núcleo según lo que pasa con la voz y el chat.
// Función pura para poder probarla sin ventana.

import type { CoreState } from "../components/Core";
import type { ToolState } from "./chat";
import type { VoiceState } from "./types";

export interface CoreInputs {
  voice: VoiceState;
  /** Hace un momento sonó la frase de activación. */
  justWoke: boolean;
  /** NOVA está armando una respuesta. */
  chatRunning: boolean;
  /** Estados de las herramientas del turno actual. */
  tools: ToolState[];
  /** Hubo un error reciente de voz o del chat. */
  recentError: boolean;
}

export function coreState(i: CoreInputs): CoreState {
  if (i.recentError) return "error";
  if (i.tools.includes("esperando")) return "confirmando";
  if (i.voice === "hablando") return "hablando";
  if (i.voice === "cargando") return "activandose";
  if (i.voice === "escuchando") return i.justWoke ? "activandose" : "escuchando";
  if (i.voice === "transcribiendo") return "procesando";
  if (i.chatRunning) return i.tools.includes("corriendo") ? "ejecutando" : "procesando";
  return "inactivo";
}

/** Texto corto para acompañar el núcleo. */
export const CORE_LABELS: Record<CoreState, string> = {
  inactivo: "En espera",
  activandose: "Activándose",
  escuchando: "Te escucho",
  procesando: "Pensando",
  hablando: "Hablando",
  ejecutando: "Haciendo lo que pediste",
  confirmando: "Necesito que lo confirmes",
  error: "Algo falló",
};

/** Estado del motor de voz, dicho para personas. */
export const VOICE_LABELS: Record<VoiceState, string> = {
  apagado: "Micrófono apagado",
  pasivo: "Esperando la frase de activación",
  escuchando: "Escuchando",
  cargando: "Cargando modelos",
  transcribiendo: "Entendiendo lo que dijiste",
  hablando: "Hablando",
};
