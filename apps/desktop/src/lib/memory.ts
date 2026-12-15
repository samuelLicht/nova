import type { Memory, RoutineStep, ToolInfo } from "./types";

export const KIND_LABELS: Record<string, string> = {
  personal: "Personal",
  preferencia: "Preferencia",
  rutina: "Rutina",
  proyecto: "Proyecto",
  estudio: "Estudio",
  objetivo: "Objetivo",
  otro: "Otro",
};

/** Minúsculas y sin tildes. */
export function fold(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "");
}

/** Filtro rápido de la página: todas las palabras deben aparecer en el texto o el tipo. */
export function filterMemories(list: Memory[], query: string): Memory[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return list;
  return list.filter((m) => {
    const hay = fold(`${m.text} ${KIND_LABELS[m.kind] ?? m.kind}`);
    return words.every((w) => hay.includes(w));
  });
}

/** Una línea legible por paso, para la lista de rutinas. */
export function stepText(step: RoutineStep, tools: ToolInfo[]): string {
  const tool = tools.find((t) => t.name === step.tool);
  const values = Object.values(step.args).filter((v) => v.trim() !== "");
  const label = tool?.label ?? step.tool;
  return values.length ? `${label}: ${values.join(", ")}` : label;
}

/** Quita los parámetros vacíos y los que la herramienta no tiene. */
export function cleanStep(step: RoutineStep, tools: ToolInfo[]): RoutineStep {
  const tool = tools.find((t) => t.name === step.tool);
  const allowed = new Set(tool?.params.map((p) => p.name) ?? []);
  const args: Record<string, string> = {};
  for (const [k, v] of Object.entries(step.args)) {
    if (allowed.has(k) && v.trim() !== "") args[k] = v.trim();
  }
  return { tool: step.tool, args };
}

/** Pasos con un parámetro obligatorio vacío. */
export function missingParams(step: RoutineStep, tools: ToolInfo[]): string[] {
  const tool = tools.find((t) => t.name === step.tool);
  return (tool?.params ?? []).filter((p) => p.required && !(step.args[p.name] ?? "").trim()).map((p) => p.name);
}

const STATUS_LABELS: Record<string, string> = {
  dicha: "Dicha",
  notificada: "Solo notificación",
  omitida: "Omitida",
};

export function statusLabel(status: string): string {
  return STATUS_LABELS[status] ?? status;
}
