import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';

import { computeCropZoomBox } from '@/lib/framing';
import { invoke, isTauri } from '@/lib/tauri';
import type { Format } from '@/types';

export type CompositionPlayerHandle = {
  play: () => void;
  pause: () => void;
  togglePlay: () => void;
  seek: (seconds: number) => void;
  seekRelative: (delta: number) => void;
  getCurrentTime: () => number;
  isPlaying: () => boolean;
};

type Props = {
  path: string;
  second?: string | null;
  /** Смещение старта второго видео (сек) для анти-дубликата пачки — 1:1 с экспортом. */
  secondOffset?: number;
  layout: 'clean' | 'blur' | 'dual' | 'pip';
  format: Format;
  start?: number;
  end?: number;
  /** Скорость воспроизведения клипа (0.8..=1.5, по умолчанию 1.0). */
  speed?: number;
  /** Путь к фоновой музыке для живого прослушивания микса в превью. */
  musicPath?: string | null;
  /** Громкость фоновой музыки 0..100 %. */
  musicVolume?: number;
  /** Включён ли Auto-Ducking под речь. */
  musicDucking?: boolean;
  /** Идёт ли прямо сейчас активная реплика спикера (для живого приглушения музыки). */
  duckNow?: boolean;
  /** Горизонтальный центр кропа в процентах (0 = левый край, 50 = центр, 100 = правый). */
  cropX?: number;
  /** Вертикальный центр кропа в процентах (0 = верх, 50 = центр, 100 = низ). */
  cropY?: number;
  /** Масштаб (зум) кадра в процентах (100..250, по умолчанию 100). */
  cropZoom?: number;
  /** Показывать ли встроенные нативные контролы <video>. */
  showControls?: boolean;
  /** Зацикливать отрезок start..end. */
  loop?: boolean;
  /** Активна ли текущая вкладка: неактивные вкладки не держат декодер WKWebView. */
  active?: boolean;
  className?: string;
  onTime?: (seconds: number) => void;
  onPlayingChange?: (playing: boolean) => void;
  /** Клик по пустому слоту второго видео (в режимах 50/50 и PiP). */
  onPickSecond?: () => void;
  codec?: string | null;
};

const posterCache = new Map<string, string>();

export function normalizeMediaPath(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('file://localhost')) {
    try {
      return decodeURIComponent(trimmed.slice('file://localhost'.length));
    } catch {
      return trimmed.slice('file://localhost'.length);
    }
  }
  if (trimmed.startsWith('file://')) {
    const rest = trimmed.slice('file://'.length);
    try {
      return decodeURIComponent(rest);
    } catch {
      return rest;
    }
  }
  return trimmed;
}

function needsImmediateProxy(path: string, codec?: string | null): boolean {
  const ext = path.split('.').pop()?.toLowerCase() ?? '';
  if (ext && !['mp4', 'm4v', 'mov'].includes(ext)) {
    return true;
  }
  if (codec && !['h264', 'hevc', 'avc1'].includes(codec.toLowerCase())) {
    return true;
  }
  return false;
}

type PreviewMediaResponse = {
  url: string;
  offset: number;
  proxied: boolean;
};

type PlayableMedia = {
  url: string | null;
  offset: number;
  poster: string | null;
  loadingProxy: boolean;
  error: string | null;
  triggerProxyFallback: () => void;
};

/**
 * Подготавливает видео для WKWebView / WebView2 через `prepare_preview`:
 * 1) мгновенно достаёт JPEG-кадр (`poster`), чтобы никогда не было пустого экрана;
 * 2) отдаёт прямой локальный HTTP Range URL для MP4/MOV H.264;
 * 3) для MKV/TS/HEVC `hev1` делает секундную перепаковку (`-c:v copy`) без потери качества;
 * 4) для длинных VP9/AV1 клипов готовит короткий прокси ТОЛЬКО выбранного отрезка за 1–2 с (`offset`),
 *    а прогресс транслирует в глобальную строку процессов.
 */
