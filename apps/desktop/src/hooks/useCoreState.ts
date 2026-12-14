import { useEffect, useState } from "react";
import type { CoreState } from "../components/Core";
import { api } from "../lib/api";
import type { ToolState } from "../lib/chat";
import { coreState } from "../lib/coreState";
import { useVoice } from "../store/voice";

const WAKE_FLASH_MS = 1200;
const ERROR_MS = 4000;

/**
 * Estado del núcleo a partir de la voz y del chat. Escucha sus propios
 * eventos para funcionar igual en la ventana principal y en el núcleo flotante.
 */
export function useCoreState(): CoreState {
  const voice = useVoice((s) => s.state);
  const wokeAt = useVoice((s) => s.wokeAt);
  const voiceErrorAt = useVoice((s) => s.error?.at ?? 0);
  const [running, setRunning] = useState(false);
  const [tools, setTools] = useState<Record<string, ToolState>>({});
  const [chatErrorAt, setChatErrorAt] = useState(0);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    void useVoice.getState().init();
    void api.chatRunning().then(setRunning, () => undefined);
    const offs = [
      api.onChatEvent((event) => {
        switch (event.type) {
          case "start":
            setRunning(true);
            setTools({});
            break;
          case "tool_start":
            setTools((t) => ({ ...t, [event.id]: event.needs_confirmation ? "esperando" : "corriendo" }));
            break;
          case "tool_result":
            setTools((t) => ({ ...t, [event.id]: event.ok ? "ok" : "error" }));
            break;
          case "error":
            setChatErrorAt(Date.now());
            break;
          default:
            break;
        }
      }),
      api.onChatExternal(() => setRunning(true)),
      api.onChatIdle(() => {
        setRunning(false);
        setTools({});
      }),
    ];
    return () => offs.forEach((off) => void off.then((fn) => fn()));
  }, []);

  // Vuelve a calcular cuando se vencen el destello de activación o el error.
  const last = Math.max(wokeAt + WAKE_FLASH_MS, voiceErrorAt + ERROR_MS, chatErrorAt + ERROR_MS);
  useEffect(() => {
    const wait = last - Date.now();
    if (wait <= 0) return;
    const timer = window.setTimeout(() => setNow(Date.now()), wait + 20);
    return () => window.clearTimeout(timer);
  }, [last]);

  const current = Math.max(now, Date.now());
  return coreState({
    voice,
    justWoke: current - wokeAt < WAKE_FLASH_MS,
    chatRunning: running,
    tools: Object.values(tools),
    recentError: current - Math.max(voiceErrorAt, chatErrorAt) < ERROR_MS,
  });
}
