export function Toggle({
  label,
  description,
  checked,
  onChange,
  hideLabel = false,
}: {
  label: string;
  description?: string;
  /** El texto solo para lectores de pantalla (filas que ya muestran el nombre). */
  hideLabel?: boolean;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <label className={`flex cursor-pointer items-start justify-between gap-6 ${hideLabel ? "" : "py-2"}`}>
      <span className={hideLabel ? "sr-only" : undefined}>
        <span className="block text-sm text-fg">{label}</span>
        {description && <span className="mt-0.5 block text-xs text-fg-3">{description}</span>}
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
        className={`relative mt-0.5 h-6 w-11 shrink-0 rounded-full border transition-colors ${
          checked ? "border-accent bg-accent" : "border-line bg-raised"
        }`}
      >
        <span
          className={`absolute top-0.5 left-0 h-4.5 w-4.5 rounded-full bg-fg transition-transform ${
            checked ? "translate-x-5.5" : "translate-x-0.5"
          }`}
        />
      </button>
    </label>
  );
}
