/**
 * Баннер с озвучкой (из boCut): PNG / GIF / WEBM / MP4, удаление зелёного или чёрного фона,
 * однократная вставка в паузу речи и приглушение основного звука на время показа.
 */
import { useEffect, useState } from 'react';

import { setTimedBanner, useBocut, type KeyMode } from '@/lib/bocut';
import { invoke, isTauri } from '@/lib/tauri';
import { cn } from '@/lib/utils';

import { Hint, Range, Toggle } from './bocutUi';

const KEY_MODES: { id: KeyMode; label: string }[] = [
  { id: 'none', label: 'Без удаления' },
  { id: 'green', label: 'Зелёный фон' },
  { id: 'black', label: 'Чёрный фон' },
  { id: 'black_screen', label: 'Чёрный (свечение)' },
];

export function TimedBannerPanel() {
  const tb = useBocut().timedBanner;
  const [preview, setPreview] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const name = tb.path ? tb.path.split(/[\\/]/).pop() : '';
  const isStill = /\.(png|jpe?g|webp|bmp)$/i.test(tb.path);

  useEffect(() => {
    let alive = true;
    if (!tb.path || !isTauri()) {
      setPreview(null);
      return;
    }
    const timer = window.setTimeout(() => {
      invoke<string>('banner_preview', {
        path: tb.path,
        keyMode: tb.keyMode,
        keyColor: tb.keyColor || null,
        similarity: tb.similarity,
        blend: tb.blend,
      })
        .then(uri => {
          if (!alive) return;
          setPreview(uri ?? null);
          setErr(null);
        })
        .catch(e => alive && setErr(e instanceof Error ? e.message : String(e)));
    }, 250);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [tb.path, tb.keyMode, tb.keyColor, tb.similarity, tb.blend]);

  const pick = async () => {
    const path = await invoke<string | null>('pick_timed_banner').catch(() => null);
    if (path) setTimedBanner({ path, enabled: true });
  };

  return (
    <div className="sec">
      <div className="sec-h">
        <div className="sec-t">Баннер с озвучкой</div>
        <span className="sec-note">один раз в паузе речи</span>
      </div>
      <Toggle
        title="Вставлять рекламный баннер"
        note={tb.path ? name : 'PNG · GIF · WEBM · MP4 · MOV — со звуком или без'}
        on={tb.enabled}
        disabled={!tb.path}
        onChange={on => setTimedBanner({ enabled: on })}
      />
      <div style={{ display: 'flex', gap: 6, marginTop: 8 }}>
        <button className="btn sm" onClick={() => void pick()}>
          {tb.path ? 'Заменить файл…' : 'Выбрать файл…'}
        </button>
        {tb.path ? (
          <button className="btn sm" onClick={() => setTimedBanner({ path: '', enabled: false })}>
            Убрать
          </button>
        ) : null}
      </div>

      {tb.path ? (
        <>
          <div className="sec-h" style={{ marginTop: 12 }}>
            <div className="sec-t" style={{ fontSize: 11 }}>
              Удаление фона (хромакей)
            </div>
          </div>
          <div className="chips">
            {KEY_MODES.map(m => (
              <button
                key={m.id}
                className={cn('chip', tb.keyMode === m.id && 'on')}
                onClick={() => setTimedBanner({ keyMode: m.id })}
              >
                {m.label}
              </button>
            ))}
          </div>
          {tb.keyMode === 'green' ? (
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 8 }}>
              <input
                type="color"
                value={tb.keyColor || '#00b140'}
                onChange={e => setTimedBanner({ keyColor: e.target.value })}
                style={{ width: 32, height: 24, border: 'none', background: 'none' }}
              />
              <span style={{ fontSize: 10, color: 'var(--v2-text3)' }}>
                {tb.keyColor
                  ? `цвет ключа ${tb.keyColor}`
                  : 'цвет определяется автоматически по углам'}
              </span>
              {tb.keyColor ? (
                <button className="link" onClick={() => setTimedBanner({ keyColor: '' })}>
                  авто
                </button>
              ) : null}
            </div>
          ) : null}
          {tb.keyMode !== 'none' ? (
            <>
              <Range
                label="Сила ключа"
                value={tb.similarity}
                min={0.05}
                max={0.6}
                step={0.01}
                digits={2}
                onChange={v => setTimedBanner({ similarity: v })}
              />
              <Range
                label="Мягкость края"
                value={tb.blend}
                min={0}
                max={0.4}
                step={0.01}
                digits={2}
                onChange={v => setTimedBanner({ blend: v })}
              />
            </>
          ) : null}
          <div
            style={{
              marginTop: 8,
              borderRadius: 6,
              border: '1px solid #232936',
              minHeight: 60,
              display: 'grid',
              placeItems: 'center',
              backgroundColor: '#2a2f3a',
              backgroundImage:
                'linear-gradient(45deg,#353b48 25%,transparent 25%),linear-gradient(-45deg,#353b48 25%,transparent 25%),linear-gradient(45deg,transparent 75%,#353b48 75%),linear-gradient(-45deg,transparent 75%,#353b48 75%)',
              backgroundSize: '16px 16px',
              backgroundPosition: '0 0,0 8px,8px -8px,-8px 0',
            }}
          >
            {preview ? (
              <img
                src={preview}
                alt="превью баннера"
                style={{ maxWidth: '100%', maxHeight: 140 }}
              />
            ) : (
              <span style={{ fontSize: 10, color: 'var(--v2-text3)' }}>
                {err ?? 'превью появится в приложении'}
              </span>
            )}
          </div>

          <Range
            label="Ширина"
            value={tb.scale}
            min={20}
            max={100}
            suffix=" %"
            onChange={v => setTimedBanner({ scale: v })}
          />
          <Range
            label="Позиция по X"
            value={tb.x}
            min={0}
            max={100}
            suffix=" %"
            onChange={v => setTimedBanner({ x: v })}
          />
          <Range
            label="Позиция по Y"
            value={tb.y}
            min={0}
            max={100}
            suffix=" %"
            onChange={v => setTimedBanner({ y: v })}
          />
          {isStill ? (
            <Range
              label="Показ картинки"
              value={tb.stillDuration}
              min={1}
              max={15}
              step={0.5}
              digits={1}
              suffix=" с"
              onChange={v => setTimedBanner({ stillDuration: v })}
            />
          ) : null}

          <div className="sec-h" style={{ marginTop: 12 }}>
            <div className="sec-t" style={{ fontSize: 11 }}>
              Звук
            </div>
          </div>
          <Range
            label="Громкость озвучки"
            value={tb.volume}
            min={0}
            max={200}
            suffix=" %"
            onChange={v => setTimedBanner({ volume: v })}
          />
          <Range
            label="Основной звук во время баннера"
            value={tb.duck}
            min={0}
            max={100}
            suffix=" %"
            onChange={v => setTimedBanner({ duck: v })}
          />

          <div className="sec-h" style={{ marginTop: 12 }}>
            <div className="sec-t" style={{ fontSize: 11 }}>
              Когда вставлять
            </div>
          </div>
          <Range
            label="Окно: с"
            value={tb.windowStart}
            min={0}
            max={60}
            suffix=" с"
            onChange={v => setTimedBanner({ windowStart: v, windowEnd: Math.max(v, tb.windowEnd) })}
          />
          <Range
            label="Окно: по"
            value={tb.windowEnd}
            min={0}
            max={90}
            suffix=" с"
            onChange={v => setTimedBanner({ windowEnd: Math.max(v, tb.windowStart) })}
          />
          <Hint>
            Баннер ставится один раз в самую длинную паузу речи внутри окна и заканчивается минимум
            за 3 с до конца клипа. Если клип короче — окно сдвигается раньше. Итог по каждому клипу
            пишется в «ПАСПОРТ_ПАЧКИ.txt».
          </Hint>
        </>
      ) : null}
    </div>
  );
}
