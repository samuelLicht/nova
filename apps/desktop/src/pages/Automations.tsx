import { useCallback, useEffect, useState } from "react";
import { MessageSquarePlus, Pencil, Play, Plus, Save, X } from "lucide-react";
import { ConfirmButton } from "../components/ConfirmButton";
import { buttonClass, errorText, inputClass, primaryClass } from "../components/fields";
import { Panel } from "../components/Panel";
import { PrioritySelect } from "../components/PriorityDot";
import { Toggle } from "../components/Toggle";
import { api } from "../lib/api";
import { cleanStep, missingParams, statusLabel, stepText } from "../lib/memory";
import type { InitiativeLevel, Intervention, Priority, Routine, RoutineStep, RuleView, ToolInfo } from "../lib/types";
import { useApp } from "../store/app";
import { useGaming } from "../store/gaming";

const LEVELS: { id: InitiativeLevel; label: string; text: string }[] = [
  { id: "apagada", label: "Apagada", text: "No hablo por mi cuenta." },
  { id: "baja", label: "Baja", text: "Solo antes de eventos, choques y tus mensajes." },
  { id: "normal", label: "Normal", text: "Todas las reglas activas." },
  { id: "alta", label: "Alta", text: "También eventos de prioridad baja." },
];

/** Qué ajusta cada regla incluida y cómo se llama su parámetro. */
const RULE_FIELDS: Record<string, { key: string; label: string; type: "number" | "time"; text: string }> = {
  antes_evento: { key: "minutos", label: "Minutos antes", type: "number", text: "Te aviso antes de que empiece un evento." },
  descanso: { key: "minutos", label: "Cada (min)", type: "number", text: "Si llevas mucho rato frente al PC sin pausa." },
  pendientes: { key: "hora", label: "Desde", type: "time", text: "Te cuento las tareas que vencen hoy." },
  retomar: { key: "dias", label: "Tras (días)", type: "number", text: "Te recuerdo una tarea sin fecha que lleva días quieta." },
  choques: { key: "hora", label: "A las", type: "time", text: "Reviso si mañana tienes eventos que se cruzan." },
};

const emptyRoutine = { name: "", phrase: "", at_time: "", days: "", enabled: true, steps: [] as RoutineStep[] };

