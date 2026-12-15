import { describe, expect, it } from "vitest";
import { blocker, checkLine } from "./update";

const base = { behind: 0, summary: "", dirty: false, dev: false };

describe("buscar actualización", () => {
  it("dice si estás al día", () => {
    expect(checkLine(base)).toContain("al día");
  });

  it("cuenta los cambios", () => {
    expect(checkLine({ ...base, behind: 3, summary: "2 novedades y 1 arreglo" })).toBe(
      "Hay 3 cambios nuevos (2 novedades y 1 arreglo).",
    );
    expect(checkLine({ ...base, behind: 1 })).toBe("Hay 1 cambio nuevo.");
  });

  it("no actualiza encima de cambios sin guardar", () => {
    expect(blocker({ ...base, behind: 2, dirty: true })).toContain("sin guardar");
    expect(blocker({ ...base, behind: 2 })).toBeNull();
    expect(blocker({ ...base, dirty: true })).toBeNull();
  });
});
