import type { Analysis, LengthPreset, MediaInfo } from '@/types';

/**
 * Демо-режим (?demo=1): данные для скриншотов и сравнения с макетом.
 * Только браузер; в Tauri DEMO-ветки не используются.
 */
export const DEMO = new URLSearchParams(window.location.search).has('demo');

export const DEMO_INFO: MediaInfo = {
  width: 1920,
  height: 1080,
  duration: 2772,
  hasAudio: true,
  audioCodec: 'aac',
  sizeBytes: 1409286144,
};

export const DEMO_SOURCE = {
  path: '/Users/ivan/Movies/подкаст-про-деньги.mp4',
  title: 'подкаст-про-деньги.mp4',
  sizeBytes: 1409286144,
  info: DEMO_INFO,
};

export const DEMO_PRESETS: LengthPreset[] = [
  { id: '30-90', label: '30–90 с · по умолчанию', min: 30, max: 90 },
  { id: '15-30', label: '15–30 с', min: 15, max: 30 },
  { id: '60-90', label: '60–90 с', min: 60, max: 90 },
];

export function demoAnalysis(): Analysis {
  const raw: [number, number, number, number][] = [
    [42.5, 108.9, 87, 0.74],
    [214.0, 292.4, 84, 0.69],
    [396.5, 470.1, 81, 0.62],
    [588.2, 655.0, 76, 0.58],
    [742.8, 828.3, 72, 0.58],
    [1004.1, 1071.6, 68, 0.51],
    [1310.4, 1392.8, 64, 0.49],
    [1655.7, 1718.2, 61, 0.46],
  ];
  const moments = raw.map(([start, end, score, speechRatio], index) => ({
    id: index + 1,
    start,
    end,
    duration: Math.round((end - start) * 10) / 10,
    score,
    speechRatio,
    basis: 'audio',
    edited: false,
  }));
  return {
    media: DEMO_INFO,
    moments,
    pool: moments.slice(),
    found: 34,
    returned: moments.length,
    top: 20,
    basis: 'audio',
    notice: 'демо-данные: анализ не запускался',
  };
}

/** Кадр-заглушка 96×54 для демо: тот же формат, что отдаёт preview_frame. */
const previewCache = new Map<number, string>();
export function demoPreview(start: number): string {
  const cached = previewCache.get(start);
  if (cached) return cached;
  const canvas = document.createElement('canvas');
  canvas.width = 96;
  canvas.height = 54;
  const ctx = canvas.getContext('2d');
  if (!ctx) return '';
  const hue = 268 + (start % 40) - 20;
  ctx.fillStyle = `hsl(${hue} 42% 12%)`;
  ctx.fillRect(0, 0, 96, 54);
  const glow = ctx.createRadialGradient(58, 24, 2, 58, 24, 46);
  glow.addColorStop(0, `hsla(${hue} 82% 68% / 0.55)`);
  glow.addColorStop(1, 'hsla(320 70% 60% / 0)');
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, 96, 54);
  ctx.fillStyle = 'rgba(255,255,255,0.10)';
  ctx.fillRect(0, 40, 96, 14);
  const data = canvas.toDataURL('image/jpeg', 0.72);
  previewCache.set(start, data);
  return data;
}
