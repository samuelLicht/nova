import {
  Activity,
  BellRing,
  Brain,
  CalendarDays,
  History,
  House,
  MessageSquare,
  Plug,
  Settings,
  Workflow,
  type LucideIcon,
} from "lucide-react";
import { useApp, type PageId } from "../store/app";

export const NAV: { id: PageId; label: string; icon: LucideIcon }[] = [
  { id: "inicio", label: "Inicio", icon: House },
  { id: "chat", label: "Chat", icon: MessageSquare },
  { id: "agenda", label: "Agenda", icon: CalendarDays },
  { id: "recordatorios", label: "Recordatorios", icon: BellRing },
  { id: "memoria", label: "Memoria", icon: Brain },
  { id: "automatizaciones", label: "Automatizaciones", icon: Workflow },
  { id: "integraciones", label: "Integraciones", icon: Plug },
  { id: "historial", label: "Historial", icon: History },
  { id: "rendimiento", label: "Rendimiento", icon: Activity },
  { id: "configuracion", label: "Configuración", icon: Settings },
];

export function TopBar() {
  const page = useApp((s) => s.page);
  const setPage = useApp((s) => s.setPage);
  return (
    <header className="flex h-14 shrink-0 items-center gap-6 border-b border-line bg-ink/90 px-5 backdrop-blur">
      <div className="flex items-center gap-2.5">
        <span className="h-2.5 w-2.5 rounded-full bg-accent shadow-[0_0_12px_var(--color-accent)]" aria-hidden />
        <span className="font-display text-[15px] font-semibold tracking-[0.3em]">NOVA</span>
      </div>
      <nav aria-label="Secciones" className="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto">
        {NAV.map(({ id, label, icon: Icon }) => {
          const active = id === page;
          return (
            <button
              key={id}
              type="button"
              title={label}
              aria-current={active ? "page" : undefined}
              onClick={() => setPage(id)}
              className={`flex shrink-0 items-center gap-2 rounded-lg px-2.5 py-1.5 text-[13px] transition-colors ${
                active ? "bg-raised text-fg" : "text-fg-3 hover:bg-surface hover:text-fg-2"
              }`}
            >
              <Icon size={16} strokeWidth={1.8} className={active ? "text-accent-text" : undefined} />
              <span className="hidden xl:inline">{label}</span>
            </button>
          );
        })}
      </nav>
    </header>
  );
}
