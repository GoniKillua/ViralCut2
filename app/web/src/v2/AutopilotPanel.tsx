/**
 * Автопилот: список каналов YouTube / Twitch, автоматическая нарезка каждого нового видео
 * и лента готовых результатов. Вся работа идёт в ядре, интерфейс только опрашивает статус.
 */
import { useCallback, useEffect, useState } from 'react';

import { loadExportTemplate } from '@/lib/bocut';
import type { SourceMode } from '@/lib/sourceMode';
import { invoke, isTauri } from '@/lib/tauri';
import { cn } from '@/lib/utils';

import { Hint, Range, Toggle } from './bocutUi';

type ChannelConfig = { url: string; enabled: boolean };
type AutopilotConfig = {
  enabled: boolean;
  channels: ChannelConfig[];
  intervalMin: number;
  top: number;
  minVideoSec: number;
  quality: number;
  useSpeech: boolean;
  deleteSource: boolean;
  cookiesFromBrowser?: string | null;
  outputDir?: string | null;
  template?: unknown;
};
type VideoRef = {
  id: string;
  url: string;
  title: string;
  channel: string;
  duration?: number | null;
};
type ChannelState = {
  title: string;
  lastError?: string | null;
  lastCheck?: number | null;
  baselined: boolean;
};
type ResultItem = {
  video: VideoRef;
  finishedAt: number;
  ok: boolean;
  folder?: string | null;
  files: string[];
  skipped?: string | null;
  error?: string | null;
};
export type AutopilotStatus = {
  config: AutopilotConfig;
  channels: Record<string, ChannelState>;
  queue: VideoRef[];
  results: ResultItem[];
  busy: boolean;
  phase: string;
  message: string;
  percent: number;
  current?: VideoRef | null;
  lastCheck?: number | null;
  nextCheck?: number | null;
};

/** Переключатель «Вручную / Автопилот» над экраном источника. */
export function SourceModeSwitch({
  mode,
  onChange,
}: {
  mode: SourceMode;
  onChange: (m: SourceMode) => void;
}) {
  return (
    <div className="chips" style={{ padding: '10px 16px 0', gap: 6 }}>
      <button className={cn('chip', mode === 'manual' && 'on')} onClick={() => onChange('manual')}>
        ✋ Вручную — своя ссылка или файл
      </button>
      <button className={cn('chip', mode === 'auto' && 'on')} onClick={() => onChange('auto')}>
        🤖 Автопилот — новые видео с каналов
      </button>
    </div>
  );
}

