import { describe, expect, it } from 'vitest';

import {
  DEFAULT_STATE,
  applyPreset,
  batchSchedule,
  bocutExportOptions,
  getBocut,
  normalizeRegion,
  savePreset,
  setTimedBanner,
  setWebcam,
} from './bocut';

describe('bocut: сплит вебки', () => {
  it('нормализует выделение мышью в любую сторону', () => {
    const r = normalizeRegion({ x: 0.9, y: 0.8 }, { x: 0.6, y: 0.5 });
    expect(r).toEqual({ x: 0.6, y: 0.5, w: 0.3, h: 0.3 });
    const tiny = normalizeRegion({ x: 0.5, y: 0.5 }, { x: 0.5, y: 0.5 });
    expect(tiny.w).toBeGreaterThanOrEqual(0.02);
  });

  it('отдаёт регион вебки в экспорт только для композиции webcam', () => {
    setWebcam({ region: { x: 0.7, y: 0.65, w: 0.28, h: 0.33 }, camPct: 40, retention: true });
    const cam = bocutExportOptions('webcam');
    expect(cam.webcam).toMatchObject({ x: 0.7, camPct: 40, retention: true });
    expect(bocutExportOptions('dual').webcam).toBeNull();
  });

  it('сохраняет и применяет пресет стримера', () => {
    setWebcam({ region: { x: 0.1, y: 0.1, w: 0.2, h: 0.2 }, camPct: 30, camTop: false });
    savePreset('  shroud ');
    setWebcam({ region: null });
    applyPreset('shroud');
    expect(getBocut().webcam.region).toEqual({ x: 0.1, y: 0.1, w: 0.2, h: 0.2 });
    expect(getBocut().webcam.camTop).toBe(false);
    expect(getBocut().webcam.method).toBe('preset');
  });
});

describe('bocut: баннер и автопостинг', () => {
  it('баннер уходит в экспорт только включённым и с файлом', () => {
    expect(bocutExportOptions('clean').timedBanner).toBeNull();
    setTimedBanner({ enabled: true, path: '/tmp/promo.webm', keyMode: 'green' });
    expect(bocutExportOptions('clean').timedBanner).toMatchObject({
      path: '/tmp/promo.webm',
      keyMode: 'green',
    });
    setTimedBanner({ ...DEFAULT_STATE.timedBanner });
  });

  it('пакетная отложка идёт с заданным интервалом', () => {
    const first = new Date('2027-01-01T10:00:00Z');
    const slots = batchSchedule(first, 3, 90);
    expect(slots).toEqual([
      '2027-01-01T10:00:00.000Z',
      '2027-01-01T11:30:00.000Z',
      '2027-01-01T13:00:00.000Z',
    ]);
  });
});
