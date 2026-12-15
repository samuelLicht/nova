import { useState } from "react";
import { AlertTriangle, CalendarPlus, Pencil, Repeat as RepeatIcon, X } from "lucide-react";
import { ConfirmButton } from "../components/ConfirmButton";
import { buttonClass, errorText, inputClass, primaryClass } from "../components/fields";
import { Panel } from "../components/Panel";
import { PriorityDot, PrioritySelect } from "../components/PriorityDot";
import { RepeatFields } from "../components/RepeatFields";
import { useAgenda } from "../hooks/useAgenda";
import { clock, dayLabel, durationText, groupByDay, localInput, occurrenceKey, overlaps } from "../lib/agenda";
import { api } from "../lib/api";
import type { EventInput, Occurrence, Priority, Repeat } from "../lib/types";
import { useApp } from "../store/app";

const DURATIONS = ["15 minutos", "30 minutos", "45 minutos", "1 hora", "1 hora 30 minutos", "2 horas", "3 horas"];
const REMINDS: { value: number | null; label: string }[] = [
  { value: 0, label: "Al empezar" },
  { value: 5, label: "5 min antes" },
  { value: 10, label: "10 min antes" },
  { value: 30, label: "30 min antes" },
  { value: 60, label: "1 hora antes" },
  { value: null, label: "Sin aviso" },
];

interface Draft {
  id: number | null;
  title: string;
  start: string;
  duration: string;
  repeat: Repeat;
  days: string;
  remind: number | null;
  priority: Priority;
}

function emptyDraft(timeZone: string): Draft {
  const next = new Date(Math.ceil(Date.now() / 3_600_000) * 3_600_000);
  return { id: null, title: "", start: localInput(next.toISOString(), timeZone), duration: "1 hora", repeat: "no", days: "", remind: 10, priority: "normal" };
}

/** Lo guardado viene como RRULE; el formulario usa palabras. */
function repeatFromRule(rrule: string | null): { repeat: Repeat; days: string } {
  if (!rrule) return { repeat: "no", days: "" };
  if (rrule.includes("FREQ=DAILY")) return { repeat: "diario", days: "" };
  const by = /BYDAY=([A-Z,]+)/.exec(rrule)?.[1];
  if (by === "MO,TU,WE,TH,FR") return { repeat: "lunes_a_viernes", days: "" };
  if (by === "SA,SU") return { repeat: "fines_de_semana", days: "" };
  if (!by || !by.includes(",")) return { repeat: "semanal", days: "" };
  const names: Record<string, string> = { MO: "lunes", TU: "martes", WE: "miércoles", TH: "jueves", FR: "viernes", SA: "sábado", SU: "domingo" };
  return { repeat: "dias", days: by.split(",").map((d) => names[d]).join(", ") };
}

