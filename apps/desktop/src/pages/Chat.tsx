import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  ArrowUp,
  Check,
  CircleAlert,
  Copy,
  LoaderCircle,
  MessagesSquare,
  Plus,
  RefreshCw,
  ShieldAlert,
  Square,
  Trash2,
  Volume2,
  X,
} from "lucide-react";
import { Core } from "../components/Core";
import { api } from "../lib/api";
import { argsPreview, type ToolChip, type UiMessage } from "../lib/chat";
import { Markdown } from "../lib/markdown";
import { useApp } from "../store/app";
import { useChat } from "../store/chat";
import { useVoice } from "../store/voice";

const SUGGESTIONS = [
  "¿Qué hora es?",
  "¿Cómo va mi PC ahora mismo?",
  "Abre la calculadora",
  "Busca PDF en mis Descargas",
];

export function Chat() {
  const nickname = useApp((s) => s.config?.user.nickname) || "Sam";
  const {
    conversations,
    currentId,
    messages,
    running,
    status,
    checking,
    problem,
    init,
    checkStatus,
    open,
    startNew,
    send,
    stop,
    confirm,
    remove,
  } = useChat();
  const [draft, setDraft] = useState("");
  const [showList, setShowList] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const stick = useRef(true);

  useEffect(() => {
    void init();
  }, [init]);

  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [messages]);

  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [draft]);

  const ready = status?.available && status.model_ready;
  const needsSetup = status !== null && !ready;
  const title = conversations.find((c) => c.id === currentId)?.title ?? "Conversación nueva";

  const submit = (text = draft) => {
    if (!text.trim() || running) return;
    stick.current = true;
    void send(text);
    setDraft("");
  };

  return (
    <div className="relative mx-auto flex h-full max-w-4xl flex-col">
      <header className="flex shrink-0 items-center gap-3 pb-4">
        <div className="min-w-0 flex-1">
          <h1 className="truncate font-display text-lg font-semibold">{title}</h1>
          <p className="mt-0.5 flex items-center gap-2 text-xs text-fg-3">
            <span
              className={`h-1.5 w-1.5 rounded-full ${ready ? "bg-ok" : status ? "bg-warn" : "bg-fg-3"}`}
              aria-hidden
            />
            {status ? `${status.model} · local en tu equipo` : "Revisando el modelo…"}
          </p>
        </div>
        <button
          type="button"
          onClick={() => setShowList((v) => !v)}
          aria-expanded={showList}
          className="flex items-center gap-2 rounded-lg border border-line px-3 py-1.5 text-sm text-fg-2 hover:bg-surface"
        >
          <MessagesSquare size={16} strokeWidth={1.8} />
          Conversaciones
        </button>
        <button
          type="button"
          onClick={() => {
            startNew();
            setShowList(false);
            input.current?.focus();
          }}
          disabled={running}
          className="flex items-center gap-2 rounded-lg bg-accent px-3 py-1.5 text-sm font-medium text-white hover:brightness-110 disabled:opacity-40"
        >
          <Plus size={16} strokeWidth={2} />
          Nueva
        </button>
      </header>

      {showList && (
        <aside
          aria-label="Conversaciones"
          className="absolute top-12 right-0 z-10 max-h-[70%] w-80 overflow-y-auto rounded-2xl border border-line bg-surface p-2 shadow-2xl shadow-black/60"
        >
          {conversations.length === 0 && <p className="px-3 py-4 text-sm text-fg-3">Todavía no hay conversaciones.</p>}
          {conversations.map((c) => (
            <div
              key={c.id}
              className={`group flex items-center gap-1 rounded-lg ${c.id === currentId ? "bg-raised" : "hover:bg-raised/60"}`}
            >
              <button
                type="button"
                disabled={running}
                onClick={() => {
                  void open(c.id);
                  setShowList(false);
                }}
                className="min-w-0 flex-1 px-3 py-2 text-left disabled:opacity-50"
              >
                <span className="block truncate text-sm text-fg">{c.title}</span>
                <span className="text-xs text-fg-3">
                  {new Date(c.updated_at).toLocaleString("es-CO", { dateStyle: "medium", timeStyle: "short" })}
                </span>
              </button>
              <button
                type="button"
                title="Borrar conversación"
                aria-label={`Borrar ${c.title}`}
                onClick={() => void remove(c.id)}
                className="mr-1 rounded-md p-1.5 text-fg-3 opacity-0 group-hover:opacity-100 hover:bg-ink hover:text-accent-text focus:opacity-100"
              >
                <Trash2 size={15} />
              </button>
            </div>
          ))}
        </aside>
      )}

      <div
        ref={scroller}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
        }}
        className="min-h-0 flex-1 overflow-y-auto pr-1"
      >
        {needsSetup && status && <Setup status={status} checking={checking} onRetry={() => void checkStatus()} />}

        {messages.length === 0 && !needsSetup && (
          <div className="flex h-full flex-col items-center justify-center text-center">
            <Core size={150} />
            <p className="mt-6 font-display text-xl font-semibold">¿En qué te ayudo, {nickname}?</p>
            <p className="mt-2 max-w-md text-sm text-fg-3">
              Todo corre en tu PC. Puedo abrir apps, buscar archivos en tus carpetas permitidas y decirte cómo va
              el equipo.
            </p>
            <div className="mt-6 flex flex-wrap justify-center gap-2">
              {SUGGESTIONS.map((s) => (
                <button
                  key={s}
                  type="button"
                  disabled={!ready || running}
                  onClick={() => submit(s)}
                  className="rounded-full border border-line px-3.5 py-1.5 text-sm text-fg-2 hover:border-accent hover:text-fg disabled:opacity-40"
                >
                  {s}
                </button>
              ))}
            </div>
          </div>
        )}

        {messages.length > 0 && (
          <ol className="space-y-6 pb-4">
            {messages.map((m) => (
              <Message key={m.key} message={m} onConfirm={(id, ok) => void confirm(id, ok)} />
            ))}
          </ol>
        )}

        {problem && problem.kind === "otro" && (
          <div role="alert" className="mb-4 flex items-start gap-2 rounded-xl border border-line bg-accent-soft px-4 py-3 text-sm">
            <CircleAlert size={16} className="mt-0.5 shrink-0 text-accent-text" />
            <span>{problem.message}</span>
          </div>
        )}
      </div>

      <form
        className="mt-2 flex shrink-0 items-end gap-2 rounded-2xl border border-line bg-surface p-2 focus-within:border-accent"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <label htmlFor="chat-input" className="sr-only">
          Mensaje para NOVA
        </label>
        <textarea
          id="chat-input"
          ref={input}
          rows={1}
          value={draft}
          maxLength={8000}
          placeholder={ready ? "Escríbele a NOVA…" : "Cuando el modelo esté listo podrás escribir aquí"}
          disabled={!ready}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit();
            }
          }}
          className="max-h-44 min-h-10 flex-1 resize-none bg-transparent px-3 py-2 text-[15px] text-fg placeholder:text-fg-3 focus:outline-none focus-visible:outline-none disabled:cursor-not-allowed"
        />
        {running ? (
          <button
            type="button"
            onClick={() => void stop()}
            title="Detener"
            aria-label="Detener respuesta"
            className="flex h-10 w-10 items-center justify-center rounded-xl bg-raised text-fg hover:bg-line"
          >
            <Square size={14} fill="currentColor" />
          </button>
        ) : (
          <button
            type="submit"
            title="Enviar"
            aria-label="Enviar mensaje"
            disabled={!ready || !draft.trim()}
            className="flex h-10 w-10 items-center justify-center rounded-xl bg-accent text-white hover:brightness-110 disabled:opacity-30"
          >
            <ArrowUp size={18} strokeWidth={2.2} />
          </button>
        )}
      </form>
      <p className="mt-2 text-center text-[11px] text-fg-3">Enter envía · Shift+Enter hace un salto de línea</p>
    </div>
  );
}

