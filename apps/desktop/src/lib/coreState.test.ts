import { describe, expect, it } from "vitest";
import { coreState, type CoreInputs } from "./coreState";

const base: CoreInputs = { voice: "pasivo", justWoke: false, chatRunning: false, tools: [], recentError: false };

describe("coreState", () => {
  it("queda inactivo esperando la frase", () => {
    expect(coreState(base)).toBe("inactivo");
    expect(coreState({ ...base, voice: "apagado" })).toBe("inactivo");
  });

  it("sigue el ciclo de una orden por voz", () => {
    expect(coreState({ ...base, voice: "escuchando", justWoke: true })).toBe("activandose");
    expect(coreState({ ...base, voice: "escuchando" })).toBe("escuchando");
    expect(coreState({ ...base, voice: "transcribiendo" })).toBe("procesando");
    expect(coreState({ ...base, chatRunning: true })).toBe("procesando");
    expect(coreState({ ...base, chatRunning: true, tools: ["ok", "corriendo"] })).toBe("ejecutando");
    expect(coreState({ ...base, voice: "hablando", chatRunning: true })).toBe("hablando");
  });

  it("la confirmación y los errores ganan", () => {
    expect(coreState({ ...base, voice: "hablando", tools: ["esperando"] })).toBe("confirmando");
    expect(coreState({ ...base, voice: "escuchando", tools: ["esperando"], recentError: true })).toBe("error");
  });

  it("cargar modelos se ve como activándose", () => {
    expect(coreState({ ...base, voice: "cargando" })).toBe("activandose");
  });
});
