// Ventana flotante y transparente con el núcleo. Aparece cuando NOVA
// escucha, piensa o habla, y un clic abre la ventana principal.

import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { accentPalette } from "../lib/color";
import { CORE_LABELS } from "../lib/coreState";
import { useCoreState } from "../hooks/useCoreState";
import { Core } from "./Core";
import { useGaming } from "../store/gaming";

export function CoreWindow() {
  const state = useCoreState();
  const [accent, setAccent] = useState("#D0213B");
  const [reduce, setReduce] = useState<boolean | null>(null);

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    void useGaming.getState().init();
    void api.getConfig().then(
      (c) => {
        setAccent(c.appearance.accent);
        setReduce(c.appearance.reduce_motion);
      },
      () => undefined,
    );
  }, []);

  const palette = useMemo(() => accentPalette(accent), [accent]);
  const motionClass = reduce === true ? "reduce-motion" : reduce === false ? "" : "follow-system";

  return (
    <button
      type="button"
      onClick={() => void api.showMain()}
      title={`${CORE_LABELS[state]}. Clic para abrir NOVA`}
      aria-label={`${CORE_LABELS[state]}. Abrir NOVA`}
      className={`flex h-full w-full items-center justify-center rounded-full bg-transparent ${motionClass}`}
      style={
        {
          "--color-accent": palette.base,
          "--color-accent-text": palette.text,
          "--color-accent-deep": palette.deep,
          "--color-accent-soft": palette.soft,
        } as React.CSSProperties
      }
    >
      <Core size={136} state={state} />
    </button>
  );
}
