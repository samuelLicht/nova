import { useEffect, useState } from "react";
import { Check, FolderPlus, Plus, X } from "lucide-react";
import { Panel } from "../components/Panel";
import { Toggle } from "../components/Toggle";
import { UpdatePanel } from "../components/UpdatePanel";
import { VoiceSettings } from "../components/VoiceSettings";
import { ACCENT_PRESETS, parseHex } from "../lib/color";
import { parseCallApps } from "../lib/listening";
import type { Config, PerformanceProfile } from "../lib/types";
import { useApp } from "../store/app";

const PROFILES: { id: PerformanceProfile; label: string; text: string }[] = [
  { id: "bajo", label: "Bajo", text: "Modelos pequeños y casi nada en GPU." },
  { id: "equilibrado", label: "Equilibrado", text: "Calidad alta y margen para tus otras apps." },
  { id: "rendimiento", label: "Rendimiento", text: "Respuestas más rápidas; usa más GPU." },
];

const inputClass =
  "w-full rounded-lg border border-line bg-raised px-3 py-2 text-sm text-fg placeholder:text-fg-3 focus:border-accent focus:outline-none";

export function Settings() {
  const saved = useApp((s) => s.config);
  const recommended = useApp((s) => s.hardware?.recommendation.llm_model);
  const saveConfig = useApp((s) => s.saveConfig);
  const [draft, setDraft] = useState<Config | null>(saved);
  const [phrase, setPhrase] = useState("");
  const [folder, setFolder] = useState("");
  const [state, setState] = useState<{ kind: "idle" | "saving" | "saved" | "error"; message?: string }>({
    kind: "idle",
  });

  useEffect(() => setDraft(saved), [saved]);
  if (!draft) return <p className="text-fg-3">Cargando…</p>;

  const dirty = JSON.stringify(draft) !== JSON.stringify(saved);
  const update = (fn: (c: Config) => void) => {
    const next = structuredClone(draft);
    fn(next);
    setDraft(next);
    setState({ kind: "idle" });
  };

  const save = async () => {
    setState({ kind: "saving" });
    try {
      await saveConfig(draft);
      setState({ kind: "saved" });
    } catch (err) {
      setState({ kind: "error", message: String(err) });
    }
  };

  const addPhrase = () => {
    const value = phrase.trim().toLowerCase();
    if (!value || draft.voice.wake_phrases.includes(value)) return;
    update((c) => c.voice.wake_phrases.push(value));
    setPhrase("");
  };

  const addFolder = () => {
    const value = folder.trim();
    if (!value || draft.permissions.allowed_folders.includes(value)) return;
    update((c) => c.permissions.allowed_folders.push(value));
    setFolder("");
  };

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 pb-24">
      <header>
        <h1 className="font-display text-2xl font-semibold">Configuración</h1>
        <p className="mt-1 text-sm text-fg-2">Todo se guarda en tu equipo.</p>
      </header>

      <Panel title="Perfil">
        <div className="grid grid-cols-2 gap-4">
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Nombre</span>
            <input className={inputClass} value={draft.user.name} onChange={(e) => update((c) => (c.user.name = e.target.value))} />
          </label>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Cómo te llamo</span>
            <input className={inputClass} value={draft.user.nickname} onChange={(e) => update((c) => (c.user.nickname = e.target.value))} />
          </label>
        </div>
        <p className="mt-3 text-xs text-fg-3">Zona horaria: {draft.user.timezone}</p>
      </Panel>

      <Panel title="Apariencia">
        <p className="mb-3 text-sm text-fg-2">Color de acento</p>
        <div className="flex flex-wrap items-center gap-3">
          {ACCENT_PRESETS.map((preset) => {
            const active = draft.appearance.accent.toUpperCase() === preset.value;
            return (
              <button
                key={preset.value}
                type="button"
                onClick={() => update((c) => (c.appearance.accent = preset.value))}
                className={`flex items-center gap-2 rounded-lg border px-3 py-2 text-sm ${
                  active ? "border-fg-2 text-fg" : "border-line text-fg-2 hover:border-fg-3"
                }`}
              >
                <span className="h-4 w-4 rounded-full" style={{ background: preset.value }} aria-hidden />
                {preset.name}
              </button>
            );
          })}
          <label className="flex items-center gap-2 text-sm text-fg-2">
            <input
              type="color"
              aria-label="Color personalizado"
              value={parseHex(draft.appearance.accent) ? draft.appearance.accent : "#D0213B"}
              onChange={(e) => update((c) => (c.appearance.accent = e.target.value.toUpperCase()))}
              className="h-9 w-9 cursor-pointer rounded-lg border border-line bg-raised"
            />
            Otro
          </label>
        </div>
        <div className="mt-5">
          <p className="mb-2 text-sm text-fg-2">Animaciones</p>
          <div className="flex gap-2">
            {[
              { value: null, label: "Como el sistema" },
              { value: false, label: "Activadas" },
              { value: true, label: "Reducidas" },
            ].map((opt) => (
              <button
                key={String(opt.value)}
                type="button"
                onClick={() => update((c) => (c.appearance.reduce_motion = opt.value))}
                className={`rounded-lg border px-3 py-1.5 text-sm ${
                  draft.appearance.reduce_motion === opt.value ? "border-fg-2 text-fg" : "border-line text-fg-3 hover:text-fg-2"
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>
      </Panel>

      <Panel title="Voz">
        <Toggle
          label="Escucha pasiva"
          description="Si la apagas, NOVA no usa el micrófono hasta que la llames con el atajo o el botón."
          checked={draft.voice.passive_listening}
          onChange={(v) => update((c) => (c.voice.passive_listening = v))}
        />
        <Toggle
          label="Activación estricta"
          description="La frase tiene que ir al principio y sonar clara, y NOVA no hace caso a la música ni a los videos. Apágala si te cuesta despertarla."
          checked={draft.voice.wake_strict}
          onChange={(v) => update((c) => (c.voice.wake_strict = v))}
        />
        <Toggle
          label="Detector de activación propio"
          description="Un modelo pequeño que corre en tu PC revisa primero si dijiste la frase, y solo entonces se despierta Whisper. Gasta menos y se confunde menos con la música. Se descarga con los demás modelos de voz."
          checked={draft.voice.own_wake_detector}
          onChange={(v) => update((c) => (c.voice.own_wake_detector = v))}
        />
        <Toggle
          label="Pausar en llamadas"
          description="Mientras Discord u otra app de llamadas usa el micrófono, NOVA no escucha la frase de activación para no despertarse con las voces de la llamada. El atajo para hablarle sigue funcionando."
          checked={draft.voice.pause_in_calls}
          onChange={(v) => update((c) => (c.voice.pause_in_calls = v))}
        />
        {draft.voice.pause_in_calls && (
          <label className="mt-2 block text-sm">
            <span className="mb-1.5 block text-fg-2">Apps de llamadas</span>
            <input
              key={saved?.voice.call_apps.join(",")}
              className={inputClass}
              defaultValue={draft.voice.call_apps.join(", ")}
              placeholder="discord, teams, zoom"
              onBlur={(e) => {
                const apps = parseCallApps(e.target.value);
                update((c) => (c.voice.call_apps = apps));
              }}
            />
            <span className="mt-1 block text-xs text-fg-3">Separadas por comas. Basta con una parte del nombre del programa.</span>
          </label>
        )}
        <Toggle
          label="Sonido al activarse"
          checked={draft.voice.activation_sound}
          onChange={(v) => update((c) => (c.voice.activation_sound = v))}
        />
        <div className="mt-3">
          <p className="mb-2 text-sm text-fg-2">Frases para despertarla</p>
          <div className="flex flex-wrap gap-2">
            {draft.voice.wake_phrases.map((p) => (
              <span key={p} className="inline-flex items-center gap-1.5 rounded-full bg-raised py-1 pr-1.5 pl-3 text-sm">
                «{p}»
                <button
                  type="button"
                  aria-label={`Quitar ${p}`}
                  disabled={draft.voice.wake_phrases.length === 1}
                  onClick={() => update((c) => (c.voice.wake_phrases = c.voice.wake_phrases.filter((x) => x !== p)))}
                  className="rounded-full p-0.5 text-fg-3 hover:text-fg disabled:opacity-30"
                >
                  <X size={14} />
                </button>
              </span>
            ))}
          </div>
          <div className="mt-3 flex gap-2">
            <input
              className={inputClass}
              placeholder="Nueva frase, por ejemplo «nova despierta»"
              value={phrase}
              onChange={(e) => setPhrase(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && addPhrase()}
            />
            <button type="button" onClick={addPhrase} className="rounded-lg border border-line px-3 text-fg-2 hover:text-fg" aria-label="Agregar frase">
              <Plus size={16} />
            </button>
          </div>
        </div>
        <VoiceSettings draft={draft} update={update} />
      </Panel>

      <Panel title="Avisos y agenda">
        <Toggle
          label="Notificaciones de Windows"
          description="Para eventos que empiezan y recordatorios."
          checked={draft.agenda.notify}
          onChange={(v) => update((c) => (c.agenda.notify = v))}
        />
        <Toggle
          label="Decir los avisos en voz alta"
          description="Fuera de las horas de silencio."
          checked={draft.agenda.speak_alerts}
          onChange={(v) => update((c) => (c.agenda.speak_alerts = v))}
        />
        <div className="mt-3 grid grid-cols-3 gap-4">
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Resumen del día</span>
            <input type="time" className={inputClass} value={draft.agenda.daily_summary} onChange={(e) => update((c) => (c.agenda.daily_summary = e.target.value))} />
          </label>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Silencio desde</span>
            <input type="time" className={inputClass} value={draft.agenda.quiet_start} onChange={(e) => update((c) => (c.agenda.quiet_start = e.target.value))} />
          </label>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Hasta</span>
            <input type="time" className={inputClass} value={draft.agenda.quiet_end} onChange={(e) => update((c) => (c.agenda.quiet_end = e.target.value))} />
          </label>
        </div>
        <p className="mt-2 text-xs text-fg-3">Deja el resumen vacío para apagarlo. En silencio llega la notificación, pero NOVA no habla.</p>
      </Panel>

      <Panel title="Carpetas permitidas">
        <p className="mb-3 text-sm text-fg-2">NOVA solo puede buscar, abrir u organizar archivos dentro de estas carpetas.</p>
        <ul className="space-y-1.5">
          {draft.permissions.allowed_folders.map((f) => (
            <li key={f} className="flex items-center justify-between rounded-lg bg-raised px-3 py-2 font-mono text-[13px]">
              {f}
              <button
                type="button"
                aria-label={`Quitar ${f}`}
                onClick={() => update((c) => (c.permissions.allowed_folders = c.permissions.allowed_folders.filter((x) => x !== f)))}
                className="text-fg-3 hover:text-fg"
              >
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
        <div className="mt-3 flex gap-2">
          <input
            className={`${inputClass} font-mono`}
            placeholder="C:\Users\samue\Proyectos"
            value={folder}
            onChange={(e) => setFolder(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && addFolder()}
          />
          <button type="button" onClick={addFolder} className="rounded-lg border border-line px-3 text-fg-2 hover:text-fg" aria-label="Agregar carpeta">
            <FolderPlus size={16} />
          </button>
        </div>
        <div className="mt-4">
          <Toggle
            label="Buscar por lo que dicen"
            description="NOVA lee poco a poco los documentos de estas carpetas cuando el PC está tranquilo y guarda un índice solo en tu equipo, para encontrar «el PDF donde hablé de redes». Si lo apagas, borra ese índice."
            checked={draft.permissions.search_contents}
            onChange={(v) => update((c) => (c.permissions.search_contents = v))}
          />
        </div>
      </Panel>

      <Panel title="Modelo de IA">
        <label className="block text-sm">
          <span className="mb-1.5 block text-fg-3">Modelo de Ollama</span>
          <input
            className={inputClass}
            value={draft.ai.model}
            placeholder={`Automático: ${recommended ?? "según tu equipo"}`}
            spellCheck={false}
            onChange={(e) => update((c) => (c.ai.model = e.target.value.trim()))}
          />
        </label>
        <p className="mt-2 text-xs text-fg-3">
          Déjalo vacío para usar el recomendado para tu equipo. Si pones otro, descárgalo antes con{" "}
          <code className="font-mono">ollama pull</code>.
        </p>
        <label className="mt-4 block text-sm">
          <span className="mb-1.5 block text-fg-3">Modelo para la memoria</span>
          <input
            className={inputClass}
            value={draft.ai.embed_model}
            placeholder="Vacío: busca solo por palabras"
            spellCheck={false}
            onChange={(e) => update((c) => (c.ai.embed_model = e.target.value.trim()))}
          />
        </label>
        <p className="mt-2 text-xs text-fg-3">
          Busca tus recuerdos por significado, en tu PC. El recomendado es <code className="font-mono">qwen3-embedding:0.6b</code>.
        </p>
        <label className="mt-4 block text-sm">
          <span className="mb-1.5 block text-fg-3">Modelo para ver la pantalla</span>
          <input
            className={inputClass}
            value={draft.ai.vision_model}
            placeholder="Vacío: el mismo de la conversación"
            spellCheck={false}
            onChange={(e) => update((c) => (c.ai.vision_model = e.target.value.trim()))}
          />
        </label>
        <p className="mt-2 text-xs text-fg-3">
          Lo uso cuando me pides mirar tu pantalla. Si el de la conversación no ve imágenes, pon uno que sí, como{" "}
          <code className="font-mono">qwen3-vl:8b</code>.
        </p>
        <div className="mt-4">
          <Toggle
            label="Pensar antes de responder"
            description="Razona paso a paso antes de contestar. Algunas respuestas mejoran, pero tarda bastante más."
            checked={draft.ai.think}
            onChange={(v) => update((c) => (c.ai.think = v))}
          />
        </div>
      </Panel>

      <Panel title="Rendimiento">
        <div className="grid grid-cols-3 gap-3">
          {PROFILES.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => update((c) => (c.performance.profile = p.id))}
              className={`rounded-xl border p-3 text-left ${
                draft.performance.profile === p.id ? "border-accent bg-accent-soft" : "border-line hover:border-fg-3"
              }`}
            >
              <span className="block text-sm font-semibold">{p.label}</span>
              <span className="mt-1 block text-xs text-fg-3">{p.text}</span>
            </button>
          ))}
        </div>
      </Panel>

      <Panel title="Inicio">
        <Toggle
          label="Iniciar con Windows"
          description="NOVA arranca minimizada en la bandeja al entrar a tu sesión."
          checked={draft.startup.autostart}
          onChange={(v) => update((c) => (c.startup.autostart = v))}
        />
        <Toggle
          label="Abrir siempre minimizada"
          checked={draft.startup.start_minimized}
          onChange={(v) => update((c) => (c.startup.start_minimized = v))}
        />
      </Panel>

      <UpdatePanel />

      <div className="fixed right-8 bottom-6 flex items-center gap-3">
        {state.kind === "error" && (
          <span role="alert" className="max-w-sm rounded-lg border border-line bg-surface px-3 py-2 text-sm text-warn shadow-lg shadow-black/40">
            {state.message}
          </span>
        )}
        {state.kind === "saved" && !dirty && (
          <span className="inline-flex items-center gap-1 text-sm text-ok">
            <Check size={15} /> Guardado
          </span>
        )}
        <button
          type="button"
          disabled={!dirty || state.kind === "saving"}
          onClick={() => void save()}
          className="rounded-xl bg-accent px-5 py-2.5 text-sm font-semibold text-white shadow-lg shadow-black/40 disabled:cursor-not-allowed disabled:opacity-40"
        >
          {state.kind === "saving" ? "Guardando…" : "Guardar cambios"}
        </button>
      </div>
    </div>
  );
}
