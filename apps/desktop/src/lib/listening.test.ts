import { describe, expect, it } from "vitest";
import { homeLine, parseCallApps, pauseLabel } from "./listening";

const idle = { manual: false, call: null, paused: false };
const P = ["activación nova"];

describe("pausa de la escucha", () => {
  it("dice por qué no escucha", () => {
    expect(homeLine({ manual: false, call: "Discord", paused: true }, true, "Ctrl+Shift+Space", P)).toContain(
      "llamada de Discord",
    );
    expect(homeLine({ manual: true, call: null, paused: true }, true, "Ctrl+Shift+Space", P)).toContain("Pausaste");
    expect(homeLine(idle, true, "Ctrl+Shift+Space", P)).toContain("«Activación Nova»");
    expect(homeLine(idle, true, "Ctrl+Shift+Space", ["oye jarvis"])).toContain("«Oye Jarvis»");
    expect(homeLine({ manual: false, call: "Discord", paused: true }, false, "Ctrl+Shift+Space", P)).toContain(
      "micrófono apagado",
    );
  });

  it("arma el texto del botón", () => {
    expect(pauseLabel(idle, "Ctrl+Alt+N")).toBe("Pausar escucha (Ctrl+Alt+N)");
    expect(pauseLabel({ manual: true, call: null, paused: true }, "")).toBe("Reanudar escucha");
  });

  it("lee la lista de apps", () => {
    expect(parseCallApps("discord, Teams ,,discord\nzoom")).toEqual(["discord", "Teams", "zoom"]);
  });
});