function Message({ message, onConfirm }: { message: UiMessage; onConfirm: (id: string, ok: boolean) => void }) {
  if (message.role === "user") {
    return (
      <li className="flex justify-end">
        <div className="max-w-[80%] rounded-2xl rounded-br-md bg-accent-soft px-4 py-2.5 whitespace-pre-wrap text-fg select-text">
          {message.text}
        </div>
      </li>
    );
  }
  const thinking = message.streaming && !message.text && message.tools.every((t) => t.state !== "esperando");
  return (
    <li className="flex gap-3">
      <span className="mt-1.5 h-2 w-2 shrink-0 rounded-full bg-accent shadow-[0_0_10px_var(--color-accent)]" aria-hidden />
      <div className="min-w-0 flex-1 space-y-3 text-[15px] text-fg-2">
        {message.tools.length > 0 && (
          <div className="flex flex-col gap-2">
            {message.tools.map((t) => (
              <Tool key={t.id} tool={t} onConfirm={onConfirm} />
            ))}
          </div>
        )}
        {message.text && <Markdown source={message.text} />}
        {thinking && (
          <p className="flex items-center gap-2 text-sm text-fg-3">
            <LoaderCircle size={14} className="nova-spin-icon" />
            Pensando…
          </p>
        )}
        {message.streaming && message.text && <span className="nova-caret" aria-hidden />}
        {message.stopped && <p className="text-xs text-fg-3">Detuviste esta respuesta.</p>}
        {!message.streaming && message.text && <ReadAloud text={message.text} />}
      </div>
    </li>
  );
}

