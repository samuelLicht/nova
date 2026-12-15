import { describe, expect, it } from "vitest";
import { BLOCKED_PREFIX, applyEvent, argsPreview, fromStored, markAnswered, type UiMessage } from "./chat";
import type { ChatEvent, StoredMessage } from "./types";

const at = "2026-12-14T15:00:00.000Z";

function streaming(): UiMessage[] {
  return [
    { key: "u", role: "user", text: "abre la calculadora", tools: [], streaming: false, stopped: false },
    { key: "a", role: "assistant", text: "", tools: [], streaming: true, stopped: false },
  ];
}

function run(events: ChatEvent[]): UiMessage[] {
  return events.reduce(applyEvent, streaming());
}

describe("applyEvent", () => {
  it("junta el texto que llega en pedazos", () => {
    const out = run([
      { type: "delta", text: "Hola " },
      { type: "delta", text: "Sam" },
      { type: "done", content: "Hola Sam", stopped: false },
    ]);
    expect(out[1]).toMatchObject({ text: "Hola Sam", streaming: false });
  });

  it("muestra herramientas y su resultado en la misma burbuja", () => {
    const out = run([
      {
        type: "tool_start",
        id: "5-0",
        name: "abrir_app",
        label: "Abrir app",
        args: { app: "calculadora" },
        risk: "cambio",
        needs_confirmation: false,
      },
      { type: "tool_result", id: "5-0", ok: true, summary: "Abrí calculadora" },
      { type: "round" },
      { type: "delta", text: "Listo." },
      { type: "done", content: "Listo.", stopped: false },
    ]);
    expect(out[1]?.tools).toEqual([
      expect.objectContaining({ id: "5-0", state: "ok", summary: "Abrí calculadora" }),
    ]);
    expect(out[1]?.text).toBe("Listo.");
  });

  it("quita el texto cuando NOVA dijo que hizo algo sin hacerlo", () => {
    const out = run([
      { type: "delta", text: "Listo, agendé el gimnasio." },
      { type: "retract", text: "Listo, agendé el gimnasio." },
      { type: "round" },
      { type: "delta", text: "Agendado de verdad." },
      { type: "done", content: "Agendado de verdad.", stopped: false },
    ]);
    expect(out[1]?.text).toBe("Agendado de verdad.");
  });

  it("deja la herramienta peligrosa esperando hasta que respondas", () => {
    let out = run([
      {
        type: "tool_start",
        id: "6-0",
        name: "cerrar_app",
        label: "Cerrar app",
        args: { proceso: "chrome" },
        risk: "peligrosa",
        needs_confirmation: true,
      },
    ]);
    expect(out[1]?.tools[0]?.state).toBe("esperando");
    expect(out[1]?.tools[0]?.target).toBeUndefined();
    out = markAnswered(out, "6-0", true);
    expect(out[1]?.tools[0]?.state).toBe("corriendo");
  });

  it("guarda qué va a tocar la acción que pide permiso", () => {
    const out = run([
      {
        type: "tool_start",
        id: "7-0",
        name: "memoria_olvidar",
        label: "Olvidar",
        args: { que: "guitarra" },
        risk: "peligrosa",
        needs_confirmation: true,
        target: "Está aprendiendo guitarra eléctrica",
      },
    ]);
    expect(out[1]?.tools[0]?.target).toBe("Está aprendiendo guitarra eléctrica");
  });

  it("quita la burbuja vacía si hubo un error", () => {
    const out = run([{ type: "error", kind: "sin_ollama", message: "Ollama no está abierto" }]);
    expect(out).toHaveLength(1);
  });

  it("conserva lo que alcanzó a escribir si lo detienes", () => {
    const out = run([
      { type: "delta", text: "Te cuento que" },
      { type: "done", content: "Te cuento que", stopped: true },
    ]);
    expect(out[1]).toMatchObject({ text: "Te cuento que", stopped: true, streaming: false });
  });
});

describe("fromStored", () => {
  it("agrupa la respuesta con sus herramientas", () => {
    const stored: StoredMessage[] = [
      { id: 1, role: "user", content: "busca la factura", tool_calls: [], tool_name: null, created_at: at },
      {
        id: 2,
        role: "assistant",
        content: "",
        tool_calls: [{ function: { name: "buscar_archivos", arguments: { consulta: "factura" } } }],
        tool_name: null,
        created_at: at,
      },
      {
        id: 3,
        role: "tool",
        content: "Error: no hay carpetas permitidas",
        tool_calls: [],
        tool_name: "buscar_archivos",
        created_at: at,
      },
      { id: 4, role: "assistant", content: "No tengo carpetas.", tool_calls: [], tool_name: null, created_at: at },
    ];
    const out = fromStored(stored);
    expect(out).toHaveLength(2);
    expect(out[1]?.text).toBe("No tengo carpetas.");
    expect(out[1]?.tools[0]).toMatchObject({
      label: "Buscar archivos",
      risk: "lectura",
      state: "error",
      summary: "no hay carpetas permitidas",
    });
  });
});

describe("fromStored con acciones negadas", () => {
  it("muestra que no lo permitiste", () => {
    const out = fromStored([
      { id: 1, role: "user", content: "cierra chrome", tool_calls: [], tool_name: null, created_at: at },
      {
        id: 2,
        role: "assistant",
        content: "",
        tool_calls: [{ function: { name: "cerrar_app", arguments: { proceso: "chrome" } } }],
        tool_name: null,
        created_at: at,
      },
      {
        id: 3,
        role: "tool",
        content: "Error: el usuario no permitió esta acción. No la hagas ni la intentes de otra forma.",
        tool_calls: [],
        tool_name: "cerrar_app",
        created_at: at,
      },
    ]);
    expect(out[1]?.tools[0]).toMatchObject({ state: "error", summary: "No lo permitiste", risk: "peligrosa" });
  });
});

describe("argsPreview", () => {
  it("muestra los valores de forma corta", () => {
    expect(argsPreview({ app: "bloc_de_notas" })).toBe("bloc de notas");
    expect(argsPreview(null)).toBe("");
    expect(argsPreview({ consulta: "x".repeat(80) })).toHaveLength(60);
  });
});

describe("fromStored con acciones que nadie pidió", () => {
  it("no muestra la herramienta que NOVA no ejecutó", () => {
    const out = fromStored([
      { id: 1, role: "user", content: "cual es la clave de aprenderlo", tool_calls: [], tool_name: null, created_at: at },
      {
        id: 2,
        role: "assistant",
        content: "",
        tool_calls: [{ function: { name: "abrir_app", arguments: { app: "navegador" } } }],
        tool_name: null,
        created_at: at,
      },
      {
        id: 3,
        role: "tool",
        content: `${BLOCKED_PREFIX} el último mensaje del usuario no pide esa acción.`,
        tool_calls: [],
        tool_name: "abrir_app",
        created_at: at,
      },
      { id: 4, role: "assistant", content: "La constancia.", tool_calls: [], tool_name: null, created_at: at },
    ]);
    expect(out).toHaveLength(2);
    expect(out[1]).toMatchObject({ text: "La constancia.", tools: [] });
  });
});
