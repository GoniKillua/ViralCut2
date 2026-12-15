/**
 * Настройки функций, перенесённых из boCut: сплит «Вебка + Экран», «Фулл + залипалка»,
 * баннер с озвучкой и автопостинг Zernio. Живут в одном маленьком сторе с записью в
 * localStorage, чтобы не трогать большой `session.tsx`.
 */
import { useSyncExternalStore } from 'react';

import type { Composition } from '@/types';

export type Region = { x: number; y: number; w: number; h: number };

export type WebcamSplitState = {
  /** Регион вебки в долях 0..1 исходника; null — ещё не выбран. */
  region: Region | null;
  /** Как найден регион: `border` / `face_pad` (автопоиск) или `manual`. */
  method: string | null;
  camPct: number;
  camTop: boolean;
  separator: boolean;
  sepColor: string;
  /** Под вебкой — второе видео (залипалка) вместо экрана игры. */
  retention: boolean;
};

export type StreamerPreset = { name: string; region: Region; camPct: number; camTop: boolean };

export type KeyMode = 'none' | 'green' | 'black' | 'black_screen';

export type TimedBannerState = {
  enabled: boolean;
  path: string;
  keyMode: KeyMode;
  /** Пусто — цвет хромакея определяется автоматически по углам кадра. */
  keyColor: string;
  similarity: number;
  blend: number;
  x: number;
  y: number;
  scale: number;
  volume: number;
  duck: number;
  stillDuration: number;
  windowStart: number;
  windowEnd: number;
};

export type PublishPlatform = 'instagram' | 'tiktok' | 'youtube';

export type PublishSettings = {
  apiKey: string;
  /** Выбранные аккаунты Zernio (id). */
  accountIds: string[];
  youtubeVisibility: 'public' | 'unlisted' | 'private';
  youtubeMadeForKids: boolean;
  tiktokPrivacy:
    'PUBLIC_TO_EVERYONE' | 'MUTUAL_FOLLOW_FRIENDS' | 'FOLLOWER_OF_CREATOR' | 'SELF_ONLY';
  tiktokAllowComment: boolean;
  tiktokAllowDuet: boolean;
  tiktokAllowStitch: boolean;
  instagramShareToFeed: boolean;
  /** Интервал между клипами при пакетной отложке, минуты. */
  batchIntervalMin: number;
};

export type BocutState = {
  webcam: WebcamSplitState;
  presets: StreamerPreset[];
  retentionPct: number;
  timedBanner: TimedBannerState;
  publish: PublishSettings;
};

export const DEFAULT_STATE: BocutState = {
  webcam: {
    region: null,
    method: null,
    camPct: 35,
    camTop: true,
    separator: false,
    sepColor: '#ffffff',
    retention: false,
  },
  presets: [],
  retentionPct: 50,
  timedBanner: {
    enabled: false,
    path: '',
    keyMode: 'none',
    keyColor: '',
    similarity: 0.22,
    blend: 0.08,
    x: 50,
    y: 50,
    scale: 80,
    volume: 100,
    duck: 25,
    stillDuration: 5,
    windowStart: 10,
    windowEnd: 20,
  },
  publish: {
    apiKey: '',
    accountIds: [],
    youtubeVisibility: 'public',
    youtubeMadeForKids: false,
    tiktokPrivacy: 'PUBLIC_TO_EVERYONE',
    tiktokAllowComment: true,
    tiktokAllowDuet: true,
    tiktokAllowStitch: true,
    instagramShareToFeed: true,
    batchIntervalMin: 60,
  },
};

/** Быстрые углы: типичное место вебки на стриме (доли кадра). */
export const CORNER_PRESETS: { id: string; label: string; region: Region }[] = [
  { id: 'tl', label: '↖ Лево-верх', region: { x: 0.0, y: 0.0, w: 0.28, h: 0.3 } },
  { id: 'tr', label: '↗ Право-верх', region: { x: 0.72, y: 0.0, w: 0.28, h: 0.3 } },
  { id: 'bl', label: '↙ Лево-низ', region: { x: 0.0, y: 0.7, w: 0.28, h: 0.3 } },
  { id: 'br', label: '↘ Право-низ', region: { x: 0.72, y: 0.7, w: 0.28, h: 0.3 } },
];

const STORAGE_KEY = 'viralcut2.bocut.v1';

function load(): BocutState {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(STORAGE_KEY) : null;
    if (!raw) return DEFAULT_STATE;
    const parsed = JSON.parse(raw) as Partial<BocutState>;
    return {
      webcam: { ...DEFAULT_STATE.webcam, ...(parsed.webcam ?? {}) },
      presets: Array.isArray(parsed.presets) ? parsed.presets : [],
      retentionPct: Number(parsed.retentionPct ?? DEFAULT_STATE.retentionPct),
      timedBanner: { ...DEFAULT_STATE.timedBanner, ...(parsed.timedBanner ?? {}) },
      publish: { ...DEFAULT_STATE.publish, ...(parsed.publish ?? {}) },
    };
  } catch {
    return DEFAULT_STATE;
  }
}

