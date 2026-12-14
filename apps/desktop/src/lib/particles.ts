// Matemática de la esfera de partículas del núcleo. Funciones puras: no tocan
// el DOM ni WebGL, así se prueban sin ventana y se comparten entre los dos
// dibujantes (WebGL y canvas 2D).

import type { CoreState } from "../components/Core";

export interface Particles {
  count: number;
  /** Dirección de cada partícula sobre la esfera unidad (x, y, z). */
  dir: Float32Array;
  /** Distancia al centro, de 0 a 1. */
  radius: Float32Array;
  /** Fase propia para el parpadeo y el temblor. */
  phase: Float32Array;
  /** Tamaño relativo, de 0,5 a 1,5. */
  size: Float32Array;
  /** Mezcla entre el acento (0) y su tono claro (1). */
  tone: Float32Array;
}

/** Generador pseudoaleatorio con semilla: la esfera sale igual en cada arranque. */
function random(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function makeParticles(count: number, seed = 7): Particles {
  const rand = random(seed);
  const p: Particles = {
    count,
    dir: new Float32Array(count * 3),
    radius: new Float32Array(count),
    phase: new Float32Array(count),
    size: new Float32Array(count),
    tone: new Float32Array(count),
  };
  for (let i = 0; i < count; i++) {
    // Dirección uniforme sobre la esfera.
    const z = rand() * 2 - 1;
    const a = rand() * Math.PI * 2;
    const ring = Math.sqrt(1 - z * z);
    p.dir[i * 3] = ring * Math.cos(a);
    p.dir[i * 3 + 1] = ring * Math.sin(a);
    p.dir[i * 3 + 2] = z;
    // Volumen casi uniforme, un poco más denso hacia la superficie: se ve como una nube redonda.
    p.radius[i] = Math.pow(rand(), 0.28);
    p.phase[i] = rand() * Math.PI * 2;
    p.size[i] = 0.5 + rand() * rand() * 1.0;
    p.tone[i] = rand() < 0.22 ? 0.6 + rand() * 0.4 : rand() * 0.35;
  }
  return p;
}

/** Cuántas partículas dibujar según el tamaño en pantalla. Tope para no cargar la GPU. */
export function particleCount(sizePx: number): number {
  return Math.round(Math.min(4500, Math.max(1100, sizePx * sizePx * 0.045)));
}

export interface Motion {
  /** Giro en radianes por segundo. */
  spin: number;
  /** Radio de la nube (1 llena el lienzo dejando margen al brillo). */
  scale: number;
  /** Cuánto late la nube entera. */
  pulse: number;
  /** Latidos por segundo. */
  rate: number;
  /** Ondas que recorren la nube mientras piensa. */
  ripple: number;
  /** Temblor de cada partícula. */
  jitter: number;
  /** Brillo general. */
  glow: number;
  /** Cuánto se tiñe del color de aviso. */
  warn: number;
}

export const MOTION: Record<CoreState, Motion> = {
  inactivo: { spin: 0.07, scale: 0.86, pulse: 0.025, rate: 0.18, ripple: 0, jitter: 0.004, glow: 0.75, warn: 0 },
  activandose: { spin: 0.55, scale: 1.0, pulse: 0.05, rate: 1.4, ripple: 0, jitter: 0.01, glow: 1.15, warn: 0 },
  escuchando: { spin: 0.16, scale: 0.97, pulse: 0.035, rate: 0.9, ripple: 0, jitter: 0.006, glow: 0.95, warn: 0 },
  procesando: { spin: 0.5, scale: 0.92, pulse: 0.02, rate: 0.5, ripple: 0.06, jitter: 0.006, glow: 0.9, warn: 0 },
  hablando: { spin: 0.2, scale: 0.97, pulse: 0.07, rate: 2.6, ripple: 0.015, jitter: 0.008, glow: 1.05, warn: 0 },
  ejecutando: { spin: 0.38, scale: 0.95, pulse: 0.03, rate: 1.2, ripple: 0.03, jitter: 0.006, glow: 1.0, warn: 0 },
  confirmando: { spin: 0.1, scale: 0.92, pulse: 0.05, rate: 1.1, ripple: 0, jitter: 0.004, glow: 0.95, warn: 0.55 },
  error: { spin: 0.05, scale: 0.84, pulse: 0.01, rate: 0.4, ripple: 0, jitter: 0.03, glow: 0.6, warn: 1 },
};

/** Acerca `current` a `target` sin saltos; `dt` en segundos. */
export function ease(current: Motion, target: Motion, dt: number): Motion {
  const k = 1 - Math.exp(-dt * 4);
  const out = { ...current };
  for (const key of Object.keys(target) as (keyof Motion)[]) {
    out[key] = current[key] + (target[key] - current[key]) * k;
  }
  return out;
}

export interface Frame {
  /** Posición en coordenadas de recorte (-1 a 1), x e y. */
  xy: Float32Array;
  /** Tamaño en píxeles de pantalla (sin multiplicar por la densidad). */
  size: Float32Array;
  /** Opacidad de 0 a 1. */
  alpha: Float32Array;
}

export function makeFrame(count: number): Frame {
  return { xy: new Float32Array(count * 2), size: new Float32Array(count), alpha: new Float32Array(count) };
}

const CAMERA = 3.2;
const TILT = 0.38;

/**
 * Calcula dónde cae cada partícula en el instante `t` (segundos), con el giro
 * acumulado `angle` y el movimiento `m`. Escribe en `out` para no crear basura.
 */
export function project(p: Particles, m: Motion, t: number, angle: number, basePx: number, out: Frame): void {
  const cosA = Math.cos(angle);
  const sinA = Math.sin(angle);
  const tilt = TILT + Math.sin(t * 0.13) * 0.08;
  const cosT = Math.cos(tilt);
  const sinT = Math.sin(tilt);
  // Latido de toda la nube: dos senos para que al hablar no suene a metrónomo.
  const beat = 1 + m.pulse * (0.65 * Math.sin(t * m.rate * Math.PI * 2) + 0.35 * Math.sin(t * m.rate * 4.7 + 1.3));
  const fit = 0.78 * m.scale;
  for (let i = 0; i < p.count; i++) {
    const dx = p.dir[i * 3]!;
    const dy = p.dir[i * 3 + 1]!;
    const dz = p.dir[i * 3 + 2]!;
    const ph = p.phase[i]!;
    let r = p.radius[i]! * beat;
    r += m.ripple * Math.sin(dy * 9 + t * 3.4) * p.radius[i]!;
    r += m.jitter * Math.sin(t * 7 + ph * 5);
    // Giro alrededor de y, luego inclinación hacia la cámara.
    const x1 = (dx * cosA + dz * sinA) * r;
    const z1 = (-dx * sinA + dz * cosA) * r;
    const y1 = dy * r;
    const y2 = y1 * cosT - z1 * sinT;
    const z2 = y1 * sinT + z1 * cosT;
    const persp = CAMERA / (CAMERA - z2);
    out.xy[i * 2] = x1 * persp * fit;
    out.xy[i * 2 + 1] = y2 * persp * fit;
    out.size[i] = basePx * p.size[i]! * persp;
    const depth = 0.4 + 0.6 * ((z2 + 1) / 2);
    const twinkle = 0.72 + 0.28 * Math.sin(t * (1.1 + (ph % 1.7)) + ph);
    out.alpha[i] = Math.min(1, depth * twinkle * m.glow);
  }
}