function usePlayableMedia(
  rawPath: string | null | undefined,
  codecHint: string | null | undefined,
  previewTime: number,
  clipStart: number,
  clipEnd: number | undefined,
  enabled: boolean
): PlayableMedia {
  const path = normalizeMediaPath(rawPath);
  const [url, setUrl] = useState<string | null>(null);
  const [offset, setOffset] = useState<number>(0);
  const [poster, setPoster] = useState<string | null>(() => {
    if (!path) return null;
    return posterCache.get(`${path}@${Math.round(previewTime)}`) ?? null;
  });
  const [forceProxy, setForceProxy] = useState(false);
  const [loadingProxy, setLoadingProxy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const clipDuration = clipEnd !== undefined ? Math.max(0.5, clipEnd - clipStart) : null;
  const clipWindowKey =
    clipDuration !== null
      ? `${Math.round(clipStart * 10)}:${Math.round(clipDuration * 10)}`
      : 'full';

  useEffect(() => {
    setForceProxy(false);
    setError(null);
    setUrl(null);
    setOffset(0);
  }, [path]);

  /* Мгновенный JPEG-постер через ffmpeg: виден сразу до старта воспроизведения. */
  useEffect(() => {
    if (!enabled || !path || !isTauri()) {
      if (!path) setPoster(null);
      return;
    }
    const cacheKey = `${path}@${Math.round(previewTime)}`;
    const cached = posterCache.get(cacheKey);
    if (cached) {
      setPoster(cached);
      return;
    }
    let alive = true;
    void invoke<string>('preview_frame', { path, time: Math.max(0, previewTime) })
      .then(data => {
        if (!alive || !data) return;
        if (posterCache.size > 60) posterCache.clear();
        posterCache.set(cacheKey, data);
        setPoster(data);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [enabled, path, previewTime]);

  /* Основной URL, мгновенный ремукс или быстрый прокси отрезка. */
  useEffect(() => {
    if (!enabled || !path || !isTauri()) {
      setUrl(null);
      setOffset(0);
      setLoadingProxy(false);
      return;
    }
    let alive = true;
    const likelyNeedsWork = forceProxy || needsImmediateProxy(path, codecHint);
    if (likelyNeedsWork) {
      setLoadingProxy(true);
    }
    setError(null);

    void invoke<PreviewMediaResponse>('prepare_preview', {
      path,
      start: clipDuration !== null ? Math.max(0, clipStart) : 0,
      duration: clipDuration,
      forceTranscode: forceProxy,
    })
      .then(res => {
        if (!alive) return;
        setLoadingProxy(false);
        if (res?.url) {
          setOffset(Number.isFinite(res.offset) ? res.offset : 0);
          setUrl(prev => (prev === res.url ? prev : res.url));
          if (res.proxied) {
            void invoke('qa_dump', {
              name: 'proxy',
              body: JSON.stringify({ ready: true, url: res.url, offset: res.offset }),
            }).catch(() => null);
          }
        } else {
          setError('Не удалось подготовить предпросмотр видео');
        }
      })
      .catch(err => {
        if (!alive) return;
        setLoadingProxy(false);
        setError(err instanceof Error ? err.message : String(err));
      });

    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, path, codecHint, forceProxy, clipWindowKey]);

  const triggerProxyFallback = useCallback(() => {
    if (!forceProxy) {
      setUrl(null);
      setOffset(0);
      setForceProxy(true);
    } else {
      setError('Формат видео не декодируется плеером (экспорт всё равно сработает)');
    }
  }, [forceProxy]);

  return { url, offset, poster, loadingProxy, error, triggerProxyFallback };
}

export const CompositionPlayer = forwardRef<CompositionPlayerHandle, Props>(
  function CompositionPlayer(
    {
      path,
      second,
      secondOffset = 0,
      layout,
      format,
      start = 0,
      end,
      speed = 1.0,
      musicPath = null,
      musicVolume = 22,
      musicDucking = true,
      duckNow = false,
      cropX = 50,
      cropY = 50,
      cropZoom = 100,
      showControls = false,
      loop = true,
      active = true,
      className,
      onTime,
      onPlayingChange,
      onPickSecond,
      codec,
    },
    ref
  ) {
    const mainRef = useRef<HTMLVideoElement | null>(null);
    const blurRef = useRef<HTMLVideoElement | null>(null);
    const secondRef = useRef<HTMLVideoElement | null>(null);
    const musicAudioRef = useRef<HTMLAudioElement | null>(null);
    const safeSpeed = Math.max(0.8, Math.min(1.5, Number(speed) || 1.0));
    const musicUrl = useMediaUrl(active && musicPath ? musicPath : null);

    const mainMedia = usePlayableMedia(path, codec, start + 0.3, start, end, active);
    const wantSecondSlot = layout === 'dual' || layout === 'pip';
    const secondMedia = usePlayableMedia(
      second ?? null,
      null,
      Math.max(0.5, secondOffset + 0.5),
      0,
      undefined,
      active && wantSecondSlot && Boolean(second)
    );

    const offset = mainMedia.offset;
    const localStart = Math.max(0, start - offset);
    const localEnd = end !== undefined ? Math.max(localStart + 0.1, end - offset) : undefined;

    const clampSourceTarget = useCallback(
      (sourceSec: number) => {
        const main = mainRef.current;
        const upper =
          end !== undefined
            ? end
            : main && Number.isFinite(main.duration)
              ? main.duration + offset
              : Infinity;
        return Math.max(start, Math.min(upper, Math.max(offset, sourceSec)));
      },
      [start, end, offset]
    );

    useImperativeHandle(
      ref,
      () => ({
        play: () => {
          const main = mainRef.current;
          if (!main) return;
          if (
            main.readyState >= 1 &&
            localEnd !== undefined &&
            (main.currentTime < localStart - 0.05 || main.currentTime >= localEnd - 0.05)
          ) {
            main.currentTime = localStart;
          }
          void main.play().catch(() => {});
        },
        pause: () => {
          mainRef.current?.pause();
          blurRef.current?.pause();
          secondRef.current?.pause();
          musicAudioRef.current?.pause();
        },
        togglePlay: () => {
          const main = mainRef.current;
          if (!main) return;
          if (main.paused) {
            if (
              main.readyState >= 1 &&
              localEnd !== undefined &&
              (main.currentTime < localStart - 0.05 || main.currentTime >= localEnd - 0.05)
            ) {
              main.currentTime = localStart;
            }
            void main.play().catch(() => {});
          } else {
            main.pause();
            blurRef.current?.pause();
            secondRef.current?.pause();
            musicAudioRef.current?.pause();
          }
        },
        seek: (seconds: number) => {
          const main = mainRef.current;
          if (!main) return;
          const targetSource = clampSourceTarget(seconds);
          if (main.readyState >= 1) {
            main.currentTime = Math.max(0, targetSource - offset);
          }
          onTime?.(targetSource);
        },
        seekRelative: (delta: number) => {
          const main = mainRef.current;
          if (!main) return;
          const baseSource = (main.readyState >= 1 ? main.currentTime : localStart) + offset;
          const targetSource = clampSourceTarget(baseSource + delta);
          if (main.readyState >= 1) {
            main.currentTime = Math.max(0, targetSource - offset);
          }
          onTime?.(targetSource);
        },
        getCurrentTime: () => (mainRef.current?.currentTime ?? localStart) + offset,
        isPlaying: () => Boolean(mainRef.current && !mainRef.current.paused),
      }),
      [localStart, localEnd, offset, clampSourceTarget, onTime]
    );

    /* При смене активного клипа переводим уже загруженный <video> на новый localStart. */
    useEffect(() => {
      const main = mainRef.current;
      if (!main || main.readyState < 1) return;
      if (Math.abs(main.currentTime - localStart) > 0.05) {
        main.currentTime = localStart;
        onTime?.(localStart + offset);
      }
      // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [mainMedia.url, localStart, localEnd, offset]);

    /* Синхронизация скорости воспроизведения и живого Auto-Ducking громкости музыки. */
    useEffect(() => {
      if (mainRef.current) mainRef.current.playbackRate = safeSpeed;
      if (blurRef.current) blurRef.current.playbackRate = safeSpeed;
      if (secondRef.current) secondRef.current.playbackRate = safeSpeed;
    }, [safeSpeed, mainMedia.url, secondMedia.url, layout]);

    useEffect(() => {
      const audio = musicAudioRef.current;
      if (!audio) return;
      const baseVol = Math.max(0, Math.min(1, (Number(musicVolume) || 0) / 100));
      const duckFactor = musicDucking && duckNow ? 0.36 : 1.0;
      audio.volume = Math.max(0, Math.min(1, baseVol * duckFactor));
    }, [musicVolume, musicDucking, duckNow, musicUrl]);

    /* Синхронизация основного и второго видео + плавный rAF-тикер. */
    useEffect(() => {
      if (!active) return;
      const main = mainRef.current;
      if (!main) return;

      let rafId = 0;

      const syncSecond = () => {
        const blurEl = blurRef.current;
        if (
          blurEl &&
          blurEl.readyState >= 1 &&
          Math.abs(blurEl.currentTime - main.currentTime) > 0.25
        ) {
          blurEl.currentTime = main.currentTime;
        }
        const extra = secondRef.current;
        if (!extra || extra.readyState < 1) return;
        const duration = extra.duration || 0;
        if (!duration || !Number.isFinite(duration)) return;
        const elapsed = Math.max(0, main.currentTime - localStart);
        const target = (Math.max(0, secondOffset - secondMedia.offset) + elapsed) % duration;
        if (Math.abs(extra.currentTime - target) > 0.3) {
          extra.currentTime = target;
        }
      };

      const tick = () => {
        if (!main || main.paused) {
          rafId = 0;
          return;
        }
        if (localEnd !== undefined && main.currentTime >= localEnd - 0.03) {
          if (loop) {
            main.currentTime = localStart;
          } else {
            main.pause();
            main.currentTime = localEnd;
          }
        }
        onTime?.(main.currentTime + offset);
        syncSecond();
        rafId = window.requestAnimationFrame(tick);
      };

      const onLoaded = () => {
        if (Math.abs(main.currentTime - localStart) > 0.05) {
          main.currentTime = localStart;
        }
        onTime?.(main.currentTime + offset);
        syncSecond();
      };
      const onTimeUpdate = () => {
        if (localEnd !== undefined && main.currentTime >= localEnd - 0.03) {
          if (loop) {
            main.currentTime = localStart;
          } else {
            main.pause();
          }
        } else if (main.currentTime < localStart - 0.05 && main.readyState >= 1) {
          main.currentTime = localStart;
        }
        onTime?.(main.currentTime + offset);
        syncSecond();
      };
      const onPlay = () => {
        onPlayingChange?.(true);
        main.playbackRate = safeSpeed;
        const blurEl = blurRef.current;
        if (blurEl) {
          blurEl.muted = true;
          blurEl.playbackRate = safeSpeed;
          void blurEl.play().catch(() => {});
        }
        const extra = secondRef.current;
        if (extra) {
          extra.muted = true;
          extra.playbackRate = safeSpeed;
          syncSecond();
          void extra.play().catch(() => {});
        }
        const mus = musicAudioRef.current;
        if (mus && musicUrl) {
          void mus.play().catch(() => {});
        }
        if (!rafId) rafId = window.requestAnimationFrame(tick);
      };
      const onPause = () => {
        onPlayingChange?.(false);
        blurRef.current?.pause();
        secondRef.current?.pause();
        musicAudioRef.current?.pause();
        if (rafId) {
          window.cancelAnimationFrame(rafId);
          rafId = 0;
        }
      };
      const onSeek = () => {
        syncSecond();
        onTime?.(main.currentTime + offset);
      };

      main.addEventListener('loadedmetadata', onLoaded);
      main.addEventListener('play', onPlay);
      main.addEventListener('pause', onPause);
      main.addEventListener('seeked', onSeek);
      main.addEventListener('timeupdate', onTimeUpdate);
      syncSecond();
      return () => {
        if (rafId) window.cancelAnimationFrame(rafId);
        main.removeEventListener('loadedmetadata', onLoaded);
        main.removeEventListener('play', onPlay);
        main.removeEventListener('pause', onPause);
        main.removeEventListener('seeked', onSeek);
        main.removeEventListener('timeupdate', onTimeUpdate);
      };
    }, [
      active,
      localEnd,
      localStart,
      loop,
      mainMedia.url,
      musicUrl,
      offset,
      onPlayingChange,
      onTime,
      safeSpeed,
      secondMedia.offset,
      secondMedia.url,
      secondOffset,
    ]);

    /* Не монтируем скрытые <video> на неактивных экранах, чтобы WKWebView не терял слой рендера. */
    if (!active) {
      return null;
    }

    const dual = layout === 'dual';
    const pip = layout === 'pip';
    const isBlur = layout === 'blur';
    const pipSize = pipPercent(format);
    const { safeCropX, safeCropY, leftPct, topPct, widthPct, heightPct, objectPosition } =
      computeCropZoomBox(cropX, cropY, cropZoom, isBlur);

    return (
      <div
        className={className}
        style={{
          position: 'absolute',
          inset: 0,
          width: '100%',
          height: '100%',
          background: '#05060A',
          overflow: 'hidden',
        }}
      >
        {musicUrl ? (
          <audio
            ref={musicAudioRef}
            src={musicUrl}
            loop
            preload="auto"
            onLoadedData={e => {
              if (mainRef.current && !mainRef.current.paused) {
                void e.currentTarget.play().catch(() => {});
              }
            }}
          />
        ) : null}

        {/* Верхнее / основное видео (или весь кадр поверх размытого фона в режиме Blur) */}
        <div
          style={{
            position: 'absolute',
            left: 0,
            right: 0,
            top: 0,
            height: dual ? '50%' : '100%',
            overflow: 'hidden',
            backgroundColor: '#05060A',
          }}
        >
          {isBlur ? (
            mainMedia.url ? (
              <video
                ref={blurRef}
                src={mainMedia.url}
                poster={mainMedia.poster ?? undefined}
                muted
                playsInline
                preload="metadata"
                style={{
                  position: 'absolute',
                  inset: 0,
                  width: '100%',
                  height: '100%',
                  objectFit: 'cover',
                  filter: 'blur(18px) brightness(0.62)',
                  transform: 'scale(1.12)',
                  pointerEvents: 'none',
                }}
              />
            ) : mainMedia.poster ? (
              <div
                style={{
                  position: 'absolute',
                  inset: 0,
                  backgroundImage: `url(${mainMedia.poster})`,
                  backgroundSize: 'cover',
                  backgroundPosition: 'center',
                  filter: 'blur(18px) brightness(0.62)',
                  transform: 'scale(1.12)',
                  pointerEvents: 'none',
                }}
              />
            ) : null
          ) : null}

          {/* Внутренний контейнер зума + панорамирования: даёт 1:1 совпадение с FFmpeg scale+crop на любых пропорциях */}
          <div
            style={{
              position: 'absolute',
              left: `${leftPct}%`,
              top: `${topPct}%`,
              width: `${widthPct}%`,
              height: `${heightPct}%`,
              backgroundImage: !isBlur && mainMedia.poster ? `url(${mainMedia.poster})` : undefined,
              backgroundSize: 'cover',
              backgroundPosition: `${safeCropX}% ${safeCropY}%`,
            }}
          >
            {mainMedia.url ? (
              <video
                ref={mainRef}
                src={mainMedia.url}
                poster={!isBlur ? (mainMedia.poster ?? undefined) : undefined}
                controls={showControls}
                playsInline
                preload="metadata"
                data-video-stage
                data-role="main"
                onLoadedMetadata={e => {
                  const v = e.currentTarget;
                  v.playbackRate = safeSpeed;
                  if (Math.abs(v.currentTime - localStart) > 0.05) {
                    v.currentTime = localStart;
                  }
                }}
                onError={() => {
                  mainMedia.triggerProxyFallback();
                }}
                style={{
                  position: 'relative',
                  zIndex: 1,
                  width: '100%',
                  height: '100%',
                  display: 'block',
                  objectFit: isBlur ? 'contain' : 'cover',
                  objectPosition,
                  backgroundColor: 'transparent',
                }}
              />
            ) : null}
          </div>

          {!mainMedia.url && (!mainMedia.poster || mainMedia.error) ? (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'grid',
                placeItems: 'center',
                padding: 12,
                textAlign: 'center',
                fontSize: 11,
                color: '#C9D1DE',
                background: mainMedia.poster ? 'rgba(5,6,10,0.52)' : '#05060A',
              }}
            >
              {!isTauri()
                ? 'Предпросмотр доступен в приложении'
                : mainMedia.error
                  ? mainMedia.error
                  : mainMedia.loadingProxy
                    ? 'Готовлю быстрый предпросмотр…'
                    : 'Загружаю кадр…'}
            </div>
          ) : null}

          {mainMedia.loadingProxy && mainMedia.url === null ? (
            <div className="poster-note" style={{ zIndex: 5 }}>
              Готовлю быстрый предпросмотр отрезка (см. строку процессов сверху)…
            </div>
          ) : null}
        </div>

        {/* Слот второго видео (50/50 снизу или PiP в углу) */}
        {dual || pip ? (
          <div
            onClick={e => {
              if (!second && onPickSecond) {
                e.stopPropagation();
                onPickSecond();
              }
            }}
            style={
              dual
                ? {
                    position: 'absolute',
                    left: 0,
                    right: 0,
                    bottom: 0,
                    height: '50%',
                    borderTop: '2px solid #0B0C0F',
                    overflow: 'hidden',
                    backgroundColor: '#0B0E14',
                    backgroundImage: secondMedia.poster ? `url(${secondMedia.poster})` : undefined,
                    backgroundSize: 'cover',
                    backgroundPosition: 'center',
                    cursor: !second && onPickSecond ? 'pointer' : undefined,
                    zIndex: 3,
                  }
                : {
                    position: 'absolute',
                    right: '4%',
                    bottom: format === '9:16' ? '18%' : '4%',
                    ...pipSize,
                    borderRadius: 8,
                    border: '1.5px solid rgba(255,255,255,0.28)',
                    boxShadow: '0 10px 28px rgba(0,0,0,0.55)',
                    overflow: 'hidden',
                    backgroundColor: '#0B0E14',
                    backgroundImage: secondMedia.poster ? `url(${secondMedia.poster})` : undefined,
                    backgroundSize: 'cover',
                    backgroundPosition: 'center',
                    cursor: !second && onPickSecond ? 'pointer' : undefined,
                    zIndex: 3,
                  }
            }
          >
            {second ? (
              secondMedia.url ? (
                <video
                  ref={secondRef}
                  src={secondMedia.url}
                  poster={secondMedia.poster ?? undefined}
                  muted
                  loop
                  playsInline
                  preload="metadata"
                  data-video-stage
                  data-role="second"
                  onLoadedData={e => {
                    const main = mainRef.current;
                    if (main && !main.paused) {
                      void e.currentTarget.play().catch(() => {});
                    }
                  }}
                  onError={() => {
                    secondMedia.triggerProxyFallback();
                  }}
                  style={{
                    width: '100%',
                    height: '100%',
                    display: 'block',
                    objectFit: 'cover',
                    backgroundColor: 'transparent',
                  }}
                />
              ) : (
                <div
                  style={{
                    position: 'absolute',
                    inset: 0,
                    display: 'grid',
                    placeItems: 'center',
                    padding: 8,
                    textAlign: 'center',
                    fontSize: 10.5,
                    color: '#C9D1DE',
                    background: secondMedia.poster ? 'rgba(5,6,10,0.45)' : '#0B0E14',
                  }}
                >
                  {secondMedia.loadingProxy
                    ? 'Готовлю 2-е видео…'
                    : secondMedia.error
                      ? secondMedia.error
                      : 'Загружаю 2-е видео…'}
                </div>
              )
            ) : (
              <div
                style={{
                  position: 'absolute',
                  inset: 0,
                  display: 'grid',
                  placeItems: 'center',
                  padding: 12,
                  textAlign: 'center',
                  fontSize: 11,
                  fontWeight: 600,
                  color: '#FFB08E',
                  background: 'rgba(20,24,33,0.92)',
                }}
              >
                + Нажмите, чтобы выбрать 2-е видео
              </div>
            )}
          </div>
        ) : null}
      </div>
    );
  }
);

/** Доля кадра для PiP — совпадает с filter_graph_mode в export.rs. */
function pipPercent(format: Format): { width: string; height: string } {
  switch (format) {
    case '9:16':
      return { width: '33.333%', height: '25%' };
    case '4:5':
      return { width: '33.333%', height: '26.667%' };
    case '1:1':
      return { width: '33.333%', height: '33.333%' };
    case '4:3':
      return { width: '33.333%', height: '44.444%' };
    case '16:9':
      return { width: '25%', height: '25%' };
    case '21:9':
      return { width: '25%', height: '33.333%' };
    case '3:4':
      return { width: '33.333%', height: '25%' };
    case '2:3':
      return { width: '33.333%', height: '22.222%' };
    default:
      return { width: '25%', height: '25%' };
  }
}

export function useMediaUrl(rawPath: string | null): string | null {
  const path = normalizeMediaPath(rawPath);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!path || !isTauri()) {
      setUrl(null);
      return;
    }
    let alive = true;
    void (async () => {
      const value = await invoke<string>('media_url', { path }).catch(() => null);
      if (alive) setUrl(value);
    })();
    return () => {
      alive = false;
    };
  }, [path]);
  return url;
}
