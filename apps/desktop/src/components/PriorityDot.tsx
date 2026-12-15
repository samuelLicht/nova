import type { Priority } from "../lib/types";
import { PRIORITY_LABEL } from "../lib/agenda";

export function PriorityDot({ priority }: { priority: Priority }) {
  const color = priority === "alta" ? "bg-accent" : priority === "baja" ? "bg-fg-3" : "bg-fg-2";
  return <span className={`inline-block h-2 w-2 shrink-0 rounded-full ${color}`} title={`Prioridad ${PRIORITY_LABEL[priority].toLowerCase()}`} aria-label={`Prioridad ${PRIORITY_LABEL[priority].toLowerCase()}`} />;
}

export function PrioritySelect({ value, onChange, id }: { value: Priority; onChange: (p: Priority) => void; id?: string }) {
  return (
    <div className="flex gap-1.5" role="radiogroup" aria-labelledby={id}>
      {(["baja", "normal", "alta"] as Priority[]).map((p) => (
        <button
          key={p}
          type="button"
          role="radio"
          aria-checked={value === p}
          onClick={() => onChange(p)}
          className={`rounded-lg border px-3 py-1.5 text-sm ${value === p ? "border-fg-2 text-fg" : "border-line text-fg-3 hover:text-fg-2"}`}
        >
          {PRIORITY_LABEL[p]}
        </button>
      ))}
    </div>
  );
}
