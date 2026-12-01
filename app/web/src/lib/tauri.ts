import { invoke as coreInvoke } from '@tauri-apps/api/core';

import { DEMO, DEMO_PRESETS, demoPreview } from '@/lib/demo';

/** Приложение открыто внутри Tauri, а не в браузере. */
declare global {
  interface Window {
    __vcCalls?: { cmd: string; args?: Record<string, unknown> }[];
    __vcLastExportOptions?: Record<string, unknown>;
  }
}

export function isTauri(): boolean {
  if (typeof window === 'undefined') return false;
  const w = window as unknown as Record<string, unknown>;
  return '__TAURI_INTERNALS__' in w || '__TAURI__' in w;
}

/**
 * Вызов команды ядра. В браузере (скриншоты, `vite dev`) возвращает null и
 * ничего не бросает: интерфейс обязан жить без ядра и честно показывать «—».
 */
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  /* Демо-кадры не зависят от ядра: иначе внутри приложения ?demo=1 стучится
     в несуществующий файл и показывает ошибку вместо превью. */
  if (DEMO && cmd === 'preview_frame') {
    const time = Number(args?.time) || 0;
    return demoPreview(time) as T;
  }
  if (!isTauri()) {
    window.__vcCalls = window.__vcCalls || [];
    window.__vcCalls.push({ cmd, args });
    /* Демо-режим: тот же путь вызова, но транспорт замокан — ядро не нужно. */
    if (DEMO && cmd === 'length_presets') return DEMO_PRESETS as T;
    if (DEMO && cmd === 'pick_second') return '/Users/ivan/Movies/фон-вертикаль.mp4' as T;
    if (DEMO && cmd === 'pick_banner') return '/Users/ivan/Desktop/cityfit_1080x240.png' as T;
    if (DEMO && cmd === 'pick_cookies') return '/Users/ivan/Documents/cookies.txt' as T;
    if (DEMO && cmd === 'open_folder') return null;
    if (DEMO && cmd === 'start_export') return null;
    return null;
  }
  try {
    return await coreInvoke<T>(cmd, args);
  } catch (error) {
    throw error instanceof Error ? error : new Error(String(error));
  }
}
