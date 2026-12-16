// Parte de Configuración → Voz que depende del motor: voces con muestra,
// dispositivos de audio, atajo y modelos descargados.

import { useEffect, useState } from "react";
import { Download, Play } from "lucide-react";
import { api } from "../lib/api";
import type { Config } from "../lib/types";
import { useVoice } from "../store/voice";
import { Toggle } from "./Toggle";

export const VOICES = [
  { id: "ef_dora", label: "Dora", detail: "femenina, clara" },
  { id: "em_alex", label: "Alex", detail: "masculina, cercana" },
  { id: "em_santa", label: "Santa", detail: "masculina, grave" },
];

const ENGINES = [
  { id: "chatterbox", label: "Natural", detail: "Chatterbox, más humana. Usa unos 3 GB de la GPU." },
  { id: "kokoro", label: "Ligera", detail: "Kokoro, casi no gasta recursos. Mejor mientras juegas." },
] as const;

const STT_MODELS = [
  { id: "large-v3-turbo", label: "Alta precisión (large-v3-turbo, 1,6 GB)" },
  { id: "small", label: "Equilibrado (small, 0,5 GB)" },
  { id: "base", label: "Ligero (base, 0,15 GB)" },
];

const CONVERSATION_SECS = [5, 8, 12, 20];

const inputClass =
  "w-full rounded-lg border border-line bg-raised px-3 py-2 text-sm text-fg placeholder:text-fg-3 focus:border-accent focus:outline-none";

function mb(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}

