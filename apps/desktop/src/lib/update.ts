import type { UpdateCheck } from "./types";

/** Lo que dice el panel después de buscar. */
export function checkLine(check: UpdateCheck): string {
  if (check.behind === 0) return "Estás al día: tienes la última versión.";
  const count = check.behind === 1 ? "1 cambio nuevo" : `${check.behind} cambios nuevos`;
  const detail = check.summary ? ` (${check.summary})` : "";
  return `Hay ${count}${detail}.`;
}

/** Por qué no se puede actualizar ahora, si hay algo que lo impide. */
export function blocker(check: UpdateCheck): string | null {
  if (check.behind === 0) return null;
  if (check.dirty) {
    return "Tu carpeta nova tiene archivos cambiados sin guardar en git. Guárdalos o descártalos antes de actualizar.";
  }
  return null;
}
