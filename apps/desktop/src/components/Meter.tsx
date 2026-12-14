export function Meter({
  label,
  value,
  percent,
  hint,
}: {
  label: string;
  value: string;
  percent: number | null;
  hint?: string;
}) {
  const clamped = percent === null ? 0 : Math.max(0, Math.min(100, percent));
  const tone = clamped >= 90 ? "bg-warn" : "bg-accent";
  return (
    <div>
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-sm text-fg-2">{label}</span>
        <span className="font-mono text-lg text-fg">{value}</span>
      </div>
      <div
        className="mt-2 h-1.5 overflow-hidden rounded-full bg-raised"
        role="meter"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(clamped)}
      >
        <div className={`h-full rounded-full ${tone} transition-[width] duration-700`} style={{ width: `${clamped}%` }} />
      </div>
      {hint && <p className="mt-1.5 text-xs text-fg-3">{hint}</p>}
    </div>
  );
}
