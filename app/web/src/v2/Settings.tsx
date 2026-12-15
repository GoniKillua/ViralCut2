import { Check, Gauge, Trash2, TriangleAlert, Zap } from 'lucide-react';
import { useEffect, useState } from 'react';

import { invoke, isTauri } from '@/lib/tauri';
import { useSession } from '@/state';
import { useSystemStats } from '@/hooks/useSystemStats';
import { fmtBytes } from '@/lib/format';
import { DEMO } from '@/lib/demo';
import { cn } from '@/lib/utils';
import type { EncoderId } from '@/lib/settings';
import { ZernioSettingsSection } from './PublishPanel';

const IS_WIN =
  typeof navigator !== 'undefined' && /win/i.test(navigator.platform || navigator.userAgent);
const OS_LABEL = IS_WIN ? 'Windows' : 'macOS';

const RENDER: { id: EncoderId; title: string; note: string; tag?: string; gpu?: boolean }[] = IS_WIN
  ? [
      {
        id: 'auto',
        title: 'Авто (GPU / CPU)',
        note: 'автоподбор NVENC / AMD AMF / Intel QSV / Vulkan / MF',
        tag: 'реком.',
        gpu: true,
      },
      {
        id: 'nvenc',
        title: 'GPU · NVIDIA NVENC',
        note: 'видеокарты GeForce / RTX / GTX',
        gpu: true,
      },
      { id: 'amf', title: 'GPU · AMD AMF', note: 'видеокарты Radeon RX / Vega / RDNA', gpu: true },
      {
        id: 'qsv',
        title: 'GPU · Intel QuickSync',
        note: 'Intel Arc и встроенная графика UHD / Iris',
        gpu: true,
      },
      {
        id: 'vulkan',
        title: 'GPU · Vulkan Video',
        note: 'универсальный аппаратный H.264 через Vulkan',
        gpu: true,
      },
      {
        id: 'mf',
        title: 'GPU · MediaFoundation',
        note: 'системный аппаратный H.264 Windows',
        gpu: true,
      },
      { id: 'libx264', title: 'CPU · libx264', note: 'универсальный, работает на любом ПК' },
    ]
  : [
      {
        id: 'auto',
        title: 'Авто (GPU / CPU)',
        note: 'VideoToolbox на macOS, иначе CPU',
        tag: 'реком.',
        gpu: true,
      },
      {
        id: 'videotoolbox',
        title: 'GPU · VideoToolbox',
        note: 'быстрее в 3–4× на Apple Silicon',
        tag: 'быстро',
        gpu: true,
      },
      { id: 'libx264', title: 'CPU · libx264', note: 'медленнее, меньше нагрев GPU' },
    ];

