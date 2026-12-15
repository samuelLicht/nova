// Ayudas puras para las páginas de agenda y recordatorios.
import type { Occurrence, Priority, Task } from "./types";

export const PRIORITY_LABEL: Record<Priority, string> = { baja: "Baja", normal: "Normal", alta: "Alta" };

/** Fecha local "YYYY-MM-DD" en la zona indicada. */
export function dayKey(date: Date, timeZone: string): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone, year: "numeric", month: "2-digit", day: "2-digit" }).format(date);
}

export function clock(iso: string, timeZone: string): string {
  return new Intl.DateTimeFormat("es-CO", { hour: "numeric", minute: "2-digit", hour12: true, timeZone })
    .format(new Date(iso))
    .replace(/\s/g, " ");
}

/** "Hoy", "Mañana" o "Miércoles 16 de diciembre". */
export function dayLabel(key: string, now: Date, timeZone: string): string {
  const today = dayKey(now, timeZone);
  const tomorrow = dayKey(new Date(now.getTime() + 86_400_000), timeZone);
  if (key === today) return "Hoy";
  if (key === tomorrow) return "Mañana";
  const text = new Intl.DateTimeFormat("es-CO", {
    weekday: "long",
    day: "numeric",
    month: "long",
    timeZone: "UTC",
  }).format(new Date(`${key}T12:00:00Z`));
  return text.charAt(0).toUpperCase() + text.slice(1).replace(",", "");
}

/** Agrupa las ocurrencias por día local, en orden. */
export function groupByDay(items: Occurrence[], timeZone: string): { key: string; items: Occurrence[] }[] {
  const groups = new Map<string, Occurrence[]>();
  for (const item of [...items].sort((a, b) => a.start.localeCompare(b.start))) {
    const key = dayKey(new Date(item.start), timeZone);
    const list = groups.get(key) ?? [];
    list.push(item);
    groups.set(key, list);
  }
  return [...groups.entries()].map(([key, items]) => ({ key, items }));
}

/** Pares de eventos del mismo día que se cruzan. */
export function overlaps(items: Occurrence[]): Set<string> {
  const ids = new Set<string>();
  const sorted = [...items].sort((a, b) => a.start.localeCompare(b.start));
  sorted.forEach((a, i) => {
    for (const b of sorted.slice(i + 1)) {
      if (new Date(b.start) >= new Date(a.end)) break;
      ids.add(occurrenceKey(a));
      ids.add(occurrenceKey(b));
    }
  });
  return ids;
}

export function occurrenceKey(o: Occurrence): string {
  return `${o.event_id}@${o.start}`;
}

/** Minutos entre dos fechas ISO, como texto para el formulario ("1h 30min"). */
export function durationText(start: string, end: string): string {
  const minutes = Math.max(0, Math.round((new Date(end).getTime() - new Date(start).getTime()) / 60_000));
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h && m) return `${h} ${h === 1 ? "hora" : "horas"} ${m} minutos`;
  if (h) return h === 1 ? "1 hora" : `${h} horas`;
  return `${m} minutos`;
}

/** Valor para un <input type="datetime-local"> en la zona indicada. */
export function localInput(iso: string, timeZone: string): string {
  const d = new Date(iso);
  const parts = Object.fromEntries(
    new Intl.DateTimeFormat("en-CA", {
      timeZone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
    })
      .formatToParts(d)
      .map((p) => [p.type, p.value]),
  );
  return `${parts.year}-${parts.month}-${parts.day}T${parts.hour}:${parts.minute}`;
}

/** Tareas vencidas (fecha límite antes de hoy). */
export function isOverdue(task: Task, today: string): boolean {
  return !task.done_at && task.due_on !== null && task.due_on < today;
}
