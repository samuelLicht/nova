// Núcleo visual de NOVA: una nube esférica de partículas brillantes en el
// color de acento. Cambia de ritmo según lo que hace NOVA.
//
// Pensado para gastar poco: WebGL con puntos (canvas 2D si no hay WebGL), como
// mucho 30 cuadros por segundo (15 en reposo), y se detiene cuando no se ve.

import { useEffect, useRef } from "react";
import { useGaming } from "../store/gaming";
import { parseHex } from "../lib/color";
import { MOTION, ease, makeFrame, makeParticles, particleCount, project, type Frame, type Particles } from "../lib/particles";

export type CoreState =
  | "inactivo"
  | "activandose"
  | "escuchando"
  | "procesando"
  | "hablando"
  | "ejecutando"
  | "confirmando"
  | "error";

type Rgb = [number, number, number];

const FALLBACK_ACCENT: Rgb = [208, 33, 59];
const FALLBACK_LIGHT: Rgb = [239, 81, 103];
const FALLBACK_WARN: Rgb = [232, 176, 75];

function cssColor(el: Element, name: string, fallback: Rgb): Rgb {
  const raw = getComputedStyle(el).getPropertyValue(name).trim();
  const hex = parseHex(raw);
  if (hex) return hex;
  const rgb = /^rgba?\((\d+)[ ,]+(\d+)[ ,]+(\d+)/.exec(raw);
  return rgb ? [Number(rgb[1]), Number(rgb[2]), Number(rgb[3])] : fallback;
}

interface Palette {
  accent: Rgb;
  light: Rgb;
  warn: Rgb;
}

function readPalette(el: Element): Palette {
  return {
    accent: cssColor(el, "--color-accent", FALLBACK_ACCENT),
    light: cssColor(el, "--color-accent-text", FALLBACK_LIGHT),
    warn: cssColor(el, "--color-warn", FALLBACK_WARN),
  };
}

function wantsStill(el: Element): boolean {
  // Jugando, el núcleo se queda quieto para no gastar GPU.
  if (useGaming.getState().active) return true;
  if (el.closest(".reduce-motion")) return true;
  if (!el.closest(".follow-system")) return false;
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

interface Painter {
  draw(frame: Frame, palette: Palette, warn: number): void;
  dispose(): void;
}

const VERTEX = `
attribute vec2 a_xy;
attribute float a_size;
attribute float a_alpha;
attribute float a_tone;
uniform float u_dpr;
varying float v_alpha;
varying float v_tone;
void main() {
  gl_Position = vec4(a_xy, 0.0, 1.0);
  gl_PointSize = a_size * u_dpr * 3.0;
  v_alpha = a_alpha;
  v_tone = a_tone;
}`;

const FRAGMENT = `
precision mediump float;
uniform vec3 u_accent;
uniform vec3 u_light;
uniform vec3 u_warn;
uniform float u_warnMix;
varying float v_alpha;
varying float v_tone;
void main() {
  float d = length(gl_PointCoord - 0.5) * 2.0;
  if (d > 1.0) discard;
  float core = smoothstep(0.38, 0.0, d);
  float halo = exp(-d * d * 5.0) * 0.28;
  vec3 color = mix(mix(u_accent, u_light, v_tone), u_warn, u_warnMix);
  float a = (core + halo) * v_alpha;
  gl_FragColor = vec4(color * a, a);
}`;

function compile(gl: WebGLRenderingContext, type: number, source: string): WebGLShader | null {
  const shader = gl.createShader(type);
  if (!shader) return null;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  return gl.getShaderParameter(shader, gl.COMPILE_STATUS) ? shader : null;
}

function webglPainter(canvas: HTMLCanvasElement, particles: Particles, dpr: number): Painter | null {
  const gl = canvas.getContext("webgl", {
    alpha: true,
    premultipliedAlpha: true,
    antialias: false,
    depth: false,
    powerPreference: "low-power",
  });
  if (!gl) return null;
  const vs = compile(gl, gl.VERTEX_SHADER, VERTEX);
  const fs = compile(gl, gl.FRAGMENT_SHADER, FRAGMENT);
  const program = gl.createProgram();
  if (!vs || !fs || !program) return null;
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);

  const buffer = (name: string, size: number, data: Float32Array, usage: number) => {
    const buf = gl.createBuffer();
    const loc = gl.getAttribLocation(program, name);
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, data, usage);
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, size, gl.FLOAT, false, 0, 0);
    return buf;
  };
  const frame = makeFrame(particles.count);
  const xyBuf = buffer("a_xy", 2, frame.xy, gl.DYNAMIC_DRAW);
  const sizeBuf = buffer("a_size", 1, frame.size, gl.DYNAMIC_DRAW);
  const alphaBuf = buffer("a_alpha", 1, frame.alpha, gl.DYNAMIC_DRAW);
  const toneBuf = buffer("a_tone", 1, particles.tone, gl.STATIC_DRAW);

  const u = (name: string) => gl.getUniformLocation(program, name);
  const uAccent = u("u_accent");
  const uLight = u("u_light");
  const uWarn = u("u_warn");
  const uWarnMix = u("u_warnMix");
  gl.uniform1f(u("u_dpr"), dpr);
  gl.enable(gl.BLEND);
  // Suma de luz: donde se juntan partículas, brilla más.
  gl.blendFunc(gl.ONE, gl.ONE);
  gl.clearColor(0, 0, 0, 0);

  const norm = (c: Rgb) => [c[0] / 255, c[1] / 255, c[2] / 255] as const;
  return {
    draw(f, palette, warn) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.uniform3f(uAccent, ...norm(palette.accent));
      gl.uniform3f(uLight, ...norm(palette.light));
      gl.uniform3f(uWarn, ...norm(palette.warn));
      gl.uniform1f(uWarnMix, warn);
      gl.bindBuffer(gl.ARRAY_BUFFER, xyBuf);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, f.xy);
      gl.bindBuffer(gl.ARRAY_BUFFER, sizeBuf);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, f.size);
      gl.bindBuffer(gl.ARRAY_BUFFER, alphaBuf);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, f.alpha);
      gl.drawArrays(gl.POINTS, 0, particles.count);
    },
    dispose() {
      for (const b of [xyBuf, sizeBuf, alphaBuf, toneBuf]) gl.deleteBuffer(b);
      gl.deleteProgram(program);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
    },
  };
}

