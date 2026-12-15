import { useEffect, useMemo, useRef, useState } from 'react';
import {
  CheckCircle2,
  Copy,
  Download,
  FolderOpen,
  Pause,
  Play,
  Shield,
  Sparkles,
  TriangleAlert,
} from 'lucide-react';

import { CompositionPlayer, type CompositionPlayerHandle } from '@/components/CompositionPlayer';
import { useAssetUrl } from '@/hooks/useAssetUrl';
import { calcSecondOffset, resolveClipHook } from '@/lib/export';
import { findActiveCue, subtitlePreviewStyle } from '@/lib/subtitles';
import { useSession } from '@/state';
import { fmtBytes, fmtClock, plural } from '@/lib/format';
import { cn } from '@/lib/utils';
import type { Format } from '@/types';
import { PublishPanel } from './PublishPanel';
import { HookBadge, LiveCaption } from './V2App';

const PLATFORMS: { id: string; label: string; note: string; format: Format }[] = [
  { id: 'tiktok', label: 'TikTok', note: '9:16 · 1080×1920', format: '9:16' },
  { id: 'reels', label: 'Reels', note: '9:16 · 1080×1920', format: '9:16' },
  { id: 'shorts', label: 'Shorts', note: '9:16 · 1080×1920', format: '9:16' },
  { id: 'vk', label: 'VK Клипы', note: '9:16 · 1080×1920', format: '9:16' },
  { id: 'ig45', label: 'Лента 4:5', note: '4:5 · 1080×1350', format: '4:5' },
];