export function SettingsStage() {
  const s = useSession();
  const { stats } = useSystemStats(DEMO);
  const cpu = Math.max(1, stats?.cpuCount ?? 8);
  /* Точно та же формула, что в resources.rs: floor(total * percent / 100), минимум 1 поток. */
  const activeThreads = Math.max(1, Math.min(cpu, Math.floor((cpu * s.settings.limit) / 100)));
  const niceLevel = Math.round(((100 - s.settings.limit) / 80) * 15);
  const sliderPct = Math.max(0, Math.min(100, ((s.settings.limit - 20) / 80) * 100));

  return (
    <>
      <div className="stagebar">
        <div className="pill">
          <Gauge size={13} />
          <b>Производительность и система</b>
        </div>
        <div className="sb-right">
          <span className="sec-note">локально · без облака</span>
        </div>
      </div>

      <div
        style={{
          flex: 1,
          overflowY: 'auto',
          padding: '14px 16px',
          display: 'grid',
          gap: 12,
          alignContent: 'start',
        }}
      >
        <div className="plat">
          <span className="os">{OS_LABEL}</span>
          <span className="pt">
            <b>
              {IS_WIN ? 'Windows x64' : 'macOS'} ·{' '}
              {stats ? `${Math.round(stats.ramTotalMb / 1024)} ГБ RAM` : '—'}
            </b>
            <i>
              {IS_WIN ? 'MediaFoundation / NVENC' : 'VideoToolbox · Apple Vision'} ·{' '}
              {stats ? `${stats.cpuCount} потоков` : '—'}
            </i>
          </span>
        </div>

        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Кодирование видео (H.264)</div>
            <span className="sec-note">экспорт</span>
          </div>
          {RENDER.map(r => {
            const on = (s.settings.encoder ?? 'auto') === r.id;
            return (
              <button
                key={r.id}
                className={cn('opt', on && 'on')}
                style={{ width: '100%', textAlign: 'left' }}
                onClick={() => s.setEncoder(r.id)}
              >
                <span className="rad" />
                <span className="ot">
                  <b>{r.title}</b>
                  <i>{r.note}</i>
                </span>
                {r.tag && <span className={cn('otag', 'g')}>{r.tag}</span>}
                {r.gpu && <Zap size={13} style={{ color: 'var(--v2-accent)' }} />}
              </button>
            );
          })}
        </div>

        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Распознавание речи</div>
            <span className="sec-note">локально · Whisper Small</span>
          </div>
          <div className="avail">
            <span>Локальная модель (RU / EN · офлайн)</span>
            <span className="st ok">
              <Check size={11} />
              {activeThreads} из {cpu} потоков
            </span>
          </div>
        </div>

        <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Лимит нагрузки CPU</div>
            <span className="sec-note">
              {s.settings.limit}%
              {niceLevel > 0 ? ` · приоритет nice +${niceLevel}` : ' · полный приоритет'}
            </span>
          </div>
          <div className="slid">
            <span className="sl">Потоки</span>
            <div className="slider" style={{ position: 'relative', cursor: 'pointer' }}>
              <span className="fill" style={{ width: `${sliderPct}%` }} />
              <span className="knob" style={{ left: `${sliderPct}%` }} />
              <input
                type="range"
                min={20}
                max={100}
                step={5}
                value={s.settings.limit}
                onChange={e => s.setLimit(Number(e.target.value))}
                aria-label="Лимит ресурсов"
                style={{
                  position: 'absolute',
                  inset: '-8px 0',
                  width: '100%',
                  height: 22,
                  opacity: 0,
                  cursor: 'pointer',
                  margin: 0,
                }}
              />
            </div>
            <b>
              {activeThreads} из {cpu}
            </b>
          </div>
          <div className="chips" style={{ marginTop: 8 }}>
            {(
              [
                { label: 'Экономно (30%)', value: 30 },
                { label: 'Баланс (60%)', value: 60 },
                { label: 'Максимум (100%)', value: 100 },
              ] as const
            ).map(preset => (
              <button
                key={preset.value}
                className={cn('chip', s.settings.limit === preset.value && 'on')}
                onClick={() => s.setLimit(preset.value)}
              >
                {preset.label}
              </button>
            ))}
          </div>
          <div className="sec-sub" style={{ marginTop: 8 }}>
            Действует на декодеры, склейку 50/50, субтитры, Whisper, анализ, прокси предпросмотра и
            трекинг лица.
          </div>
        </div>
      </div>
    </>
  );
}

type BenchResult = {
  cpu_ms: number;
  gpu_ms: number;
  ratio: number;
  cpu_encoder: string;
  gpu_encoder: string;
};