function timeText(iso: string): string {
  return new Date(iso).toLocaleString("es-CO", { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
}

export function Automations() {
  const config = useApp((s) => s.config);
  const saveConfig = useApp((s) => s.saveConfig);
  const [rules, setRules] = useState<RuleView[]>([]);
  const [routines, setRoutines] = useState<Routine[]>([]);
  const [tools, setTools] = useState<ToolInfo[]>([]);
  const [log, setLog] = useState<Intervention[]>([]);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const [custom, setCustom] = useState({ texto: "", hora: "", dias: "", prioridad: "normal" as Priority });
  const [editing, setEditing] = useState<number | null>(null);
  const [routine, setRoutine] = useState(emptyRoutine);
  const [game, setGame] = useState("");
  const [city, setCity] = useState<string | null>(null);
  const gaming = useGaming();

  const reload = useCallback(async () => {
    try {
      const [r, rt, l] = await Promise.all([api.rulesList(), api.routinesList(), api.interventionsList(30)]);
      setRules(r);
      setRoutines(rt);
      setLog(l);
    } catch (err) {
      setMessage({ ok: false, text: errorText(err) });
    }
  }, []);

  useEffect(() => {
    void reload();
    void api.routineTools().then(setTools).catch(() => setTools([]));
    const offs = [api.onProactiveChanged(() => void reload()), api.onRoutinesChanged(() => void reload())];
    return () => offs.forEach((off) => void off.then((fn) => fn()));
  }, [reload]);

  const run = async (fn: () => Promise<unknown>, ok: string) => {
    try {
      await fn();
      setMessage({ ok: true, text: ok });
      await reload();
      return true;
    } catch (err) {
      setMessage({ ok: false, text: errorText(err) });
      return false;
    }
  };

  const setProactive = (change: Partial<NonNullable<typeof config>["proactive"]>) => {
    if (!config) return;
    void saveConfig({ ...config, proactive: { ...config.proactive, ...change } }).catch((err) =>
      setMessage({ ok: false, text: errorText(err) }),
    );
  };

  const setGaming = (change: Partial<NonNullable<typeof config>["gaming"]>) => {
    if (!config) return;
    void saveConfig({ ...config, gaming: { ...config.gaming, ...change } }).catch((err) =>
      setMessage({ ok: false, text: errorText(err) }),
    );
  };

  const updateRule = (rule: RuleView, enabled: boolean, params = rule.params) =>
    void run(() => api.ruleUpdate(rule.id, enabled, params), enabled ? "Regla activa." : "Regla apagada.");

  const addCustom = async () => {
    if (!custom.texto.trim() || !custom.hora) return;
    const done = await run(() => api.ruleAddMessage({ ...custom, texto: custom.texto.trim() }), "Mensaje programado.");
    if (done) setCustom({ texto: "", hora: "", dias: "", prioridad: "normal" });
  };

  const editRoutine = (r: Routine) => {
    setEditing(r.id);
    setRoutine({ name: r.name, phrase: r.phrase, at_time: r.at_time ?? "", days: r.days.join(", "), enabled: r.enabled, steps: r.steps });
  };

  const resetRoutine = () => {
    setEditing(null);
    setRoutine(emptyRoutine);
  };

  const setStep = (i: number, step: RoutineStep) =>
    setRoutine((r) => ({ ...r, steps: r.steps.map((s, j) => (j === i ? step : s)) }));

  const saveRoutine = async () => {
    const steps = routine.steps.map((s) => cleanStep(s, tools));
    const done = await run(
      () =>
        api.routineSave(editing, {
          name: routine.name.trim(),
          phrase: routine.phrase.trim(),
          at_time: routine.at_time || null,
          days: routine.days,
          enabled: routine.enabled,
          steps,
        }),
      editing ? "Rutina actualizada." : "Rutina creada.",
    );
    if (done) resetRoutine();
  };

  const incomplete = routine.steps.some((s) => missingParams(s, tools).length > 0);
  const builtin = rules.filter((r) => !r.custom);
  const messages = rules.filter((r) => r.custom);

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 pb-24">
      <header>
        <h1 className="font-display text-2xl font-semibold">Automatizaciones</h1>
        <p className="mt-1 text-sm text-fg-2">Rutinas que lanzas con una frase y avisos que doy por mi cuenta, sin usar el modelo de IA.</p>
      </header>

      {message && (
        <div role={message.ok ? "status" : "alert"} className={`rounded-xl border border-line px-4 py-3 text-sm ${message.ok ? "bg-surface" : "bg-accent-soft"}`}>
          {message.text}
        </div>
      )}

      {config && (
        <Panel title="Iniciativa">
          <div className="grid grid-cols-4 gap-2" role="radiogroup" aria-label="Nivel de iniciativa">
            {LEVELS.map((l) => (
              <button
                key={l.id}
                type="button"
                role="radio"
                aria-checked={config.proactive.level === l.id}
                onClick={() => setProactive({ level: l.id })}
                className={`rounded-xl border px-3 py-2.5 text-left ${config.proactive.level === l.id ? "border-accent bg-accent-soft" : "border-line hover:border-fg-3"}`}
              >
                <span className="block text-sm font-medium text-fg">{l.label}</span>
                <span className="mt-0.5 block text-xs text-fg-3">{l.text}</span>
              </button>
            ))}
          </div>
          <div className="mt-4">
            <Toggle
              label="Modo concentración"
              description="Solo hablo por algo de prioridad alta."
              checked={config.proactive.focus}
              onChange={(v) => setProactive({ focus: v })}
            />
          </div>
          <label className="mt-3 flex items-center justify-between gap-4 text-sm">
            <span>
              <span className="block text-fg">Máximo de avisos por hora</span>
              <span className="block text-xs text-fg-3">Lo de prioridad alta siempre llega. Las horas de silencio están en Configuración.</span>
            </span>
            <input
              type="number"
              min={1}
              max={20}
              className={`${inputClass} w-20`}
              value={config.proactive.max_per_hour}
              onChange={(e) => {
                const n = Number(e.target.value);
                if (n >= 1 && n <= 20) setProactive({ max_per_hour: n });
              }}
            />
          </label>
        </Panel>
      )}

      {config && (
        <Panel
          title="Resumen de la mañana"
          action={
            <button
              type="button"
              className={buttonClass}
              onClick={() => void run(() => api.morningSummaryNow(), "Te lo cuento en un momento.")}
            >
              <Play size={14} aria-hidden /> Probar ahora
            </button>
          }
        >
          <p className="mb-2 text-sm text-fg-2">
            La primera vez que usas el PC en la mañana te cuento tu agenda, recordatorios, tareas del día y el clima. Una
            vez al día, hasta el mediodía.
          </p>
          <Toggle
            label="Resumen hablado"
            checked={config.proactive.morning_summary}
            onChange={(v) => setProactive({ morning_summary: v })}
          />
          <div className="mt-3 grid grid-cols-2 gap-3">
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-2">Desde las</span>
              <input
                type="time"
                max="11:59"
                className={inputClass}
                value={config.proactive.summary_from}
                onChange={(e) => {
                  if (e.target.value && e.target.value < "12:00") setProactive({ summary_from: e.target.value });
                }}
              />
            </label>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-2">Ciudad para el clima</span>
              <input
                className={inputClass}
                maxLength={80}
                placeholder="Vacío: sin clima"
                value={city ?? config.proactive.weather_city}
                onChange={(e) => setCity(e.target.value)}
                onBlur={() => {
                  if (city !== null && city !== config.proactive.weather_city) setProactive({ weather_city: city.trim() });
                  setCity(null);
                }}
              />
            </label>
          </div>
          <p className="mt-2 text-xs text-fg-3">El clima viene de Open-Meteo, gratis y sin cuenta: solo se envía el nombre de la ciudad.</p>
        </Panel>
      )}

      {config && (
        <Panel
          title="Modo juego"
          action={
            gaming.active ? (
              <span className="rounded-full bg-accent-soft px-2.5 py-0.5 text-xs text-accent-text">
                {gaming.status.game ? `Jugando ${gaming.status.game}` : "Activo"}
              </span>
            ) : undefined
          }
        >
          <p className="mb-2 text-sm text-fg-2">
            Mientras juegas no hablo por mi cuenta (solo notifico lo de prioridad alta) y el núcleo se queda quieto. Reconozco
            los juegos solo por el nombre del proceso: no toco el juego ni su antitrampas.
          </p>
          <Toggle label="Detectar mis juegos" checked={config.gaming.auto_detect} onChange={(v) => setGaming({ auto_detect: v })} />
          <Toggle
            label="Liberar la GPU al jugar"
            description="Suelto el modelo de IA y uso la voz ligera hasta que cierres el juego."
            checked={config.gaming.free_gpu}
            onChange={(v) => setGaming({ free_gpu: v })}
          />
          <Toggle label="Modo juego a mano" description="Para juegos que no están en la lista." checked={config.proactive.gaming} onChange={(v) => setProactive({ gaming: v })} />
          <ul className="mt-3 flex flex-wrap gap-2">
            {config.gaming.processes.map((p) => (
              <li key={p} className="flex items-center gap-1.5 rounded-full border border-line px-3 py-1 font-mono text-xs">
                {p}
                <button type="button" aria-label={`Quitar ${p}`} className="text-fg-3 hover:text-fg" onClick={() => setGaming({ processes: config.gaming.processes.filter((x) => x !== p) })}>
                  <X size={12} aria-hidden />
                </button>
              </li>
            ))}
          </ul>
          <form
            className="mt-3 flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              const name = game.trim();
              if (name && !config.gaming.processes.some((p) => p.toLowerCase() === name.toLowerCase())) {
                setGaming({ processes: [...config.gaming.processes, name] });
              }
              setGame("");
            }}
          >
            <input className={inputClass} value={game} placeholder="Proceso del juego, como cs2.exe" spellCheck={false} onChange={(e) => setGame(e.target.value)} />
            <button type="submit" className={buttonClass} disabled={!game.trim()}>
              <Plus size={14} aria-hidden /> Agregar
            </button>
          </form>
          <p className="mt-2 text-xs text-fg-3">El nombre está en el Administrador de tareas → Detalles.</p>
        </Panel>
      )}

      <Panel title="Reglas">
        <ul className="flex flex-col divide-y divide-line">
          {builtin.map((r) => {
            const field = RULE_FIELDS[r.kind];
            return (
              <li key={r.id} className="flex items-center gap-4 py-2.5">
                <span className="min-w-0 flex-1">
                  <span className="block text-sm text-fg">{r.label}</span>
                  {field && <span className="block text-xs text-fg-3">{field.text}</span>}
                </span>
                {field && (
                  <label className="flex items-center gap-2 text-xs text-fg-3">
                    {field.label}
                    <input
                      key={`${r.id}-${String(r.params[field.key])}`}
                      type={field.type}
                      className={`${inputClass} ${field.type === "time" ? "w-28" : "w-20"}`}
                      defaultValue={String(r.params[field.key] ?? "")}
                      onBlur={(e) => {
                        const value = field.type === "number" ? Number(e.target.value) : e.target.value;
                        if (String(value) !== String(r.params[field.key])) updateRule(r, r.enabled, { ...r.params, [field.key]: value });
                      }}
                    />
                  </label>
                )}
                <Toggle label={`Activar ${r.label}`} checked={r.enabled} onChange={(v) => updateRule(r, v)} hideLabel />
              </li>
            );
          })}
        </ul>
      </Panel>

      <Panel title="Mensajes programados">
        {messages.length > 0 && (
          <ul className="mb-4 flex flex-col divide-y divide-line">
            {messages.map((r) => (
              <li key={r.id} className="flex items-center gap-3 py-2.5">
                <span className="w-14 shrink-0 font-mono text-xs text-fg-3">{String(r.params.hora)}</span>
                <span className="min-w-0 flex-1">
                  <span className="block text-sm text-fg">{String(r.params.texto)}</span>
                  <span className="block text-xs text-fg-3">{String(r.params.dias || "todos los días")}</span>
                </span>
                <Toggle label={`Activar ${String(r.params.texto)}`} checked={r.enabled} onChange={(v) => updateRule(r, v)} hideLabel />
                <ConfirmButton label={`Borrar ${String(r.params.texto)}`} onConfirm={() => void run(() => api.ruleDelete(r.id), "Mensaje borrado.")} />
              </li>
            ))}
          </ul>
        )}
        <form className="flex flex-col gap-3" onSubmit={(e) => { e.preventDefault(); void addCustom(); }}>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Qué digo</span>
            <input className={inputClass} maxLength={200} value={custom.texto} placeholder="Hora de estirar la espalda" onChange={(e) => setCustom({ ...custom, texto: e.target.value })} />
          </label>
          <div className="flex flex-wrap items-end gap-3">
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">A las</span>
              <input type="time" className={inputClass} value={custom.hora} onChange={(e) => setCustom({ ...custom, hora: e.target.value })} />
            </label>
            <label className="min-w-40 flex-1 text-sm">
              <span className="mb-1.5 block text-fg-3">Días</span>
              <input className={inputClass} value={custom.dias} placeholder="lunes a viernes (vacío: todos)" onChange={(e) => setCustom({ ...custom, dias: e.target.value })} />
            </label>
            <div className="text-sm">
              <span id="custom-priority" className="mb-1.5 block text-fg-3">Prioridad</span>
              <PrioritySelect id="custom-priority" value={custom.prioridad} onChange={(p) => setCustom({ ...custom, prioridad: p })} />
            </div>
            <button type="submit" className={primaryClass} disabled={!custom.texto.trim() || !custom.hora}>
              <MessageSquarePlus size={16} aria-hidden /> Programar
            </button>
          </div>
        </form>
      </Panel>

      <Panel title="Rutinas">
        {routines.length === 0 && <p className="mb-4 text-sm text-fg-3">Aún no hay rutinas. Crea una y luego dime «inicia mi rutina de…».</p>}
        <ul className="mb-4 flex flex-col divide-y divide-line">
          {routines.map((r) => (
            <li key={r.id} className="flex items-center gap-3 py-2.5">
              <span className="min-w-0 flex-1">
                <span className="block text-sm text-fg">{r.name}</span>
                <span className="block truncate text-xs text-fg-3">
                  {r.steps.map((s) => stepText(s, tools)).join(" · ")}
                  {r.at_time && r.enabled && ` · sola a las ${r.at_time}${r.days.length ? ` (${r.days.join(", ")})` : ""}`}
                </span>
              </span>
              <button
                type="button"
                className={buttonClass}
                onClick={() =>
                  void api.routineRun(r.id).then(
                    (text) => {
                      setMessage({ ok: true, text });
                      void reload();
                    },
                    (err) => setMessage({ ok: false, text: errorText(err) }),
                  )
                }
              >
                <Play size={14} aria-hidden /> Correr
              </button>
              <button type="button" className="rounded-lg px-2 py-1 text-fg-3 hover:text-fg" aria-label={`Editar ${r.name}`} onClick={() => editRoutine(r)}>
                <Pencil size={14} aria-hidden />
              </button>
              <ConfirmButton label={`Borrar ${r.name}`} onConfirm={() => void run(() => api.routineDelete(r.id), "Rutina borrada.")} />
            </li>
          ))}
        </ul>

        <form className="flex flex-col gap-3 rounded-xl border border-line p-4" onSubmit={(e) => { e.preventDefault(); void saveRoutine(); }}>
          <p className="text-sm font-medium text-fg">{editing ? "Editar rutina" : "Nueva rutina"}</p>
          <div className="grid grid-cols-2 gap-3">
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Nombre</span>
              <input className={inputClass} value={routine.name} placeholder="Estudio" onChange={(e) => setRoutine({ ...routine, name: e.target.value })} />
            </label>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Otra forma de pedirla (opcional)</span>
              <input className={inputClass} value={routine.phrase} placeholder="a estudiar" onChange={(e) => setRoutine({ ...routine, phrase: e.target.value })} />
            </label>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Correr sola a las (opcional)</span>
              <input type="time" className={inputClass} value={routine.at_time} onChange={(e) => setRoutine({ ...routine, at_time: e.target.value })} />
            </label>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Días</span>
              <input className={inputClass} value={routine.days} placeholder="lunes a viernes (vacío: todos)" onChange={(e) => setRoutine({ ...routine, days: e.target.value })} />
            </label>
          </div>

          <ol className="flex flex-col gap-2">
            {routine.steps.map((step, i) => {
              const tool = tools.find((t) => t.name === step.tool);
              return (
                <li key={i} className="flex flex-wrap items-end gap-2 rounded-lg bg-raised p-3">
                  <span className="w-5 pb-2 font-mono text-xs text-fg-3">{i + 1}</span>
                  <label className="text-sm">
                    <span className="mb-1 block text-xs text-fg-3">Acción</span>
                    <select className={inputClass} value={step.tool} onChange={(e) => setStep(i, { tool: e.target.value, args: {} })}>
                      {tools.map((t) => (
                        <option key={t.name} value={t.name}>
                          {t.label}
                        </option>
                      ))}
                    </select>
                  </label>
                  {tool?.params.map((p) => (
                    <label key={p.name} className="min-w-32 flex-1 text-sm" title={p.description}>
                      <span className="mb-1 block text-xs text-fg-3">
                        {p.name}
                        {p.required ? "" : " (opcional)"}
                      </span>
                      {p.options ? (
                        <select className={inputClass} value={step.args[p.name] ?? ""} onChange={(e) => setStep(i, { ...step, args: { ...step.args, [p.name]: e.target.value } })}>
                          <option value="">—</option>
                          {p.options.map((o) => (
                            <option key={o} value={o}>
                              {o.replaceAll("_", " ")}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <input className={inputClass} value={step.args[p.name] ?? ""} placeholder={p.description.slice(0, 40)} onChange={(e) => setStep(i, { ...step, args: { ...step.args, [p.name]: e.target.value } })} />
                      )}
                    </label>
                  ))}
                  <button
                    type="button"
                    className="pb-2 text-fg-3 hover:text-fg"
                    aria-label={`Quitar el paso ${i + 1}`}
                    onClick={() => setRoutine((r) => ({ ...r, steps: r.steps.filter((_, j) => j !== i) }))}
                  >
                    <X size={14} aria-hidden />
                  </button>
                </li>
              );
            })}
          </ol>

          <div className="flex items-center justify-between gap-3">
            <button
              type="button"
              className={buttonClass}
              disabled={routine.steps.length >= 10 || tools.length === 0}
              onClick={() => setRoutine((r) => ({ ...r, steps: [...r.steps, { tool: tools[0]?.name ?? "", args: {} }] }))}
            >
              <Plus size={14} aria-hidden /> Agregar paso
            </button>
            <div className="flex gap-2">
              {editing && (
                <button type="button" className={buttonClass} onClick={resetRoutine}>
                  Cancelar
                </button>
              )}
              <button type="submit" className={primaryClass} disabled={!routine.name.trim() || routine.steps.length === 0 || incomplete}>
                <Save size={16} aria-hidden /> Guardar rutina
              </button>
            </div>
          </div>
          <p className="text-xs text-fg-3">Las acciones que borran o cierran cosas no pueden ir en una rutina: esas siempre te las pregunto en el momento.</p>
        </form>
      </Panel>

      <Panel title="Historial de avisos">
        {log.length === 0 && <p className="text-sm text-fg-3">Todavía no he dicho nada por mi cuenta.</p>}
        <ul className="flex flex-col divide-y divide-line">
          {log.map((i) => (
            <li key={i.id} className="flex items-start gap-3 py-2.5">
              <span className="w-28 shrink-0 text-xs text-fg-3">{timeText(i.at)}</span>
              <span className="min-w-0 flex-1 text-sm text-fg">{i.message}</span>
              <span className="shrink-0 text-right text-xs text-fg-3">
                {statusLabel(i.status)}
                {i.reason && <span className="block">{i.reason}</span>}
              </span>
            </li>
          ))}
        </ul>
      </Panel>
    </div>
  );
}
