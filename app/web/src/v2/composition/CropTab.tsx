import type { FaceTrajSnapshot } from '@/lib/framing';
import { useSession } from '@/state/session';
import { cn } from '@/lib/utils';
import { FORMATS, type FormatSpec } from '../constants';

export function CropTab({
  fmtSpec,
  effectiveCropX,
  horizontalLockedAt100,
  cropTargetId,
  hasValidFaceTraj,
  faceTraj,
  faceBusy,
  onRescanFace,
  onResetFaceTraj,
}: {
  fmtSpec: FormatSpec;
  effectiveCropX: number;
  horizontalLockedAt100: boolean;
  cropTargetId: number | null;
  hasValidFaceTraj: boolean;
  faceTraj: FaceTrajSnapshot | null;
  faceBusy: boolean;
  onRescanFace: () => void;
  onResetFaceTraj: () => void;
}) {
  const s = useSession();
  const crop = s.crop;
  const patchCrop = s.patchCrop;

  return (
    <div className="panel" style={{ display: 'flex', overflowY: 'auto' }}>
      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Формат кадра</div>
          <span className="sec-note">{fmtSpec.dims}</span>
        </div>
        <div className="chips">
          {FORMATS.slice(0, 4).map(f => (
            <button
              key={f.id}
              className={cn('chip', s.format === f.id && 'on')}
              onClick={() => s.setFormat(f.id)}
            >
              {f.label}
            </button>
          ))}
        </div>
      </div>

      {s.composition === 'blur' ? (
        <div className="sec">
          <div className="callout" style={{ marginTop: 0 }}>
            <p>
              Сейчас включён режим <b>«Весь кадр + размытие»</b> — исходник вписан целиком без
              обрезки. Чтобы двигать и приближать кадр, переключитесь на заполнение кадра.
            </p>
          </div>
          <button
            className="btn sm"
            style={{ width: '100%', justifyContent: 'center', marginTop: 8 }}
            onClick={() => s.setComposition('clean')}
          >
            Переключить на обрезку кадра
          </button>
        </div>
      ) : null}

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Положение и зум кадра</div>
          <span className="sec-note">
            X {Math.round(effectiveCropX)}% · Y {Math.round(crop.panY)}% · {Math.round(crop.zoom)}%
          </span>
        </div>
        <div className="range" style={{ marginTop: 6 }}>
          <div className="range-top">
            <span>Зум кадра</span>
            <b>{Math.round(crop.zoom)}%</b>
          </div>
          <input
            type="range"
            min={100}
            max={200}
            step={2}
            value={crop.zoom}
            disabled={s.composition === 'blur'}
            onChange={e => patchCrop({ zoom: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
        <div className="range" style={{ marginTop: 8 }}>
          <div className="range-top">
            <span>Сдвиг по горизонтали (X)</span>
            <b>{Math.round(crop.panX)}%</b>
          </div>
          <input
            type="range"
            min={0}
            max={100}
            value={crop.panX}
            disabled={s.composition === 'blur'}
            onChange={e => patchCrop({ panX: Number(e.target.value), track: false })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
        <div className="range" style={{ marginTop: 8 }}>
          <div className="range-top">
            <span>Сдвиг по вертикали (Y)</span>
            <b>{Math.round(crop.panY)}%</b>
          </div>
          <input
            type="range"
            min={0}
            max={100}
            value={crop.panY}
            disabled={s.composition === 'blur'}
            onChange={e => patchCrop({ panY: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
        {horizontalLockedAt100 ? (
          <div className="sec-sub" style={{ marginTop: 6, color: '#FFE66D' }}>
            Исходник уже совпадает с форматом {s.format}. Поставьте Зум 115–130%, чтобы двигать кадр
            влево/вправо и вверх/вниз.
          </div>
        ) : null}
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Авто-слежение за лицом</div>
          <span
            className={cn('sw', crop.track && 'on')}
            style={{ cursor: 'pointer' }}
            onClick={() => patchCrop({ track: !crop.track })}
          />
        </div>
        <div className="range" style={{ marginTop: 8 }}>
          <div className="range-top">
            <span>Плавность слежения</span>
            <b>{crop.smooth}%</b>
          </div>
          <input
            type="range"
            min={10}
            max={100}
            value={crop.smooth}
            onChange={e => patchCrop({ smooth: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
        <div className="range" style={{ marginTop: 8 }}>
          <div className="range-top">
            <span>Мёртвая зона</span>
            <b>{crop.dead}%</b>
          </div>
          <input
            type="range"
            min={0}
            max={25}
            value={crop.dead}
            onChange={e => patchCrop({ dead: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Траектория лица</div>
          <span className="sec-note">
            {faceTraj &&
            cropTargetId !== null &&
            faceTraj.clipId === cropTargetId &&
            faceTraj.faceCoveragePct > 0
              ? `${faceTraj.maxSpeedPctPerSec}%/с`
              : '≤ 12%/с'}
          </span>
        </div>
        <svg className="traj" viewBox="0 0 320 56" preserveAspectRatio="none">
          <line
            x1="0"
            y1="28"
            x2="320"
            y2="28"
            stroke="#2E3541"
            strokeWidth="1"
            strokeDasharray="3 4"
          />
          <path
            d={
              hasValidFaceTraj && faceTraj && faceTraj.points.length > 1
                ? faceTraj.points
                    .map((pt, idx) => {
                      const x = (idx / (faceTraj.points.length - 1)) * 320;
                      const y = 52 - (pt.xPercent / 100) * 48;
                      return `${idx === 0 ? 'M' : 'L'}${x.toFixed(1)} ${y.toFixed(1)}`;
                    })
                    .join(' ')
                : `M0 ${(52 - (effectiveCropX / 100) * 48).toFixed(1)} L320 ${(52 - (effectiveCropX / 100) * 48).toFixed(1)}`
            }
            fill="none"
            stroke="#FF6B35"
            strokeWidth="2"
          />
        </svg>
        <div className="tmeta">
          {faceBusy
            ? 'Ищу лицо спикера на кадрах клипа…'
            : faceTraj && cropTargetId !== null && faceTraj.clipId === cropTargetId
              ? !faceTraj.available
                ? 'Детектор лица недоступен — работает ручной сдвиг X/Y и Зум'
                : faceTraj.faceCoveragePct > 0
                  ? `${faceTraj.jumps} скачков · лицо в кадре ${faceTraj.faceCoveragePct}% · центр ${faceTraj.avgXPercent}%${!crop.track ? ' (выкл — ручной X)' : ''}`
                  : 'Лицо крупным планом не обнаружено — работает ручной сдвиг X/Y'
              : 'При включении тумблера лицо сканируется автоматически.'}
        </div>
        <button
          className="btn sm"
          style={{ width: '100%', justifyContent: 'center', marginTop: 8 }}
          disabled={!s.source || cropTargetId === null || faceBusy}
          onClick={() => {
            patchCrop({ track: true });
            onRescanFace();
          }}
        >
          {faceBusy ? 'Сканирую лицо…' : 'Пересканировать лицо на клипе'}
        </button>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Safe-зоны TikTok</div>
          <span
            className={cn('sw', s.safe && 'on')}
            style={{ cursor: 'pointer' }}
            onClick={() => s.setSafe(!s.safe)}
          />
        </div>
        <div className="sec-sub" style={{ marginTop: 4 }}>
          Сверху 10%, снизу 34%. Подсказка для проверки перекрытия кнопками.
        </div>
      </div>

      <div className="insp-foot">
        <button
          className="btn btn-wide"
          onClick={() => {
            patchCrop({ panX: 50, panY: 50, zoom: 100 });
            onResetFaceTraj();
          }}
        >
          Сбросить кадр по центру
        </button>
      </div>
    </div>
  );
}
