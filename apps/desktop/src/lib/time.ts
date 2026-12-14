/** Hora (0-23) de `date` en la zona horaria `timeZone`. */
export function hourIn(date: Date, timeZone: string): number {
  const hour = new Intl.DateTimeFormat("es-CO", {
    hour: "numeric",
    hourCycle: "h23",
    timeZone,
  }).format(date);
  return Number.parseInt(hour, 10);
}

export function greeting(date: Date, timeZone: string): string {
  const hour = hourIn(date, timeZone);
  if (hour >= 5 && hour < 12) return "Buenos días";
  if (hour >= 12 && hour < 19) return "Buenas tardes";
  return "Buenas noches";
}

export function longDate(date: Date, timeZone: string): string {
  const text = new Intl.DateTimeFormat("es-CO", {
    weekday: "long",
    day: "numeric",
    month: "long",
    timeZone,
  }).format(date);
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function formatMb(mb: number): string {
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`;
}
