import { describe, expect, it } from "vitest";
import { formatMb, greeting, hourIn, longDate } from "./time";

const BOGOTA = "America/Bogota";

describe("time", () => {
  it("reads the hour in Bogotá (UTC-5)", () => {
    expect(hourIn(new Date("2026-12-14T15:00:00Z"), BOGOTA)).toBe(10);
  });

  it("greets by time of day in Bogotá", () => {
    expect(greeting(new Date("2026-12-14T13:00:00Z"), BOGOTA)).toBe("Buenos días");
    expect(greeting(new Date("2026-12-14T20:00:00Z"), BOGOTA)).toBe("Buenas tardes");
    expect(greeting(new Date("2026-12-15T02:00:00Z"), BOGOTA)).toBe("Buenas noches");
    expect(greeting(new Date("2026-12-14T09:30:00Z"), BOGOTA)).toBe("Buenas noches");
  });

  it("writes the long date in Spanish", () => {
    expect(longDate(new Date("2026-12-14T15:00:00Z"), BOGOTA)).toBe("Lunes, 14 de diciembre");
  });

  it("formats memory sizes", () => {
    expect(formatMb(512)).toBe("512 MB");
    expect(formatMb(12282)).toBe("12.0 GB");
  });
});
