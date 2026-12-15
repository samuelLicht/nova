import { useEffect, useState } from "react";
import { Ear, EarOff, Mic, MessageSquare, RotateCw } from "lucide-react";
import { Core } from "../components/Core";
import { EngineBadge } from "../components/EngineBadge";
import { Panel } from "../components/Panel";
import { useCoreState } from "../hooks/useCoreState";
import { api } from "../lib/api";
import { CORE_LABELS, VOICE_LABELS } from "../lib/coreState";
import { homeLine, pauseLabel } from "../lib/listening";
import type { ListeningStatus } from "../lib/types";
import { formatMb, greeting, longDate } from "../lib/time";
import { useApp } from "../store/app";
import { useVoice } from "../store/voice";

function useNow(intervalMs = 30_000) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), intervalMs);
    return () => window.clearInterval(id);
  }, [intervalMs]);
  return now;
}

function useListening() {
  const [status, setStatus] = useState<ListeningStatus | null>(null);
  useEffect(() => {
    let alive = true;
    void api.listeningStatus().then((s) => alive && setStatus(s)).catch(() => undefined);
    const off = api.onListeningChanged((s) => setStatus(s));
    return () => {
      alive = false;
      void off.then((fn) => fn());
    };
  }, []);
  return [status, setStatus] as const;
}

export function Home() {
  const config = useApp((s) => s.config);
  const engine = useApp((s) => s.engine);
  const hardware = useApp((s) => s.hardware);
  const restartEngine = useApp((s) => s.restartEngine);
  const setPage = useApp((s) => s.setPage);
  const now = useNow();
  const tz = config?.user.timezone ?? "America/Bogota";
  const gpu = hardware?.gpus[0];
  const core = useCoreState();
  const voice = useVoice((s) => s.state);
  const device = useVoice((s) => s.device);
  const connected = useVoice((s) => s.connected);
  const hotkey = config?.voice.hotkey ?? "Ctrl+Shift+Space";
  const passive = config?.voice.passive_listening ?? true;
  const pauseHotkey = config?.voice.pause_hotkey ?? "";
  const [listening, setListening] = useListening();
  const coreShown = engine.state === "fallo" ? "error" : core;

  return (
    <div className="grid h-full grid-cols-[minmax(0,1.3fr)_minmax(320px,1fr)] gap-6">
      <section className="flex flex-col justify-center gap-10 pl-4">
        <div>
          <p className="text-sm text-fg-3">{longDate(now, tz)}</p>
          <h1 className="mt-2 font-display text-4xl font-semibold tracking-tight">
            {greeting(now, tz)}, {config?.user.nickname ?? "Sam"}.
          </h1>
          <p className="mt-3 max-w-md text-fg-2">
            {homeLine(listening, passive, hotkey, config?.voice.wake_phrases ?? [])}
          </p>
          <div className="mt-5 flex gap-2">
            <button
              type="button"
              onClick={() => setPage("chat")}
              className="flex items-center gap-2 rounded-lg bg-accent px-4 py-2 text-sm font-medium text-white hover:brightness-110"
            >
              <MessageSquare size={16} strokeWidth={1.9} />
              Escribirle a NOVA
            </button>
            <button
              type="button"
              disabled={!connected}
              onClick={() => void api.voiceToggle()}
              className="flex items-center gap-2 rounded-lg border border-line px-4 py-2 text-sm text-fg-2 hover:text-fg disabled:opacity-40"
            >
              <Mic size={16} strokeWidth={1.9} />
              {voice === "escuchando" ? "Dejar de escuchar" : voice === "hablando" ? "Callar" : "Hablarle"}
            </button>
            {passive && (
              <button
                type="button"
                aria-pressed={listening?.manual ?? false}
                onClick={() =>
                  void api
                    .listeningSetPaused(!(listening?.manual ?? false))
                    .then(setListening)
                    .catch(() => undefined)
                }
                className="flex items-center gap-2 rounded-lg border border-line px-4 py-2 text-sm text-fg-2 hover:text-fg"
              >
                {listening?.manual ? <Ear size={16} strokeWidth={1.9} /> : <EarOff size={16} strokeWidth={1.9} />}
                {pauseLabel(listening, pauseHotkey)}
              </button>
            )}
          </div>
        </div>
        <div className="flex flex-col items-center gap-3 pr-10">
          <Core size={320} state={coreShown} />
          <p className="text-sm text-fg-3" aria-live="polite">
            {CORE_LABELS[coreShown]}
          </p>
        </div>
      </section>

      <aside className="flex flex-col gap-4 overflow-y-auto py-2 pr-1">
        <Panel
          title="Motor local"
          action={
            <button
              type="button"
              onClick={() => void restartEngine()}
              className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-xs text-fg-3 hover:bg-raised hover:text-fg-2"
            >
              <RotateCw size={13} /> Reiniciar
            </button>
          }
        >
          <EngineBadge status={engine} />
          {engine.state === "activo" && (
            <p className="mt-2 text-xs text-fg-3">
              Versión {engine.version}. Solo acepta conexiones de este equipo.
            </p>
          )}
          {engine.state === "fallo" && <p className="mt-2 text-sm text-fg-2">{engine.message}</p>}
        </Panel>

        <Panel title="Voz">
          {connected ? (
            <>
              <p className="text-sm">{VOICE_LABELS[voice]}</p>
              <p className="mt-1 text-xs text-fg-3">
                {device === "cuda"
                  ? "Entiende lo que dices con la GPU."
                  : device === "cpu"
                    ? "Entiende lo que dices con el procesador (más lento)."
                    : "Los modelos se cargan la primera vez que le hablas."}
              </p>
            </>
          ) : (
            <p className="text-sm text-fg-3">El motor de voz arranca junto con el motor local.</p>
          )}
        </Panel>

        <Panel title="Tu equipo">
          {hardware ? (
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
              <dt className="text-fg-3">Procesador</dt>
              <dd>{hardware.cpu_name}</dd>
              <dt className="text-fg-3">Gráfica</dt>
              <dd>{gpu ? `${gpu.name} · ${formatMb(gpu.vram_total_mb)}` : "Sin GPU NVIDIA detectada"}</dd>
              <dt className="text-fg-3">Memoria</dt>
              <dd>{formatMb(hardware.ram_total_mb)}</dd>
              <dt className="text-fg-3">Sistema</dt>
              <dd>{hardware.os}</dd>
            </dl>
          ) : (
            <p className="text-sm text-fg-3">Leyendo el hardware…</p>
          )}
        </Panel>

        {hardware && (
          <Panel title="Lo que voy a usar">
            <ul className="space-y-1.5 text-sm">
              <li>
                <span className="text-fg-3">Cerebro:</span> {hardware.recommendation.llm_model}
              </li>
              <li>
                <span className="text-fg-3">Oído:</span> faster-whisper {hardware.recommendation.stt_model} (
                {hardware.recommendation.stt_device === "cuda" ? "GPU" : "CPU"})
              </li>
              <li>
                <span className="text-fg-3">Voz:</span> {hardware.recommendation.tts_engine === "kokoro" ? "Kokoro" : "Piper"}
              </li>
            </ul>
            <p className="mt-3 text-xs text-fg-3">{hardware.recommendation.reason}</p>
          </Panel>
        )}
      </aside>
    </div>
  );
}
