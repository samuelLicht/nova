import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { AgendaView } from "../lib/types";
import { errorText } from "../components/fields";

/** La vista de agenda, recargada cada vez que algo cambia (también por voz o chat). */
export function useAgenda(days = 14) {
  const [view, setView] = useState<AgendaView | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      setView(await api.agendaView(days));
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, [days]);

  useEffect(() => {
    void reload();
    const off = api.onAgendaChanged(() => void reload());
    // La hora avanza: refresca cada minuto para que "hoy" no se quede viejo.
    const timer = window.setInterval(() => void reload(), 60_000);
    return () => {
      window.clearInterval(timer);
      void off.then((fn) => fn());
    };
  }, [reload]);

  return { view, error, reload };
}