export function VoiceSettings({ draft, update }: { draft: Config; update: (fn: (c: Config) => void) => void }) {
  const connected = useVoice((s) => s.connected);
  const device = useVoice((s) => s.device);
  const models = useVoice((s) => s.models);
  const devices = useVoice((s) => s.devices);
  const download = useVoice((s) => s.download);
  const error = useVoice((s) => s.error);
  const refreshModels = useVoice((s) => s.refreshModels);
  const refreshDevices = useVoice((s) => s.refreshDevices);
  const startDownload = useVoice((s) => s.startDownload);
  const [previewError, setPreviewError] = useState<string | null>(null);

  useEffect(() => {
    if (!connected) return;
    void refreshModels();
    void refreshDevices();
  }, [connected, refreshModels, refreshDevices]);

  const preview = async (voice: string) => {
    setPreviewError(null);
    try {
      await api.voicePreview(voice);
    } catch (err) {
      setPreviewError(String(err));
    }
  };

  const v = draft.voice;
  return (
    <>
      <div className="mt-5" />
      <Toggle
        label="Leer mis respuestas en voz alta"
        description="Cuando le hablas, NOVA te responde hablando. Lo que escribes se responde solo con texto."
        checked={v.speak_replies}
        onChange={(x) => update((c) => (c.voice.speak_replies = x))}
      />
      <Toggle
        label="Modo conversación"
        description="Después de responderte, NOVA sigue escuchando unos segundos para que contestes sin decir la frase de activación. Di «gracias» o «eso es todo» para terminar."
        checked={v.conversation_secs > 0}
        onChange={(x) => update((c) => (c.voice.conversation_secs = x ? 8 : 0))}
      />
      {v.conversation_secs > 0 && (
        <label className="mt-2 block text-sm">
          <span className="mb-1.5 block text-fg-2">Te espera</span>
          <select
            className={inputClass}
            value={v.conversation_secs}
            onChange={(e) => update((c) => (c.voice.conversation_secs = Number(e.target.value)))}
          >
            {CONVERSATION_SECS.map((s) => (
              <option key={s} value={s}>
                {s} segundos
              </option>
            ))}
          </select>
        </label>
      )}
      <Toggle
        label="Núcleo flotante"
        description="Un núcleo pequeño en la esquina mientras NOVA te escucha o habla."
        checked={v.floating_core}
        onChange={(x) => update((c) => (c.voice.floating_core = x))}
      />

      <fieldset className="mt-5">
        <legend className="mb-2 text-sm text-fg-2">Motor de voz</legend>
        <div className="grid grid-cols-2 gap-2">
          {ENGINES.map((engine) => (
            <label
              key={engine.id}
              className={`flex cursor-pointer flex-col rounded-lg border px-3 py-2 text-sm ${
                v.tts_engine === engine.id ? "border-accent bg-accent-soft" : "border-line bg-raised"
              }`}
            >
              <span className="flex items-center gap-2">
                <input
                  type="radio"
                  name="tts_engine"
                  className="accent-[var(--color-accent)]"
                  checked={v.tts_engine === engine.id}
                  onChange={() => update((c) => (c.voice.tts_engine = engine.id))}
                />
                {engine.label}
              </span>
              <span className="pl-5 text-xs text-fg-3">{engine.detail}</span>
            </label>
          ))}
        </div>
        {v.tts_engine === "chatterbox" && models && !models.natural_installed && (
          <p className="mt-2 text-xs text-warn">
            La voz natural aún no está instalada en el motor; mientras tanto NOVA usa la ligera. Los pasos están en «Voz
            natural» de docs/INSTALLATION.md.
          </p>
        )}
        {v.tts_engine === "chatterbox" && models?.natural_state === "cargando" && (
          <p className="mt-2 text-xs text-fg-3">
            Cargando la voz natural en la GPU. La primera vez puede tardar uno o dos minutos; mientras tanto NOVA
            habla con la ligera.
          </p>
        )}
        {v.tts_engine === "chatterbox" && models?.natural_state === "lista" && (
          <p className="mt-2 text-xs text-fg-3">La voz natural está lista.</p>
        )}
        {error?.kind === "voz" && models?.natural_state !== "lista" && (
          <p className="mt-2 text-xs text-warn">{error.message}</p>
        )}
      </fieldset>

      <fieldset className="mt-5">
        <legend className="mb-2 text-sm text-fg-2">Voz de NOVA</legend>
        <div className="grid grid-cols-3 gap-2">
          {VOICES.map((voice) => (
            <div
              key={voice.id}
              className={`flex items-center justify-between rounded-lg border px-3 py-2 text-sm ${
                v.tts_voice === voice.id ? "border-accent bg-accent-soft" : "border-line bg-raised"
              }`}
            >
              <label className="flex cursor-pointer flex-col">
                <span className="flex items-center gap-2">
                  <input
                    type="radio"
                    name="tts_voice"
                    className="accent-[var(--color-accent)]"
                    checked={v.tts_voice === voice.id}
                    onChange={() => update((c) => (c.voice.tts_voice = voice.id))}
                  />
                  {voice.label}
                </span>
                <span className="pl-5 text-xs text-fg-3">{voice.detail}</span>
              </label>
              <button
                type="button"
                disabled={!connected || !models?.kokoro}
                onClick={() => void preview(voice.id)}
                aria-label={`Escuchar a ${voice.label}`}
                title="Escuchar"
                className="rounded-full p-1.5 text-fg-3 hover:bg-surface hover:text-fg disabled:opacity-30"
              >
                <Play size={14} />
              </button>
            </div>
          ))}
        </div>
        {previewError && <p className="mt-2 text-xs text-warn">{previewError}</p>}
      </fieldset>

      <label className="mt-5 block text-sm">
        <span className="mb-1.5 flex justify-between text-fg-2">
          Velocidad al hablar <span className="font-mono text-fg-3">{v.tts_speed.toFixed(2)}×</span>
        </span>
        <input
          type="range"
          min={0.6}
          max={1.6}
          step={0.05}
          value={v.tts_speed}
          onChange={(e) => update((c) => (c.voice.tts_speed = Number(e.target.value)))}
          className="w-full accent-[var(--color-accent)]"
        />
        {v.tts_engine === "chatterbox" && (
          <span className="mt-1 block text-xs text-fg-3">La voz natural habla a su propio ritmo; esto solo cambia la ligera.</span>
        )}
      </label>

      <div className="mt-5 grid grid-cols-2 gap-4">
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-2">Micrófono</span>
          <select
            className={inputClass}
            value={v.input_device ?? ""}
            onChange={(e) => update((c) => (c.voice.input_device = e.target.value || null))}
          >
            <option value="">Predeterminado de Windows</option>
            {withSaved(devices?.inputs, v.input_device).map((d) => (
              <option key={d} value={d}>
                {d}
              </option>
            ))}
          </select>
        </label>
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-2">Salida de audio</span>
          <select
            className={inputClass}
            value={v.output_device ?? ""}
            onChange={(e) => update((c) => (c.voice.output_device = e.target.value || null))}
          >
            <option value="">Predeterminada de Windows</option>
            {withSaved(devices?.outputs, v.output_device).map((d) => (
              <option key={d} value={d}>
                {d}
              </option>
            ))}
          </select>
        </label>
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-2">Atajo para hablarle</span>
          <input
            className={`${inputClass} font-mono`}
            value={v.hotkey}
            maxLength={40}
            placeholder="Ctrl+Shift+Space"
            onChange={(e) => update((c) => (c.voice.hotkey = e.target.value))}
          />
        </label>
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-2">Atajo para pausar la escucha</span>
          <input
            className={`${inputClass} font-mono`}
            value={v.pause_hotkey}
            maxLength={40}
            placeholder="Ctrl+Alt+N (vacío: sin atajo)"
            onChange={(e) => update((c) => (c.voice.pause_hotkey = e.target.value))}
          />
        </label>
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-2">Atajo para dictar donde estás escribiendo</span>
          <input
            className={`${inputClass} font-mono`}
            value={v.dictation_hotkey}
            maxLength={40}
            placeholder="Ctrl+Alt+D (vacío: sin atajo)"
            onChange={(e) => update((c) => (c.voice.dictation_hotkey = e.target.value))}
          />
        </label>
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-2">Modelo para entenderte</span>
          <select className={inputClass} value={v.stt_model} onChange={(e) => update((c) => (c.voice.stt_model = e.target.value))}>
            {STT_MODELS.map((m) => (
              <option key={m.id} value={m.id}>
                {m.label}
              </option>
            ))}
          </select>
        </label>
      </div>
      <p className="mt-2 text-xs text-fg-3">
        Los atajos funcionan aunque NOVA esté minimizada. El de hablar: una vez para hablar, otra para cancelar o callarla. El de pausar deja de escuchar la frase de activación hasta que lo vuelvas a usar; también está en el icono de la bandeja.
      </p>

      <div className="mt-5 rounded-lg border border-line bg-raised p-4 text-sm">
        {!connected ? (
          <p className="text-fg-3">El motor de voz todavía no está activo.</p>
        ) : !models ? (
          <p className="text-fg-3">Revisando los modelos…</p>
        ) : models.ready ? (
          <>
            <p className="text-fg">Modelos de voz listos.</p>
            <p className="mt-1 text-xs text-fg-3">
              {device === "cuda"
                ? "Whisper usa la GPU."
                : device === "cpu"
                  ? "Whisper usa el procesador porque no encontró CUDA."
                  : "Se cargan la primera vez que le hablas."}{" "}
              Guardados en <span className="font-mono">{models.dir}</span>.
            </p>
          </>
        ) : (
          <>
            <p className="text-fg">
              Faltan modelos de voz por descargar (unos {models.missing_mb.toLocaleString("es")} MB). Se descargan una sola vez y
              todo corre en tu equipo.
            </p>
            {download ? (
              <div className="mt-3">
                <div className="h-1.5 overflow-hidden rounded-full bg-surface">
                  <div
                    className="h-full bg-accent transition-[width]"
                    style={{ width: download.total ? `${Math.min(100, (download.done / download.total) * 100)}%` : "4%" }}
                  />
                </div>
                <p className="mt-1.5 text-xs text-fg-3">
                  {download.file ? `${download.file}: ${mb(download.done)} de ${mb(download.total)}` : "Empezando…"}
                </p>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => void startDownload()}
                className="mt-3 inline-flex items-center gap-2 rounded-lg bg-accent px-3.5 py-1.5 text-sm font-medium text-white hover:brightness-110"
              >
                <Download size={15} /> Descargar modelos
              </button>
            )}
          </>
        )}
        {error && (error.kind === "descarga" || error.kind === "microfono") && (
          <p className="mt-2 text-xs text-warn">{error.message}</p>
        )}
      </div>
    </>
  );
}

/** Deja visible el aparato guardado aunque ya no aparezca en la lista (desconectado o renombrado). */
function withSaved(list: string[] | undefined, saved: string | null | undefined): string[] {
  const names = list ?? [];
  return saved && !names.includes(saved) ? [...names, saved] : names;
}
