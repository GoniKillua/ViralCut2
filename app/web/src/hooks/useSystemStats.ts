import { useEffect, useState } from 'react';

import { invoke, isTauri } from '@/lib/tauri';
import type { SystemStats } from '@/types';

const DEMO_STATS: SystemStats = {
  cpuPercent: 34,
  ramPercent: 36,
  ramUsedMb: 5800,
  ramTotalMb: 16384,
  cpuCount: 10,
  diskFreeGb: 168,
  diskTotalGb: 494,
  gpuPercent: 27,
};

/**
 * Нагрузка на машину: system_stats раз в 2,5 с.
 * В браузере — либо демо-значения (?demo=1), либо «нет данных»: нули не показываем,
 * иначе виджет врёт про свободную машину.
 */
export function useSystemStats(demo: boolean, intervalMs = 2500) {
  const [stats, setStats] = useState<SystemStats | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    if (!isTauri()) {
      if (demo) setStats(DEMO_STATS);
      else setFailed(true);
      return () => {
        alive = false;
      };
    }

    let unlisten: (() => void) | undefined;
    void (async () => {
      /* Ядро пушит stats:update раз в 2 секунды — опрос не нужен. */
      try {
        const { listen } = await import('@tauri-apps/api/event');
        unlisten = await listen<SystemStats>('stats:update', event => {
          if (!alive) return;
          const value = event.payload as SystemStats | null;
          if (value) {
            setStats(value);
            setFailed(false);
          }
        });
      } catch {
        /* события недоступны — ниже одноразовый запрос */
      }
      const value = await invoke<SystemStats>('system_stats').catch(() => null);
      if (alive && value) {
        setStats(value);
        setFailed(false);
      }
    })();

    return () => {
      alive = false;
      unlisten?.();
    };
  }, [demo, intervalMs]);

  return { stats, failed };
}
