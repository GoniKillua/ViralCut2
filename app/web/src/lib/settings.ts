import type { SubsLang } from '@/types';

export type EncoderId =
  'auto' | 'libx264' | 'videotoolbox' | 'mf' | 'nvenc' | 'amf' | 'qsv' | 'vulkan' | 'openh264';

/** Простые настройки, которые не требуют ядра: живут в localStorage. */
export type AppSettings = {
  limit: number;
  uiLang: 'ru' | 'en';
  subsLang: SubsLang;
  cookiesPath: string | null;
  project: string;
  encoder: EncoderId;
};

const KEY = 'vc.settings.v1';

export const DEFAULT_SETTINGS: AppSettings = {
  limit: 100,
  uiLang: 'ru',
  subsLang: 'ru',
  cookiesPath: null,
  project: '',
  encoder: 'auto',
};

const ENCODERS: EncoderId[] = [
  'auto',
  'libx264',
  'videotoolbox',
  'mf',
  'nvenc',
  'amf',
  'qsv',
  'vulkan',
  'openh264',
];

export function asEncoder(value: unknown): EncoderId {
  return typeof value === 'string' && (ENCODERS as string[]).includes(value)
    ? (value as EncoderId)
    : 'auto';
}

export function loadSettings(): AppSettings {
  try {
    const raw = window.localStorage.getItem(KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    return {
      limit: clampLimit(Number(parsed.limit)),
      uiLang: parsed.uiLang === 'en' ? 'en' : 'ru',
      subsLang: parsed.subsLang === 'en' || parsed.subsLang === 'auto' ? parsed.subsLang : 'ru',
      cookiesPath: typeof parsed.cookiesPath === 'string' ? parsed.cookiesPath : null,
      project: typeof parsed.project === 'string' ? parsed.project : '',
      encoder: asEncoder(parsed.encoder),
    };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(patch: Partial<AppSettings>): void {
  try {
    window.localStorage.setItem(KEY, JSON.stringify({ ...loadSettings(), ...patch }));
  } catch {
    /* приватный режим — просто не сохраняем */
  }
}

export function clampLimit(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_SETTINGS.limit;
  const rounded = Math.round(value / 5) * 5;
  return Math.max(20, Math.min(100, rounded));
}

/** Тот же расчёт, что в resources.rs: потоки и nice. */
export function limitEffect(limit: number, cpuCount: number) {
  const total = Math.max(1, cpuCount || 1);
  const threads = Math.max(1, Math.floor((total * limit) / 100));
  const nice = Math.round(((100 - limit) / 80) * 15);
  const priority =
    nice === 0
      ? 'обычный'
      : nice <= 5
        ? 'чуть ниже обычного'
        : nice <= 10
          ? 'ниже обычного'
          : 'низкий';
  return { threads, nice, priority };
}
