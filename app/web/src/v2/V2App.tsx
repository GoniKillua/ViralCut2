import { useEffect, useMemo, useRef, useState } from 'react';
import { Download, Film, Plus, Settings as SettingsIcon } from 'lucide-react';

import './v2.css';
import type { CompositionPlayerHandle } from '@/components/CompositionPlayer';
import { useSystemStats } from '@/hooks/useSystemStats';
import { DEMO } from '@/lib/demo';
import { calcSecondOffset, resolveClipHook } from '@/lib/export';
import { fmtClock, plural } from '@/lib/format';
import {
  hasUsableFaceTrajectory,
  interpolateFaceCropX,
  type FaceTrajSnapshot,
} from '@/lib/framing';
import { awaitJobDone, currentJob, onAux, onJob, type AuxSnapshot } from '@/lib/jobs';
import { invoke, isTauri } from '@/lib/tauri';
import { cn } from '@/lib/utils';
import { useSession } from '@/state/session';
import type { DownloadedClip, JobSnapshot, MediaInfo, ViewId } from '@/types';

import { FORMATS, STEPS, TABS, type TabId } from './constants';
import { BannerTab } from './composition/BannerTab';
import { CompositionStage } from './composition/CompositionStage';
import { CompTab } from './composition/CompTab';
import { CropTab } from './composition/CropTab';
import { SubsTab } from './composition/SubsTab';
import { EditorView } from './Editor';
import { ExportInspector, ExportStage } from './Export';
import { MomentsInspector, MomentsStage } from './Moments';
import { HookBadge, LiveCaption, RailClipRow } from './PreviewOverlays';
import { SettingsInspector, SettingsStage } from './Settings';
import { SourceInspector, SourceStage } from './Source';

export { HookBadge, LiveCaption };

