import type { CSSProperties } from 'react';
import type { Cue, SubsState } from '@/types';

export type SubFontOption = {
  /** Точное имя семейства из TTF-таблицы `name` — совпадает в CSS и libass. */
  family: string;
  label: string;
  group: 'Хит' | 'Спорт / Заголовок' | 'Чистые' | 'Рукописные' | 'Акцентные';
};

export const SUB_FONTS: SubFontOption[] = [
  { family: 'Montserrat', label: 'Montserrat ExtraBold', group: 'Хит' },
  { family: 'Inter Black', label: 'Inter Black', group: 'Хит' },
  { family: 'Manrope ExtraBold', label: 'Manrope ExtraBold', group: 'Хит' },
  { family: 'Rubik ExtraBold', label: 'Rubik ExtraBold', group: 'Хит' },
  { family: 'Unbounded Bold', label: 'Unbounded Bold', group: 'Хит' },
  { family: 'Onest ExtraBold', label: 'Onest ExtraBold', group: 'Хит' },
  { family: 'Oswald Bold', label: 'Oswald Bold', group: 'Спорт / Заголовок' },
  { family: 'Russo One', label: 'Russo One', group: 'Спорт / Заголовок' },
  { family: 'Roboto Condensed Bold', label: 'Roboto Condensed', group: 'Спорт / Заголовок' },
  { family: 'PT Sans Narrow', label: 'PT Sans Narrow', group: 'Спорт / Заголовок' },
  { family: 'Exo 2 Bold', label: 'Exo 2 Bold', group: 'Спорт / Заголовок' },
  { family: 'Play', label: 'Play Bold', group: 'Спорт / Заголовок' },
  { family: 'Geologica', label: 'Geologica', group: 'Чистые' },
  { family: 'Golos Text Bold', label: 'Golos Text', group: 'Чистые' },
  { family: 'Lato', label: 'Lato Black', group: 'Чистые' },
  { family: 'IBM Plex Sans Condensed', label: 'IBM Plex Condensed', group: 'Чистые' },
  { family: 'Comfortaa Bold', label: 'Comfortaa', group: 'Чистые' },
  { family: 'Philosopher', label: 'Philosopher', group: 'Чистые' },
  { family: 'Yeseva One', label: 'Yeseva One', group: 'Чистые' },
  { family: 'Caveat Bold', label: 'Caveat (рукоп.)', group: 'Рукописные' },
  { family: 'Bad Script', label: 'Bad Script', group: 'Рукописные' },
  { family: 'Marck Script', label: 'Marck Script', group: 'Рукописные' },
  { family: 'Marmelad', label: 'Marmelad', group: 'Рукописные' },
  { family: 'Rubik Mono One', label: 'Rubik Mono One', group: 'Акцентные' },
  { family: 'Ruslan Display', label: 'Ruslan Display', group: 'Акцентные' },
  { family: 'Stalinist One', label: 'Stalinist One', group: 'Акцентные' },
  { family: 'Underdog', label: 'Underdog', group: 'Акцентные' },
];

export type SubStylePreset = {
  id: string;
  name: string;
  size: number;
  color: string;
  outline: number;
  font: string;
  uppercase?: boolean;
  sample: string;
};

/** Все 12 стилей, 1:1 совпадающие с параметрами libass в `subs.rs`. */
export const SUB_STYLES: SubStylePreset[] = [
  {
    id: 'classic',
    name: 'Классика',
    size: 84,
    color: '#FFFFFF',
    outline: 2.5,
    font: 'Montserrat',
    sample: 'ЧЕК',
  },
  {
    id: 'karaoke',
    name: 'Караоке',
    size: 82,
    color: '#FFE66D',
    outline: 2.5,
    font: 'Montserrat',
    sample: '+40%',
  },
  {
    id: 'dense',
    name: 'Плотный',
    size: 74,
    color: '#FFFFFF',
    outline: 2.0,
    font: 'Inter Black',
    sample: 'ЧЕК',
  },
  {
    id: 'kinetic',
    name: 'Кинетика',
    size: 88,
    color: '#FFFFFF',
    outline: 2.5,
    font: 'Unbounded Bold',
    sample: 'ХИТ',
  },
  {
    id: 'plate',
    name: 'Плашка',
    size: 76,
    color: '#FFFFFF',
    outline: 1.8,
    font: 'Manrope ExtraBold',
    sample: 'ФОН',
  },
  {
    id: 'neon',
    name: 'Неон',
    size: 80,
    color: '#FFE6EF',
    outline: 3.0,
    font: 'Rubik ExtraBold',
    sample: 'НЕОН',
  },
  {
    id: 'meme',
    name: 'Мем',
    size: 92,
    color: '#FFFFFF',
    outline: 4.0,
    font: 'Russo One',
    uppercase: true,
    sample: 'МЕМ',
  },
  {
    id: 'caps',
    name: 'КАПС',
    size: 82,
    color: '#FFE66D',
    outline: 2.5,
    font: 'Oswald Bold',
    uppercase: true,
    sample: 'ТОП',
  },
  {
    id: 'stroke',
    name: 'Контур',
    size: 86,
    color: '#FFFFFF',
    outline: 3.5,
    font: 'Unbounded Bold',
    sample: 'КОНТУР',
  },
  {
    id: 'shadow',
    name: 'Тень',
    size: 82,
    color: '#FFFFFF',
    outline: 1.5,
    font: 'Geologica',
    sample: 'ТЕНЬ',
  },
  {
    id: 'hand',
    name: 'Рукопись',
    size: 86,
    color: '#FFD9F0',
    outline: 2.0,
    font: 'Caveat Bold',
    sample: 'Стиль',
  },
  {
    id: 'minimal',
    name: 'Минимал',
    size: 70,
    color: '#FFFFFF',
    outline: 1.2,
    font: 'Golos Text Bold',
    sample: 'чисто',
  },
];