function fmtTime(sec?: number | null): string {
  if (!sec) return '—';
  return new Date(sec * 1000).toLocaleString('ru-RU', {
    day: '2-digit',
    month: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

const PHASE_LABEL: Record<string, string> = {
  check: 'Проверка каналов',
  download: 'Скачивание',
  analyze: 'Поиск моментов',
  transcribe: 'Субтитры',
  export: 'Нарезка',
};

const inputStyle = {
  background: '#0f1218',
  border: '1px solid #232936',
  borderRadius: 6,
  color: 'var(--v2-text)',
  padding: '7px 10px',
  fontSize: 12,
} as const;

export function AutopilotPanel() {
  const [st, setSt] = useState<AutopilotStatus | null>(null);
  const [draftUrl, setDraftUrl] = useState('');
  const [error, setError] = useState<string | null>(null);
  const template = loadExportTemplate();

  const refresh = useCallback(async () => {
    if (!isTauri()) return;
    try {
      const next = await invoke<AutopilotStatus>('autopilot_status');
      if (next) setSt(next);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 2000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const save = async (patch: Partial<AutopilotConfig>) => {
    if (!st) return;
    setError(null);
    try {
      const next = await invoke<AutopilotStatus>('autopilot_set_config', {
        config: {
          ...st.config,
          ...patch,
          template: loadExportTemplate() ?? st.config.template ?? null,
        },
      });
      if (next) setSt(next);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  if (!isTauri()) {
    return (
      <div style={{ padding: 24 }}>
        <Hint tone="warn">Автопилот работает только в приложении ViralCut2.</Hint>
      </div>
    );
  }
  if (!st)
    return (
      <div style={{ padding: 24, fontSize: 12, color: 'var(--v2-text3)' }}>
        Загрузка автопилота…
      </div>
    );

  const cfg = st.config;
  const addChannel = () => {
    const url = draftUrl.trim();
    if (!url) return;
    if (cfg.channels.some(c => c.url === url)) return;
    setDraftUrl('');
    void save({ channels: [...cfg.channels, { url, enabled: true }] });
  };

  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: 'minmax(320px, 1fr) minmax(320px, 1.2fr)',
        gap: 16,
        padding: 16,
        width: '100%',
        overflow: 'auto',
      }}
    >
      {/* ---- левая колонка: каналы и настройки ---- */}
      <div style={{ display: 'grid', gap: 12, alignContent: 'start' }}>
        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <Toggle
            title={cfg.enabled ? 'Автопилот включён' : 'Автопилот выключен'}
            note={
              cfg.enabled
                ? `проверка каждые ${cfg.intervalMin} мин · следующая ${fmtTime(st.nextCheck)}`
                : 'включите, и новые видео с каналов будут нарезаться сами'
            }
            on={cfg.enabled}
            onChange={on => void save({ enabled: on })}
          />
          {st.busy || st.phase !== 'idle' ? (
            <div style={{ marginTop: 8 }}>
              <div style={{ fontSize: 11, color: 'var(--v2-text2)' }}>
                {PHASE_LABEL[st.phase] ?? 'Работаю'} · {st.message}
              </div>
              <div style={{ height: 4, borderRadius: 2, background: '#232936', marginTop: 4 }}>
                <div
                  style={{
                    width: `${st.percent}%`,
                    height: '100%',
                    borderRadius: 2,
                    background: 'var(--v2-accent)',
                  }}
                />
              </div>
            </div>
          ) : null}
          <div style={{ display: 'flex', gap: 6, marginTop: 8 }}>
            <button
              className="btn sm"
              disabled={!cfg.channels.length}
              onClick={() => void invoke('autopilot_check_now').then(() => refresh())}
            >
              Проверить сейчас
            </button>
          </div>
          {error ? <Hint tone="warn">{error}</Hint> : null}
        </div>

        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Каналы</div>
            <span className="sec-note">{cfg.channels.length || 'нет'}</span>
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            <input
              value={draftUrl}
              placeholder="youtube.com/@канал или twitch.tv/ник"
              onChange={e => setDraftUrl(e.target.value)}
              onKeyDown={e => e.key === 'Enter' && addChannel()}
              style={{ ...inputStyle, flex: 1, minWidth: 0 }}
            />
            <button className="btn-accent" onClick={addChannel}>
              Добавить
            </button>
          </div>
          <div style={{ display: 'grid', gap: 6, marginTop: 8 }}>
            {cfg.channels.map(ch => {
              const cs = st.channels[ch.url];
              const twitch = ch.url.includes('twitch.tv');
              return (
                <div
                  key={ch.url}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    padding: '6px 8px',
                    borderRadius: 7,
                    background: '#131720',
                    border: '1px solid #232936',
                  }}
                >
                  <span
                    style={{
                      fontSize: 10,
                      fontWeight: 700,
                      color: twitch ? '#a970ff' : '#ff4d4d',
                      width: 22,
                    }}
                  >
                    {twitch ? 'TW' : 'YT'}
                  </span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: 11.5,
                        color: 'var(--v2-text)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {cs?.title || ch.url}
                    </div>
                    <div
                      style={{
                        fontSize: 9.5,
                        color: cs?.lastError ? '#f5a524' : 'var(--v2-text3)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                      title={cs?.lastError ?? ''}
                    >
                      {cs?.lastError
                        ? `ошибка: ${cs.lastError}`
                        : cs?.lastCheck
                          ? `проверен ${fmtTime(cs.lastCheck)}${cs.baselined ? ' · ждёт новых видео' : ''}`
                          : 'ещё не проверялся'}
                    </div>
                  </div>
                  <span
                    className={cn('sw', ch.enabled && 'on')}
                    style={{ cursor: 'pointer' }}
                    title={ch.enabled ? 'Пауза для этого канала' : 'Включить канал'}
                    onClick={() =>
                      void save({
                        channels: cfg.channels.map(c =>
                          c.url === ch.url ? { ...c, enabled: !c.enabled } : c
                        ),
                      })
                    }
                  />
                  <button
                    className="link"
                    title="Убрать канал"
                    onClick={() =>
                      void save({ channels: cfg.channels.filter(c => c.url !== ch.url) })
                    }
                  >
                    ×
                  </button>
                </div>
              );
            })}
          </div>
          <Hint>
            Видео, которые уже есть на канале в момент добавления, не режутся — только новые.
            Twitch-VOD режется после окончания стрима.
          </Hint>
        </div>

        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Как резать</div>
          </div>
          <Range
            label="Проверять каждые"
            value={cfg.intervalMin}
            min={5}
            max={240}
            step={5}
            suffix=" мин"
            onChange={v => void save({ intervalMin: v })}
          />
          <Range
            label="Клипов с одного видео"
            value={cfg.top}
            min={1}
            max={20}
            onChange={v => void save({ top: v })}
          />
          <Range
            label="Пропускать видео короче"
            value={cfg.minVideoSec / 60}
            min={1}
            max={30}
            suffix=" мин"
            onChange={v => void save({ minVideoSec: v * 60 })}
          />
          <div className="chips" style={{ marginTop: 8 }}>
            {[720, 1080, 1440].map(q => (
              <button
                key={q}
                className={cn('chip', cfg.quality === q && 'on')}
                onClick={() => void save({ quality: q })}
              >
                {q}p
              </button>
            ))}
          </div>
          <Toggle
            title="Искать моменты по речи"
            note="точнее, но дольше (локальный Whisper)"
            on={cfg.useSpeech}
            onChange={on => void save({ useSpeech: on })}
          />
          <Toggle
            title="Удалять исходник после нарезки"
            note="экономит место на диске"
            on={cfg.deleteSource}
            onChange={on => void save({ deleteSource: on })}
          />
          <Hint tone={template ? 'ok' : 'warn'}>
            {template
              ? `Формат, композиция, субтитры и баннеры — из вашего последнего экспорта (${new Date(template.savedAt ?? Date.now()).toLocaleString('ru-RU')}). Поменяли настройки — сделайте один экспорт вручную, автопилот подхватит.`
              : 'Сделайте хотя бы один экспорт вручную с нужными настройками — автопилот будет резать так же. Пока используется 9:16 с размытым фоном.'}
          </Hint>
          {template ? (
            <button className="btn sm" style={{ marginTop: 6 }} onClick={() => void save({})}>
              Обновить шаблон из последнего экспорта
            </button>
          ) : null}
        </div>
      </div>

      {/* ---- правая колонка: очередь и результаты ---- */}
      <div style={{ display: 'grid', gap: 12, alignContent: 'start' }}>
        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Очередь</div>
            <span className="sec-note">{st.queue.length || 'пусто'}</span>
          </div>
          {st.queue.length ? (
            st.queue.map(v => (
              <div
                key={v.id}
                style={{
                  fontSize: 11,
                  color: st.current?.id === v.id ? 'var(--v2-accent)' : 'var(--v2-text2)',
                  padding: '3px 0',
                }}
              >
                {st.current?.id === v.id ? '▶ ' : '• '}
                {v.title}
              </div>
            ))
          ) : (
            <Hint>Новых видео пока нет.</Hint>
          )}
        </div>

        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Готовые нарезки</div>
            {st.results.length ? (
              <button
                className="link"
                onClick={() =>
                  void invoke<AutopilotStatus>('autopilot_clear_results').then(s => s && setSt(s))
                }
              >
                очистить
              </button>
            ) : null}
          </div>
          {st.results.length ? (
            <div style={{ display: 'grid', gap: 6 }}>
              {st.results.map(r => (
                <div
                  key={`${r.video.id}-${r.finishedAt}`}
                  style={{
                    padding: '8px 10px',
                    borderRadius: 8,
                    background: '#131720',
                    border: `1px solid ${r.error ? '#5a3a12' : '#232936'}`,
                  }}
                >
                  <div style={{ fontSize: 12, color: 'var(--v2-text)', fontWeight: 600 }}>
                    {r.video.title}
                  </div>
                  <div style={{ fontSize: 10, color: 'var(--v2-text3)', marginTop: 2 }}>
                    {st.channels[r.video.channel]?.title || r.video.channel} ·{' '}
                    {fmtTime(r.finishedAt)}
                  </div>
                  <div
                    style={{
                      fontSize: 11,
                      marginTop: 4,
                      color: r.error ? '#f5a524' : r.skipped ? 'var(--v2-text3)' : '#3ecf8e',
                    }}
                  >
                    {r.error
                      ? `Ошибка: ${r.error}`
                      : r.skipped
                        ? `Пропущено: ${r.skipped}`
                        : `✓ ${r.files.length} клипов`}
                  </div>
                  <div style={{ display: 'flex', gap: 6, marginTop: 6 }}>
                    {r.folder ? (
                      <button
                        className="btn sm"
                        onClick={() => void invoke('open_folder', { path: r.folder })}
                      >
                        Открыть папку
                      </button>
                    ) : null}
                    <button
                      className="btn sm"
                      onClick={() => void invoke('open_url', { url: r.video.url })}
                    >
                      Оригинал
                    </button>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <Hint>Здесь появятся нарезки, сделанные автоматически.</Hint>
          )}
        </div>
      </div>
    </div>
  );
}