function canvasPainter(canvas: HTMLCanvasElement, particles: Particles, dpr: number): Painter | null {
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  // Sin WebGL se dibuja una de cada tres partículas: el canvas 2D es más caro.
  const step = 3;
  return {
    draw(f, palette, warn) {
      const w = canvas.width;
      const h = canvas.height;
      ctx.globalCompositeOperation = "source-over";
      ctx.clearRect(0, 0, w, h);
      ctx.globalCompositeOperation = "lighter";
      for (let i = 0; i < particles.count; i += step) {
        const tone = particles.tone[i]!;
        const c = [0, 1, 2].map((k) => {
          const base = palette.accent[k]! + (palette.light[k]! - palette.accent[k]!) * tone;
          return Math.round(base + (palette.warn[k]! - base) * warn);
        });
        ctx.fillStyle = `rgba(${c[0]},${c[1]},${c[2]},${f.alpha[i]!.toFixed(2)})`;
        const x = ((f.xy[i * 2]! + 1) / 2) * w;
        const y = ((1 - f.xy[i * 2 + 1]!) / 2) * h;
        ctx.beginPath();
        ctx.arc(x, y, Math.max(0.6, f.size[i]! * dpr * 0.6), 0, Math.PI * 2);
        ctx.fill();
      }
    },
    dispose() {},
  };
}

export function Core({ size = 240, state = "inactivo" }: { size?: number; state?: CoreState }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const stateRef = useRef(state);
  const wakeRef = useRef<() => void>(() => undefined);
  const gaming = useGaming((s) => s.active);

  useEffect(() => {
    wakeRef.current();
  }, [gaming]);

  useEffect(() => {
    stateRef.current = state;
    wakeRef.current();
  }, [state]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.round(size * dpr);
    canvas.height = Math.round(size * dpr);

    const particles = makeParticles(particleCount(size));
    const painter = webglPainter(canvas, particles, dpr) ?? canvasPainter(canvas, particles, dpr);
    if (!painter) return;
    const frame = makeFrame(particles.count);
    const basePx = Math.max(1.2, size * 0.0058);

    let motion = { ...MOTION[stateRef.current] };
    let palette = readPalette(canvas);
    let paletteAt = 0;
    let angle = 0;
    let last = performance.now();
    let lastDraw = 0;
    let raf = 0;
    let visible = true;
    let still = wantsStill(canvas);

    const render = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      motion = ease(motion, MOTION[stateRef.current], still ? 1 : dt);
      if (!still) angle += motion.spin * dt;
      // El color de acento se puede cambiar en Configuración: se relee de vez en cuando.
      if (now - paletteAt > 1000) {
        palette = readPalette(canvas);
        paletteAt = now;
      }
      project(particles, motion, still ? 0 : now / 1000, angle, basePx, frame);
      painter.draw(frame, palette, motion.warn);
    };

    const loop = (now: number) => {
      raf = 0;
      if (!visible || document.hidden) return;
      const idle = stateRef.current === "inactivo";
      const minGap = idle ? 1000 / 15 : 1000 / 30;
      if (now - lastDraw >= minGap - 1) {
        lastDraw = now;
        render(now);
      }
      if (!still) raf = requestAnimationFrame(loop);
    };

    const wake = () => {
      still = wantsStill(canvas);
      if (still) {
        render(performance.now());
        return;
      }
      if (!raf && visible && !document.hidden) {
        last = performance.now();
        raf = requestAnimationFrame(loop);
      }
    };
    wakeRef.current = wake;

    const onVisibility = () => wake();
    document.addEventListener("visibilitychange", onVisibility);
    const observer =
      typeof IntersectionObserver === "undefined"
        ? null
        : new IntersectionObserver((entries) => {
            visible = entries.some((e) => e.isIntersecting);
            wake();
          });
    observer?.observe(canvas);
    render(performance.now());
    wake();

    return () => {
      if (raf) cancelAnimationFrame(raf);
      wakeRef.current = () => undefined;
      document.removeEventListener("visibilitychange", onVisibility);
      observer?.disconnect();
      painter.dispose();
    };
  }, [size]);

  return (
    <div
      role="img"
      aria-label={`Núcleo de NOVA: ${state}`}
      className={`nova-core nova-core--${state} relative`}
      style={{ width: size, height: size }}
    >
      <div
        aria-hidden="true"
        className="nova-breathe absolute inset-[8%] rounded-full"
        style={{
          background:
            state === "error" || state === "confirmando"
              ? "radial-gradient(circle, color-mix(in srgb, var(--color-warn) 22%, transparent) 0%, transparent 68%)"
              : "radial-gradient(circle, color-mix(in srgb, var(--color-accent) 32%, transparent) 0%, transparent 68%)",
        }}
      />
      <canvas ref={canvasRef} className="absolute inset-0 h-full w-full" />
    </div>
  );
}
