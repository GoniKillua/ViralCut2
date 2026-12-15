/**
 * Сплит «Вебка + Экран» (из boCut): автопоиск вебки по кадру, ручное выделение мышью,
 * быстрые углы, пресеты стримеров и живая схема итогового кадра 9:16.
 */
import { useEffect, useRef, useState } from 'react';

import {
  CORNER_PRESETS,
  applyPreset,
  deletePreset,
  normalizeRegion,
  savePreset,
  setWebcam,
  useBocut,
  type Region,
} from '@/lib/bocut';
import { invoke, isTauri } from '@/lib/tauri';
import { cn } from '@/lib/utils';

import { Hint, Range, Toggle } from './bocutUi';

type Props = {
  sourcePath: string | null;
  duration: number;
  /** Время кадра для разметки (обычно начало активного клипа). */
  time: number;
  hasSecond: boolean;
};

type Detected = { x: number; y: number; w: number; h: number; method: string; confidence: number };

export function WebcamSplitPanel({ sourcePath, duration, time, hasSecond }: Props) {
  const b = useBocut();
  const cam = b.webcam;
  const [frame, setFrame] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ text: string; tone: 'muted' | 'warn' | 'ok' } | null>(null);
  const [drag, setDrag] = useState<{
    a: { x: number; y: number };
    b: { x: number; y: number };
  } | null>(null);
  const [presetName, setPresetName] = useState('');
  const boxRef = useRef<HTMLDivElement | null>(null);

  const frameTime = Math.max(0, Math.min(Math.max(0, duration - 0.5), time || duration * 0.35));

  useEffect(() => {
    let alive = true;
    if (!sourcePath) {
      setFrame(null);
      return;
    }
    invoke<string>('preview_frame', { path: sourcePath, time: frameTime })
      .then(uri => alive && setFrame(uri ?? null))
      .catch(() => alive && setFrame(null));
    return () => {
      alive = false;
    };
  }, [sourcePath, frameTime]);

  const pointFromEvent = (e: React.PointerEvent) => {
    const r = boxRef.current?.getBoundingClientRect();
    if (!r) return { x: 0, y: 0 };
    return {
      x: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)),
      y: Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)),
    };
  };

  const detect = async () => {
    if (!sourcePath) return;
    if (!isTauri()) {
      setMsg({ text: 'Автопоиск доступен только в приложении.', tone: 'warn' });
      return;
    }
    setBusy(true);
    setMsg({ text: 'Ищу вебку по нескольким кадрам…', tone: 'muted' });
    try {
      const found = await invoke<Detected | null>('detect_webcam', { path: sourcePath });
      if (found) {
        setWebcam({
          region: { x: found.x, y: found.y, w: found.w, h: found.h },
          method: found.method,
        });
        setMsg({
          text:
            found.method === 'border'
              ? `Вебка найдена по рамке (уверенность ${(found.confidence * 100).toFixed(0)} %).`
              : 'Рамки нет — взял область вокруг лица. Подправьте мышью, если нужно.',
          tone: 'ok',
        });
      } else {
        setMsg({
          text: 'Вебка не найдена (нет лица в углу кадра или это Just Chatting). Выделите область мышью или выберите угол.',
          tone: 'warn',
        });
      }
    } catch (error) {
      setMsg({
        text: `Ошибка поиска: ${error instanceof Error ? error.message : String(error)}`,
        tone: 'warn',
      });
    } finally {
      setBusy(false);
    }
  };

  const shown: Region | null = drag ? normalizeRegion(drag.a, drag.b) : cam.region;

  return (
    <div className="sec">
      <div className="sec-h">
        <div className="sec-t">Вебка + Экран</div>
        <span className="sec-note">
          {cam.region
            ? cam.method === 'manual'
              ? 'выделено вручную'
              : cam.method === 'preset'
                ? 'из пресета'
                : 'найдено автоматически'
            : 'область не выбрана'}
        </span>
      </div>

      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
        <button className="btn-accent" disabled={!sourcePath || busy} onClick={() => void detect()}>
          {busy ? 'Ищу…' : '🔍 Найти вебку'}
        </button>
        {cam.region ? (
          <button className="btn sm" onClick={() => setWebcam({ region: null, method: null })}>
            Сбросить
          </button>
        ) : null}
      </div>
      {msg ? <Hint tone={msg.tone}>{msg.text}</Hint> : null}

      <Hint>Или выделите область вебки мышью прямо на кадре:</Hint>
      <div
        ref={boxRef}
        onPointerDown={e => {
          (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
          const p = pointFromEvent(e);
          setDrag({ a: p, b: p });
        }}
        onPointerMove={e => drag && setDrag({ a: drag.a, b: pointFromEvent(e) })}
        onPointerUp={() => {
          if (drag) {
            const r = normalizeRegion(drag.a, drag.b);
            if (r.w > 0.03 && r.h > 0.03) setWebcam({ region: r, method: 'manual' });
          }
          setDrag(null);
        }}
        style={{
          position: 'relative',
          marginTop: 6,
          width: '100%',
          aspectRatio: '16 / 9',
          borderRadius: 6,
          overflow: 'hidden',
          background: '#0b0d12',
          border: '1px solid #232936',
          cursor: 'crosshair',
          userSelect: 'none',
          touchAction: 'none',
        }}
      >
        {frame ? (
          <img
            src={frame}
            alt="кадр исходника"
            draggable={false}
            style={{ width: '100%', height: '100%', objectFit: 'fill', pointerEvents: 'none' }}
          />
        ) : (
          <div
            style={{
              position: 'absolute',
              inset: 0,
              display: 'grid',
              placeItems: 'center',
              fontSize: 10,
              color: 'var(--v2-text3)',
            }}
          >
            {sourcePath ? 'загружаю кадр…' : 'сначала выберите видео'}
          </div>
        )}
        {shown ? (
          <div
            style={{
              position: 'absolute',
              left: `${shown.x * 100}%`,
              top: `${shown.y * 100}%`,
              width: `${shown.w * 100}%`,
              height: `${shown.h * 100}%`,
              border: '2px solid #FF6B35',
              boxShadow: '0 0 0 9999px rgba(0,0,0,0.45)',
              borderRadius: 3,
              pointerEvents: 'none',
            }}
          />
        ) : null}
      </div>

      <div className="chips" style={{ marginTop: 8 }}>
        {CORNER_PRESETS.map(c => (
          <button
            key={c.id}
            className="chip"
            onClick={() => setWebcam({ region: c.region, method: 'manual' })}
          >
            {c.label}
          </button>
        ))}
      </div>

      <div className="sec-h" style={{ marginTop: 12 }}>
        <div className="sec-t" style={{ fontSize: 11 }}>
          Пресеты стримеров
        </div>
      </div>
      {b.presets.length ? (
        <div className="chips">
          {b.presets.map(p => (
            <span
              key={p.name}
              className="chip"
              style={{ display: 'inline-flex', gap: 6, alignItems: 'center' }}
            >
              <span
                style={{ cursor: 'pointer' }}
                onClick={() => applyPreset(p.name)}
                title="Применить пресет"
              >
                {p.name}
              </span>
              <span
                style={{ cursor: 'pointer', opacity: 0.6 }}
                title="Удалить пресет"
                onClick={() => deletePreset(p.name)}
              >
                ×
              </span>
            </span>
          ))}
        </div>
      ) : (
        <Hint>Сохраните область вебки под ником стримера, чтобы потом применять в один клик.</Hint>
      )}
      <div style={{ display: 'flex', gap: 6, marginTop: 6 }}>
        <input
          value={presetName}
          placeholder="Ник стримера"
          onChange={e => setPresetName(e.target.value)}
          style={{
            flex: 1,
            minWidth: 0,
            background: '#0f1218',
            border: '1px solid #232936',
            borderRadius: 6,
            color: 'var(--v2-text)',
            padding: '5px 8px',
            fontSize: 11,
          }}
        />
        <button
          className="btn sm"
          disabled={!cam.region || !presetName.trim()}
          onClick={() => {
            savePreset(presetName);
            setPresetName('');
          }}
        >
          Сохранить
        </button>
      </div>

      <Range
        label="Высота вебки"
        value={cam.camPct}
        min={20}
        max={60}
        suffix=" %"
        onChange={v => setWebcam({ camPct: v })}
      />
      <div className="chips" style={{ marginTop: 8 }}>
        <button
          className={cn('chip', cam.camTop && 'on')}
          onClick={() => setWebcam({ camTop: true })}
        >
          Вебка сверху
        </button>
        <button
          className={cn('chip', !cam.camTop && 'on')}
          onClick={() => setWebcam({ camTop: false })}
        >
          Вебка снизу
        </button>
      </div>
      <Toggle
        title="Линия-разделитель"
        note="тонкая полоса на стыке вебки и экрана"
        on={cam.separator}
        onChange={on => setWebcam({ separator: on })}
      />
      <Toggle
        title="Залипалка вместо экрана"
        note={
          hasSecond
            ? 'под вебкой — второе видео из библиотеки ниже'
            : 'выберите второе видео в библиотеке ниже'
        }
        on={cam.retention}
        onChange={on => setWebcam({ retention: on })}
      />
      <Hint>
        Часть экрана игры по горизонтали выбирается ползунком «Сдвиг по X» во вкладке «Кадр».
      </Hint>
      <SplitSchema
        frame={frame}
        region={cam.region}
        camPct={cam.camPct}
        camTop={cam.camTop}
        retention={cam.retention && hasSecond}
      />
    </div>
  );
}

