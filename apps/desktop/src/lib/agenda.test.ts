import { describe, expect, it } from "vitest";
import { clock, dayKey, dayLabel, durationText, groupByDay, isOverdue, localInput, overlaps } from "./agenda";
import type { Occurrence } from "./types";

const TZ = "America/Bogota";
const occ = (id: number, start: string, end: string): Occurrence => ({
  event_id: id,
  title: `e${id}`,
  start,
  end,
  priority: "normal",
  repeat: null,
});

describe("agenda helpers", () => {
  it("uses the Bogotá day, not UTC", () => {
    expect(dayKey(new Date("2026-12-16T03:00:00Z"), TZ)).toBe("2026-12-15");
  });

  it("labels today, tomorrow and later days", () => {
    const now = new Date("2026-12-15T15:00:00Z");
    expect(dayLabel("2026-12-15", now, TZ)).toBe("Hoy");
    expect(dayLabel("2026-12-16", now, TZ)).toBe("Mañana");
    expect(dayLabel("2026-12-17", now, TZ)).toBe("Jueves 17 de diciembre");
  });

  it("groups occurrences by local day in order", () => {
    const groups = groupByDay(
      [occ(2, "2026-12-16T10:00:00-05:00", "2026-12-16T11:00:00-05:00"), occ(1, "2026-12-15T22:00:00-05:00", "2026-12-15T23:00:00-05:00")],
      TZ,
    );
    expect(groups.map((g) => g.key)).toEqual(["2026-12-15", "2026-12-16"]);
  });

  it("finds overlapping events", () => {
    const a = occ(1, "2026-12-15T10:00:00-05:00", "2026-12-15T11:00:00-05:00");
    const b = occ(2, "2026-12-15T10:30:00-05:00", "2026-12-15T11:30:00-05:00");
    const c = occ(3, "2026-12-15T11:30:00-05:00", "2026-12-15T12:00:00-05:00");
    const set = overlaps([a, b, c]);
    expect(set.size).toBe(2);
    expect(set.has("3@2026-12-15T11:30:00-05:00")).toBe(false);
  });

  it("writes durations, clock times and input values", () => {
    expect(durationText("2026-12-15T10:00:00-05:00", "2026-12-15T11:30:00-05:00")).toBe("1 hora 30 minutos");
    expect(durationText("2026-12-15T10:00:00-05:00", "2026-12-15T11:00:00-05:00")).toBe("1 hora");
    expect(localInput("2026-12-15T15:30:00Z", TZ)).toBe("2026-12-15T10:30");
    expect(clock("2026-12-15T19:00:00Z", TZ)).toMatch(/^2:00/);
  });

  it("marks overdue tasks", () => {
    expect(isOverdue({ id: 1, title: "x", priority: "normal", due_on: "2026-12-14", done_at: null }, "2026-12-15")).toBe(true);
    expect(isOverdue({ id: 1, title: "x", priority: "normal", due_on: "2026-12-15", done_at: null }, "2026-12-15")).toBe(false);
  });
});
