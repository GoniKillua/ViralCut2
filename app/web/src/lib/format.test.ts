import { describe, it, expect } from 'vitest';
import {
  clampNumber,
  fmtClock,
  fmtDuration,
  fmtBytes,
  plural,
  basename,
  fmtTime,
  momentRange,
  resampleWaveform,
} from '@/lib/format';

describe('lib/format.ts — pure functions', () => {
  describe('clampNumber', () => {
    it('clamps within bounds', () => {
      expect(clampNumber(5, 0, 10)).toBe(5);
      expect(clampNumber(-5, 0, 10)).toBe(0);
      expect(clampNumber(15, 0, 10)).toBe(10);
    });

    it('returns min for NaN/Infinity', () => {
      expect(clampNumber(NaN, 0, 10)).toBe(0);
      expect(clampNumber(Infinity, 0, 10)).toBe(0);
      expect(clampNumber(-Infinity, 0, 10)).toBe(0);
    });
  });

  describe('fmtClock', () => {
    it('formats MM:SS for < 1 hour', () => {
      expect(fmtClock(0)).toBe('0:00');
      expect(fmtClock(5)).toBe('0:05');
      expect(fmtClock(65)).toBe('1:05');
      expect(fmtClock(3599)).toBe('59:59');
    });

    it('formats H:MM:SS for >= 1 hour', () => {
      expect(fmtClock(3600)).toBe('1:00:00');
      expect(fmtClock(3661)).toBe('1:01:01');
      expect(fmtClock(7200)).toBe('2:00:00');
    });

    it('clamps negative to 0', () => {
      expect(fmtClock(-10)).toBe('0:00');
    });
  });

  describe('fmtDuration', () => {
    it('shows seconds with 1 decimal for < 60s', () => {
      expect(fmtDuration(0)).toBe('0.0 с');
      expect(fmtDuration(5.5)).toBe('5.5 с');
      expect(fmtDuration(59.9)).toBe('59.9 с');
    });

    it('uses fmtClock for >= 60s', () => {
      expect(fmtDuration(60)).toBe('1:00');
      expect(fmtDuration(65)).toBe('1:05');
      expect(fmtDuration(3661)).toBe('1:01:01');
    });
  });

  describe('fmtBytes', () => {
    it('formats bytes', () => {
      expect(fmtBytes(0)).toBe('0 Б');
      expect(fmtBytes(500)).toBe('500 Б');
      expect(fmtBytes(1024)).toBe('1 КБ');
      expect(fmtBytes(1536)).toBe('2 КБ');
      expect(fmtBytes(1024 * 1024)).toBe('1.0 МБ');
      expect(fmtBytes(1.5 * 1024 * 1024)).toBe('1.5 МБ');
      expect(fmtBytes(1024 * 1024 * 1024)).toBe('1.00 ГБ');
      expect(fmtBytes(2 * 1024 * 1024 * 1024)).toBe('2.00 ГБ');
    });

    it('handles NaN/Infinity', () => {
      expect(fmtBytes(NaN)).toBe('0 Б');
      // Infinity is treated as a very large number, formats as GB
      expect(fmtBytes(Infinity)).toBe('Infinity ГБ');
    });
  });

  describe('plural (Russian)', () => {
    it("handles 'one' (1, 21, 31...)", () => {
      expect(plural(1, 'клип', 'клипа', 'клипов')).toBe('клип');
      expect(plural(21, 'клип', 'клипа', 'клипов')).toBe('клип');
      expect(plural(101, 'клип', 'клипа', 'клипов')).toBe('клип');
    });

    it("handles 'few' (2-4, 22-24...)", () => {
      expect(plural(2, 'клип', 'клипа', 'клипов')).toBe('клипа');
      expect(plural(3, 'клип', 'клипа', 'клипов')).toBe('клипа');
      expect(plural(4, 'клип', 'клипа', 'клипов')).toBe('клипа');
      expect(plural(22, 'клип', 'клипа', 'клипов')).toBe('клипа');
    });

    it("handles 'many' (5-20, 25-30...)", () => {
      expect(plural(5, 'клип', 'клипа', 'клипов')).toBe('клипов');
      expect(plural(10, 'клип', 'клипа', 'клипов')).toBe('клипов');
      expect(plural(11, 'клип', 'клипа', 'клипов')).toBe('клипов');
      expect(plural(12, 'клип', 'клипа', 'клипов')).toBe('клипов');
      expect(plural(25, 'клип', 'клипа', 'клипов')).toBe('клипов');
    });

    it('uses absolute value', () => {
      expect(plural(-1, 'клип', 'клипа', 'клипов')).toBe('клип');
      expect(plural(-2, 'клип', 'клипа', 'клипов')).toBe('клипа');
    });
  });

  describe('basename', () => {
    it('extracts filename from path', () => {
      expect(basename('/path/to/file.mp4')).toBe('file.mp4');
      expect(basename('C:\\path\\to\\file.mov')).toBe('file.mov');
      expect(basename('file.mp4')).toBe('file.mp4');
      expect(basename('')).toBe('');
    });

    it('handles trailing slashes', () => {
      // basename returns the full path for trailing slashes (no filename part)
      expect(basename('/path/to/')).toBe('/path/to/');
    });
  });

  describe('fmtTime', () => {
    it('formats as MM:SS.d (tenths)', () => {
      expect(fmtTime(0)).toBe('00:00.0');
      expect(fmtTime(5)).toBe('00:05.0');
      expect(fmtTime(5.3)).toBe('00:05.3');
      expect(fmtTime(65)).toBe('01:05.0');
      expect(fmtTime(65.7)).toBe('01:05.7');
      expect(fmtTime(3600)).toBe('60:00.0');
    });

    it('clamps negative to 0', () => {
      expect(fmtTime(-1)).toBe('00:00.0');
    });
  });

  describe('momentRange', () => {
    it('formats start – end', () => {
      expect(momentRange(0, 10)).toBe('00:00.0 – 00:10.0');
      expect(momentRange(5.5, 15.2)).toBe('00:05.5 – 00:15.2');
    });
  });

  describe('resampleWaveform', () => {
    it('returns default array for empty wave', () => {
      const r = resampleWaveform([], 64);
      expect(r).toHaveLength(64);
      expect(r.every(v => v === 12)).toBe(true);
    });

    it('resamples to target bins', () => {
      const wave = Array.from({ length: 720 }, (_, i) => (i % 10) * 10);
      const r = resampleWaveform(wave, 64);
      expect(r).toHaveLength(64);
    });

    it('preserves peaks (max pooling)', () => {
      const wave = [4, 4, 4, 4, 100, 4, 4]; // one peak
      const r = resampleWaveform(wave, 2); // minimum 8 bins
      // With 8 bins and 7 elements: peak 100 at index 4 maps to bin 5
      expect(r).toHaveLength(8);
      expect(r[5]).toBe(100); // peak preserved in bin 5
    });

    it('clamps output to 4..100', () => {
      const wave = [0, 0, 200, 0];
      const r = resampleWaveform(wave, 2);
      expect(r[0]).toBeGreaterThanOrEqual(4);
      expect(r[1]).toBeLessThanOrEqual(100);
    });

    it('minimum 8 bins', () => {
      const wave = [10, 20, 30];
      const r = resampleWaveform(wave, 2);
      expect(r).toHaveLength(8);
    });
  });
});