/** Схема итогового кадра 9:16, нарисованная на canvas из того же кадра. */
function SplitSchema(props: {
  frame: string | null;
  region: Region | null;
  camPct: number;
  camTop: boolean;
  retention: boolean;
}) {
  const { frame, region, camPct, camTop, retention } = props;
  const ref = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    const W = canvas.width;
    const H = canvas.height;
    ctx.fillStyle = '#0b0d12';
    ctx.fillRect(0, 0, W, H);
    if (!frame || !region) return;
    const img = new Image();
    img.onload = () => {
      const iw = img.naturalWidth;
      const ih = img.naturalHeight;
      const camH = Math.round((H * camPct) / 100);
      const otherH = H - camH;
      const camY = camTop ? 0 : otherH;
      const otherY = camTop ? camH : 0;
      const drawCover = (
        sx: number,
        sy: number,
        sw: number,
        sh: number,
        dy: number,
        dh: number
      ) => {
        const k = Math.max(W / sw, dh / sh);
        const cw = W / k;
        const ch = dh / k;
        ctx.drawImage(img, sx + (sw - cw) / 2, sy + (sh - ch) / 2, cw, ch, 0, dy, W, dh);
      };
      drawCover(region.x * iw, region.y * ih, region.w * iw, region.h * ih, camY, camH);
      if (retention) {
        ctx.fillStyle = '#1b2230';
        ctx.fillRect(0, otherY, W, otherH);
        ctx.fillStyle = '#8b94a7';
        ctx.font = '10px sans-serif';
        ctx.textAlign = 'center';
        ctx.fillText('залипалка', W / 2, otherY + otherH / 2);
      } else {
        drawCover(0, 0, iw, ih, otherY, otherH);
      }
    };
    img.src = frame;
  }, [frame, region, camPct, camTop, retention]);
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginTop: 10 }}>
      <canvas
        ref={ref}
        width={108}
        height={192}
        style={{ borderRadius: 6, border: '1px solid #232936' }}
      />
      <Hint>Схема итогового кадра 9:16. Точный результат — после экспорта.</Hint>
    </div>
  );
}
