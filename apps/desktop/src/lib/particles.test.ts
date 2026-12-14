import { describe, expect, it } from "vitest";
import { MOTION, ease, makeFrame, makeParticles, particleCount, project } from "./particles";

describe("esfera de partículas", () => {
  it("sale igual con la misma semilla y queda dentro de la esfera", () => {
    const a = makeParticles(500);
    const b = makeParticles(500);
    expect(Array.from(a.radius)).toEqual(Array.from(b.radius));
    for (let i = 0; i < a.count; i++) {
      const len = Math.hypot(a.dir[i * 3]!, a.dir[i * 3 + 1]!, a.dir[i * 3 + 2]!);
      expect(len).toBeCloseTo(1, 4);
      expect(a.radius[i]).toBeGreaterThanOrEqual(0);
      expect(a.radius[i]).toBeLessThanOrEqual(1);
    }
  });

  it("limita la cantidad de partículas para no cargar la GPU", () => {
    expect(particleCount(136)).toBe(1100);
    expect(particleCount(320)).toBe(4500);
    expect(particleCount(2000)).toBe(4500);
  });

  it("proyecta todo dentro del lienzo en cualquier estado", () => {
    const p = makeParticles(800);
    const frame = makeFrame(p.count);
    for (const [state, motion] of Object.entries(MOTION)) {
      for (const t of [0, 1.3, 7.9]) {
        project(p, motion, t, t * motion.spin, 2, frame);
        for (let i = 0; i < p.count * 2; i++) {
          expect(Math.abs(frame.xy[i]!), state).toBeLessThan(1);
        }
        for (let i = 0; i < p.count; i++) {
          expect(frame.alpha[i]!).toBeGreaterThanOrEqual(0);
          expect(frame.alpha[i]!).toBeLessThanOrEqual(1);
          expect(frame.size[i]!).toBeGreaterThan(0);
        }
      }
    }
  });

  it("cambia de estado sin saltos", () => {
    const halfway = ease(MOTION.inactivo, MOTION.hablando, 1 / 30);
    expect(halfway.pulse).toBeGreaterThan(MOTION.inactivo.pulse);
    expect(halfway.pulse).toBeLessThan(MOTION.hablando.pulse);
    let m = MOTION.inactivo;
    for (let i = 0; i < 90; i++) m = ease(m, MOTION.error, 1 / 30);
    expect(m.warn).toBeGreaterThan(0.99);
  });
});
