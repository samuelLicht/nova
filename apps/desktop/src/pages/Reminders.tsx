import { useState } from "react";
import { BellPlus, Check, Clock, ListPlus, Repeat as RepeatIcon } from "lucide-react";
import { ConfirmButton } from "../components/ConfirmButton";
import { buttonClass, errorText, inputClass, primaryClass } from "../components/fields";
import { Panel } from "../components/Panel";
import { PriorityDot, PrioritySelect } from "../components/PriorityDot";
import { RepeatFields } from "../components/RepeatFields";
import { useAgenda } from "../hooks/useAgenda";
import { clock, dayKey, dayLabel, isOverdue } from "../lib/agenda";
import { api } from "../lib/api";
import type { Priority, Repeat } from "../lib/types";
import { useApp } from "../store/app";

const SNOOZES = [
  { minutes: 10, label: "10 min" },
  { minutes: 60, label: "1 hora" },
];

export function Reminders() {
  const timeZone = useApp((s) => s.config?.user.timezone ?? "America/Bogota");
  const { view, error } = useAgenda(1);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  const [text, setText] = useState("");
  const [when, setWhen] = useState("");
  const [repeat, setRepeat] = useState<Repeat>("no");
  const [days, setDays] = useState("");
  const [priority, setPriority] = useState<Priority>("normal");

  const [task, setTask] = useState("");
  const [taskPriority, setTaskPriority] = useState<Priority>("normal");
  const [due, setDue] = useState("");

  const run = async (fn: () => Promise<unknown>, ok: string) => {
    try {
      await fn();
      setMessage({ ok: true, text: ok });
      return true;
    } catch (err) {
      setMessage({ ok: false, text: errorText(err) });
      return false;
    }
  };

  const addReminder = async () => {
    if (!text.trim() || !when.trim()) return;
    const done = await run(() => api.reminderSave(text.trim(), when.trim(), repeat, repeat === "dias" ? days : null, priority), "Recordatorio guardado.");
    if (done) {
      setText("");
      setWhen("");
      setRepeat("no");
      setDays("");
      setPriority("normal");
    }
  };

  const addTask = async () => {
    if (!task.trim()) return;
    const done = await run(() => api.taskSave(task.trim(), taskPriority, due || null), "Tarea anotada.");
    if (done) {
      setTask("");
      setDue("");
      setTaskPriority("normal");
    }
  };

  const now = view ? new Date(view.now) : new Date();
  const today = dayKey(now, timeZone);
  const whenText = (iso: string) => {
    const key = dayKey(new Date(iso), timeZone);
    return `${dayLabel(key, now, timeZone)}, ${clock(iso, timeZone)}`;
  };

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 pb-24">
      <header>
        <h1 className="font-display text-2xl font-semibold">Recordatorios y tareas</h1>
        <p className="mt-1 text-sm text-fg-2">Te aviso con una notificación y, si quieres, en voz alta.</p>
      </header>

      {(error || message) && (
        <div role={message?.ok ? "status" : "alert"} className={`rounded-xl border border-line px-4 py-3 text-sm ${message?.ok ? "bg-surface" : "bg-accent-soft"}`}>
          {error ?? message?.text}
        </div>
      )}

      <Panel title="Pendientes">
        {view && view.reminders.length === 0 && <p className="text-sm text-fg-3">No hay recordatorios pendientes.</p>}
        <ul className="flex flex-col divide-y divide-line">
          {view?.reminders.map((r) => (
            <li key={r.id} className="flex items-center gap-3 py-2.5">
              <PriorityDot priority={r.priority} />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm text-fg">{r.text}</span>
                <span className="flex items-center gap-2 text-xs text-fg-3">
                  {r.next ? whenText(r.next) : "Sin próxima fecha"}
                  {r.repeat && (
                    <span className="flex items-center gap-1">
                      <RepeatIcon size={11} aria-hidden /> {r.repeat}
                    </span>
                  )}
                </span>
              </span>
              {SNOOZES.map((s) => (
                <button
                  key={s.minutes}
                  type="button"
                  className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs text-fg-3 hover:text-fg"
                  aria-label={`Posponer ${r.text} ${s.label}`}
                  onClick={() => void run(() => api.reminderSnooze(r.id, s.minutes), `Pospuesto ${s.label}.`)}
                >
                  <Clock size={12} aria-hidden /> {s.label}
                </button>
              ))}
              <ConfirmButton label={`Borrar ${r.text}`} onConfirm={() => void run(() => api.reminderDelete(r.id), "Recordatorio borrado.")} />
            </li>
          ))}
        </ul>
      </Panel>

      <Panel title="Nuevo recordatorio">
        <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void addReminder(); }}>
          <div className="grid grid-cols-2 gap-3">
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Qué</span>
              <input className={inputClass} value={text} placeholder="Tomar agua" onChange={(e) => setText(e.target.value)} />
            </label>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Cuándo</span>
              <input className={inputClass} value={when} placeholder="en 20 minutos, mañana a las 8…" onChange={(e) => setWhen(e.target.value)} />
            </label>
          </div>
          <RepeatFields repeat={repeat} days={days} onRepeat={setRepeat} onDays={setDays} />
          <div className="flex items-end justify-between gap-3">
            <div className="text-sm">
              <span id="reminder-priority" className="mb-1.5 block text-fg-3">Prioridad</span>
              <PrioritySelect id="reminder-priority" value={priority} onChange={setPriority} />
            </div>
            <button type="submit" className={primaryClass} disabled={!text.trim() || !when.trim()}>
              <BellPlus size={16} aria-hidden /> Guardar
            </button>
          </div>
        </form>
      </Panel>

      <Panel title="Tareas">
        <form className="mb-4 flex flex-wrap items-end gap-3" onSubmit={(e) => { e.preventDefault(); void addTask(); }}>
          <label className="min-w-48 flex-1 text-sm">
            <span className="mb-1.5 block text-fg-3">Tarea</span>
            <input className={inputClass} value={task} placeholder="Pagar el internet" onChange={(e) => setTask(e.target.value)} />
          </label>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Para</span>
            <input type="date" className={inputClass} value={due} onChange={(e) => setDue(e.target.value)} />
          </label>
          <div className="text-sm">
            <span id="task-priority" className="mb-1.5 block text-fg-3">Prioridad</span>
            <PrioritySelect id="task-priority" value={taskPriority} onChange={setTaskPriority} />
          </div>
          <button type="submit" className={buttonClass} disabled={!task.trim()}>
            <ListPlus size={16} aria-hidden /> Añadir
          </button>
        </form>
        {view && view.tasks.length === 0 && <p className="text-sm text-fg-3">No tienes tareas abiertas.</p>}
        <ul className="flex flex-col divide-y divide-line">
          {view?.tasks.map((t) => (
            <li key={t.id} className="flex items-center gap-3 py-2.5">
              <button
                type="button"
                aria-label={`Marcar ${t.title} como hecha`}
                className="flex h-5 w-5 shrink-0 items-center justify-center rounded-md border border-line text-transparent hover:border-accent hover:text-accent-text"
                onClick={() => void run(() => api.taskDone(t.id), "Tarea completada.")}
              >
                <Check size={13} />
              </button>
              <PriorityDot priority={t.priority} />
              <span className="min-w-0 flex-1 truncate text-sm text-fg">{t.title}</span>
              {t.due_on && (
                <span className={`text-xs ${isOverdue(t, today) ? "text-accent-text" : "text-fg-3"}`}>
                  {isOverdue(t, today) ? "Vencida · " : ""}
                  {dayLabel(t.due_on, now, timeZone)}
                </span>
              )}
              <ConfirmButton label={`Borrar ${t.title}`} onConfirm={() => void run(() => api.taskDelete(t.id), "Tarea borrada.")} />
            </li>
          ))}
        </ul>
      </Panel>
    </div>
  );
}