function ReadAloud({ text }: { text: string }) {
  const connected = useVoice((s) => s.connected);
  const speaking = useVoice((s) => s.state === "hablando");
  if (!connected) return null;
  return (
    <button
      type="button"
      onClick={() => void (speaking ? api.voiceStopSpeaking() : api.voiceSpeak(text))}
      className="inline-flex items-center gap-1.5 rounded-md px-1.5 py-0.5 text-xs text-fg-3 hover:bg-raised hover:text-fg-2"
    >
      {speaking ? <Square size={12} /> : <Volume2 size={13} />}
      {speaking ? "Callar" : "Leer en voz alta"}
    </button>
  );
}

const RISK_TEXT = { lectura: "Solo lee", cambio: "Hace un cambio", peligrosa: "Necesita tu permiso" } as const;

/** Qué puede pasar si se permite cada acción que pide permiso. */
const CONFIRM_TEXT: Record<string, string> = {
  cerrar_app: "Puede cerrar ventanas con trabajo sin guardar.",
  memoria_olvidar: "Lo borro de mi memoria y no se puede deshacer.",
  recordatorio_borrar: "Borro el recordatorio y no se puede deshacer.",
  agenda_borrar: "Borro el evento de tu agenda y no se puede deshacer.",
  organizar_archivos: "Muevo los archivos sueltos a subcarpetas. No borro ninguno.",
};

