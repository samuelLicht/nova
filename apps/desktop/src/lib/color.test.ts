import { describe, expect, it } from "vitest";
import { accentPalette, BACKGROUND, contrast, mix, parseHex, readableOn } from "./color";

describe("color", () => {
  it("parses hex colors", () => {
    expect(parseHex("#D0213B")).toEqual([208, 33, 59]);
    expect(parseHex("rojo")).toBeNull();
    expect(parseHex("#FFF")).toBeNull();
  });

  it("computes WCAG contrast", () => {
    expect(contrast("#000000", "#FFFFFF")).toBeCloseTo(21, 0);
    expect(contrast("#D0213B", BACKGROUND)).toBeCloseTo(3.78, 1);
  });

  it("mixes colors", () => {
    expect(mix("#000000", "#FFFFFF", 0.5)).toBe("#808080");
    expect(mix("#D0213B", "#D0213B", 0.3)).toBe("#D0213B");
  });

  it("makes the accent readable as text on the background", () => {
    const text = readableOn("#D0213B", BACKGROUND);
    expect(contrast(text, BACKGROUND)).toBeGreaterThanOrEqual(4.5);
    // Si ya se lee bien, no lo cambia.
    expect(readableOn("#F0566A", BACKGROUND)).toBe("#F0566A");
  });

  it("builds a full palette and falls back on bad input", () => {
    const palette = accentPalette("#d0213b");
    expect(palette.base).toBe("#D0213B");
    expect(contrast(palette.text, BACKGROUND)).toBeGreaterThanOrEqual(4.5);
    expect(accentPalette("nada").base).toBe("#D0213B");
  });
});
