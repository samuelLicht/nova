import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";

/** Borrar en dos toques: el primero pregunta, el segundo confirma. */
export function ConfirmButton({ label, onConfirm }: { label: string; onConfirm: () => void }) {
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    if (!asking) return;
    const t = window.setTimeout(() => setAsking(false), 4000);
    return () => window.clearTimeout(t);
  }, [asking]);
  return (
    <button
      type="button"
      aria-label={asking ? `Confirmar: ${label}` : label}
      title={label}
      onClick={() => (asking ? onConfirm() : setAsking(true))}
      className={`inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs ${
        asking ? "bg-accent text-white" : "text-fg-3 hover:text-fg"
      }`}
    >
      <Trash2 size={14} aria-hidden />
      {asking && "¿Borrar?"}
    </button>
  );
}