function Tool({ tool, onConfirm }: { tool: ToolChip; onConfirm: (id: string, ok: boolean) => void }) {
  const detail = tool.target ?? argsPreview(tool.args);
  const warning = CONFIRM_TEXT[tool.name] ?? "Es una acción con efectos.";
  if (tool.state === "esperando") {
    return (
      <div className="rounded-xl border border-accent/60 bg-accent-soft p-4">
        <p className="flex items-center gap-2 font-medium text-fg">
          <ShieldAlert size={17} className="text-accent-text" />
          ¿Permito «{tool.label}»{detail ? `: ${detail}` : ""}?
        </p>
        <p className="mt-1 text-sm text-fg-2">{warning} Si no respondes en 2 minutos, no lo hago.</p>
        <div className="mt-3 flex gap-2">
          <button
            type="button"
            onClick={() => onConfirm(tool.id, true)}
            className="rounded-lg bg-accent px-3.5 py-1.5 text-sm font-medium text-white hover:brightness-110"
          >
            Permitir
          </button>
          <button
            type="button"
            onClick={() => onConfirm(tool.id, false)}
            className="rounded-lg border border-line px-3.5 py-1.5 text-sm text-fg-2 hover:bg-surface"
          >
            Cancelar
          </button>
        </div>
      </div>
    );
  }
  const icon =
    tool.state === "corriendo" ? (
      <LoaderCircle size={14} className="nova-spin-icon text-fg-3" />
    ) : tool.state === "ok" ? (
      <Check size={14} className="text-ok" />
    ) : (
      <X size={14} className="text-accent-text" />
    );
  return (
    <div
      className="flex w-fit max-w-full items-center gap-2 rounded-lg border border-line bg-surface px-3 py-1.5 text-[13px]"
      title={RISK_TEXT[tool.risk]}
    >
      {icon}
      <span className="font-medium text-fg">{tool.label}</span>
      {detail && <span className="truncate text-fg-3">{detail}</span>}
      {tool.summary && <span className="truncate text-fg-2">· {tool.summary}</span>}
    </div>
  );
}

function Setup({
  status,
  checking,
  onRetry,
}: {
  status: { available: boolean; model: string };
  checking: boolean;
  onRetry: () => void;
}) {
  const steps = status.available
    ? [{ text: "Descarga el modelo (pesa varios GB y se baja una sola vez):", command: `ollama pull ${status.model}` }]
    : [
        { text: "Instala Ollama, que es gratis y corre los modelos en tu GPU:", command: "winget install Ollama.Ollama" },
        { text: "Cierra y vuelve a abrir PowerShell, y descarga el modelo:", command: `ollama pull ${status.model}` },
      ];
  return (
    <div className="mx-auto mt-6 max-w-xl rounded-2xl border border-line bg-surface p-6">
      <p className="font-display text-lg font-semibold">
        {status.available ? `Falta descargar ${status.model}` : "Ollama no está abierto en este equipo"}
      </p>
      <p className="mt-1 text-sm text-fg-2">
        {status.available
          ? "Ollama ya está listo. Solo falta el modelo con el que conversa NOVA."
          : "NOVA usa Ollama para pensar sin internet. Si ya lo instalaste, ábrelo desde el menú Inicio."}
      </p>
      <ol className="mt-5 space-y-4">
        {steps.map((step, i) => (
          <li key={step.command} className="text-sm">
            <p className="text-fg-2">
              {i + 1}. {step.text}
            </p>
            <Command text={step.command} />
          </li>
        ))}
      </ol>
      <button
        type="button"
        onClick={onRetry}
        disabled={checking}
        className="mt-5 flex items-center gap-2 rounded-lg bg-accent px-3.5 py-2 text-sm font-medium text-white hover:brightness-110 disabled:opacity-50"
      >
        <RefreshCw size={15} className={checking ? "nova-spin-icon" : undefined} />
        Ya lo hice, revisar otra vez
      </button>
    </div>
  );
}

function Command({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="mt-2 flex items-center gap-2 rounded-lg border border-line bg-ink px-3 py-2">
      <code className="flex-1 font-mono text-[13px] text-fg select-text">{text}</code>
      <button
        type="button"
        title="Copiar"
        aria-label={`Copiar ${text}`}
        onClick={() => {
          void navigator.clipboard.writeText(text).then(() => {
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          });
        }}
        className="rounded-md p-1 text-fg-3 hover:bg-raised hover:text-fg"
      >
        {copied ? <Check size={15} className="text-ok" /> : <Copy size={15} />}
      </button>
    </div>
  );
}
