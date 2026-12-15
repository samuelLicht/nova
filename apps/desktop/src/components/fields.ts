export const inputClass =
  "w-full rounded-lg border border-line bg-raised px-3 py-2 text-sm text-fg placeholder:text-fg-3 focus:border-accent focus:outline-none";

export const buttonClass =
  "inline-flex items-center gap-1.5 rounded-lg border border-line px-3 py-1.5 text-sm text-fg-2 hover:border-fg-3 hover:text-fg disabled:opacity-50";

export const primaryClass =
  "inline-flex items-center gap-1.5 rounded-lg bg-accent px-4 py-2 text-sm font-medium text-white hover:brightness-110 disabled:opacity-40";

export function errorText(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : "Algo salió mal";
}
