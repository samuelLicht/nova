import { describe, expect, it } from "vitest";
import { cleanStep, filterMemories, missingParams, stepText } from "./memory";
import type { Memory, ToolInfo } from "./types";

const memory = (id: number, text: string, kind = "otro"): Memory => ({
  id,
  text,
  kind,
  indexed: false,
  created_at: "",
  updated_at: "",
});

const tools: ToolInfo[] = [
  {
    name: "temporizador",
    label: "Temporizador",
    description: "",
    params: [
      { name: "duracion", description: "", required: true, options: null },
      { name: "etiqueta", description: "", required: false, options: null },
    ],
  },
];

describe("memoria", () => {
  it("filtra sin tildes y por tipo", () => {
    const list = [memory(1, "Está aprendiendo guitarra eléctrica", "estudio"), memory(2, "No toma café")];
    expect(filterMemories(list, "electrica").map((m) => m.id)).toEqual([1]);
    expect(filterMemories(list, "estudio").map((m) => m.id)).toEqual([1]);
    expect(filterMemories(list, "  ")).toHaveLength(2);
    expect(filterMemories(list, "cafe guitarra")).toHaveLength(0);
  });

  it("limpia y describe pasos de rutina", () => {
    const step = { tool: "temporizador", args: { duracion: " 25 minutos ", etiqueta: "", otro: "x" } };
    expect(cleanStep(step, tools)).toEqual({ tool: "temporizador", args: { duracion: "25 minutos" } });
    expect(stepText(cleanStep(step, tools), tools)).toBe("Temporizador: 25 minutos");
    expect(missingParams({ tool: "temporizador", args: {} }, tools)).toEqual(["duracion"]);
    expect(stepText({ tool: "desconocida", args: {} }, tools)).toBe("desconocida");
  });
});
