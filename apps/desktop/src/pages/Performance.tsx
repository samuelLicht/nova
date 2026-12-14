import { useEffect, useState } from "react";
import { Meter } from "../components/Meter";
import { Panel } from "../components/Panel";
import { api } from "../lib/api";
import { formatMb } from "../lib/time";
import type { LiveStats } from "../lib/types";

const INTERVAL_MS = 2000;

/** Lee el consumo solo mientras esta página está abierta y visible. */
function useLiveStats() {
  const [stats, setStats] = useState<LiveStats | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    const tick = async () => {
      if (document.visibilityState !== "visible") return;
      try {
        const next = await api.getLiveStats();
        if (!cancelled) {
          setStats(next);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) setError(String(err));
      }
    };
    void tick();
    const id = window.setInterval(tick, INTERVAL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, []);
  return { stats, error };
}

export function Performance() {
  const { stats, error } = useLiveStats();
  const gpu = stats?.gpu;
  return (
    <div className="mx-auto flex max-w-4xl flex-col gap-5">
      <header>
        <h1 className="font-display text-2xl font-semibold">Rendimiento</h1>
        <p className="mt-1 text-sm text-fg-2">Medición real cada 2 segundos, solo mientras esta pantalla está abierta.</p>
      </header>
      {error && <p className="text-sm text-warn">{error}</p>}
      <Panel title="Equipo">
        <div className="grid grid-cols-2 gap-x-8 gap-y-6">
          <Meter
            label="CPU"
            value={stats ? `${stats.cpu_percent.toFixed(0)} %` : "…"}
            percent={stats?.cpu_percent ?? null}
          />
          <Meter
            label="RAM"
            value={stats ? `${formatMb(stats.ram_used_mb)} / ${formatMb(stats.ram_total_mb)}` : "…"}
            percent={stats ? (stats.ram_used_mb / stats.ram_total_mb) * 100 : null}
          />
          <Meter
            label="GPU"
            value={gpu?.utilization_percent != null ? `${gpu.utilization_percent} %` : "Sin datos"}
            percent={gpu?.utilization_percent ?? null}
          />
          <Meter
            label="VRAM"
            value={gpu ? `${formatMb(gpu.vram_used_mb)} / ${formatMb(gpu.vram_total_mb)}` : "Sin datos"}
            percent={gpu ? (gpu.vram_used_mb / gpu.vram_total_mb) * 100 : null}
          />
        </div>
      </Panel>
      <Panel title="Consumo de NOVA">
        <div className="grid grid-cols-2 gap-8">
          <div>
            <p className="text-sm text-fg-3">Memoria</p>
            <p className="mt-1 font-mono text-3xl">{stats ? formatMb(stats.nova_ram_mb) : "…"}</p>
          </div>
          <div>
            <p className="text-sm text-fg-3">CPU</p>
            <p className="mt-1 font-mono text-3xl">{stats ? `${stats.nova_cpu_percent.toFixed(1)} %` : "…"}</p>
          </div>
        </div>
        <p className="mt-4 text-xs text-fg-3">Incluye la app y su motor local. La vista web de Windows corre aparte y no se cuenta aquí.</p>
      </Panel>
    </div>
  );
}
