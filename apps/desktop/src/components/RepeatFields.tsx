import type { Repeat } from "../lib/types";
import { inputClass } from "./fields";

export const REPEATS: { id: Repeat; label: string }[] = [
  { id: "no", label: "No se repite" },
  { id: "diario", label: "Todos los días" },
  { id: "lunes_a_viernes", label: "De lunes a viernes" },
  { id: "fines_de_semana", label: "Fines de semana" },
  { id: "semanal", label: "Cada semana" },
  { id: "dias", label: "Días que elijo" },
];

export function RepeatFields({
  repeat,
  days,
  onRepeat,
  onDays,
}: {
  repeat: Repeat;
  days: string;
  onRepeat: (r: Repeat) => void;
  onDays: (d: string) => void;
}) {
  return (
    <div className="grid grid-cols-2 gap-3">
      <label className="text-sm">
        <span className="mb-1.5 block text-fg-3">Repetir</span>
        <select className={inputClass} value={repeat} onChange={(e) => onRepeat(e.target.value as Repeat)}>
          {REPEATS.map((r) => (
            <option key={r.id} value={r.id}>
              {r.label}
            </option>
          ))}
        </select>
      </label>
      {repeat === "dias" && (
        <label className="text-sm">
          <span className="mb-1.5 block text-fg-3">Qué días</span>
          <input className={inputClass} value={days} placeholder="lunes, miércoles y viernes" onChange={(e) => onDays(e.target.value)} />
        </label>
      )}
    </div>
  );
}
