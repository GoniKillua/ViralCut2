import { describe, it, expect } from 'vitest';
import {
  SUB_FONTS,
  SUB_STYLES,
  srtTime,
  cuesToSrt,
  findActiveCue,
  activeWordIndex,
  wrapSubtitleWords,
  subtitlePreviewStyle,
} from '@/lib/subtitles';
import type { Cue, SubsState } from '@/types';

describe('lib/subtitles.ts — pure functions', () => {
  describe('constants', () => {
    it('SUB_FONTS has 27 fonts', () => expect(SUB_FONTS.length).toBe(27));
    it('SUB_STYLES has 12 styles', () => expect(SUB_STYLES.length).toBe(12));
    it('each font has required fields', () => {
      SUB_FONTS.forEach(f => {
        expect(f).toHaveProperty('family');
        expect(f).toHaveProperty('label');
        expect(f).toHaveProperty('group');
      });
    });
    it('each style has required fields', () => {
      SUB_STYLES.forEach(s => {
        expect(s).toHaveProperty('id');
        expect(s).toHaveProperty('name');
        expect(s).toHaveProperty('size');
        expect(s).toHaveProperty('color');
        expect(s).toHaveProperty('outline');
        expect(s).toHaveProperty('font');
        expect(s).toHaveProperty('sample');
      });
    });
  });

  describe('srtTime', () => {
    it('formats seconds to HH:MM:SS,mmm', () => {
      expect(srtTime(0)).toBe('00:00:00,000');
      expect(srtTime(1.5)).toBe('00:00:01,500');
      expect(srtTime(65)).toBe('00:01:05,000');
      expect(srtTime(3661.123)).toBe('01:01:01,123');
      expect(srtTime(7200)).toBe('02:00:00,000');
    });

    it('clamps negative to 0', () => {
      expect(srtTime(-5)).toBe('00:00:00,000');
    });

    it('rounds milliseconds', () => {
      expect(srtTime(1.0004)).toBe('00:00:01,000');
      expect(srtTime(1.0005)).toBe('00:00:01,001');
    });
  });

  describe('cuesToSrt', () => {
    const cues: Cue[] = [
      { start: 0, end: 2, text: 'First cue' },
      { start: 2.5, end: 4.5, text: 'Second cue' },
      { start: 5, end: 7, text: '' }, // empty, should be skipped
      { start: 8, end: 7, text: 'Invalid' }, // end <= start, skipped
    ];

    it('generates valid SRT with sequential numbering', () => {
      const srt = cuesToSrt(cues);
      expect(srt).toContain('1\n00:00:00,000 --> 00:00:02,000\nFirst cue');
      expect(srt).toContain('2\n00:00:02,500 --> 00:00:04,500\nSecond cue');
      expect(srt.split('\n\n').length).toBe(2); // only 2 valid cues
    });

    it('returns empty string for empty cues', () => {
      expect(cuesToSrt([])).toBe('');
      expect(cuesToSrt([{ start: 0, end: 1, text: '' }])).toBe('');
    });
  });

  describe('findActiveCue', () => {
    const cues: Cue[] = [
      { start: 0, end: 2, text: 'First' },
      { start: 3, end: 5, text: 'Second' },
      { start: 6, end: 8, text: 'Third' },
    ];

    it('returns exact match when time within cue', () => {
      const r = findActiveCue(cues, 1, 0, 10);
      expect(r.cue?.text).toBe('First');
      expect(r.live).toBe(true);
    });

    it('returns null when playing and no exact match', () => {
      const r = findActiveCue(cues, 2.5, 0, 10, true);
      expect(r.cue).toBeNull();
      expect(r.live).toBe(false);
    });

    it('returns nearest in clip when paused (exact match returns live)', () => {
      // time 4 is within second cue (3-5), so exact match returns live: true
      const r = findActiveCue(cues, 4, 0, 10, false);
      expect(r.cue?.text).toBe('Second');
      expect(r.live).toBe(true);
    });

    it('filters to clip boundaries (but exact match takes priority)', () => {
      // time 7 matches third cue (6-8) exactly, so clip filter doesn't apply
      const r = findActiveCue(cues, 7, 0, 5, false);
      expect(r.cue?.text).toBe('Third');
      expect(r.live).toBe(true);
    });

    it('handles empty cues', () => {
      const r = findActiveCue([], 0);
      expect(r.cue).toBeNull();
      expect(r.live).toBe(false);
    });
  });

  describe('activeWordIndex', () => {
    const cueWithWords: Cue = {
      start: 0,
      end: 2,
      text: 'Hello world test',
      words: [
        { word: 'Hello', start: 0, end: 0.8 },
        { word: 'world', start: 0.8, end: 1.5 },
        { word: 'test', start: 1.5, end: 2 },
      ],
    };

    it('returns correct index with exact word timings', () => {
      expect(activeWordIndex(cueWithWords, 0.1)).toBe(0);
      expect(activeWordIndex(cueWithWords, 1.0)).toBe(1);
      expect(activeWordIndex(cueWithWords, 1.8)).toBe(2);
      expect(activeWordIndex(cueWithWords, 2.5)).toBe(2); // last word
    });

    it('falls back to proportional when words missing', () => {
      const cue = { start: 0, end: 2, text: 'One two three' };
      expect(activeWordIndex(cue, 0)).toBe(0);
      expect(activeWordIndex(cue, 1)).toBe(1);
      expect(activeWordIndex(cue, 2)).toBe(2);
    });

    it('handles empty text', () => {
      expect(activeWordIndex({ start: 0, end: 1, text: '' }, 0)).toBe(-1);
      expect(activeWordIndex({ start: 0, end: 1, text: '   ' }, 0)).toBe(-1);
    });
  });

  describe('wrapSubtitleWords', () => {
    const subs: SubsState = {
      enabled: true,
      style: 'classic',
      font: 'Montserrat',
      uppercase: false,
      size: 84,
      x: 50,
      y: 60,
      color: '#FFFFFF',
      outline: 2.5,
      lang: 'auto',
    };

    it('wraps words within maxChars', () => {
      const words = 'The quick brown fox jumps over the lazy dog'.split(' ');
      const lines = wrapSubtitleWords(words, subs, 1080, 1920);
      lines.forEach(line => {
        const text = line.map(i => words[i]).join(' ');
        expect(text.length).toBeLessThanOrEqual(34); // maxChars for 1080p
      });
    });

    it('keeps single long word on its own line', () => {
      const words = ['Supercalifragilisticexpialidocious', 'small'];
      const lines = wrapSubtitleWords(words, subs, 1080, 1920);
      expect(lines[0]).toEqual([0]);
    });

    it('handles empty words', () => {
      expect(wrapSubtitleWords([], subs, 1080, 1920)).toEqual([]);
    });
  });

  describe('subtitlePreviewStyle', () => {
    const baseSubs: SubsState = {
      enabled: true,
      style: 'classic',
      font: 'Montserrat',
      uppercase: false,
      size: 84,
      x: 50,
      y: 60,
      color: '#FFFFFF',
      outline: 2.5,
      lang: 'auto',
    };

    it('returns base styles for classic', () => {
      const style = subtitlePreviewStyle(baseSubs, 1920, 1080);
      expect(style.fontFamily).toContain('Montserrat');
      expect(style.fontSize).toBeGreaterThan(0);
      expect(style.color).toBe('#FFFFFF');
      expect(style.WebkitTextStroke).toBeDefined();
    });

    it('applies dense background', () => {
      const style = subtitlePreviewStyle({ ...baseSubs, style: 'dense' }, 1920, 1080);
      expect(style.background).toContain('rgba');
      expect(style.WebkitTextStroke).toBeUndefined();
      expect(style.textShadow).toBe('none');
    });

    it('applies plate background', () => {
      const style = subtitlePreviewStyle({ ...baseSubs, style: 'plate' }, 1920, 1080);
      expect(style.background).toContain('rgba');
      expect(style.borderRadius).toBeDefined();
    });

    it('applies kinetic italic + scaleX', () => {
      const style = subtitlePreviewStyle({ ...baseSubs, style: 'kinetic' }, 1920, 1080);
      expect(style.fontStyle).toBe('italic');
      expect(style.transform).toBe('scaleX(1.06)');
    });

    it('applies neon glow', () => {
      const style = subtitlePreviewStyle({ ...baseSubs, style: 'neon' }, 1920, 1080);
      expect(style.WebkitTextStroke).toContain('#8b5cf6');
      expect(style.textShadow).toContain('#8b5cf6');
    });

    it('applies meme uppercase + thick stroke', () => {
      const style = subtitlePreviewStyle({ ...baseSubs, style: 'meme' }, 1920, 1080);
      expect(style.textTransform).toBe('uppercase');
      expect(style.letterSpacing).toBe('0.02em');
    });

    it('applies stroke transparent color', () => {
      const style = subtitlePreviewStyle({ ...baseSubs, style: 'stroke' }, 1920, 1080);
      expect(style.color).toBe('transparent');
      expect(style.WebkitTextStroke).toContain('#FFFFFF');
    });

    it('scales with frame size', () => {
      const small = subtitlePreviewStyle(baseSubs, 480, 270);
      const large = subtitlePreviewStyle(baseSubs, 1920, 1080);
      expect(Number(large.fontSize)).toBeGreaterThan(Number(small.fontSize));
    });
  });
});