export function ExportStage({
  active = true,
  onOpenSubs,
}: {
  active?: boolean;
  onOpenSubs?: () => void;
}) {
  const s = useSession();
  const [platform, setPlatform] = useState('tiktok');
  const [time, setTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [watchRendered, setWatchRendered] = useState(true);
  const playerRef = useRef<CompositionPlayerHandle | null>(null);

  const selectedList = useMemo(
    () => s.moments.filter(m => s.selected.has(m.id)),
    [s.moments, s.selected]
  );
  const previewClip = selectedList.find(m => m.id === s.activeClipId) ?? selectedList[0] ?? null;
  const previewIndex = Math.max(
    0,
    selectedList.findIndex(m => m.id === previewClip?.id)
  );
  const exportedClip = s.exportState.files[previewIndex] ?? null;
  const showingRenderedMp4 = Boolean(watchRendered && exportedClip?.path);

  /* Как только появился готовый MP4 — автоматически включаем показ реального файла. */
  useEffect(() => {
    if (exportedClip?.path) setWatchRendered(true);
  }, [exportedClip?.path]);

  const previewSecondOffset = useMemo(() => {
    if (!s.secondRandomOffset || !s.second || !previewClip) return 0;
    return calcSecondOffset(previewIndex, previewClip.id, previewClip.start, s.second.duration);
  }, [s.secondRandomOffset, s.second, previewIndex, previewClip]);
  const previewHookText = useMemo(
    () => resolveClipHook(previewClip, previewIndex, s.cues),
    [previewClip, previewIndex, s.cues]
  );
  const clipElapsed = previewClip ? Math.max(0, time - previewClip.start) : 0;
  const clipOutElapsed = clipElapsed / Math.max(0.8, s.speed || 1);
  const count = selectedList.length;
  const running = s.exportState.status === 'running';
  const done = s.exportState.status === 'done';
  const pct = Math.round(s.exportState.percent);

  const previewW =
    s.format === '16:9' ? 320 : s.format === '1:1' ? 240 : s.format === '4:5' ? 216 : 198;
  const previewH =
    s.format === '16:9' ? 180 : s.format === '1:1' ? 240 : s.format === '4:5' ? 270 : 352;
  const bannerUrl = useAssetUrl(s.banner?.path ?? null);

  const { cue: previewCue, live: isLiveCue } = findActiveCue(
    s.cues,
    time,
    previewClip?.start,
    previewClip?.end,
    playing
  );
  const subCss = subtitlePreviewStyle(s.subs, previewH, previewW);

  return (
    <>
      <div className="stagebar">
        <div className="pill">
          <Download size={13} />
          <b>Экспорт</b> · {count} {plural(count, 'клип', 'клипа', 'клипов')}
        </div>
        <div className="sb-right">
          <span className="sec-note">локально · H.264 + AAC · −14 LUFS · 1:1 с предпросмотром</span>
        </div>
      </div>

      <div
        style={{
          flex: 1,
          padding: '14px 16px',
          display: 'grid',
          gap: 14,
          alignContent: 'start',
          overflowY: 'auto',
        }}
      >
        <div className="chips" style={{ gap: 8 }}>
          {PLATFORMS.map(p => (
            <button
              key={p.id}
              className={cn('chip', platform === p.id && 'on')}
              style={{
                height: 40,
                flexDirection: 'column',
                alignItems: 'flex-start',
                justifyContent: 'center',
                gap: 2,
                padding: '0 12px',
              }}
              onClick={() => {
                setPlatform(p.id);
                s.setFormat(p.format);
              }}
            >
              <span style={{ fontWeight: 650, fontSize: 11.5 }}>{p.label}</span>
              <span style={{ fontSize: 9, opacity: 0.75 }}>{p.note}</span>
            </button>
          ))}
        </div>

        <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', alignItems: 'flex-start' }}>
          {/* Живой контрольный предпросмотр 1:1 ИЛИ просмотр уже отрендеренного .mp4 */}
          {s.source && previewClip ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, alignItems: 'center' }}>
              {exportedClip?.path ? (
                <div className="chips" style={{ gap: 4 }}>
                  <button
                    className={cn('chip', showingRenderedMp4 && 'on')}
                    style={{ height: 22, fontSize: 10, padding: '0 8px' }}
                    onClick={() => setWatchRendered(true)}
                  >
                    <CheckCircle2 size={11} />
                    Готовый MP4
                  </button>
                  <button
                    className={cn('chip', !showingRenderedMp4 && 'on')}
                    style={{ height: 22, fontSize: 10, padding: '0 8px' }}
                    onClick={() => setWatchRendered(false)}
                  >
                    Макет
                  </button>
                </div>
              ) : null}
              <div
                className="frame"
                style={{
                  width: previewW,
                  height: previewH,
                  position: 'relative',
                  cursor: 'pointer',
                }}
                onClick={() => playerRef.current?.togglePlay()}
              >
                {showingRenderedMp4 && exportedClip ? (
                  <CompositionPlayer
                    ref={playerRef}
                    path={exportedClip.path}
                    codec="h264"
                    layout="clean"
                    format={s.format}
                    start={0}
                    active={active}
                    onTime={setTime}
                    onPlayingChange={setPlaying}
                  />
                ) : (
                  <CompositionPlayer
                    ref={playerRef}
                    path={s.source.path}
                    codec={s.source.info.videoCodec}
                    second={s.second?.path ?? null}
                    secondOffset={previewSecondOffset}
                    layout={s.composition}
                    format={s.format}
                    start={previewClip.start}
                    end={previewClip.end}
                    speed={s.speed}
                    musicPath={s.music.enabled ? s.music.path : null}
                    musicVolume={s.music.volume}
                    musicDucking={s.music.ducking}
                    duckNow={isLiveCue}
                    cropX={s.crop.panX}
                    cropY={s.crop.panY}
                    cropZoom={s.crop.zoom}
                    active={active}
                    onTime={setTime}
                    onPlayingChange={setPlaying}
                  />
                )}
                {!playing ? (
                  <button
                    type="button"
                    className="play"
                    onClick={e => {
                      e.stopPropagation();
                      playerRef.current?.togglePlay();
                    }}
                    style={{
                      position: 'absolute',
                      left: '50%',
                      top: !showingRenderedMp4 && s.composition === 'dual' ? '25%' : '50%',
                      transform: 'translate(-50%, -50%)',
                      zIndex: 5,
                    }}
                  >
                    <Play size={13} />
                  </button>
                ) : null}
                {!showingRenderedMp4 && s.banner?.enabled ? (
                  <div
                    style={{
                      position: 'absolute',
                      left: `${s.banner.x}%`,
                      top: `${s.banner.y}%`,
                      transform: 'translate(-50%, -50%)',
                      width: `${s.banner.scale ?? 40}%`,
                      zIndex: 6,
                      pointerEvents: 'none',
                    }}
                  >
                    {bannerUrl ? (
                      <img src={bannerUrl} alt="" style={{ width: '100%', display: 'block' }} />
                    ) : null}
                  </div>
                ) : null}
                {!showingRenderedMp4 &&
                s.hookConfig.enabled &&
                previewHookText &&
                (!playing || clipOutElapsed <= s.hookConfig.duration) ? (
                  <div
                    style={{
                      position: 'absolute',
                      left: '50%',
                      top: `${s.hookConfig.y}%`,
                      transform: 'translate(-50%, -50%)',
                      maxWidth: '88%',
                      width: 'max-content',
                      zIndex: 8,
                      pointerEvents: 'none',
                    }}
                  >
                    <HookBadge text={previewHookText} frameW={previewW} frameH={previewH} />
                  </div>
                ) : null}
                {!showingRenderedMp4 && s.subs.enabled ? (
                  <div
                    style={{
                      position: 'absolute',
                      left: `${s.subs.x}%`,
                      top: `${s.subs.y}%`,
                      transform: 'translate(-50%, -50%)',
                      maxWidth: '86%',
                      width: 'max-content',
                      zIndex: 7,
                      pointerEvents: 'none',
                    }}
                  >
                    <LiveCaption
                      cue={previewCue}
                      hasAnyCues={s.cues.length > 0}
                      playing={playing}
                      time={time}
                      isLive={isLiveCue}
                      subs={s.subs}
                      frameW={previewW}
                      frameH={previewH}
                      style={subCss}
                    />
                  </div>
                ) : null}
              </div>
              <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                <button className="btn sm" onClick={() => playerRef.current?.togglePlay()}>
                  {playing ? <Pause size={12} /> : <Play size={12} />}
                  {playing
                    ? 'Пауза'
                    : showingRenderedMp4
                      ? 'Смотреть готовый MP4'
                      : 'Проверить со звуком'}
                </button>
                {onOpenSubs ? (
                  <button className="link" onClick={onOpenSubs}>
                    Субтитры →
                  </button>
                ) : null}
              </div>
            </div>
          ) : null}

          <div style={{ flex: 1, minWidth: 260, display: 'grid', gap: 12 }}>
            {s.subs.enabled && s.cues.length === 0 && s.source ? (
              <div
                className="callout"
                style={{ marginTop: 0, alignItems: 'center', justifyContent: 'space-between' }}
              >
                <p>
                  Текст субтитров ещё не распознан. Нажмите кнопку справа, чтобы сразу увидеть
                  реальные фразы в предпросмотре до экспорта.
                </p>
                <button
                  className="btn sm"
                  disabled={s.transcript.status === 'running'}
                  onClick={() => void s.transcribe({ force: true })}
                >
                  <Sparkles size={12} />
                  {s.transcript.status === 'running'
                    ? `${Math.round(s.transcript.percent)}%…`
                    : 'Распознать сейчас'}
                </button>
              </div>
            ) : null}

            <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
              <div className="sec-h">
                <div className="sec-t">Параметры пачки</div>
                <span className="sec-note">{s.format}</span>
              </div>
              <div className="avail">
                <span>Формат</span>
                <span className="st ok">{s.format}</span>
              </div>
              <div className="avail">
                <span>Композиция</span>
                <span className="st ok">
                  {s.composition === 'dual'
                    ? 'два видео 50/50'
                    : s.composition === 'blur'
                      ? 'весь кадр + размытие'
                      : s.composition === 'pip'
                        ? 'PiP'
                        : 'чистая'}
                </span>
              </div>
              <div className="avail">
                <span>Баннер</span>
                <span className={cn('st', s.banner?.enabled ? 'ok' : 'no')}>
                  {s.banner?.enabled ? 'включён' : 'выключен'}
                </span>
              </div>
              <div className="avail">
                <span>Субтитры</span>
                <span className="st ok">
                  {s.subs.enabled
                    ? `${s.subs.style || 'classic'} · ${s.subs.font || 'Montserrat'} · ${s.cues.length ? `${s.cues.length} реплик` : 'авто при рендере'}`
                    : 'выкл'}
                </span>
              </div>
              <div className="avail">
                <span>Заголовок-хук</span>
                <span className={cn('st', s.hookConfig.enabled ? 'ok' : 'no')}>
                  {s.hookConfig.enabled ? `вкл · ${s.hookConfig.duration.toFixed(1)}с` : 'выключен'}
                </span>
              </div>
              <div className="avail">
                <span>Музыка и темп</span>
                <span className="st ok">
                  {s.music.enabled ? `музыка ${Math.round(s.music.volume)}% · ` : 'без музыки · '}
                  {s.speed}×
                </span>
              </div>
              <div className="avail">
                <span>Кодирование</span>
                <span className="st ok">{s.settings.encoder || 'auto'}</span>
              </div>
            </div>

            <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
              <div className="sec-h">
                <div className="sec-t">Упаковка под публикацию</div>
                <span className="sec-note">+ ПАСПОРТ_ПАЧКИ.txt</span>
              </div>
              <div
                className="avail"
                style={{ cursor: 'pointer' }}
                onClick={() => s.setNamedFiles(!s.namedFiles)}
              >
                <span>Понятные имена файлов по хуку (01_Заголовок.mp4)</span>
                <span className={cn('sw', s.namedFiles && 'on')} />
              </div>
              <div
                className="avail"
                style={{ cursor: 'pointer' }}
                onClick={() => s.setGenerateCovers(!s.generateCovers)}
              >
                <span>Сохранять вертикальные обложки (*_cover.jpg)</span>
                <span className={cn('sw', s.generateCovers && 'on')} />
              </div>
              <div
                className="avail"
                style={{ cursor: 'pointer' }}
                onClick={() => s.setTrimSilence(!s.trimSilence)}
              >
                <span>Автовырезка длинных пауз тишины (&gt; 0.6 с)</span>
                <span className={cn('sw', s.trimSilence && 'on')} />
              </div>
            </div>

            <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
              <div className="sec-h">
                <div className="sec-t">Куда сохраняются файлы</div>
                <div style={{ display: 'flex', gap: 8 }}>
                  {s.outputDir ? (
                    <button className="link" onClick={s.clearOutputDir}>
                      Сбросить
                    </button>
                  ) : null}
                  <button className="link" onClick={() => void s.pickOutputDir()}>
                    Выбрать папку…
                  </button>
                </div>
              </div>
              <div
                className="folder-row"
                style={{ height: 34, cursor: 'pointer' }}
                onClick={() => void s.pickOutputDir()}
                title="Нажмите, чтобы выбрать свою папку для сохранения роликов"
              >
                <FolderOpen size={14} />
                <span
                  style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                >
                  {s.exportState.folder ??
                    s.outputDir ??
                    `~/Movies/ViralCut2/${s.settings.project || 'проект'}/`}
                </span>
              </div>
            </div>
          </div>
        </div>

        {s.exportState.status === 'error' ? (
          <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
            <div className="sec-h">
              <div className="sec-t">Экспорт не удался</div>
            </div>
            <div className="src-note" style={{ color: '#FFB0A0' }}>
              <TriangleAlert size={14} />
              <span>{s.exportState.error || 'неизвестная ошибка'}</span>
            </div>
            <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
              <button className="btn" onClick={() => void s.startExport()}>
                Повторить
              </button>
              <button
                className="btn"
                onClick={() => {
                  s.patchSubs({ enabled: false });
                  void s.startExport();
                }}
              >
                Без субтитров
              </button>
            </div>
          </div>
        ) : null}

        {running || done ? (
          <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
            <div className="sec-h">
              <div className="sec-t">{done ? 'Экспорт завершён' : 'Рендер пачки'}</div>
              <span className="sec-note">
                {done ? `${s.exportState.files.length} файлов` : `${pct}%`}
              </span>
            </div>
            <div className="progress">
              <i style={{ width: `${done ? 100 : pct}%` }} />
            </div>
            <div className="sec-sub" style={{ marginTop: 6 }}>
              {s.exportState.message}
            </div>
            {running ? (
              <button
                className="btn sm"
                style={{ marginTop: 8 }}
                onClick={() => void s.cancelJob()}
              >
                Остановить экспорт
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
    </>
  );
}

export function ExportInspector() {
  const s = useSession();
  const list = s.moments.filter(m => s.selected.has(m.id));
  const count = list.length;
  const running = s.exportState.status === 'running';
  const done = s.exportState.status === 'done';
  const [copiedId, setCopiedId] = useState<number | null>(null);

  const copyPostText = (m: (typeof list)[number], idx: number, exportedDesc?: string) => {
    const text =
      exportedDesc ||
      (() => {
        const hook = resolveClipHook(m, idx, s.cues);
        const lines = s.cues
          .filter(c => c.end > m.start + 0.1 && c.start < m.end)
          .slice(0, 3)
          .map(c => c.text)
          .join(' ');
        return `${hook}${lines ? `\n\n«${lines}»` : ''}\n\n#shorts #reels #tiktok #рек`;
      })();
    void navigator.clipboard.writeText(text).then(() => {
      setCopiedId(m.id);
      window.setTimeout(() => setCopiedId(curr => (curr === m.id ? null : curr)), 1800);
    });
  };

  return (
    <div className="panels">
      <div className="panel" style={{ display: 'flex', overflowY: 'auto' }}>
        <div className="sec" style={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
          <div className="sec-h">
            <div className="sec-t">Очередь клипов</div>
            <span className="sec-note">{list.length || '—'} в пачке</span>
          </div>
          {list.map((m, i) => {
            const exported = s.exportState.files[i];
            const isCurrent = running && s.exportState.clipIndex === i;
            const isDone = Boolean(exported) || (running && i < s.exportState.clipIndex);
            return (
              <div
                key={m.id}
                className="exp-row"
                style={{
                  padding: '6px 6px',
                  cursor: 'pointer',
                  borderRadius: 7,
                  background: s.activeClipId === m.id ? 'rgba(255,107,53,.10)' : 'transparent',
                }}
                onClick={() => s.setActiveClipId(m.id)}
                title={
                  exported
                    ? 'Нажмите, чтобы воспроизвести готовый MP4 слева'
                    : 'Нажмите, чтобы проверить клип в предпросмотре слева'
                }
              >
                <span className="exp-n">{String(i + 1).padStart(2, '0')}</span>
                <div
                  className="exp-thumb"
                  style={{
                    background: 'linear-gradient(150deg,#2A3140,#171B22)',
                    display: 'grid',
                    placeItems: 'center',
                  }}
                >
                  {exported ? <Play size={11} style={{ color: '#7BE3AE' }} /> : null}
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div className="exp-name">{m.hook || resolveClipHook(m, i, s.cues)}</div>
                  <div className="exp-meta">
                    {fmtClock(m.duration)} ·{' '}
                    {exported
                      ? fmtBytes(exported.sizeBytes)
                      : s.composition === 'dual'
                        ? '50/50'
                        : s.composition === 'blur'
                          ? 'blur'
                          : s.composition === 'webcam'
                            ? 'вебка+экран'
                            : s.composition === 'full'
                              ? 'фулл+залипалка'
                              : 'одно'}
                    {exported?.coverPath ? ' · обложка' : ''}
                  </div>
                </div>
                <button
                  className="iconbtn"
                  style={{ width: 24, height: 24 }}
                  title="Скопировать готовое описание и хэштеги для публикации"
                  onClick={e => {
                    e.stopPropagation();
                    copyPostText(m, i, exported?.description);
                  }}
                >
                  {copiedId === m.id ? (
                    <CheckCircle2 size={12} style={{ color: '#7BE3AE' }} />
                  ) : (
                    <Copy size={12} />
                  )}
                </button>
                <span className={cn('exp-st', isDone ? 'ok' : isCurrent ? 'run' : 'q')}>
                  {isDone
                    ? 'готов'
                    : isCurrent
                      ? `${Math.round(s.exportState.clipPercent)}%`
                      : 'в очереди'}
                </span>
              </div>
            );
          })}
          {!list.length && (
            <div className="sec-sub">
              В пачке нет клипов — выберите моменты или добавьте в редакторе.
            </div>
          )}
        </div>

        <PublishPanel files={done ? s.exportState.files : []} />

        <div className="insp-foot">
          <div className="foot-note">
            <Shield size={13} />
            Без водяного знака, без облака и без лимитов.
          </div>
          {done ? (
            <div style={{ display: 'grid', gap: 6 }}>
              <button className="btn-accent btn-wide" onClick={() => void s.openExportFolder()}>
                <FolderOpen size={14} />
                Открыть папку с клипами
              </button>
              <button className="btn btn-wide" onClick={() => void s.startExport()}>
                Пересобрать пачку
              </button>
            </div>
          ) : (
            <button
              className="btn-accent btn-wide"
              disabled={running || !count}
              onClick={() => void s.startExport()}
            >
              <Download size={14} />
              {running
                ? `Рендер ${Math.round(s.exportState.percent)}%`
                : `Экспортировать ${count} ${plural(count, 'клип', 'клипа', 'клипов')}`}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