let state: BocutState = load();
const listeners = new Set<() => void>();

function emit() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    /* приватный режим / нет места — настройки просто не переживут перезапуск */
  }
  listeners.forEach(l => l());
}

export function getBocut(): BocutState {
  return state;
}

export function updateBocut(patch: (prev: BocutState) => BocutState) {
  state = patch(state);
  emit();
}

export function setWebcam(patch: Partial<WebcamSplitState>) {
  updateBocut(prev => ({ ...prev, webcam: { ...prev.webcam, ...patch } }));
}

export function setTimedBanner(patch: Partial<TimedBannerState>) {
  updateBocut(prev => ({ ...prev, timedBanner: { ...prev.timedBanner, ...patch } }));
}

export function setPublish(patch: Partial<PublishSettings>) {
  updateBocut(prev => ({ ...prev, publish: { ...prev.publish, ...patch } }));
}

export function setRetentionPct(value: number) {
  updateBocut(prev => ({ ...prev, retentionPct: clamp(value, 35, 65) }));
}

export function savePreset(name: string) {
  const clean = name.trim();
  const { region, camPct, camTop } = state.webcam;
  if (!clean || !region) return;
  updateBocut(prev => ({
    ...prev,
    presets: [
      ...prev.presets.filter(p => p.name !== clean),
      { name: clean, region, camPct, camTop },
    ],
  }));
}

export function applyPreset(name: string) {
  const p = state.presets.find(x => x.name === name);
  if (!p) return;
  setWebcam({ region: p.region, camPct: p.camPct, camTop: p.camTop, method: 'preset' });
}

export function deletePreset(name: string) {
  updateBocut(prev => ({ ...prev, presets: prev.presets.filter(p => p.name !== name) }));
}

export function useBocut(): BocutState {
  return useSyncExternalStore(
    cb => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    () => state,
    () => state
  );
}

export function clamp(v: number, lo: number, hi: number): number {
  const n = Number.isFinite(v) ? v : lo;
  return Math.min(hi, Math.max(lo, n));
}

/** Нормализует прямоугольник, нарисованный мышью (доли 0..1, минимум 2 %). */
export function normalizeRegion(a: { x: number; y: number }, b: { x: number; y: number }): Region {
  const x0 = clamp(Math.min(a.x, b.x), 0, 1);
  const y0 = clamp(Math.min(a.y, b.y), 0, 1);
  const x1 = clamp(Math.max(a.x, b.x), 0, 1);
  const y1 = clamp(Math.max(a.y, b.y), 0, 1);
  return {
    x: round4(x0),
    y: round4(y0),
    w: round4(Math.max(0.02, x1 - x0)),
    h: round4(Math.max(0.02, y1 - y0)),
  };
}

function round4(v: number): number {
  return Math.round(v * 10000) / 10000;
}

/** Поля экспорта для ядра (`ExportOptions` в Rust). */
export function bocutExportOptions(composition: Composition, s: BocutState = state) {
  const webcam =
    composition === 'webcam' && s.webcam.region
      ? {
          ...s.webcam.region,
          camPct: s.webcam.camPct,
          camTop: s.webcam.camTop,
          separator: s.webcam.separator,
          sepColor: s.webcam.sepColor,
          retention: s.webcam.retention,
        }
      : null;
  const tb = s.timedBanner;
  return {
    webcam,
    retentionPct: s.retentionPct,
    timedBanner: tb.enabled && tb.path ? { ...tb } : null,
  };
}

const TEMPLATE_KEY = 'viralcut2.exportTemplate.v1';

/** Запоминает опции последнего ручного экспорта — их использует автопилот. */
export function saveExportTemplate(options: Record<string, unknown>) {
  try {
    const { input: _input, moments: _moments, project: _project, ...rest } = options;
    void _input;
    void _moments;
    void _project;
    const subs = (rest.subs ?? {}) as Record<string, unknown>;
    localStorage.setItem(
      TEMPLATE_KEY,
      JSON.stringify({ ...rest, subs: { ...subs, srt: null }, savedAt: Date.now() })
    );
  } catch {
    /* нет localStorage — автопилот возьмёт настройки по умолчанию */
  }
}

export function loadExportTemplate(): (Record<string, unknown> & { savedAt?: number }) | null {
  try {
    const raw = localStorage.getItem(TEMPLATE_KEY);
    return raw ? (JSON.parse(raw) as Record<string, unknown> & { savedAt?: number }) : null;
  } catch {
    return null;
  }
}

/** Распределяет отложенные публикации пачки с шагом `intervalMin` от `firstAt`. */
export function batchSchedule(firstAt: Date, count: number, intervalMin: number): string[] {
  const step = Math.max(1, intervalMin) * 60_000;
  return Array.from({ length: count }, (_, i) =>
    new Date(firstAt.getTime() + i * step).toISOString()
  );
}
