import { useEffect, useRef, useState, type RefObject } from 'react';
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Film,
  Frame,
  Move,
  Pause,
  Play,
  RotateCcw,
  RotateCw,
  Shield,
  Sparkles,
  Volume2,
} from 'lucide-react';

import { CompositionPlayer, type CompositionPlayerHandle } from '@/components/CompositionPlayer';
import { useAssetUrl } from '@/hooks/useAssetUrl';
import { detectDangerZoneLayers, isHookVisibleAtTime } from '@/lib/framing';
import { fmtClock } from '@/lib/format';
import { findActiveCue, subtitlePreviewStyle } from '@/lib/subtitles';
import { cn } from '@/lib/utils';
import { useSession } from '@/state/session';
import type { Cue, Moment, SystemStats } from '@/types';
import type { FormatSpec, TabId } from '../constants';
import { HookBadge, HudRow, LiveCaption } from '../PreviewOverlays';

type DraggingLayer = 'subs' | 'banner' | 'hook' | null;

export function CompositionStage({
  visible,
  compPlayerRef,
  fmtSpec,
  selectedCount,
  active,
  activeSecondOffset,
  activeHookText,
  effectiveCropX,
  time,
  setTime,
  playing,
  setPlaying,
  tab,
  setTab,
  clipCues,
  stats,
  diskUsedPct,
  diskLow,
  activeProcess,
  onOpenEditor,
}: {
  visible: boolean;
  compPlayerRef: RefObject<CompositionPlayerHandle | null>;
  fmtSpec: FormatSpec;
  selectedCount: number;
  active: Moment | null;
  activeSecondOffset: number;
  activeHookText: string;
  effectiveCropX: number;
  time: number;
  setTime: (sec: number) => void;
  playing: boolean;
  setPlaying: (val: boolean) => void;
  tab: TabId;
  setTab: (tab: TabId) => void;
  clipCues: { cue: Cue; index: number }[];
  stats: SystemStats | null;
  diskUsedPct: number;
  diskLow: boolean;
  activeProcess: { label: string; message: string; percent: number } | null;
  onOpenEditor: () => void;
}) {
  const s = useSession();
  const frameRef = useRef<HTMLDivElement | null>(null);
  const clipTlRef = useRef<HTMLDivElement | null>(null);
  const [draggingLayer, setDraggingLayer] = useState<DraggingLayer>(null);
  const [scrubbingClip, setScrubbingClip] = useState(false);

  const [frameW, frameH] = fmtSpec.preview;
  const bannerUrl = useAssetUrl(s.banner?.path ?? null);
  const bannerScale = s.banner?.scale ?? 40;

  const clipStart = active?.start ?? 0;
  const clipDur = active?.duration ?? s.source?.info.duration ?? 0;
  const clipElapsed = Math.max(0, Math.min(clipDur, time - clipStart));
  const playheadPct = clipDur > 0 ? Math.min(100, Math.max(0, (clipElapsed / clipDur) * 100)) : 0;

  /* Свободное перетаскивание субтитров, хука и баннера мышкой прямо по видеокадру. */
  useEffect(() => {
    if (!draggingLayer) return;
    const onMove = (e: PointerEvent) => {
      const rect = frameRef.current?.getBoundingClientRect();
      if (!rect || !rect.width || !rect.height) return;
      let x = ((e.clientX - rect.left) / rect.width) * 100;
      let y = ((e.clientY - rect.top) / rect.height) * 100;
      x = Math.max(5, Math.min(95, Math.round(x * 10) / 10));
      y = Math.max(5, Math.min(95, Math.round(y * 10) / 10));
      if (Math.abs(x - 50) < 2.2) x = 50;
      if (draggingLayer === 'subs') {
        s.patchSubs({ x, y });
      } else if (draggingLayer === 'banner') {
        s.patchBanner({ x, y });
      } else if (draggingLayer === 'hook') {
        s.patchHookConfig({ y: Math.max(8, Math.min(92, y)) });
      }
    };
    const onUp = () => setDraggingLayer(null);
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
  }, [draggingLayer, s]);

  /* Перемотка клипа на мини-таймлайне композиции. */
  useEffect(() => {
    if (!scrubbingClip || !active) return;
    const onMove = (e: PointerEvent) => {
      const rect = clipTlRef.current?.getBoundingClientRect();
      if (!rect || !rect.width) return;
      const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
      const target = active.start + ratio * active.duration;
      compPlayerRef.current?.seek(target);
      setTime(target);
    };
    const onUp = () => setScrubbingClip(false);
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
  }, [scrubbingClip, active, compPlayerRef, setTime]);

  const { cue: previewCue, live: isLiveCue } = findActiveCue(
    s.cues,
    time,
    active?.start,
    active?.end,
    playing
  );
  const subCss = subtitlePreviewStyle(s.subs, frameH, frameW);
  const dangerLayers = detectDangerZoneLayers(s.format, s.subs, s.hookConfig, s.banner);
  const showHook = isHookVisibleAtTime(
    s.hookConfig.enabled,
    activeHookText,
    playing,
    clipElapsed,
    s.speed,
    s.hookConfig.duration
  );

  return (
    <main className="stage" style={{ display: visible ? 'flex' : 'none' }}>
      <div className="stagebar">
        <div className="pill">
          <Frame size={13} />
          <b>{s.format}</b> · {fmtSpec.dims}
        </div>
        <div className="transport">
          <button
            className="tbtn"
            title="Предыдущий клип"
            onClick={s.prevClip}
            disabled={selectedCount < 2}
          >
            <ChevronLeft size={14} />
          </button>
          <button
            className="tbtn"
            title="−5 сек"
            onClick={() => compPlayerRef.current?.seekRelative(-5)}
            disabled={!s.source}
          >
            <RotateCcw size={13} />
          </button>
          <button
            className="play"
            title="Пробел — играть/пауза"
            onClick={() => compPlayerRef.current?.togglePlay()}
            disabled={!s.source}
          >
            {playing ? <Pause size={13} /> : <Play size={13} />}
          </button>
          <button
            className="tbtn"
            title="+5 сек"
            onClick={() => compPlayerRef.current?.seekRelative(5)}
            disabled={!s.source}
          >
            <RotateCw size={13} />
          </button>
          <button
            className="tbtn"
            title="Следующий клип"
            onClick={s.nextClip}
            disabled={selectedCount < 2}
          >
            <ChevronRight size={14} />
          </button>
          <span className="time">
            {fmtClock(clipElapsed)} <em>/ {fmtClock(clipDur)}</em>
          </span>
        </div>
        <div className="sb-right">
          <div
            className="switch-row"
            style={{ cursor: 'pointer' }}
            onClick={() => s.setSafe(!s.safe)}
          >
            <span className={cn('sw', s.safe && 'on')} />
            Safe-зоны
          </div>
        </div>
      </div>

      <div className="preview">
        <div className="canvas-col">
          <div
            ref={frameRef}
            className="frame"
            style={{
              width: frameW,
              height: frameH,
              position: 'relative',
              userSelect: 'none',
              cursor: 'pointer',
            }}
            onClick={() => compPlayerRef.current?.togglePlay()}
          >
            {s.source ? (
              <CompositionPlayer
                ref={compPlayerRef}
                codec={s.source.info.videoCodec}
                path={s.source.path}
                second={s.second?.path ?? null}
                secondOffset={activeSecondOffset}
                layout={s.composition}
                format={s.format}
                start={active?.start ?? 0}
                end={active?.end}
                speed={s.speed}
                musicPath={s.music.enabled ? s.music.path : null}
                musicVolume={s.music.volume}
                musicDucking={s.music.ducking}
                duckNow={isLiveCue}
                cropX={effectiveCropX}
                cropY={s.crop.panY}
                cropZoom={s.crop.zoom}
                active={visible}
                onTime={setTime}
                onPlayingChange={setPlaying}
                onPickSecond={() => void s.pickSecondVideo()}
                className="absolute inset-0"
              />
            ) : (
              <div
                style={{
                  display: 'grid',
                  placeItems: 'center',
                  height: '100%',
                  color: '#8B94A4',
                  fontSize: 12,
                }}
              >
                Источник не выбран
              </div>
            )}

            {s.source && !playing && !draggingLayer ? (
              <button
                type="button"
                className="play"
                aria-label="Смотреть"
                onClick={e => {
                  e.stopPropagation();
                  compPlayerRef.current?.togglePlay();
                }}
                style={{
                  position: 'absolute',
                  left: '50%',
                  top: s.composition === 'dual' ? '25%' : '50%',
                  transform: 'translate(-50%, -50%)',
                  zIndex: 5,
                  opacity: 0.9,
                }}
              >
                <Play size={14} />
              </button>
            ) : null}

            {draggingLayer ? (
              <div
                style={{
                  position: 'absolute',
                  left: '50%',
                  top: 0,
                  bottom: 0,
                  width: 1,
                  borderLeft: '1px dashed rgba(255,107,53,.75)',
                  zIndex: 8,
                  pointerEvents: 'none',
                }}
              />
            ) : null}

            {s.safe && s.format === '9:16' && (
              <>
                <div className="safe top" style={{ height: '10%', pointerEvents: 'none' }} />
                <div className="safe bot" style={{ height: '34%', pointerEvents: 'none' }} />
              </>
            )}

            {s.banner?.enabled && (
              <div
                onPointerDown={e => {
                  e.stopPropagation();
                  setTab('banner');
                  setDraggingLayer('banner');
                }}
                title="Перетащите баннер в любое место кадра"
                style={{
                  position: 'absolute',
                  left: `${s.banner.x}%`,
                  top: `${s.banner.y}%`,
                  transform: 'translate(-50%, -50%)',
                  width: `${bannerScale}%`,
                  zIndex: 6,
                  borderRadius: 6,
                  overflow: 'hidden',
                  cursor: draggingLayer === 'banner' ? 'grabbing' : 'grab',
                  outline:
                    tab === 'banner' || draggingLayer === 'banner'
                      ? '2px dashed var(--v2-accent)'
                      : 'none',
                  outlineOffset: 3,
                }}
              >
                {bannerUrl ? (
                  <img
                    src={bannerUrl}
                    alt=""
                    style={{ width: '100%', display: 'block', pointerEvents: 'none' }}
                  />
                ) : (
                  <div
                    style={{
                      background: '#fff',
                      color: '#101318',
                      fontWeight: 800,
                      fontSize: 11,
                      padding: '8px 10px',
                      textAlign: 'center',
                    }}
                  >
                    БАННЕР
                  </div>
                )}
              </div>
            )}

            {showHook ? (
              <div
                onPointerDown={e => {
                  e.stopPropagation();
                  setTab('comp');
                  setDraggingLayer('hook');
                }}
                title="Тяните заголовок-хук вверх или вниз по кадру"
                style={{
                  position: 'absolute',
                  left: '50%',
                  top: `${s.hookConfig.y}%`,
                  transform: 'translate(-50%, -50%)',
                  maxWidth: '88%',
                  width: 'max-content',
                  zIndex: 8,
                  cursor: draggingLayer === 'hook' ? 'grabbing' : 'grab',
                  outline: draggingLayer === 'hook' ? '1.5px dashed #FFE66D' : 'none',
                  outlineOffset: 3,
                }}
              >
                <HookBadge text={activeHookText} frameW={frameW} frameH={frameH} />
              </div>
            ) : null}

            {s.subs.enabled && (
              <div
                onPointerDown={e => {
                  e.stopPropagation();
                  setTab('subs');
                  setDraggingLayer('subs');
                }}
                title="Тяните субтитры в любое место кадра"
                style={{
                  position: 'absolute',
                  left: `${s.subs.x}%`,
                  top: `${s.subs.y}%`,
                  transform: 'translate(-50%, -50%)',
                  maxWidth: '88%',
                  width: 'max-content',
                  zIndex: 7,
                  cursor: draggingLayer === 'subs' ? 'grabbing' : 'grab',
                  padding: '2px 4px',
                  borderRadius: 6,
                  outline:
                    tab === 'subs' || draggingLayer === 'subs'
                      ? '1.5px dashed rgba(255,107,53,.85)'
                      : 'none',
                  outlineOffset: 3,
                }}
              >
                <LiveCaption
                  cue={previewCue}
                  hasAnyCues={s.cues.length > 0}
                  playing={playing}
                  time={time}
                  isLive={isLiveCue}
                  subs={s.subs}
                  frameW={frameW}
                  frameH={frameH}
                  style={subCss}
                />
              </div>
            )}
          </div>

          <div className="canvas-foot" style={{ width: frameW }}>
            <span>
              <b>{s.format}</b> · {fmtSpec.dims} · 30 fps
            </span>
            <span>
              <Move size={11} style={{ display: 'inline', verticalAlign: '-1px' }} /> тяните слои по
              кадру
            </span>
          </div>
        </div>

        <div className="hud" style={{ display: 'block' }}>
          <div className="hud-h">
            <span className="dot" />
            Нагрузка системы
            <ChevronDown size={12} style={{ marginLeft: 'auto' }} />
          </div>
          <HudRow
            label="CPU"
            value={stats ? `${Math.round(stats.cpuPercent)}%` : '—'}
            pct={stats?.cpuPercent ?? 0}
          />
          <HudRow
            label="GPU"
            value={stats?.gpuPercent != null ? `${Math.round(stats.gpuPercent)}%` : 'н/д'}
            pct={stats?.gpuPercent ?? 0}
          />
          <HudRow
            label="RAM"
            value={
              stats
                ? `${(stats.ramUsedMb / 1024).toFixed(1).replace('.', ',')} / ${Math.round(stats.ramTotalMb / 1024)}`
                : '—'
            }
            pct={stats?.ramPercent ?? 0}
          />
          <HudRow
            label="Диск"
            value={stats ? `своб. ${Math.round(stats.diskFreeGb)} ГБ` : '—'}
            pct={diskUsedPct}
            warm={diskLow}
            title={
              stats
                ? `Свободно ${stats.diskFreeGb.toFixed(1)} ГБ из ${Math.round(stats.diskTotalGb)} ГБ (занято ${Math.round(diskUsedPct)}%)`
                : undefined
            }
          />
          <div
            className={cn('hud-op', !activeProcess && 'idle')}
            title={
              activeProcess
                ? `${activeProcess.label}: ${activeProcess.message}`
                : 'Активных процессов нет'
            }
          >
            <span className="dot" />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {activeProcess
                ? `${activeProcess.label} · ${activeProcess.percent}%`
                : 'Готов · простой'}
            </span>
          </div>
        </div>

        <div className="legend">
          <Shield size={13} />
          {dangerLayers.length > 0
            ? `Внимание: ${dangerLayers.join(', ')} попадают в зону кнопок TikTok (сверху 10%, снизу 34%)`
            : 'Safe-зона TikTok · сверху 10% · снизу 34%'}
        </div>
      </div>

      {/* Интерактивный таймлайн активного клипа */}
      <div className="timeline">
        <div className="tl-bar">
          <span className="tl-title">Таймлайн клипа</span>
          <span className="pill">
            {active
              ? `${fmtClock(active.start)}–${fmtClock(active.end)} (${fmtClock(active.duration)})`
              : 'нет клипа'}
          </span>
          {active ? (
            <button className="link" style={{ marginLeft: 'auto' }} onClick={onOpenEditor}>
              Изменить границы в редакторе →
            </button>
          ) : null}
        </div>
        <div className="tl">
          <div className="tl-heads">
            <div className="tl-head">
              <Film size={13} />
              Видео 1
            </div>
            <div className="tl-head">
              <Film size={13} />
              Видео 2
            </div>
            <div className="tl-head">
              <Volume2 size={13} />
              Субтитры
            </div>
            <div className="tl-head">
              <Sparkles size={13} />
              Баннер
            </div>
          </div>
          <div
            ref={clipTlRef}
            className="tl-main"
            style={{ cursor: 'pointer' }}
            onPointerDown={e => {
              if (!active) return;
              const rect = e.currentTarget.getBoundingClientRect();
              const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
              const target = active.start + ratio * active.duration;
              compPlayerRef.current?.seek(target);
              setTime(target);
              setScrubbingClip(true);
            }}
          >
            <div className="ruler">
              {[0, 25, 50, 75, 100].map(p => (
                <span key={p} className="lbl" style={{ left: `${p}%` }}>
                  {Math.round(((clipDur || 30) * p) / 100)}с
                </span>
              ))}
            </div>
            <div className="tracks">
              <div className="track">
                <div
                  className="clip t1"
                  style={{ background: 'linear-gradient(90deg,#2B3340,#1B212B)' }}
                >
                  <span className="cname">{active ? `момент ${fmtClock(active.start)}` : '—'}</span>
                </div>
              </div>
              <div className="track">
                <div
                  className="clip t2"
                  style={{ background: 'linear-gradient(90deg,#243040,#161C26)' }}
                >
                  <span className="cname">
                    {s.second ? s.second.path.split(/[\\/]/).pop() : 'не выбрано'}
                  </span>
                </div>
              </div>
              <div className="track">
                {clipCues.length && active ? (
                  clipCues.slice(0, 24).map(({ cue, index }) => {
                    const l = Math.max(
                      0,
                      ((cue.start - active.start) / Math.max(0.1, active.duration)) * 100
                    );
                    const r = Math.min(
                      100,
                      ((cue.end - active.start) / Math.max(0.1, active.duration)) * 100
                    );
                    return (
                      <div
                        key={index}
                        className="sub"
                        style={{ left: `${l}%`, width: `${Math.max(2, r - l)}%` }}
                        title={cue.text}
                      >
                        {cue.text}
                      </div>
                    );
                  })
                ) : (
                  <div className="sub" style={{ left: 0, width: '100%', opacity: 0.55 }}>
                    {s.subs.enabled
                      ? 'нажмите «Распознать речь» во вкладке Субтитры'
                      : 'субтитры выключены'}
                  </div>
                )}
              </div>
              <div className="track">
                <div className="ban" style={{ opacity: s.banner?.enabled ? 1 : 0.4 }}>
                  <span className="sq" />
                  {s.banner?.enabled ? 'баннер · вся пачка' : 'выключен'}
                </div>
              </div>
            </div>
            <div className="playhead" style={{ left: `${playheadPct}%`, pointerEvents: 'none' }} />
          </div>
        </div>
      </div>
    </main>
  );
}
