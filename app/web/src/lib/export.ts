import type { Cue, Moment } from '@/types';

/** Как в export.rs: `{stem}_{NN}_{HH-MM-SS}.mp4`. */
export function clipFileName(stem: string, index: number, start: number): string {
  return `${stem}_${String(index + 1).padStart(2, '0')}_${clockFile(start)}.mp4`;
}

export function clockFile(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return [h, m, s].map(value => String(value).padStart(2, '0')).join('-');
}

export function stemOf(path: string): string {
  const base = path.split(/[\\/]/).pop() || 'clip';
  return base.replace(/\.[^.]+$/, '');
}

/** Moment для ядра: только поля, которые есть в analyze::Moment (включая заголовок-хук). */
export function toCoreMoment(moment: Moment) {
  return {
    id: moment.id,
    start: moment.start,
    end: moment.end,
    duration: Math.max(0.2, moment.end - moment.start),
    score: Math.round(moment.score),
    loudness: Number.isFinite(moment.loudness) ? (moment.loudness as number) : 0,
    speechRatio: moment.speechRatio || 0,
    basis: moment.basis || 'audio',
    hook: moment.hook?.trim() ? moment.hook.trim() : null,
  };
}

/** Детерминированное смещение старта 2-го видео для каждого клипа пачки — 1:1 с `calc_second_offset` в `export.rs`. */
export function calcSecondOffset(
  clipIndex: number,
  momentId: number,
  momentStart: number,
  secondDuration?: number | null
): number {
  const dur = Number(secondDuration) || 0;
  const span = Math.floor(dur - 2);
  if (!Number.isFinite(span) || span < 2) return 0;
  const idx = Math.max(0, Math.floor(clipIndex));
  const mid = Math.max(0, Math.floor(momentId));
  const st = Math.max(0, Math.round(momentStart));
  return (idx * 37 + mid * 19 + st * 7) % span;
}

/** Текст плашки-хука для клипа — 1:1 между живым превью и `startExport` в `session.tsx`. */
export function resolveClipHook(moment: Moment | null, clipIndex: number, cues: Cue[]): string {
  if (!moment) return '';
  const direct = moment.hook?.trim();
  if (direct) return direct;
  const firstCue = cues.find(c => c.end > moment.start + 0.1 && c.start < moment.end);
  if (firstCue?.text?.trim()) {
    return firstCue.text.trim().split(/\s+/).slice(0, 6).join(' ');
  }
  return `Часть ${Math.max(1, clipIndex + 1)}`;
}

/** Разбивка заголовка-хука на строки до 26 символов — 1:1 с `wrap_ass_words(&h_words, 26)` в `subs.rs`. */
export function wrapHookLines(text: string, maxChars = 26): string[] {
  const words = text.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const lines: string[][] = [];
  let cur: string[] = [];
  let curLen = 0;
  for (const w of words) {
    const wLen = Array.from(w).length;
    const nextLen = cur.length === 0 ? wLen : curLen + 1 + wLen;
    if (cur.length > 0 && nextLen > maxChars) {
      lines.push(cur);
      cur = [w];
      curLen = wLen;
    } else {
      cur.push(w);
      curLen = nextLen;
    }
  }
  if (cur.length) lines.push(cur);
  return lines.map(l => l.join(' '));
}