export function SettingsInspector() {
  const s = useSession();
  const { stats } = useSystemStats(DEMO);
  const [bench, setBench] = useState<BenchResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [cache, setCache] = useState<{ bytes: number; files: number } | null>(null);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<{ bytes: number; files: number }>('cache_info')
      .then(res => setCache(res))
      .catch(() => undefined);
  }, []);

  const handleClearCache = async () => {
    if (!isTauri()) return;
    setClearing(true);
    try {
      const next = await invoke<{ bytes: number; files: number }>('clear_cache');
      setCache(next);
    } finally {
      setClearing(false);
    }
  };

  const runBench = async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await invoke<BenchResult>('bench_encoders', {
        path: s.source?.path ?? null,
        start: s.source ? Math.min(10, s.source.info.duration / 4) : 0,
      });
      setBench(result);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="panels">
      <div className="panel" style={{ display: 'flex', overflowY: 'auto' }}>
        <ZernioSettingsSection />
        <div className="sec">
          <div className="sec-h">
            <div className="sec-t">Возможности платформы</div>
            <span className="sec-note">{OS_LABEL}</span>
          </div>
          {IS_WIN ? (
            <>
              <div className="avail">
                <span>NVENC · AMF · QSV · Vulkan · MF</span>
                <span className="st ok">
                  <Check size={11} />
                  GPU
                </span>
              </div>
              <div className="avail">
                <span>Whisper (Vulkan / CPU)</span>
                <span className="st ok">авто</span>
              </div>
              <div className="avail">
                <span>libx264</span>
                <span className="st ok">
                  <Check size={11} />
                  CPU
                </span>
              </div>
            </>
          ) : (
            <>
              <div className="avail">
                <span>VideoToolbox H.264</span>
                <span className="st ok">
                  <Check size={11} />
                  GPU
                </span>
              </div>
              <div className="avail">
                <span>Apple Vision Face Track</span>
                <span className="st ok">
                  <Check size={11} />
                  встроен
                </span>
              </div>
              <div className="avail">
                <span>libx264</span>
                <span className="st ok">
                  <Check size={11} />
                  CPU
                </span>
              </div>
            </>
          )}
        </div>

        <div className="sec">
          <div className="sec-h">
            <div className="sec-t">Проверка скорости</div>
            <span className="sec-note">{bench ? 'только что' : 'на этой машине'}</span>
          </div>
          <div className="rec">
            <Check size={15} />
            <div>
              <b>{bench ? `GPU быстрее в ${bench.ratio}×` : 'Тест ещё не запускался'}</b>
              <span>
                {bench
                  ? `5 с ${s.source ? 'вашего видео' : 'тестового кадра'}: ${bench.cpu_ms} мс на ${bench.cpu_encoder} против ${bench.gpu_ms} мс на ${bench.gpu_encoder}.`
                  : 'Тест закодирует 5 секунд на CPU и на GPU и сравнит время на этой машине.'}
              </span>
            </div>
          </div>
          <button
            className="btn"
            style={{ width: '100%', justifyContent: 'center', marginTop: 9 }}
            onClick={() => void runBench()}
            disabled={busy}
          >
            {busy ? 'Считаю…' : 'Прогнать тест · ~15 с'}
          </button>
          {error ? (
            <div className="note-warn" style={{ marginTop: 9 }}>
              <TriangleAlert size={13} />
              <span>{error}</span>
            </div>
          ) : null}
        </div>

        <div className="sec">
          <div className="sec-h">
            <div className="sec-t">Загрузка сейчас</div>
            <span className="sec-note">HUD</span>
          </div>
          <div className="avail">
            <span>CPU</span>
            <span className="st ok">{stats ? `${Math.round(stats.cpuPercent)}%` : '—'}</span>
          </div>
          <div className="avail">
            <span>GPU</span>
            <span className="st ok">
              {stats?.gpuPercent != null ? `${Math.round(stats.gpuPercent)}%` : 'н/д'}
            </span>
          </div>
          <div className="avail">
            <span>RAM</span>
            <span className="st ok">
              {stats
                ? `${(stats.ramUsedMb / 1024).toFixed(1)} / ${Math.round(stats.ramTotalMb / 1024)} ГБ`
                : '—'}
            </span>
          </div>
          <div className="avail">
            <span>Диск свободно</span>
            <span className="st ok">
              {stats
                ? `${Math.round(stats.diskFreeGb)} из ${Math.round(stats.diskTotalGb)} ГБ`
                : '—'}
            </span>
          </div>
        </div>

        <div className="sec" style={{ borderBottom: 0 }}>
          <div className="sec-h">
            <div className="sec-t">Временный кэш</div>
            <span className="sec-note">
              {cache ? `${fmtBytes(cache.bytes)} · ${cache.files} ф.` : 'прокси и волны'}
            </span>
          </div>
          <div className="sec-sub">
            Временные прокси предпросмотра, огибающие звука и черновики субтитров на диске.
          </div>
          <button
            className="btn sm"
            style={{ width: '100%', justifyContent: 'center', marginTop: 8 }}
            disabled={clearing || !cache || cache.files === 0}
            onClick={() => void handleClearCache()}
          >
            <Trash2 size={12} />
            {clearing
              ? 'Очищаю…'
              : cache && cache.bytes > 0
                ? `Очистить кэш (${fmtBytes(cache.bytes)})`
                : 'Кэш чист'}
          </button>
        </div>
      </div>
    </div>
  );
}
