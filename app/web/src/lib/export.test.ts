import { describe, it, expect } from 'vitest';
import {
  clipFileName,
  clockFile,
  stemOf,
  toCoreMoment,
  calcSecondOffset,
  resolveClipHook,
  wrapHookLines,
} from '@/lib/export';
import type { Moment, Cue } from '@/types';

describe('lib/export.ts — pure functions', () => {
  describe('clipFileName', () => {
    it('generates correct filename with padded index and HH-MM-SS', () => {
      expect(clipFileName('video', 0, 5)).toBe('video_01_00-00-05.mp4');
      expect(clipFileName('video', 9, 3661)).toBe('video_10_01-01-01.mp4');
      expect(clipFileName('my clip', 0, 0)).toBe('my clip_01_00-00-00.mp4');
    });
  });

  describe('clockFile', () => {
    it('formats seconds as HH-MM-SS', () => {
      expect(clockFile(0)).toBe('00-00-00');
      expect(clockFile(5)).toBe('00-00-05');
      expect(clockFile(65)).toBe('00-01-05');
      expect(clockFile(3661)).toBe('01-01-01');
      expect(clockFile(7200)).toBe('02-00-00');
    });

    it('clamps negative to 0', () => {
      expect(clockFile(-10)).toBe('00-00-00');
    });
  });

  describe('stemOf', () => {
    it('extracts filename without extension', () => {
      expect(stemOf('/path/to/video.mp4')).toBe('video');
      expect(stemOf('clip.mov')).toBe('clip');
      expect(stemOf('noext')).toBe('noext');
      expect(stemOf('/complex/path/name.with.dots.mp4')).toBe('name.with.dots');
    });
  });

  describe('toCoreMoment', () => {
    const baseMoment: Moment = {
      id: 42,
      start: 10.5,
      end: 45.2,
      duration: 34.7,
      score: 87.3,
      speechRatio: 0.74,
      loudness: -12.5,
      basis: 'audio',
      hook: 'Custom hook text',
      edited: false,
    };

    it('maps all fields correctly', () => {
      const core = toCoreMoment(baseMoment);
      expect(core.id).toBe(42);
      expect(core.start).toBe(10.5);
      expect(core.end).toBe(45.2);
      expect(core.duration).toBe(34.7);
      expect(core.score).toBe(87);
      expect(core.loudness).toBe(-12.5);
      expect(core.speechRatio).toBe(0.74);
      expect(core.basis).toBe('audio');
      expect(core.hook).toBe('Custom hook text');
    });

    it('clamps duration to minimum 0.2', () => {
      const m = { ...baseMoment, start: 10, end: 10.05, duration: 0.05 };
      expect(toCoreMoment(m).duration).toBe(0.2);
    });

    it('handles missing loudness', () => {
      const m = { ...baseMoment, loudness: undefined };
      expect(toCoreMoment(m).loudness).toBe(0);
    });

    it('returns null hook when empty/whitespace', () => {
      expect(toCoreMoment({ ...baseMoment, hook: '' }).hook).toBeNull();
      expect(toCoreMoment({ ...baseMoment, hook: '   ' }).hook).toBeNull();
    });
  });

  describe('calcSecondOffset', () => {
    it('returns 0 when second duration too short', () => {
      expect(calcSecondOffset(0, 1, 10, 1)).toBe(0);
      expect(calcSecondOffset(0, 1, 10, 2)).toBe(0);
      expect(calcSecondOffset(0, 1, 10, 3)).toBe(0);
    });

    it('produces deterministic offsets', () => {
      const dur = 100;
      const o1 = calcSecondOffset(0, 1, 10, dur);
      const o2 = calcSecondOffset(0, 1, 10, dur);
      expect(o1).toBe(o2);
    });

    it('varies by clipIndex, momentId, momentStart', () => {
      const dur = 100;
      const a = calcSecondOffset(0, 1, 10, dur);
      const b = calcSecondOffset(1, 1, 10, dur);
      const c = calcSecondOffset(0, 2, 10, dur);
      const d = calcSecondOffset(0, 1, 20, dur);
      expect(new Set([a, b, c, d]).size).toBeGreaterThan(1);
    });

    it('stays within span (dur - 2)', () => {
      const dur = 50;
      for (let i = 0; i < 100; i++) {
        const o = calcSecondOffset(i % 10, (i * 7) % 20, (i * 13) % 30, dur);
        expect(o).toBeGreaterThanOrEqual(0);
        expect(o).toBeLessThan(dur - 2);
      }
    });
  });

  describe('resolveClipHook', () => {
    const cues: Cue[] = [
      { start: 10.0, end: 12.5, text: 'First cue text here' },
      { start: 13.0, end: 15.0, text: 'Second cue' },
    ];

    it('returns moment.hook when set', () => {
      const moment: Moment = {
        id: 1,
        start: 10,
        end: 15,
        duration: 5,
        score: 80,
        speechRatio: 0.5,
        hook: 'Explicit hook',
      };
      expect(resolveClipHook(moment, 0, cues)).toBe('Explicit hook');
    });

    it('falls back to first cue words (max 6)', () => {
      const moment: Moment = {
        id: 1,
        start: 10,
        end: 15,
        duration: 5,
        score: 80,
        speechRatio: 0.5,
      };
      expect(resolveClipHook(moment, 0, cues)).toBe('First cue text here');
    });

    it('returns default when no hook and no cues', () => {
      const moment: Moment = {
        id: 1,
        start: 10,
        end: 15,
        duration: 5,
        score: 80,
        speechRatio: 0.5,
      };
      expect(resolveClipHook(moment, 0, [])).toBe('Часть 1');
      expect(resolveClipHook(moment, 4, [])).toBe('Часть 5');
    });

    it('finds cue overlapping moment', () => {
      const moment: Moment = {
        id: 1,
        start: 12,
        end: 14,
        duration: 2,
        score: 80,
        speechRatio: 0.5,
      };
      expect(resolveClipHook(moment, 0, cues)).toBe('First cue text here');
    });
  });

  describe('wrapHookLines', () => {
    it('wraps at maxChars', () => {
      const lines = wrapHookLines('One two three four five six seven eight', 20);
      expect(lines.length).toBeGreaterThan(1);
      lines.forEach(line => expect(line.length).toBeLessThanOrEqual(20));
    });

    it('keeps words intact', () => {
      const lines = wrapHookLines('Supercalifragilisticexpialidocious', 10);
      expect(lines[0]).toBe('Supercalifragilisticexpialidocious');
    });

    it('returns empty array for empty input', () => {
      expect(wrapHookLines('')).toEqual([]);
      expect(wrapHookLines('   ')).toEqual([]);
    });

    it('handles single word', () => {
      expect(wrapHookLines('Hello')).toEqual(['Hello']);
    });
  });
});
