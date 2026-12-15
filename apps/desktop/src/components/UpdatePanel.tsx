import { useEffect, useState } from "react";
import { Download, LoaderCircle, RefreshCw } from "lucide-react";
import { api } from "../lib/api";
import type { UpdateCheck, UpdateProgress } from "../lib/types";
import { blocker, checkLine } from "../lib/update";
import { buttonClass, errorText, primaryClass } from "./fields";
import { Panel } from "./Panel";

/** Buscar e instalar la versión nueva desde la carpeta del proyecto. */
export function UpdatePanel() {
  const [check, setCheck] = useState<UpdateCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void api.updateStatus().then((p) => {
      if (p.running || p.done || p.error) setProgress(p);
    });
    const off = api.onUpdateProgress(setProgress);
    return () => void off.then((fn) => fn());
  }, []);

  const search = async () => {
    setError(null);
    setChecking(true);
    try {
      setCheck(await api.updateCheck());
    } catch (err) {
      setError(errorText(err));
    } finally {
      setChecking(false);
    }
  };

  const start = async () => {
    setError(null);
    try {
      await api.updateStart();
    } catch (err) {
      setError(errorText(err));
    }
  };

  const running = progress?.running ?? false;
  const stop = check ? blocker(check) : null;

  return (
    <Panel title="Actualizaciones">
      <p className="mb-4 text-sm text-fg-2">
        Busca cambios en tu repo de GitHub. Si hay, los baja a tu carpeta nova, compila la versión nueva y abre el instalador.
        Compilar tarda unos minutos.
      </p>
      {error && <p className="mb-3 rounded-lg bg-accent-soft px-3 py-2 text-sm">{error}</p>}

      {running && progress ? (
        <div className="flex flex-col gap-1.5" aria-live="polite">
          <p className="flex items-center gap-2 text-sm text-fg">
            <LoaderCircle size={16} className="animate-spin" aria-hidden /> {progress.step}…
          </p>
          {progress.line && <p className="truncate font-mono text-xs text-fg-3">{progress.line}</p>}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          {progress?.error && (
            <p className="rounded-lg bg-accent-soft px-3 py-2 text-sm">
              No se pudo actualizar: {progress.error} El detalle queda en actualizacion.log, en la carpeta de datos de NOVA.
            </p>
          )}
          {progress?.done && <p className="text-sm text-fg">{progress.step}</p>}
          {check && <p className="text-sm text-fg-2">{checkLine(check)}</p>}
          {stop && <p className="text-xs text-accent-text">{stop}</p>}
          {check?.dev && check.behind > 0 && (
            <p className="text-xs text-fg-3">Estás en modo desarrollo: se bajan los cambios, pero no se instala nada.</p>
          )}
          <div className="flex justify-end gap-2">
            <button type="button" className={buttonClass} disabled={checking} onClick={() => void search()}>
              {checking ? <LoaderCircle size={14} className="animate-spin" aria-hidden /> : <RefreshCw size={14} aria-hidden />}
              Buscar actualización
            </button>
            {check && check.behind > 0 && (
              <button type="button" className={primaryClass} disabled={!!stop} onClick={() => void start()}>
                <Download size={16} aria-hidden /> Actualizar
              </button>
            )}
          </div>
        </div>
      )}
    </Panel>
  );
}
