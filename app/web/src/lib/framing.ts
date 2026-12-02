import type { BannerState, CropState, Format, HookState, SubsState } from '@/types';

export type FacePoint = {
  t: number;
  xPercent: number;
  detected: boolean;
};

export type FaceTrajSnapshot = {
  clipId: number;
  scanKey: string;
  points: FacePoint[];
  avgXPercent: number;
  faceCoveragePct: number;
  maxSpeedPctPerSec: number;
  jumps: number;
  available: boolean;
};

/** Проверяет, содержит ли скан лица реальные точки слежения для текущего клипа. */
export function hasUsableFaceTrajectory(
  crop: Pick<CropState, 'track'>,
  isBlur: boolean,
  faceTraj: FaceTrajSnapshot | null,
  targetClipId: number | null
): faceTraj is FaceTrajSnapshot {
  return Boolean(
    crop.track &&
    !isBlur &&
    faceTraj &&
    targetClipId !== null &&
    faceTraj.clipId === targetClipId &&
    faceTraj.available &&
    faceTraj.faceCoveragePct > 0 &&
    faceTraj.points.length > 0
  );
}

/**
 * Вычисляет живой горизонтальный центр кропа X (0..100%) в момент `clipElapsed`:
 * - если авто-трекинг выключен, включён Blur или лицо в клипе не обнаружено — возвращает `crop.panX`;
 * - иначе кусочно-линейно интерполирует траекторию (1:1 с `ffmpeg_crop_x_expr` в `facecrop.rs`).
 */
export function interpolateFaceCropX(
  crop: Pick<CropState, 'track' | 'panX'>,
  isBlur: boolean,
  faceTraj: FaceTrajSnapshot | null,
  targetClipId: number | null,
  clipElapsed: number
): number {
  if (!hasUsableFaceTrajectory(crop, isBlur, faceTraj, targetClipId)) {
    return crop.panX;
  }
  const pts = faceTraj.points;
  if (pts.length === 1 || clipElapsed <= pts[0].t) return pts[0].xPercent;
  const last = pts[pts.length - 1];
  if (clipElapsed >= last.t) return last.xPercent;
  for (let i = 0; i < pts.length - 1; i += 1) {
    const a = pts[i];
    const b = pts[i + 1];
    if (clipElapsed >= a.t && clipElapsed <= b.t) {
      const span = Math.max(0.001, b.t - a.t);
      const ratio = (clipElapsed - a.t) / span;
      return a.xPercent + (b.xPercent - a.xPercent) * ratio;
    }
  }
  return faceTraj.avgXPercent;
}

/**
 * Геометрия внутреннего контейнера зума и сдвига X/Y:
 * даёт попиксельное тождество с FFmpeg `scale=W*z:H*z:force_original_aspect_ratio=increase,crop=W:H:(iw-W)*rx:(ih-H)*ry`
 * на любых пропорциях исходника и целевого слота.
 */
export function computeCropZoomBox(
  cropX = 50,
  cropY = 50,
  cropZoom = 100,
  isBlur = false
): {
  safeCropX: number;
  safeCropY: number;
  zoomFactor: number;
  leftPct: number;
  topPct: number;
  widthPct: number;
  heightPct: number;
  objectPosition: string;
} {
  const safeCropX = Math.max(0, Math.min(100, Number.isFinite(cropX) ? cropX : 50));
  const safeCropY = Math.max(0, Math.min(100, Number.isFinite(cropY) ? cropY : 50));
  const zoomFactor = isBlur
    ? 1
    : Math.max(
        1,
        Math.min(2.5, (Number.isFinite(cropZoom) && cropZoom > 0 ? cropZoom : 100) / 100)
      );
  const rx = safeCropX / 100;
  const ry = safeCropY / 100;
  return {
    safeCropX,
    safeCropY,
    zoomFactor,
    leftPct: -rx * (zoomFactor - 1) * 100,
    topPct: -ry * (zoomFactor - 1) * 100,
    widthPct: zoomFactor * 100,
    heightPct: zoomFactor * 100,
    objectPosition: isBlur ? 'center center' : `${safeCropX}% ${safeCropY}%`,
  };
}

/** Определяет, какие включённые слои попадают в опасные зоны TikTok/Reels (сверху < 10%, снизу > 66%). */
export function detectDangerZoneLayers(
  format: Format,
  subs: Pick<SubsState, 'enabled' | 'y'>,
  hookConfig: Pick<HookState, 'enabled' | 'y'>,
  banner: Pick<BannerState, 'enabled' | 'y'> | null
): string[] {
  if (format !== '9:16') return [];
  const layers: string[] = [];
  if (subs.enabled && (subs.y < 10 || subs.y > 66)) layers.push('субтитры');
  if (hookConfig.enabled && (hookConfig.y < 10 || hookConfig.y > 66)) layers.push('заголовок-хук');
  if (banner?.enabled && (banner.y < 10 || banner.y > 66)) layers.push('баннер');
  return layers;
}

/** Проверяет видимость плашки заголовка-хука с учётом ускорения клипа `speed` (1:1 с выходным MP4). */
export function isHookVisibleAtTime(
  enabled: boolean,
  hookText: string,
  playing: boolean,
  clipElapsed: number,
  speed: number,
  hookDuration: number
): boolean {
  if (!enabled || !hookText.trim()) return false;
  if (!playing) return true;
  const outElapsed = Math.max(0, clipElapsed) / Math.max(0.8, speed || 1);
  return outElapsed <= hookDuration;
}
