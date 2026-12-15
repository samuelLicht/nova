import { useEffect, useMemo } from "react";
import { AnimatePresence, motion } from "motion/react";
import { TopBar } from "./components/TopBar";
import { api } from "./lib/api";
import { accentPalette } from "./lib/color";
import { Agenda } from "./pages/Agenda";
import { Automations } from "./pages/Automations";
import { Chat } from "./pages/Chat";
import { History } from "./pages/History";
import { Home } from "./pages/Home";
import { Integrations } from "./pages/Integrations";
import { Memory } from "./pages/Memory";
import { Performance } from "./pages/Performance";
import { Reminders } from "./pages/Reminders";
import { Settings } from "./pages/Settings";
import { useApp, type PageId } from "./store/app";
import { useChat } from "./store/chat";
import { useGaming } from "./store/gaming";
import { useVoice } from "./store/voice";

function Page({ page }: { page: PageId }) {
  switch (page) {
    case "inicio":
      return <Home />;
    case "chat":
      return <Chat />;
    case "agenda":
      return <Agenda />;
    case "recordatorios":
      return <Reminders />;
    case "memoria":
      return <Memory />;
    case "automatizaciones":
      return <Automations />;
    case "integraciones":
      return <Integrations />;
    case "rendimiento":
      return <Performance />;
    case "historial":
      return <History />;
    case "configuracion":
      return <Settings />;
  }
}

export default function App() {
  const page = useApp((s) => s.page);
  const config = useApp((s) => s.config);
  const error = useApp((s) => s.error);
  const load = useApp((s) => s.load);
  const setEngine = useApp((s) => s.setEngine);

  useEffect(() => {
    void load();
    // El chat y la voz escuchan desde el arranque: una orden hablada puede
    // llegar aunque estés en otra sección.
    void useChat.getState().init();
    void useVoice.getState().init();
    void useGaming.getState().init();
    const offs = [
      api.onEngineStatus((status) => {
        setEngine(status);
        if (status.state === "activo") void useVoice.getState().init();
      }),
      api.onNavigate((page) => useApp.getState().setPage(page as PageId)),
    ];
    return () => offs.forEach((off) => void off.then((fn) => fn()));
  }, [load, setEngine]);

  const palette = useMemo(() => accentPalette(config?.appearance.accent ?? "#D0213B"), [config?.appearance.accent]);
  const reduce = config?.appearance.reduce_motion;
  const motionClass = reduce === true ? "reduce-motion" : reduce === false ? "" : "follow-system";

  return (
    <div
      className={`flex h-full flex-col ${motionClass}`}
      style={
        {
          // Las utilidades de Tailwind leen --color-accent*, que se resuelve
          // en :root; por eso se reemplazan aquí directamente.
          "--color-accent": palette.base,
          "--color-accent-text": palette.text,
          "--color-accent-deep": palette.deep,
          "--color-accent-soft": palette.soft,
        } as React.CSSProperties
      }
    >
      <TopBar />
      {error && (
        <div role="alert" className="border-b border-line bg-accent-soft px-5 py-2 text-sm text-fg">
          {error}
        </div>
      )}
      <main className="min-h-0 flex-1 overflow-y-auto px-8 py-7">
        <AnimatePresence mode="wait">
          <motion.div
            key={page}
            className="h-full"
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.18, ease: "easeOut" }}
          >
            <Page page={page} />
          </motion.div>
        </AnimatePresence>
      </main>
    </div>
  );
}
