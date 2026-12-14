import { NAV } from "../components/TopBar";
import type { PageId } from "../store/app";

const PLANS: Partial<Record<PageId, { phase: number; text: string }>> = {
  chat: { phase: 2, text: "Conversación con Qwen3.5 en tu GPU, con respuestas en vivo e historial." },
  agenda: { phase: 4, text: "Eventos en lenguaje natural, conflictos de horario y sincronización con Google Calendar." },
  recordatorios: { phase: 4, text: "Recordatorios únicos y recurrentes, con posponer y avisos al celular." },
  memoria: { phase: 5, text: "Lo que quieras que recuerde, con búsqueda por significado. Lo puedes ver, editar, exportar y borrar." },
  automatizaciones: { phase: 5, text: "Reglas para que NOVA tome la iniciativa, con horarios de silencio y límite de avisos." },
  integraciones: { phase: 4, text: "Google Calendar primero. Después Spotify, GitHub y otras, una por una." },
};

export function Upcoming({ page }: { page: PageId }) {
  const plan = PLANS[page];
  const label = NAV.find((n) => n.id === page)?.label ?? page;
  return (
    <div className="flex h-full items-center justify-center">
      <div className="max-w-md text-center">
        <p className="font-mono text-xs tracking-widest text-accent-text">FASE {plan?.phase ?? "—"}</p>
        <h1 className="mt-3 font-display text-2xl font-semibold">{label}</h1>
        <p className="mt-3 text-fg-2">{plan?.text ?? "Esta sección llega en una próxima fase."}</p>
      </div>
    </div>
  );
}
