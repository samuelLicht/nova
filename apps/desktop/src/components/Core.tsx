// Núcleo visual de NOVA, inspirado en la flor higanbana: un centro que
// respira y estambres largos que giran muy despacio.

export type CoreState =
  | "inactivo"
  | "activandose"
  | "escuchando"
  | "procesando"
  | "hablando"
  | "ejecutando"
  | "confirmando"
  | "error";

const STAMENS = 12;

function stamen(index: number): { path: string; tip: [number, number] } {
  const angle = (index / STAMENS) * Math.PI * 2;
  const curl = angle + 0.42;
  const start: [number, number] = [Math.cos(angle) * 38, Math.sin(angle) * 38];
  const control: [number, number] = [Math.cos(angle) * 74, Math.sin(angle) * 74];
  const tip: [number, number] = [Math.cos(curl) * 96, Math.sin(curl) * 96];
  return {
    path: `M ${start[0].toFixed(1)} ${start[1].toFixed(1)} Q ${control[0].toFixed(1)} ${control[1].toFixed(1)} ${tip[0].toFixed(1)} ${tip[1].toFixed(1)}`,
    tip,
  };
}

const STAMEN_SHAPES = Array.from({ length: STAMENS }, (_, i) => stamen(i));

export function Core({ size = 240, state = "inactivo" }: { size?: number; state?: CoreState }) {
  const isError = state === "error";
  const isConfirm = state === "confirmando";
  return (
    <svg
      width={size}
      height={size}
      viewBox="-110 -110 220 220"
      role="img"
      aria-label={`Núcleo de NOVA: ${state}`}
      className={`nova-core nova-core--${state}`}
    >
      <defs>
        <radialGradient id="nova-core" r="0.6">
          <stop offset="0%" stopColor="var(--color-accent-text)" />
          <stop offset="45%" stopColor="var(--color-accent)" />
          <stop offset="100%" stopColor="var(--color-accent-deep)" />
        </radialGradient>
        <radialGradient id="nova-halo" r="0.5">
          <stop offset="0%" stopColor="var(--color-accent)" stopOpacity="0.35" />
          <stop offset="100%" stopColor="var(--color-accent)" stopOpacity="0" />
        </radialGradient>
      </defs>

      <circle r="104" fill="url(#nova-halo)" className="nova-breathe" />
      <circle r="58" fill="none" stroke="var(--color-line)" strokeWidth="1" />

      <g className="nova-spin" opacity={isError ? 0.35 : 1}>
        {STAMEN_SHAPES.map((s, i) => (
          <g key={i}>
            <path d={s.path} fill="none" stroke="var(--color-accent)" strokeWidth="1.4" strokeLinecap="round" />
            <circle cx={s.tip[0]} cy={s.tip[1]} r="2.4" fill="var(--color-accent-text)" />
          </g>
        ))}
      </g>

      <circle r="34" fill="url(#nova-core)" className="nova-breathe" />
      {(isError || isConfirm) && (
        <circle r="46" fill="none" stroke="var(--color-warn)" strokeWidth="2" className="nova-ring" />
      )}
    </svg>
  );
}
