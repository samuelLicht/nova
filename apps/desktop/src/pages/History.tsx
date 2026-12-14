import { useEffect, useState } from "react";
import { Panel } from "../components/Panel";
import { api } from "../lib/api";
import { argsPreview, TOOL_LABELS } from "../lib/chat";
import type { ActionEntry } from "../lib/types";

const STATUS_LABEL: Record<ActionEntry["status"], string> = {
  ok: "Hecha",
  error: "Falló",
  cancelada: "Cancelada",
  pendiente: "Pendiente",
};

const ACTION_LABEL: Record<string, string> = {
  iniciar_nova: "NOVA se inició",
  iniciar_motor: "Arranque del motor local",
  guardar_configuracion: "Configuración guardada",
  ...TOOL_LABELS,
};

const timeFormat = new Intl.DateTimeFormat("es-CO", {
  dateStyle: "medium",
  timeStyle: "short",
  timeZone: "America/Bogota",
});

export function History() {
  const [actions, setActions] = useState<ActionEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.getActions(200).then(setActions, (err) => setError(String(err)));
  }, []);

  return (
    <div className="mx-auto flex max-w-4xl flex-col gap-5">
      <header>
        <h1 className="font-display text-2xl font-semibold">Historial de acciones</h1>
        <p className="mt-1 text-sm text-fg-2">Todo lo que NOVA hace queda anotado aquí.</p>
      </header>
      <Panel>
        {error && <p className="text-sm text-warn">{error}</p>}
        {!actions && !error && <p className="text-sm text-fg-3">Cargando…</p>}
        {actions?.length === 0 && <p className="text-sm text-fg-3">Todavía no hay acciones.</p>}
        {actions && actions.length > 0 && (
          <table className="w-full text-left text-sm">
            <thead className="text-xs text-fg-3">
              <tr>
                <th className="pb-2 font-normal">Cuándo</th>
                <th className="pb-2 font-normal">Acción</th>
                <th className="pb-2 font-normal">Origen</th>
                <th className="pb-2 font-normal">Estado</th>
              </tr>
            </thead>
            <tbody>
              {actions.map((a) => (
                <tr key={a.id} className="border-t border-line align-top">
                  <td className="py-2.5 pr-4 whitespace-nowrap text-fg-2">{timeFormat.format(new Date(a.created_at))}</td>
                  <td className="py-2.5 pr-4">
                    {ACTION_LABEL[a.action] ?? a.action}
                    {argsPreview(a.params) && <span className="text-fg-3"> · {argsPreview(a.params)}</span>}
                    {a.detail && <span className="mt-0.5 block text-xs text-fg-3">{a.detail}</span>}
                  </td>
                  <td className="py-2.5 pr-4 text-fg-2 capitalize">{a.source}</td>
                  <td className={`py-2.5 ${a.status === "error" ? "text-warn" : "text-fg-2"}`}>{STATUS_LABEL[a.status]}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Panel>
    </div>
  );
}
