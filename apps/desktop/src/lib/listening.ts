import type { ListeningStatus } from "./types";

/** Lo que dice el inicio sobre cómo hablarle a NOVA ahora. */
export function homeLine(status: ListeningStatus | null, passive: boolean, hotkey: string, phrases: string[]): string {
  const phrase = wakeLabel(phrases);
  if (passive && status?.call && !status.manual) {
    return `Estás en una llamada de ${status.call}, así que no escucho «${phrase}» para no despertarme con tus amigos. Usa ${hotkey} o escríbeme.`;
  }
  if (passive && status?.manual) {
    return `Pausaste la escucha: no reacciono a «${phrase}». Usa ${hotkey} o escríbeme.`;
  }
  if (passive) {
    return `Estoy en segundo plano. Dime «${phrase}», usa ${hotkey} o escríbeme.`;
  }
  return `Estoy en segundo plano con el micrófono apagado. Usa ${hotkey} para hablarme o escríbeme.`;
}

/** La primera frase de activación, con mayúscula, para mostrarla. */
export function wakeLabel(phrases: string[]): string {
  const first = phrases.find((p) => p.trim())?.trim() ?? "activación nova";
  return first
    .split(/\s+/)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(" ");
}

/** Texto del botón para pausar o reanudar, con el atajo si hay. */
export function pauseLabel(status: ListeningStatus | null, pauseHotkey: string): string {
  const base = status?.manual ? "Reanudar escucha" : "Pausar escucha";
  return pauseHotkey.trim() ? `${base} (${pauseHotkey.trim()})` : base;
}

/** Lee la lista de apps de llamadas escrita con comas. */
export function parseCallApps(text: string): string[] {
  const seen = new Set<string>();
  return text
    .split(/[,\n]/)
    .map((a) => a.trim())
    .filter((a) => {
      const key = a.toLowerCase();
      if (!a || seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}
