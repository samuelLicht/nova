import type { EngineStatus } from "../lib/types";

const LABELS: Record<EngineStatus["state"], string> = {
  detenido: "Detenido",
  iniciando: "Iniciando",
  activo: "Activo",
  fallo: "Con problemas",
};

export function EngineBadge({ status }: { status: EngineStatus }) {
  const dot =
    status.state === "activo" ? "bg-ok" : status.state === "fallo" ? "bg-warn" : "bg-fg-3";
  return (
    <span className="inline-flex items-center gap-2 text-sm text-fg-2">
      <span className={`h-2 w-2 rounded-full ${dot}`} aria-hidden />
      {LABELS[status.state]}
    </span>
  );
}
