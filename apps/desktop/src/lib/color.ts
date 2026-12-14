// Utilidades de color para derivar la paleta desde un solo acento.

type Rgb = [number, number, number];

export function parseHex(hex: string): Rgb | null {
  const match = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match?.[1]) return null;
  const value = parseInt(match[1], 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

export function toHex([r, g, b]: Rgb): string {
  return "#" + [r, g, b].map((c) => Math.round(c).toString(16).padStart(2, "0")).join("").toUpperCase();
}

function luminance([r, g, b]: Rgb): number {
  const channel = (c: number) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** Relación de contraste WCAG entre dos colores. */
export function contrast(a: string, b: string): number {
  const ra = parseHex(a);
  const rb = parseHex(b);
  if (!ra || !rb) return 1;
  const [hi, lo] = [luminance(ra), luminance(rb)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

/** Mezcla `color` con `other` en proporción `amount` (0 a 1). */
export function mix(color: string, other: string, amount: number): string {
  const a = parseHex(color);
  const b = parseHex(other);
  if (!a || !b) return color;
  return toHex([0, 1, 2].map((i) => a[i]! + (b[i]! - a[i]!) * amount) as Rgb);
}

/** Aclara el acento hasta que se pueda leer como texto sobre `background`. */
export function readableOn(accent: string, background: string, target = 4.5): string {
  for (let step = 0; step <= 20; step++) {
    const candidate = mix(accent, "#FFFFFF", step * 0.05);
    if (contrast(candidate, background) >= target) return candidate;
  }
  return "#FFFFFF";
}

export const BACKGROUND = "#08080A";

export interface AccentPalette {
  base: string;
  text: string;
  deep: string;
  soft: string;
}

export function accentPalette(accent: string): AccentPalette {
  const base = parseHex(accent) ? accent.toUpperCase() : "#D0213B";
  return {
    base,
    text: readableOn(base, BACKGROUND),
    deep: mix(base, BACKGROUND, 0.55),
    soft: mix(base, BACKGROUND, 0.85),
  };
}

/** Acentos sugeridos, sacados de la flor higanbana. */
export const ACCENT_PRESETS = [
  { name: "Higanbana", value: "#D0213B" },
  { name: "Pétalo", value: "#E8384F" },
  { name: "Vino", value: "#9E1B32" },
  { name: "Brasa", value: "#C8331E" },
] as const;
