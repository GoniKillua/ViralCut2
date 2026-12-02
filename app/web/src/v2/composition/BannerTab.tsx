import { FolderOpen, Shield } from 'lucide-react';

import { useSession } from '@/state/session';
import { cn } from '@/lib/utils';

export function BannerTab({ onDone }: { onDone: () => void }) {
  const s = useSession();
  const bannerScale = s.banner?.scale ?? 40;

  return (
    <div className="panel" style={{ display: 'flex', overflowY: 'auto' }}>
      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">PNG-баннер</div>
          <span
            className={cn('sw', s.banner?.enabled && 'on')}
            style={{ cursor: 'pointer' }}
            onClick={() =>
              s.banner ? s.patchBanner({ enabled: !s.banner.enabled }) : void s.pickBanner()
            }
          />
        </div>
        <div className="file-card">
          <div className="file-thumb">
            <span className="sq" />
            <span className="bars">
              <i />
              <i />
              <i />
            </span>
          </div>
          <div>
            <div className="bn-name" style={{ maxWidth: 140 }}>
              {s.banner?.path?.split(/[\\/]/).pop() ?? 'не загружен'}
            </div>
            <div className="bn-meta">PNG · тяните прямо на видео</div>
          </div>
          <button
            className="iconbtn"
            style={{ marginLeft: 'auto' }}
            onClick={() => void s.pickBanner()}
          >
            <FolderOpen size={16} />
          </button>
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Положение и размер</div>
          <span className="sec-note">
            X {Math.round(s.banner?.x ?? 50)}% · Y {Math.round(s.banner?.y ?? 86)}%
          </span>
        </div>
        <div className="range" style={{ marginTop: 4 }}>
          <div className="range-top">
            <span>Ширина на кадре</span>
            <b>{bannerScale}%</b>
          </div>
          <input
            type="range"
            min={15}
            max={90}
            value={bannerScale}
            onChange={e => s.patchBanner({ scale: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
      </div>

      <div className="insp-foot">
        <div className="foot-note">
          <Shield size={13} />
          Баннер бесплатный, без лимита вставок.
        </div>
        <button className="btn btn-wide" onClick={onDone}>
          Готово
        </button>
      </div>
    </div>
  );
}
