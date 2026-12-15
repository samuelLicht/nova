// Cómo se arma la conversación en pantalla a partir de lo guardado y de los
// eventos que llegan mientras NOVA responde. Son funciones puras para poder
// probarlas sin ventana.

import type { ChatEvent, Risk, StoredMessage } from "./types";

export type ToolState = "corriendo" | "esperando" | "ok" | "error";

export interface ToolChip {
  id: string;
  name: string;
  label: string;
  risk: Risk;
  args: unknown;
  state: ToolState;
  summary: string;
  /** Lo que la acción va a tocar, cuando pide permiso. */
  target?: string;
}

export interface UiMessage {
  key: string;
  role: "user" | "assistant";
  text: string;
  tools: ToolChip[];
  streaming: boolean;
  stopped: boolean;
}

export const TOOL_LABELS: Record<string, string> = {
  fecha_hora: "Fecha y hora",
  info_sistema: "Estado del equipo",
  buscar_archivos: "Buscar archivos",
  abrir_archivo: "Abrir archivo",
  abrir_app: "Abrir app",
  abrir_web: "Abrir página",
  buscar_web: "Buscar en la web",
  cerrar_app: "Cerrar app",
  volumen: "Volumen",
};

/** Comienzo del resultado de una acción que NOVA no ejecutó porque nadie la pidió. */
export const BLOCKED_PREFIX = "Error: no ejecuté esta herramienta porque";

const RISKS: Record<string, Risk> = { cerrar_app: "peligrosa", fecha_hora: "lectura", info_sistema: "lectura", buscar_archivos: "lectura" };

function joinText(current: string, next: string): string {
  if (!next.trim()) return current;
  return current ? `${current}\n\n${next.trim()}` : next.trim();
}

/** Agrupa lo guardado: cada respuesta de NOVA, con sus herramientas, en una sola burbuja. */
export function fromStored(stored: StoredMessage[]): UiMessage[] {
  const out: UiMessage[] = [];
  let pending: ToolChip[] = [];
  for (const m of stored) {
    if (m.role === "user") {
      out.push({ key: `m${m.id}`, role: "user", text: m.content, tools: [], streaming: false, stopped: false });
      pending = [];
      continue;
    }
    let last = out[out.length - 1];
    if (!last || last.role !== "assistant") {
      last = { key: `m${m.id}`, role: "assistant", text: "", tools: [], streaming: false, stopped: false };
      out.push(last);
    }
    if (m.role === "assistant") {
      last.text = joinText(last.text, m.content);
      m.tool_calls.forEach((call, i) => {
        const name = call.function.name;
        const chip: ToolChip = {
          id: `${m.id}-${i}`,
          name,
          label: TOOL_LABELS[name] ?? name,
          risk: RISKS[name] ?? "cambio",
          args: call.function.arguments,
          state: "ok",
          summary: "",
        };
        last.tools.push(chip);
        pending.push(chip);
      });
    } else {
      // Resultado de una herramienta: corresponde a la primera pendiente.
      const chip = pending.shift();
      if (chip && m.content.startsWith(BLOCKED_PREFIX)) {
        // Nunca se mostró ni se ejecutó: tampoco aparece al reabrir.
        for (const msg of out) msg.tools = msg.tools.filter((t) => t !== chip);
      } else if (chip) {
        const failed = m.content.startsWith("Error:");
        chip.state = failed ? "error" : "ok";
        if (m.content.startsWith("Error: el usuario no permitió")) chip.summary = "No lo permitiste";
        else if (failed) chip.summary = m.content.slice("Error:".length).trim();
      }
    }
  }
  return out;
}

/** Aplica un evento a la conversación en pantalla. Devuelve una copia nueva. */
export function applyEvent(messages: UiMessage[], event: ChatEvent): UiMessage[] {
  const list = messages.slice();
  const index = list.length - 1;
  const last = list[index];
  if (!last || last.role !== "assistant" || !last.streaming) return list;
  const current: UiMessage = { ...last, tools: last.tools.slice() };
  list[index] = current;

  switch (event.type) {
    case "delta":
      current.text += event.text;
      break;
    case "round":
      if (current.text.trim()) current.text = `${current.text.trimEnd()}\n\n`;
      break;
    case "retract": {
      // NOVA dijo que hizo algo sin hacerlo: ese texto se quita y se intenta de nuevo.
      const cut = event.text.trim();
      const body = current.text.trimEnd();
      if (cut && body.endsWith(cut)) current.text = body.slice(0, body.length - cut.length);
      break;
    }
    case "tool_start":
      current.tools.push({
        id: event.id,
        name: event.name,
        label: event.label,
        risk: event.risk,
        args: event.args,
        state: event.needs_confirmation ? "esperando" : "corriendo",
        summary: "",
        target: event.target,
      });
      break;
    case "tool_result":
      current.tools = current.tools.map((t) =>
        t.id === event.id ? { ...t, state: event.ok ? "ok" : "error", summary: event.summary } : t,
      );
      break;
    case "done":
      current.streaming = false;
      current.stopped = event.stopped;
      current.text = current.text.trim();
      if (!current.text && !current.tools.length && !event.stopped) current.text = event.content.trim();
      if (!current.text && !current.tools.length) list.pop();
      break;
    case "error":
      current.streaming = false;
      current.text = current.text.trim();
      if (!current.text && !current.tools.length) list.pop();
      break;
    default:
      break;
  }
  return list;
}

/** Marca una herramienta que ya respondió el usuario. */
export function markAnswered(messages: UiMessage[], id: string, approved: boolean): UiMessage[] {
  return messages.map((m) =>
    m.tools.some((t) => t.id === id)
      ? {
          ...m,
          tools: m.tools.map((t) =>
            t.id === id ? { ...t, state: approved ? "corriendo" : t.state === "esperando" ? "error" : t.state } : t,
          ),
        }
      : m,
  );
}

/** Texto corto de los parámetros para el chip, por ejemplo "calculadora". */
export function argsPreview(args: unknown): string {
  if (!args || typeof args !== "object") return "";
  const values = Object.values(args as Record<string, unknown>)
    .filter((v) => typeof v === "string" || typeof v === "number")
    .map(String);
  const text = values.join(" · ").replace(/_/g, " ");
  return text.length > 60 ? `${text.slice(0, 59)}…` : text;
}
