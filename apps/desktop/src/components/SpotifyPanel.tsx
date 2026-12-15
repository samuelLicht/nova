import { useCallback, useEffect, useState } from "react";
import { Copy, ExternalLink, Link2Off, LoaderCircle, Music } from "lucide-react";
import { api } from "../lib/api";
import type { SpotifyStatus } from "../lib/types";
import { useApp } from "../store/app";
import { buttonClass, errorText, inputClass, primaryClass } from "./fields";
import { Panel } from "./Panel";

/** Un id de cliente de Spotify: 32 letras y números. */
export function validSpotifyId(id: string): boolean {
  return /^[A-Za-z0-9]{32}$/.test(id.trim());
}

export function SpotifyPanel() {
  const [status, setStatus] = useState<SpotifyStatus | null>(null);
  const [clientId, setClientId] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [linkCopied, setLinkCopied] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const s = await api.spotifyStatus();
      setStatus(s);
      setClientId((current) => current || s.client_id);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const off = api.onSpotifyStatus(() => void refresh());
    return () => void off.then((fn) => fn());
  }, [refresh]);

  const connect = async () => {
    setError(null);
    try {
      // El navegador se abre solo; termina cuando autorizas, cancelas o pasan 5 minutos.
      await api.spotifyConnect(clientId.trim());
    } catch (err) {
      setError(errorText(err));
    }
    // El id quedó guardado en la configuración: se recarga para no pisarlo.
    void useApp.getState().load();
    void refresh();
  };

  const disconnect = async () => {
    try {
      await api.spotifyDisconnect();
    } catch (err) {
      setError(errorText(err));
    }
    void refresh();
  };

  const copyRedirect = async () => {
    if (!status) return;
    try {
      await navigator.clipboard.writeText(status.redirect_uri);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  };

  const copyAuthLink = async () => {
    if (!status?.auth_url) return;
    try {
      await navigator.clipboard.writeText(status.auth_url);
      setLinkCopied(true);
      window.setTimeout(() => setLinkCopied(false), 2000);
    } catch {
      setLinkCopied(false);
    }
  };

  return (
    <Panel
      title="Spotify"
      action={
        status?.connected ? (
          <span className="flex items-center gap-1.5 text-xs text-fg-2">
            <Music size={14} aria-hidden /> Conectado
          </span>
        ) : null
      }
    >
      <p className="mb-4 text-sm text-fg-2">
        Para que NOVA te ponga música cuando se la pidas («ponme música de…»). Usa tu cuenta Premium y una app de desarrollador
        gratis que creas tú.
      </p>
      {error && <p className="mb-3 rounded-lg bg-accent-soft px-3 py-2 text-sm">{error}</p>}

      {status?.connected ? (
        <div className="flex items-center justify-between gap-3">
          <p className="text-sm text-fg-2">Pídele música por chat o por voz. Si Spotify está cerrado, NOVA lo abre.</p>
          <button type="button" className={buttonClass} onClick={() => void disconnect()}>
            <Link2Off size={14} aria-hidden /> Desconectar
          </button>
        </div>
      ) : status?.connecting ? (
        <div className="flex flex-col gap-3">
          <div className="flex items-center justify-between gap-3">
            <p className="flex items-center gap-2 text-sm text-fg-2">
              <LoaderCircle size={16} className="animate-spin" aria-hidden /> Esperando que autorices en el navegador…
            </p>
            <button type="button" className={buttonClass} onClick={() => void api.spotifyCancel().then(refresh)}>
              Cancelar
            </button>
          </div>
          {status.auth_url && (
            <div className="flex items-center justify-between gap-3 text-xs text-fg-3">
              <span>¿No se abrió la página de Spotify? Copia el enlace y pégalo en tu navegador.</span>
              <button type="button" className={buttonClass} onClick={() => void copyAuthLink()}>
                <Copy size={14} aria-hidden /> {linkCopied ? "Copiado" : "Copiar enlace"}
              </button>
            </div>
          )}
        </div>
      ) : (
        <form
          className="flex flex-col gap-4"
          onSubmit={(e) => {
            e.preventDefault();
            void connect();
          }}
        >
          <ol className="list-decimal space-y-1 pl-5 text-xs text-fg-3">
            <li>En developer.spotify.com, entra con tu cuenta y crea una app (es gratis). Marca «Web API».</li>
            <li>
              En «Redirect URIs» pon exactamente esta dirección:{" "}
              <button type="button" onClick={() => void copyRedirect()} className="inline-flex items-center gap-1 font-mono text-fg-2 hover:text-fg">
                {status?.redirect_uri ?? "http://127.0.0.1:43821/callback"} <Copy size={12} aria-hidden />
              </button>
              {copied && <span className="ml-1 text-fg-2">copiada</span>}
            </li>
            <li>Copia el «Client ID» de la app y pégalo aquí.</li>
          </ol>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Client ID</span>
            <input
              className={`${inputClass} font-mono`}
              value={clientId}
              maxLength={40}
              placeholder="32 letras y números"
              onChange={(e) => setClientId(e.target.value)}
            />
          </label>
          {clientId && !validSpotifyId(clientId) && <p className="text-xs text-accent-text">El Client ID son 32 letras y números.</p>}
          <div className="flex justify-end">
            <button type="submit" className={primaryClass} disabled={!validSpotifyId(clientId)}>
              <ExternalLink size={16} aria-hidden /> Conectar con Spotify
            </button>
          </div>
        </form>
      )}
    </Panel>
  );
}