/** SRT-таймкод из секунд: 1.5 → 00:00:01,500 */
export function srtTime(seconds: number): string {
  const totalMs = Math.max(0, Math.round((Number(seconds) || 0) * 1000));
  const ms = totalMs % 1000;
  const whole = Math.floor(totalMs / 1000);
  const h = Math.floor(whole / 3600);
  const m = Math.floor((whole % 3600) / 60);
  const s = whole % 60;
  const pad = (value: number, width = 2) => String(value).padStart(width, '0');
  return `${pad(h)}:${pad(m)}:${pad(s)},${pad(ms, 3)}`;
}

/** Собирает SRT из реплик редактора. Пустые реплики пропускаются. */
export function cuesToSrt(cues: Cue[]): string {
  const rows = cues
    .filter(cue => cue.text.trim().length > 0 && cue.end > cue.start)
    .map(
      (cue, index) =>
        `${index + 1}\n${srtTime(cue.start)} --> ${srtTime(cue.end)}\n${cue.text.trim()}\n`
    );
  return rows.join('\n');
}

/**
 * Находит активную реплику строго как в экспорте:
 * - во время воспроизведения (`playing === true`) показывает ТОЛЬКО реплику, звучащую в эту секунду,
 *   и скрывает текст на голосовых паузах;
 * - на паузе (`playing === false`) показывает текущую или ближайшую реплику ВНУТРИ активного клипа,
 *   чтобы можно было удобно настроить стиль и перетащить слой мышкой (никогда не подставляя чужие реплики из другого конца видео).
 */
export function findActiveCue(
  cues: Cue[],
  time: number,
  clipStart?: number,
  clipEnd?: number,
  playing = false
): { cue: Cue | null; live: boolean } {
  if (!cues.length) return { cue: null, live: false };
  const exact = cues.find(c => time >= c.start - 0.03 && time <= c.end + 0.03);
  if (exact) return { cue: exact, live: true };
  if (playing) {
    return { cue: null, live: false };
  }
  if (clipStart !== undefined && clipEnd !== undefined) {
    const inClip = cues.filter(c => c.end > clipStart + 0.05 && c.start < clipEnd - 0.05);
    if (!inClip.length) return { cue: null, live: false };
    let nearest = inClip[0];
    let bestDist = Math.abs(time - nearest.start);
    for (const c of inClip) {
      const d = Math.min(Math.abs(time - c.start), Math.abs(time - c.end));
      if (d < bestDist) {
        bestDist = d;
        nearest = c;
      }
    }
    return { cue: nearest, live: false };
  }
  return { cue: cues[0] ?? null, live: false };
}

/**
 * Возвращает индекс текущего произносимого слова внутри реплики (и сколько слов уже прозвучало)
 * с использованием точных голосовых таймкодов `cue.words`, совпадающих с `\kf` в `subs.rs`.
 */
export function activeWordIndex(cue: Cue, time: number): number {
  const words = cue.text.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return -1;

  if (cue.words && cue.words.length === words.length) {
    for (let i = 0; i < cue.words.length; i += 1) {
      if (time <= cue.words[i].end + 0.02) {
        return i;
      }
    }
    return words.length - 1;
  }

  const dur = Math.max(0.1, cue.end - cue.start);
  const progress = Math.max(0, Math.min(0.999, (time - cue.start) / dur));
  const weights = words.map(w => Math.max(1, w.length));
  const total = weights.reduce((a, b) => a + b, 0);
  let acc = 0;
  for (let i = 0; i < words.length; i += 1) {
    acc += weights[i] / total;
    if (progress <= acc) return i;
  }
  return words.length - 1;
}

/** Точно такой же алгоритм переноса строк по словам, как `wrap_ass_words` в `subs.rs`. */
export function wrapSubtitleWords(
  words: string[],
  subs: SubsState,
  frameW: number,
  frameH: number
): number[][] {
  const refMin = Math.max(1, Math.min(frameW, frameH));
  const ratioW = frameW / refMin;
  const virtualW = 1080 * ratioW;
  const maxChars = Math.max(14, Math.min(34, Math.round((virtualW * 0.86) / (subs.size * 0.5))));

  const lines: number[][] = [];
  let current: number[] = [];
  let curLen = 0;
  for (let idx = 0; idx < words.length; idx += 1) {
    const wLen = words[idx].length;
    const nextLen = current.length === 0 ? wLen : curLen + 1 + wLen;
    if (current.length > 0 && nextLen > maxChars) {
      lines.push(current);
      current = [idx];
      curLen = wLen;
    } else {
      current.push(idx);
      curLen = nextLen;
    }
  }
  if (current.length > 0) lines.push(current);
  return lines;
}

