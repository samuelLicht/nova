import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Download, Pencil, Plus, Search, Sparkles, Upload, X } from "lucide-react";
import { ConfirmButton } from "../components/ConfirmButton";
import { buttonClass, errorText, inputClass, primaryClass } from "../components/fields";
import { Panel } from "../components/Panel";
import { api } from "../lib/api";
import { filterMemories, KIND_LABELS } from "../lib/memory";
import type { EmbedStatus, Memory as MemoryItem, MemoryView } from "../lib/types";

export function Memory() {
  const [view, setView] = useState<MemoryView | null>(null);
  const [status, setStatus] = useState<EmbedStatus | null>(null);
  const [query, setQuery] = useState("");
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const [text, setText] = useState("");
  const [kind, setKind] = useState("personal");
  const [editing, setEditing] = useState<MemoryItem | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  const reload = useCallback(async () => {
    try {
      setView(await api.memoryList());
    } catch (err) {
      setMessage({ ok: false, text: errorText(err) });
    }
  }, []);

  useEffect(() => {
    void reload();
    void api.memoryStatus().then(setStatus).catch(() => setStatus(null));
    const off = api.onMemoryChanged(() => void reload());
    return () => void off.then((fn) => fn());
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

  const save = async () => {
    if (!text.trim()) return;
    const done = await run(
      () => api.memorySave(editing?.id ?? null, text.trim(), kind),
      editing ? "Recuerdo actualizado." : "Lo recordaré.",
    );
    if (done) {
      setText("");
      setEditing(null);
    }
  };

  const startEdit = (m: MemoryItem) => {
    setEditing(m);
    setText(m.text);
    setKind(m.kind);
  };

  const exportAll = async () => {
    try {
      const data = await api.memoryExport();
      const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `nova-memoria-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      setMessage({ ok: true, text: "Exporté tus recuerdos a la carpeta de descargas." });
    } catch (err) {
      setMessage({ ok: false, text: errorText(err) });
    }
  };

  const importFile = async (file: File) => {
    try {
      const data: unknown = JSON.parse(await file.text());
      const added = await api.memoryImport(data);
      setMessage({ ok: true, text: added === 1 ? "Importé 1 recuerdo nuevo." : `Importé ${added} recuerdos nuevos.` });
      await reload();
    } catch (err) {
      setMessage({ ok: false, text: err instanceof SyntaxError ? "Ese archivo no es un JSON válido." : errorText(err) });
    }
  };

  const shown = useMemo(() => filterMemories(view?.memories ?? [], query), [view, query]);
  const pending = view?.memories.filter((m) => !m.indexed).length ?? 0;

  return (
    <div className="mx-auto flex max-w-3xl flex-col gap-5 pb-24">
      <header className="flex items-end justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-semibold">Memoria</h1>
          <p className="mt-1 text-sm text-fg-2">
            Lo que me pides recordar. Se queda en tu PC y nunca guardo contraseñas ni números de documentos.
          </p>
        </div>
        <div className="flex shrink-0 gap-2">
          <button type="button" className={buttonClass} onClick={() => void exportAll()}>
            <Download size={14} aria-hidden /> Exportar
          </button>
          <button type="button" className={buttonClass} onClick={() => fileRef.current?.click()}>
            <Upload size={14} aria-hidden /> Importar
          </button>
          <input
            ref={fileRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (file) void importFile(file);
              e.target.value = "";
            }}
          />
        </div>
      </header>

      {message && (
        <div role={message.ok ? "status" : "alert"} className={`rounded-xl border border-line px-4 py-3 text-sm ${message.ok ? "bg-surface" : "bg-accent-soft"}`}>
          {message.text}
        </div>
      )}

      {status && !status.ready && (
        <div className="flex items-start gap-3 rounded-xl border border-line bg-surface px-4 py-3 text-sm">
          <Sparkles size={16} className="mt-0.5 shrink-0 text-accent-text" aria-hidden />
          <div>
            {status.model ? (
              <>
                <p className="text-fg">Para buscar por significado, descarga el modelo de embeddings (639 MB, gratis):</p>
                <code className="mt-1.5 block rounded-md bg-raised px-2 py-1 font-mono text-xs">ollama pull {status.model}</code>
                <p className="mt-1.5 text-fg-3">Mientras tanto busco por palabras.</p>
              </>
            ) : (
              <p className="text-fg-2">La búsqueda por significado está apagada en Configuración; busco por palabras.</p>
            )}
          </div>
        </div>
      )}

      <Panel title={editing ? "Editar recuerdo" : "Nuevo recuerdo"}>
        <form className="flex flex-wrap items-end gap-3" onSubmit={(e) => { e.preventDefault(); void save(); }}>
          <label className="min-w-64 flex-1 text-sm">
            <span className="mb-1.5 block text-fg-3">Qué recuerdo</span>
            <input className={inputClass} value={text} maxLength={500} placeholder="Está aprendiendo guitarra eléctrica" onChange={(e) => setText(e.target.value)} />
          </label>
          <label className="text-sm">
            <span className="mb-1.5 block text-fg-3">Tipo</span>
            <select className={inputClass} value={kind} onChange={(e) => setKind(e.target.value)}>
              {(view?.kinds ?? Object.keys(KIND_LABELS)).map((k) => (
                <option key={k} value={k}>
                  {KIND_LABELS[k] ?? k}
                </option>
              ))}
            </select>
          </label>
          <button type="submit" className={primaryClass} disabled={!text.trim()}>
            {editing ? <Pencil size={16} aria-hidden /> : <Plus size={16} aria-hidden />}
            {editing ? "Guardar" : "Recordar"}
          </button>
          {editing && (
            <button type="button" className={buttonClass} onClick={() => { setEditing(null); setText(""); }}>
              <X size={14} aria-hidden /> Cancelar
            </button>
          )}
        </form>
        <p className="mt-3 text-xs text-fg-3">También puedes decírmelo: «Recuerda que estoy aprendiendo guitarra eléctrica».</p>
      </Panel>

      <Panel
        title={view ? `Recuerdos (${view.memories.length})` : "Recuerdos"}
        action={pending > 0 && status?.ready ? <span className="text-xs text-fg-3">Indexando {pending}…</span> : undefined}
      >
        <label className="relative mb-4 block">
          <span className="sr-only">Buscar en la memoria</span>
          <Search size={14} className="absolute top-1/2 left-3 -translate-y-1/2 text-fg-3" aria-hidden />
          <input className={`${inputClass} pl-8`} value={query} placeholder="Buscar" onChange={(e) => setQuery(e.target.value)} />
        </label>
        {view && view.memories.length === 0 && (
          <p className="text-sm text-fg-3">Aún no hay recuerdos. Pregúntame «¿qué sabes sobre mí?» cuando guardes algunos.</p>
        )}
        {view && view.memories.length > 0 && shown.length === 0 && <p className="text-sm text-fg-3">Nada coincide con «{query}».</p>}
        <ul className="flex flex-col divide-y divide-line">
          {shown.map((m) => (
            <li key={m.id} className="flex items-center gap-3 py-2.5">
              <span className="w-24 shrink-0 text-xs text-fg-3">{KIND_LABELS[m.kind] ?? m.kind}</span>
              <span className="min-w-0 flex-1 text-sm text-fg">{m.text}</span>
              <button type="button" className="rounded-lg px-2 py-1 text-fg-3 hover:text-fg" aria-label={`Editar ${m.text}`} onClick={() => startEdit(m)}>
                <Pencil size={14} aria-hidden />
              </button>
              <ConfirmButton label={`Olvidar ${m.text}`} onConfirm={() => void run(() => api.memoryDelete(m.id), "Lo olvidé.")} />
            </li>
          ))}
        </ul>
      </Panel>
    </div>
  );
}
