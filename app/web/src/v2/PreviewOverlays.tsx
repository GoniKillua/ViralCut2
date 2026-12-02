import type { CSSProperties } from 'react';

import { wrapHookLines } from '@/lib/export';
import { fmtClock } from '@/lib/format';
import { activeWordIndex, wrapSubtitleWords } from '@/lib/subtitles';
import { cn } from '@/lib/utils';
import type { Cue, SubsState } from '@/types';
import { useMomentFrame } from './useMomentFrame';

export function HookBadge({
  text,
  frameW,
  frameH,
}: {
  text: string;
  frameW: number;
  frameH: number;
}) {
  const lines = wrapHookLines(text, 26);
  if (!lines.length) return null;
  const scale = Math.min(frameW, frameH) / 1080;
  const fontPx = Math.max(9.5, 62 * 0.84 * scale);
  const padY = Math.max(3, Math.round(14 * scale));
  const padX = Math.max(7, Math.round(24 * scale));
  return (
    <div
      style={{
        display: 'inline-flex',
        flexDirection: 'column',
        alignItems: 'center',
        gap: Math.max(1, Math.round(3 * scale)),
        fontFamily: '"Montserrat", sans-serif',
        fontWeight: 800,
        fontSize: `${fontPx.toFixed(1)}px`,
        lineHeight: 1.18,
        color: '#FFE66D',
        textAlign: 'center',
        pointerEvents: 'none',
      }}
    >
      {lines.map((line, idx) => (
        <span
          key={idx}
          style={{
            background: 'rgba(12, 16, 20, 0.86)',
            padding: `${padY}px ${padX}px`,
            borderRadius: Math.max(4, Math.round(12 * scale)),
            boxShadow: '0 4px 14px rgba(0,0,0,0.45)',
            whiteSpace: 'nowrap',
          }}
        >
          {line}
        </span>
      ))}
    </div>
  );
}

export function LiveCaption({
  cue,
  hasAnyCues,
  playing,
  time,
  isLive,
  subs,
  frameW,
  frameH,
  style,
}: {
  cue: Cue | null;
  hasAnyCues: boolean;
  playing: boolean;
  time: number;
  isLive: boolean;
  subs: SubsState;
  frameW: number;
  frameH: number;
  style: CSSProperties;
}) {
  /* Если речь уже распознана, то на паузах между фразами субтитр скрыт — 1:1 как в готовом MP4! */
  if (!cue) {
    if (hasAnyCues || playing) return null;
    const sampleWords = ['Пример', 'субтитров'];
    return <div style={style}>{sampleWords.join(' ')}</div>;
  }

  const words = cue.text.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return null;
  const lines = wrapSubtitleWords(words, subs, frameW, frameH);

  if (subs.style === 'karaoke') {
    const activeIdx = isLive ? activeWordIndex(cue, time) : Math.min(1, words.length - 1);
    const spokenColor = subs.color || '#FFE66D';
    return (
      <div style={style}>
        {lines.map((lineIdxs, lineNo) => (
          <div key={lineNo} style={{ whiteSpace: 'nowrap' }}>
            {lineIdxs.map((idx, pos) => (
              <span
                key={idx}
                style={{
                  color: idx <= activeIdx ? spokenColor : '#FFFFFF',
                }}
              >
                {words[idx]}
                {pos + 1 < lineIdxs.length ? ' ' : ''}
              </span>
            ))}
          </div>
        ))}
      </div>
    );
  }

  return (
    <div style={style}>
      {lines.map((lineIdxs, lineNo) => (
        <div key={lineNo} style={{ whiteSpace: 'nowrap' }}>
          {lineIdxs.map(idx => words[idx]).join(' ')}
        </div>
      ))}
    </div>
  );
}

export function RailClipRow({
  index,
  start,
  duration,
  manual,
  path,
  selected,
  dual,
  onSelect,
}: {
  index: number;
  start: number;
  duration: number;
  manual: boolean;
  path: string | null;
  selected: boolean;
  dual: boolean;
  onSelect: () => void;
}) {
  const frame = useMomentFrame(path, start + Math.min(1.5, duration / 3));
  return (
    <button className={cn('clip-row', selected && 'sel')} onClick={onSelect}>
      <div
        className="thumb"
        style={
          frame
            ? { backgroundImage: `url(${frame})` }
            : { background: 'linear-gradient(160deg,#2A3140,#171B22)' }
        }
      />
      <div className="clip-txt">
        <div className="clip-name">
          {String(index + 1).padStart(2, '0')} · {manual ? 'ручной' : 'момент'} {fmtClock(start)}
        </div>
        <div className="clip-meta">
          {fmtClock(duration)}
          <span className={cn('badge', manual && 'grn')}>
            {manual ? 'свой' : dual ? '2 видео' : 'одно'}
          </span>
        </div>
      </div>
    </button>
  );
}

export function HudRow({
  label,
  value,
  pct,
  warm,
  title,
}: {
  label: string;
  value: string;
  pct: number;
  warm?: boolean;
  title?: string;
}) {
  return (
    <div className="hud-row" title={title}>
      <span>{label}</span>
      <div className="hud-bar">
        <i
          className={cn(warm && 'warm')}
          style={{ width: `${Math.max(0, Math.min(100, pct))}%` }}
        />
      </div>
      <b>{value}</b>
    </div>
  );
}

/** Кадр-обложка для выбранного второго видео. */
export function SecondCardThumb({ path }: { path: string | null }) {
  const frame = useMomentFrame(path, 0.8);
  return (
    <div
      className="src-thumb"
      style={
        frame
          ? {
              backgroundImage: `url(${frame})`,
              backgroundSize: 'cover',
              backgroundPosition: 'center',
            }
          : { background: 'linear-gradient(160deg,#2A3140,#171B22)' }
      }
    />
  );
}

/** Кадр-обложка для карточки библиотеки. */
export function LibThumb({ path }: { path: string }) {
  const frame = useMomentFrame(path, 0.8);
  return (
    <span
      className="lib-thumb"
      style={
        frame
          ? {
              backgroundImage: `url(${frame})`,
              backgroundSize: 'cover',
              backgroundPosition: 'center',
            }
          : undefined
      }
    />
  );
}