export function V2App() {
  const s = useSession();
  const crop = s.crop;

  const [tab, setTab] = useState<TabId>(() => {
    const q = new URLSearchParams(window.location.search).get('tab');
    return q && ['crop', 'comp', 'banner', 'subs'].includes(q) ? (q as TabId) : 'comp';
  });

  const [view, setView] = useState<ViewId>(() => {
    const q = new URLSearchParams(window.location.search).get('view');
    if (q && ['source', 'moments', 'editor', 'composition', 'export', 'settings'].includes(q)) {
      return q as ViewId;
    }
    return s.source ? 'composition' : 'source';
  });

  const viewLabel =
    view === 'moments'
      ? 'Моменты'
      : view === 'editor'
        ? 'Свободный редактор'
        : view === 'composition'
          ? 'Композиция'
          : view === 'source'
            ? 'Источник'
            : view === 'export'
              ? 'Экспорт'
              : 'Настройки';

  const compPlayerRef = useRef<CompositionPlayerHandle | null>(null);
  const [time, setTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [faceTraj, setFaceTraj] = useState<FaceTrajSnapshot | null>(null);
  const [faceBusy, setFaceBusy] = useState(false);
  const [whisperReady, setWhisperReady] = useState<boolean | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<boolean>('whisper_available')
      .then(ok => setWhisperReady(Boolean(ok)))
      .catch(() => setWhisperReady(false));
  }, []);

  const [liveJob, setLiveJob] = useState<JobSnapshot | null>(null);
  const [auxJob, setAuxJob] = useState<AuxSnapshot | null>(null);
  useEffect(() => onJob(job => setLiveJob(job)), []);
  useEffect(() => onAux(aux => setAuxJob(aux)), []);

  const runningJob = liveJob && !liveJob.done ? liveJob : null;
  const runningAux = auxJob && auxJob.active ? auxJob : null;

  const activeProcess = useMemo(() => {
    if (runningJob) {
      const label =
        (
          {
            download: 'Скачивание видео',
            analyze: 'Поиск вирусных моментов',
            export: 'Рендер роликов',
            transcribe: 'Распознавание речи (Whisper)',
            cancel: 'Остановка процесса',
          } as Record<string, string>
        )[runningJob.phase] ?? 'Обработка';
      const percent =
        runningJob.phase === 'export' && runningJob.clipTotal && runningJob.clipIndex != null
          ? Math.round(
              ((runningJob.clipIndex + (runningJob.clipPercent ?? 0) / 100) /
                runningJob.clipTotal) *
                100
            )
          : Math.round(runningJob.percent || 0);
      return {
        label,
        message: runningJob.message || 'Выполняется…',
        percent: Math.max(0, Math.min(100, percent)),
        cancellable: runningJob.phase !== 'cancel',
      };
    }
    if (runningAux) {
      const label =
        (
          {
            proxy: 'Подготовка предпросмотра',
            facecrop: 'Трекинг лица в кадре',
          } as Record<string, string>
        )[runningAux.phase] ?? 'Фоновая задача';
      return {
        label,
        message: runningAux.message || 'Выполняется…',
        percent: Math.max(0, Math.min(100, Math.round(runningAux.percent || 0))),
        cancellable: true,
      };
    }
    return null;
  }, [runningJob, runningAux]);

  const { stats } = useSystemStats(DEMO);
  const diskUsedPct =
    stats && stats.diskTotalGb > 0
      ? Math.max(
          0,
          Math.min(100, ((stats.diskTotalGb - stats.diskFreeGb) / stats.diskTotalGb) * 100)
        )
      : 0;
  const diskLow = stats ? stats.diskFreeGb < 10 : false;

  /* Диагностика VIRALCUT2_BOOT: предзагрузка источника и автостарт анализа. */
  useEffect(() => {
    if (!isTauri()) return;
    void (async () => {
      const raw = await invoke<string>('boot_info').catch(() => null);
      if (!raw) return;
      const params = new URLSearchParams(raw);
      const dl = params.get('download');
      if (dl) {
        const started = await invoke('start_download', {
          url: dl,
          quality: 720,
          cookies: params.get('cookies'),
          cookiesFromBrowser: null,
          outdir: params.get('outdir') ?? null,
          resourcePercent: s.settings.limit,
        })
          .then(() => true)
          .catch(() => false);
        if (!started) return;
        const job = await awaitJobDone().catch(() => null);
        const clip = job?.download as DownloadedClip | null;
        if (clip) {
          const picked = {
            path: clip.path,
            info: clip.info,
            title: clip.title,
            sizeBytes: clip.sizeBytes,
          };
          s.chooseSource(picked);
          if (params.get('analyze') === '1') {
            setView('moments');
            await s.runAnalysis({ source: picked });
            const analysisJob = await currentJob();
            if (params.get('qa') === '1' && analysisJob) {
              await invoke('qa_dump', {
                name: 'analysis',
                body: JSON.stringify(analysisJob),
              }).catch(() => null);
            }
          }
          if (params.get('export') === '1') {
            setView('export');
            await s.startExport();
            const exportJob = await currentJob();
            if (params.get('qa') === '1' && exportJob) {
              await invoke('qa_dump', { name: 'export', body: JSON.stringify(exportJob) }).catch(
                () => null
              );
            }
          }
        }
        return;
      }
      const path = params.get('source');
      if (!path) return;
      const info = await invoke<MediaInfo | null>('probe_media', { path }).catch(() => null);
      if (!info) return;
      const picked = { path, info, title: path.split('/').pop() };
      s.chooseSource(picked);
      if (params.get('qa') === '1') {
        const frame = await invoke<string>('preview_frame', { path, time: 1 }).catch(() => '');
        await invoke('qa_dump', {
          name: 'source',
          body: JSON.stringify({
            codec: info.videoCodec,
            width: info.width,
            height: info.height,
            frameBytes: frame ? frame.length : 0,
          }),
        }).catch(() => null);
      }
      if (params.get('autorun') === 'analyze') await s.runAnalysis({ source: picked });
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selected = useMemo(
    () => s.moments.filter(m => s.selected.has(m.id)),
    [s.moments, s.selected]
  );
  const active = selected.find(m => m.id === s.activeClipId) ?? selected[0] ?? null;
  const activeIndex = Math.max(
    0,
    selected.findIndex(m => m.id === active?.id)
  );
  const activeSecondOffset = useMemo(() => {
    if (!s.secondRandomOffset || !s.second || !active) return 0;
    return calcSecondOffset(activeIndex, active.id, active.start, s.second.duration);
  }, [s.secondRandomOffset, s.second, activeIndex, active]);
  const activeHookText = useMemo(
    () => resolveClipHook(active, activeIndex, s.cues),
    [active, activeIndex, s.cues]
  );

  const project = s.settings.project?.trim() || s.source?.title || 'Новый проект';
  const fmtSpec = FORMATS.find(f => f.id === s.format) ?? FORMATS[0];
  const [frameW, frameH] = fmtSpec.preview;

  /* Горячие клавиши на экране композиции: Space — play/pause, ←/→ ±1с (Shift ±5с). */
  useEffect(() => {
    if (view !== 'composition') return;
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;
      if (e.code === 'Space') {
        e.preventDefault();
        compPlayerRef.current?.togglePlay();
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        compPlayerRef.current?.seekRelative(e.shiftKey ? -5 : -1);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        compPlayerRef.current?.seekRelative(e.shiftKey ? 5 : 1);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [view]);

  const clipStart = active?.start ?? 0;
  const clipDur = active?.duration ?? s.source?.info.duration ?? 0;
  const clipElapsed = Math.max(0, Math.min(clipDur, time - clipStart));

  const cropTarget = useMemo(() => {
    if (active) return active;
    if (s.moments[0]) return s.moments[0];
    if (!s.source) return null;
    const dur = Math.max(0.5, Math.min(60, s.source.info.duration || 30));
    return { id: -1, start: 0, end: dur, duration: dur };
  }, [active, s.moments, s.source]);

  const slotAspect = useMemo(() => {
    const slotH = s.composition === 'dual' ? Math.max(1, frameH / 2) : Math.max(1, frameH);
    return frameW / slotH;
  }, [frameW, frameH, s.composition]);

  const srcAspect = useMemo(() => {
    if (!s.source?.info.width || !s.source?.info.height) return 16 / 9;
    return s.source.info.width / s.source.info.height;
  }, [s.source?.info.width, s.source?.info.height]);

  const horizontalLockedAt100 =
    s.composition !== 'blur' && crop.zoom <= 101 && Math.abs(srcAspect - slotAspect) < 0.04;

  const faceScanKey =
    cropTarget && s.source
      ? `${s.source.path}|${cropTarget.id}|${cropTarget.start.toFixed(1)}|${cropTarget.duration.toFixed(1)}|${slotAspect.toFixed(3)}|${Math.round(crop.zoom)}|${crop.smooth}|${crop.dead}`
      : '';

  const isBlur = s.composition === 'blur';
  const hasValidFaceTraj = hasUsableFaceTrajectory(crop, isBlur, faceTraj, cropTarget?.id ?? null);
  const effectiveCropX = useMemo(
    () => interpolateFaceCropX(crop, isBlur, faceTraj, cropTarget?.id ?? null, clipElapsed),
    [crop, isBlur, faceTraj, cropTarget, clipElapsed]
  );

  const runFaceScan = async (overrideKey?: string) => {
    if (!s.source || !cropTarget || !isTauri()) return;
    const keyToSave = overrideKey ?? faceScanKey;
    setFaceBusy(true);
    try {
      const res = await invoke<Omit<FaceTrajSnapshot, 'clipId' | 'scanKey'>>('analyze_face_crop', {
        path: s.source.path,
        start: cropTarget.start,
        duration: cropTarget.duration,
        smooth: crop.smooth,
        deadZone: crop.dead,
        slotAspect,
        cropZoom: crop.zoom,
      });
      if (res) setFaceTraj({ ...res, clipId: cropTarget.id, scanKey: keyToSave });
    } catch (e) {
      console.error(e);
    } finally {
      setFaceBusy(false);
    }
  };

  useEffect(() => {
    if (view !== 'composition' || !crop.track || isBlur || !s.source || !cropTarget || !isTauri()) {
      return;
    }
    if (faceBusy || (faceTraj && faceTraj.scanKey === faceScanKey)) {
      return;
    }
    const timer = window.setTimeout(() => {
      void runFaceScan(faceScanKey);
    }, 280);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, crop.track, isBlur, faceScanKey]);

  const clipCues = useMemo(() => {
    if (!active) return s.cues.slice(0, 40).map((cue, index) => ({ cue, index }));
    return s.cues
      .map((cue, index) => ({ cue, index }))
      .filter(({ cue }) => cue.end > active.start && cue.start < active.end);
  }, [s.cues, active]);

  return (
    <div className="v2" data-view={view} data-tab={tab}>
      <div className="app">
        <header className="titlebar">
          <div className="brand">
            <div className="logo">
              <Film size={14} strokeWidth={2.2} />
            </div>
            <span className="brandname">ViralCut2</span>
            <span className="beta">1.0</span>
          </div>
          <div className="tb-project" title={project}>
            {project}
          </div>
          <div className="tb-right">
            <span className="tb-step">{viewLabel}</span>
            <button
              className="iconbtn"
              title="Настройки и производительность"
              onClick={() => setView('settings')}
            >
              <SettingsIcon size={16} />
            </button>
            <button
              className="btn-accent"
              onClick={() => {
                setView('export');
                void s.startExport();
              }}
              disabled={s.exportState.status === 'running' || selected.length === 0}
            >
              <Download size={14} />
              {selected.length
                ? `Экспортировать ${selected.length} ${plural(selected.length, 'клип', 'клипа', 'клипов')}`
                : 'Выберите клипы'}
            </button>
          </div>
        </header>

        <div
          className={cn('jobbar', activeProcess ? 'busy' : 'idle')}
          role="status"
          aria-live="polite"
        >
          <span className="jdot" />
          {activeProcess ? (
            <>
              <span className="jlabel">{activeProcess.label}:</span>
              <span className="jmsg" title={activeProcess.message}>
                {activeProcess.message}
              </span>
              <span className="jpct">{activeProcess.percent}%</span>
              {activeProcess.cancellable ? (
                <button className="btn sm" onClick={() => void s.cancelJob()}>
                  Остановить
                </button>
              ) : null}
            </>
          ) : (
            <>
              <span className="jlabel">Процесс:</span>
              <span className="jmsg">Готов · активных задач сейчас нет</span>
            </>
          )}

          <div className="jsys">
            <span>
              CPU <b>{stats ? `${Math.round(stats.cpuPercent)}%` : '—'}</b>
            </span>
            <span>
              RAM{' '}
              <b>
                {stats
                  ? `${(stats.ramUsedMb / 1024).toFixed(1).replace('.', ',')} / ${Math.round(stats.ramTotalMb / 1024)} ГБ`
                  : '—'}
              </b>
            </span>
            <span
              className={cn(diskLow && 'warn')}
              title={
                stats
                  ? `Свободно на диске: ${stats.diskFreeGb.toFixed(1)} ГБ из ${Math.round(stats.diskTotalGb)} ГБ`
                  : undefined
              }
            >
              Диск своб. <b>{stats ? `${Math.round(stats.diskFreeGb)} ГБ` : '—'}</b>
            </span>
          </div>

          {activeProcess ? (
            <div className="jtrack">
              <i style={{ width: `${activeProcess.percent}%` }} />
            </div>
          ) : null}
        </div>

        {s.notice ? (
          <div className="noticebar">
            <span>{s.notice}</span>
            <button className="link" onClick={s.clearNotice}>
              закрыть
            </button>
          </div>
        ) : null}

        <div className="workspace">
          <aside className="rail">
            <div className="rail-top">
              <div className="eyebrow">Проект</div>
              <div className="project-title" title={project}>
                {project}
              </div>
              <div className="project-meta">
                {s.source
                  ? `${fmtClock(s.source.info.duration)} · ${s.moments.length} ${plural(s.moments.length, 'момент', 'момента', 'моментов')}`
                  : 'источник не выбран'}
              </div>
            </div>

            <nav className="steps">
              {STEPS.map(step => {
                const Icon = step.icon;
                const isActive = view === step.id;
                const isDone =
                  !isActive &&
                  ((step.id === 'source' && Boolean(s.source)) ||
                    (step.id === 'moments' && s.moments.length > 0) ||
                    (step.id === 'editor' && s.manualCount > 0) ||
                    (step.id === 'export' && s.exportState.status === 'done'));
                return (
                  <button
                    key={step.id}
                    className={cn('step', isActive && 'active', isDone && 'done')}
                    onClick={() => {
                      setView(step.id);
                      if (
                        step.id === 'composition' &&
                        !['comp', 'subs', 'crop', 'banner'].includes(tab)
                      ) {
                        setTab('comp');
                      }
                    }}
                  >
                    <span className="sic">
                      <Icon size={14} />
                    </span>
                    {step.label}
                    <span className="st">
                      {step.id === 'source'
                        ? s.source
                          ? 'готов'
                          : '—'
                        : step.id === 'moments'
                          ? `${s.moments.length}`
                          : step.id === 'editor'
                            ? s.manualCount
                              ? `+${s.manualCount}`
                              : 'ручн.'
                            : step.id === 'composition'
                              ? `${selected.length}`
                              : `${s.exportState.files.length} / ${selected.length}`}
                    </span>
                  </button>
                );
              })}
            </nav>

            <div className="batch-head">
              <div className="eyebrow">
                Пачка · {selected.length} {plural(selected.length, 'клип', 'клипа', 'клипов')}
              </div>
              <button
                className="link"
                onClick={() => setView('editor')}
                disabled={!s.source}
                title="Добавить свой клип"
              >
                <Plus size={12} style={{ display: 'inline', verticalAlign: '-2px' }} /> Свой
              </button>
            </div>

            <div className="clips" style={{ overflowY: 'auto', flex: 1, minHeight: 0 }}>
              {selected.map((m, i) => (
                <RailClipRow
                  key={m.id}
                  index={i}
                  start={m.start}
                  duration={m.duration}
                  manual={m.basis === 'manual'}
                  path={s.source?.path ?? null}
                  selected={m.id === active?.id}
                  dual={s.composition === 'dual'}
                  onSelect={() => {
                    s.setActiveClipId(m.id);
                    if (view !== 'composition' && view !== 'editor') setView('composition');
                  }}
                />
              ))}
              {!selected.length && (
                <div className="clip-meta" style={{ padding: '8px 6px' }}>
                  Нет выбранных моментов
                </div>
              )}
            </div>

            <div
              className="rail-foot"
              onClick={() => setView('settings')}
              style={{ cursor: 'pointer' }}
            >
              <span className="dot" />
              Проект сохраняется локально
              <SettingsIcon size={13} style={{ marginLeft: 'auto' }} />
            </div>
            <a
              className="rail-tg"
              href="https://t.me/ivanAI22"
              target="_blank"
              rel="noopener noreferrer"
              title="Открыть Telegram-канал @ivanAI22"
              onClick={e => {
                if (isTauri()) {
                  e.preventDefault();
                  void invoke('open_url', { url: 'https://t.me/ivanAI22' }).catch(() => undefined);
                }
              }}
            >
              <svg
                width="13"
                height="13"
                viewBox="0 0 24 24"
                fill="currentColor"
                aria-hidden="true"
              >
                <path d="M21.94 4.66c.29-1.22-.43-1.7-1.24-1.4L2.6 10.25c-1.23.48-1.21 1.18-.22 1.49l4.63 1.45 10.74-6.77c.51-.31.97-.14.59.2L9.65 14.5l-.33 4.86c.48 0 .69-.22.96-.48l2.31-2.24 4.8 3.54c.88.49 1.52.24 1.74-.82l2.81-14.7Z" />
              </svg>
              Telegram · @ivanAI22
            </a>
          </aside>

          <CompositionStage
            visible={view === 'composition'}
            compPlayerRef={compPlayerRef}
            fmtSpec={fmtSpec}
            selectedCount={selected.length}
            active={active}
            activeSecondOffset={activeSecondOffset}
            activeHookText={activeHookText}
            effectiveCropX={effectiveCropX}
            time={time}
            setTime={setTime}
            playing={playing}
            setPlaying={setPlaying}
            tab={tab}
            setTab={setTab}
            clipCues={clipCues}
            stats={stats}
            diskUsedPct={diskUsedPct}
            diskLow={diskLow}
            activeProcess={activeProcess}
            onOpenEditor={() => setView('editor')}
          />

          <aside
            className="inspector"
            style={{ display: view === 'composition' ? 'flex' : 'none' }}
          >
            <div className="tabs">
              {TABS.map(t => (
                <button
                  key={t.id}
                  className={cn('tab', tab === t.id && 'active')}
                  onClick={() => setTab(t.id)}
                >
                  {t.label}
                </button>
              ))}
            </div>

            <div className="panels">
              {tab === 'comp' && (
                <CompTab
                  fmtSpec={fmtSpec}
                  active={active}
                  activeIndex={activeIndex}
                  activeSecondOffset={activeSecondOffset}
                  activeHookText={activeHookText}
                  onExport={() => setView('export')}
                />
              )}
              {tab === 'subs' && (
                <SubsTab
                  selectedCount={selected.length}
                  active={active}
                  time={time}
                  whisperReady={whisperReady}
                  projectName={project}
                  clipCues={clipCues}
                  onSeekCue={sec => compPlayerRef.current?.seek(sec)}
                />
              )}
              {tab === 'banner' && <BannerTab onDone={() => setTab('comp')} />}
              {tab === 'crop' && (
                <CropTab
                  fmtSpec={fmtSpec}
                  effectiveCropX={effectiveCropX}
                  horizontalLockedAt100={horizontalLockedAt100}
                  cropTargetId={cropTarget?.id ?? null}
                  hasValidFaceTraj={hasValidFaceTraj}
                  faceTraj={faceTraj}
                  faceBusy={faceBusy}
                  onRescanFace={() => void runFaceScan()}
                  onResetFaceTraj={() => setFaceTraj(null)}
                />
              )}
            </div>
          </aside>

          <main className="stage" style={{ display: view === 'moments' ? 'flex' : 'none' }}>
            <MomentsStage
              onCompose={id => {
                s.setActiveClipId(id);
                setView('composition');
                setTab('comp');
              }}
              onEditor={() => setView('editor')}
            />
          </main>
          <aside className="inspector" style={{ display: view === 'moments' ? 'flex' : 'none' }}>
            <MomentsInspector
              active={view === 'moments'}
              onCompose={id => {
                s.setActiveClipId(id);
                setView('composition');
                setTab('comp');
              }}
              onEditor={id => {
                s.focus(id);
                setView('editor');
              }}
              onExport={() => setView('export')}
            />
          </aside>

          <EditorView
            active={view === 'editor'}
            onCompose={id => {
              s.setActiveClipId(id);
              setView('composition');
              setTab('comp');
            }}
            onExport={() => setView('export')}
          />

          <main className="stage" style={{ display: view === 'settings' ? 'flex' : 'none' }}>
            <SettingsStage />
          </main>
          <aside className="inspector" style={{ display: view === 'settings' ? 'flex' : 'none' }}>
            <SettingsInspector />
          </aside>

          <main className="stage" style={{ display: view === 'export' ? 'flex' : 'none' }}>
            <ExportStage
              active={view === 'export'}
              onOpenSubs={() => {
                setView('composition');
                setTab('subs');
              }}
            />
          </main>
          <aside className="inspector" style={{ display: view === 'export' ? 'flex' : 'none' }}>
            <ExportInspector />
          </aside>

          <main className="stage" style={{ display: view === 'source' ? 'flex' : 'none' }}>
            <SourceStage
              active={view === 'source'}
              onMoments={() => setView('moments')}
              onEditor={() => setView('editor')}
            />
          </main>
          <aside className="inspector" style={{ display: view === 'source' ? 'flex' : 'none' }}>
            <SourceInspector
              onMoments={() => setView('moments')}
              onEditor={() => setView('editor')}
            />
          </aside>
        </div>
      </div>
    </div>
  );
}