export function Agenda() {
  const timeZone = useApp((s) => s.config?.user.timezone ?? "America/Bogota");
  const { view, error, reload } = useAgenda(14);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ kind: "ok" | "warn" | "error"; text: string } | null>(null);

  const edit = async (o: Occurrence) => {
    setNotice(null);
    try {
      const e = await api.agendaEvent(o.event_id);
      if (!e) return;
      setDraft({
        id: e.id,
        title: e.title,
        start: localInput(e.start, timeZone),
        duration: durationText(e.start, e.end),
        ...repeatFromRule(e.rrule),
        remind: e.remind_min,
        priority: e.priority,
      });
    } catch (err) {
      setNotice({ kind: "error", text: errorText(err) });
    }
  };

  const save = async () => {
    if (!draft || !draft.title.trim()) return;
    setBusy(true);
    try {
      const input: EventInput = {
        id: draft.id,
        title: draft.title.trim(),
        start: draft.start,
        duration: draft.duration,
        repeat: draft.repeat,
        days: draft.repeat === "dias" ? draft.days : null,
        remindMin: draft.remind,
        priority: draft.priority,
      };
      const saved = await api.agendaSaveEvent(input);
      if (saved.conflicts.length) {
        const names = saved.conflicts.slice(0, 3).map((c) => `${c.title} (${clock(c.start, timeZone)})`).join(", ");
        setNotice({ kind: "warn", text: `Guardado, pero se cruza con: ${names}.` });
      } else {
        setNotice({ kind: "ok", text: draft.id ? "Evento actualizado." : "Evento guardado." });
      }
      setDraft(null);
      void reload();
    } catch (err) {
      setNotice({ kind: "error", text: errorText(err) });
    } finally {
      setBusy(false);
    }
  };

  const remove = async (id: number) => {
    try {
      await api.agendaDeleteEvent(id);
      setNotice({ kind: "ok", text: "Evento borrado." });
      if (draft?.id === id) setDraft(null);
    } catch (err) {
      setNotice({ kind: "error", text: errorText(err) });
    }
  };

  const now = view ? new Date(view.now) : new Date();
  const groups = view ? groupByDay(view.events, timeZone) : [];
  const clashing = view ? overlaps(view.events) : new Set<string>();

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 pb-24">
      <header className="flex items-end justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-semibold">Agenda</h1>
          <p className="mt-1 text-sm text-fg-2">Los próximos 14 días. También puedes decirle a NOVA “agenda gimnasio mañana a las 6”.</p>
        </div>
        {!draft && (
          <button type="button" className={primaryClass} onClick={() => { setNotice(null); setDraft(emptyDraft(timeZone)); }}>
            <CalendarPlus size={16} aria-hidden /> Nuevo evento
          </button>
        )}
      </header>

      {(error || notice) && (
        <div
          role={notice?.kind === "ok" ? "status" : "alert"}
          className={`flex items-start gap-2 rounded-xl border border-line px-4 py-3 text-sm ${notice?.kind === "ok" ? "bg-surface" : "bg-accent-soft"}`}
        >
          {notice?.kind === "warn" && <AlertTriangle size={16} className="mt-0.5 shrink-0" aria-hidden />}
          {error ?? notice?.text}
        </div>
      )}

      {draft && (
        <Panel
          title={draft.id ? "Cambiar evento" : "Nuevo evento"}
          action={
            <button type="button" aria-label="Cerrar" className="text-fg-3 hover:text-fg" onClick={() => setDraft(null)}>
              <X size={18} />
            </button>
          }
        >
          <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void save(); }}>
            <label className="text-sm">
              <span className="mb-1.5 block text-fg-3">Qué</span>
              <input autoFocus className={inputClass} value={draft.title} placeholder="Reunión con el equipo" onChange={(e) => setDraft({ ...draft, title: e.target.value })} />
            </label>
            <div className="grid grid-cols-2 gap-3">
              <label className="text-sm">
                <span className="mb-1.5 block text-fg-3">Cuándo</span>
                <input type="datetime-local" className={inputClass} value={draft.start} onChange={(e) => setDraft({ ...draft, start: e.target.value })} />
              </label>
              <label className="text-sm">
                <span className="mb-1.5 block text-fg-3">Duración</span>
                <select className={inputClass} value={draft.duration} onChange={(e) => setDraft({ ...draft, duration: e.target.value })}>
                  {[...new Set([draft.duration, ...DURATIONS])].map((d) => (
                    <option key={d}>{d}</option>
                  ))}
                </select>
              </label>
            </div>
            <RepeatFields repeat={draft.repeat} days={draft.days} onRepeat={(repeat) => setDraft({ ...draft, repeat })} onDays={(days) => setDraft({ ...draft, days })} />
            <div className="grid grid-cols-2 gap-3">
              <label className="text-sm">
                <span className="mb-1.5 block text-fg-3">Aviso</span>
                <select
                  className={inputClass}
                  value={draft.remind === null ? "none" : String(draft.remind)}
                  onChange={(e) => setDraft({ ...draft, remind: e.target.value === "none" ? null : Number(e.target.value) })}
                >
                  {REMINDS.map((r) => (
                    <option key={String(r.value)} value={r.value === null ? "none" : String(r.value)}>
                      {r.label}
                    </option>
                  ))}
                </select>
              </label>
              <div className="text-sm">
                <span id="event-priority" className="mb-1.5 block text-fg-3">Prioridad</span>
                <PrioritySelect id="event-priority" value={draft.priority} onChange={(priority) => setDraft({ ...draft, priority })} />
              </div>
            </div>
            <div className="flex justify-end gap-2">
              <button type="button" className={buttonClass} onClick={() => setDraft(null)}>Cancelar</button>
              <button type="submit" className={primaryClass} disabled={busy || !draft.title.trim()}>
                {busy ? "Guardando…" : "Guardar"}
              </button>
            </div>
          </form>
        </Panel>
      )}

      {view && groups.length === 0 && (
        <Panel>
          <p className="text-sm text-fg-2">No tienes nada en los próximos 14 días.</p>
        </Panel>
      )}

      {groups.map((group) => (
        <Panel key={group.key} title={dayLabel(group.key, now, timeZone)}>
          <ul className="flex flex-col divide-y divide-line">
            {group.items.map((o) => {
              const past = new Date(o.end) < now;
              const clash = clashing.has(occurrenceKey(o));
              return (
                <li key={occurrenceKey(o)} className={`flex items-center gap-3 py-2.5 ${past ? "opacity-50" : ""}`}>
                  <span className="w-36 shrink-0 font-mono text-xs text-fg-2">
                    {clock(o.start, timeZone)} – {clock(o.end, timeZone)}
                  </span>
                  <PriorityDot priority={o.priority} />
                  <span className="min-w-0 flex-1 truncate text-sm text-fg">{o.title}</span>
                  {o.repeat && (
                    <span className="flex items-center gap-1 text-xs text-fg-3" title={o.repeat}>
                      <RepeatIcon size={12} aria-hidden /> {o.repeat}
                    </span>
                  )}
                  {clash && (
                    <span className="flex items-center gap-1 text-xs text-accent-text">
                      <AlertTriangle size={12} aria-hidden /> Se cruza
                    </span>
                  )}
                  <button type="button" aria-label={`Cambiar ${o.title}`} className="rounded-lg p-1 text-fg-3 hover:text-fg" onClick={() => void edit(o)}>
                    <Pencil size={14} />
                  </button>
                  <ConfirmButton label={o.repeat ? `Borrar ${o.title} (toda la serie)` : `Borrar ${o.title}`} onConfirm={() => void remove(o.event_id)} />
                </li>
              );
            })}
          </ul>
        </Panel>
      ))}
    </div>
  );
}
