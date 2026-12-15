import { useCallback, useEffect, useState } from "react";
import { CalendarCheck, ExternalLink, Link2Off, LoaderCircle, RefreshCw } from "lucide-react";
import { buttonClass, errorText, inputClass, primaryClass } from "../components/fields";
import { Panel } from "../components/Panel";
import { SpotifyPanel } from "../components/SpotifyPanel";
import { api } from "../lib/api";
import type { GoogleStatus } from "../lib/types";
import { useApp } from "../store/app";

function ago(iso: string | null): string {
  if (!iso) return "nunca";
  const minutes = Math.round((Date.now() - new Date(iso).getTime()) / 60_000);
  if (minutes < 1) return "hace un momento";
  if (minutes < 60) return `hace ${minutes} min`;
  const hours = Math.round(minutes / 60);
  return hours < 24 ? `hace ${hours} h` : `hace ${Math.round(hours / 24)} días`;
}

export function Integrations() {
  const [status, setStatus] = useState<GoogleStatus | null>(null);
  const [clientId, setClientId] = useState("");
  const [secret, setSecret] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [confirmOff, setConfirmOff] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const s = await api.googleStatus();
      setStatus(s);
      setClientId((current) => current || s.client_id);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const offs = [api.onGoogleStatus(() => void refresh()), api.onAgendaChanged(() => void refresh())];
    const timer = window.setInterval(() => void refresh(), 15_000);
    return () => {
      window.clearInterval(timer);
      offs.forEach((off) => void off.then((fn) => fn()));
    };
  }, [refresh]);

  const connect = async () => {
    setError(null);
    try {
      // El navegador se abre solo; esto termina cuando autorizas, cancelas o pasan 5 minutos.
      await api.googleConnect(clientId.trim(), secret.trim());
      setSecret("");
    } catch (err) {
      setError(errorText(err));
    }
    // El ID de cliente quedó guardado en la configuración: se recarga para que
    // Configuración no lo pise al guardar.
    void useApp.getState().load();
    void refresh();
  };

  const disconnect = async () => {
    setConfirmOff(false);
    try {
      await api.googleDisconnect();
    } catch (err) {
      setError(errorText(err));
    }
    void refresh();
  };

  const validId = /\.apps\.googleusercontent\.com$/.test(clientId.trim());
  const canConnect = validId && (secret.trim().length > 0 || Boolean(status?.has_secret));

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 pb-24">
      <header>
        <h1 className="font-display text-2xl font-semibold">Integraciones</h1>
        <p className="mt-1 text-sm text-fg-2">Todo con planes gratis. Las claves se guardan en el Administrador de credenciales de Windows.</p>
      </header>

      {error && (
        <div role="alert" className="rounded-xl border border-line bg-accent-soft px-4 py-3 text-sm">
          {error}
        </div>
      )}

      <Panel
        title="Google Calendar"
        action={
          status?.connected ? (
            <span className="flex items-center gap-1.5 text-xs text-fg-2">
              <CalendarCheck size={14} aria-hidden /> Conectado
            </span>
          ) : null
        }
      >
        <p className="mb-4 text-sm text-fg-2">
          Tus eventos y recordatorios se copian a tu calendario principal, así también te avisa el celular. Si no hay internet,
          los cambios esperan y se suben después.
        </p>

        {status?.connected ? (
          <div className="flex flex-col gap-4">
            <dl className="grid grid-cols-3 gap-3 text-sm">
              <div>
                <dt className="text-fg-3">Última subida</dt>
                <dd className="text-fg">{ago(status.last_sync)}</dd>
              </div>
              <div>
                <dt className="text-fg-3">Esperando</dt>
                <dd className="text-fg">{status.pending === 0 ? "Nada" : `${status.pending} cambios`}</dd>
              </div>
              <div>
                <dt className="text-fg-3">Estado</dt>
                <dd className="text-fg">{status.last_error ? "Con problemas" : "Bien"}</dd>
              </div>
            </dl>
            {status.last_error && <p className="rounded-lg bg-accent-soft px-3 py-2 text-sm">{status.last_error}</p>}
            <div className="flex gap-2">
              <button type="button" className={buttonClass} onClick={() => void api.googleSyncNow().then(refresh)}>
                <RefreshCw size={14} aria-hidden /> Subir ahora
              </button>
              {confirmOff ? (
                <>
                  <button type="button" className={primaryClass} onClick={() => void disconnect()}>
                    Sí, desconectar
                  </button>
                  <button type="button" className={buttonClass} onClick={() => setConfirmOff(false)}>
                    No
                  </button>
                </>
              ) : (
                <button type="button" className={buttonClass} onClick={() => setConfirmOff(true)}>
                  <Link2Off size={14} aria-hidden /> Desconectar
                </button>
              )}
            </div>
            {confirmOff && <p className="text-xs text-fg-3">Lo que ya está en Google se queda allá. NOVA deja de subir cambios.</p>}
          </div>
        ) : status?.connecting ? (
          <div className="flex items-center justify-between gap-3">
            <p className="flex items-center gap-2 text-sm text-fg-2">
              <LoaderCircle size={16} className="animate-spin" aria-hidden /> Esperando que autorices en el navegador…
            </p>
            <button type="button" className={buttonClass} onClick={() => void api.googleCancel().then(refresh)}>
              Cancelar
            </button>
          </div>
        ) : (
          <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void connect(); }}>
            <p className="text-xs text-fg-3">
              Necesitas un cliente OAuth “App de escritorio” de un proyecto gratis de Google Cloud con la API de Calendar activa. Los pasos
              están en docs/INSTALLATION.md.
            </p>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">ID de cliente</span>
              <input className={inputClass} value={clientId} placeholder="1234-abc.apps.googleusercontent.com" onChange={(e) => setClientId(e.target.value)} />
            </label>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Secreto de cliente</span>
              <input
                type="password"
                autoComplete="off"
                className={inputClass}
                value={secret}
                placeholder={status?.has_secret ? "Ya guardado; escribe uno nuevo solo si cambió" : "GOCSPX-…"}
                onChange={(e) => setSecret(e.target.value)}
              />
            </label>
            {clientId && !validId && <p className="text-xs text-accent-text">El ID debe terminar en .apps.googleusercontent.com</p>}
            <div className="flex justify-end">
              <button type="submit" className={primaryClass} disabled={!canConnect}>
                <ExternalLink size={16} aria-hidden /> Conectar con Google
              </button>
            </div>
          </form>
        )}
      </Panel>

      <SpotifyPanel />

      <Panel title="Próximamente">
        <p className="text-sm text-fg-3">GitHub y otras, una por una y siempre en planes gratis.</p>
      </Panel>
    </div>
  );
}