/**
 * Вычисляет CSS превью-субтитров с математическим масштабом 1:1 к `clip_ass` в `subs.rs`
 * (учитывает компенсацию метрик TrueType `1.24 / ~1.48 ≈ 0.84` относительно короткой стороны кадра 1080px).
 */
export function subtitlePreviewStyle(
  subs: SubsState,
  frameHeightPx: number,
  frameWidthPx?: number
): CSSProperties {
  const w = frameWidthPx ?? Math.round((frameHeightPx * 9) / 16);
  const refScale = Math.min(w, frameHeightPx) / 1080;
  const fontSize = Math.max(10, Math.min(54, +(subs.size * 0.84 * refScale).toFixed(2)));
  const outlineBase = Math.max(0, subs.outline * 1.9 * refScale);
  const shadowPx = Math.max(1, +(2.0 * refScale).toFixed(2));
  const isUpper = Boolean(subs.uppercase || subs.style === 'meme' || subs.style === 'caps');

  const base: CSSProperties = {
    fontFamily: subs.font ? `"${subs.font}", sans-serif` : `"Montserrat", sans-serif`,
    fontSize,
    lineHeight: 1.18,
    fontWeight: 800,
    color: subs.color || '#FFFFFF',
    textAlign: 'center',
    whiteSpace: 'nowrap',
    textTransform: isUpper ? 'uppercase' : undefined,
    WebkitTextStroke:
      outlineBase > 0.2 ? `${(outlineBase * 1.65).toFixed(2)}px #000000` : undefined,
    paintOrder: 'stroke fill',
    textShadow: `${shadowPx}px ${shadowPx}px ${Math.max(1.5, shadowPx * 1.2).toFixed(1)}px rgba(0,0,0,0.88)`,
  };

  switch (subs.style) {
    case 'dense':
      return {
        ...base,
        background: 'rgba(12, 16, 20, 0.79)',
        padding: `${Math.max(2, Math.round(5 * refScale))}px ${Math.max(5, Math.round(11 * refScale))}px`,
        borderRadius: Math.max(3, Math.round(6 * refScale)),
        letterSpacing: '-0.02em',
        WebkitTextStroke: undefined,
        textShadow: 'none',
      };
    case 'plate':
      return {
        ...base,
        background: 'rgba(12, 16, 20, 0.79)',
        padding: `${Math.max(3, Math.round(8 * refScale))}px ${Math.max(7, Math.round(16 * refScale))}px`,
        borderRadius: Math.max(4, Math.round(8 * refScale)),
        WebkitTextStroke: undefined,
        textShadow: 'none',
      };
    case 'kinetic':
      return {
        ...base,
        fontStyle: 'italic',
        transform: 'scaleX(1.06)',
      };
    case 'hand':
      return {
        ...base,
        fontWeight: 700,
        fontStyle: 'italic',
      };
    case 'neon':
      return {
        ...base,
        WebkitTextStroke: `${Math.max(0.8, subs.outline * 2.2 * refScale).toFixed(2)}px #8b5cf6`,
        textShadow: `0 0 ${Math.max(4, 10 * refScale).toFixed(1)}px #8b5cf6, 0 0 ${Math.max(8, 18 * refScale).toFixed(1)}px rgba(139,92,246,0.75)`,
      };
    case 'meme':
      return {
        ...base,
        letterSpacing: '0.02em',
        WebkitTextStroke: `${Math.max(1.6, subs.outline * 2.8 * refScale * 1.5).toFixed(2)}px #000000`,
      };
    case 'caps':
      return {
        ...base,
        letterSpacing: '0.06em',
      };
    case 'stroke':
      return {
        ...base,
        color: 'transparent',
        WebkitTextStroke: `${Math.max(1.2, subs.outline * 2.3 * refScale * 1.5).toFixed(2)}px ${subs.color || '#FFFFFF'}`,
        textShadow: 'none',
      };
    case 'shadow':
      return {
        ...base,
        WebkitTextStroke:
          subs.outline > 0
            ? `${Math.max(0.5, subs.outline * 0.9 * refScale).toFixed(2)}px #000000`
            : undefined,
        textShadow: `${(4.5 * refScale).toFixed(1)}px ${(4.5 * refScale).toFixed(1)}px ${(6 * refScale).toFixed(1)}px rgba(0,0,0,0.96)`,
      };
    case 'minimal':
      return {
        ...base,
        fontWeight: 600,
        WebkitTextStroke:
          subs.outline > 0
            ? `${Math.max(0.4, subs.outline * 0.8 * refScale).toFixed(2)}px #000000`
            : undefined,
      };
    default:
      return base;
  }
}
