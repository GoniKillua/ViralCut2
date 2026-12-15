/** «Фулл + залипалка» (из boCut): весь кадр целиком сверху, залипалка снизу. */
import { setRetentionPct, useBocut } from '@/lib/bocut';

import { Hint, Range } from './bocutUi';

export function FullRetentionPanel({ hasSecond }: { hasSecond: boolean }) {
  const pct = useBocut().retentionPct;
  return (
    <div className="sec">
      <div className="sec-h">
        <div className="sec-t">Фулл + залипалка</div>
        <span className="sec-note">кадр без обрезки</span>
      </div>
      <Range
        label="Высота залипалки"
        value={pct}
        min={35}
        max={65}
        suffix=" %"
        onChange={setRetentionPct}
      />
      <Hint tone={hasSecond ? 'muted' : 'warn'}>
        {hasSecond
          ? 'Сверху — исходник целиком на размытом фоне, снизу — выбранное второе видео.'
          : 'Выберите залипалку в библиотеке ниже, иначе клип уйдёт с размытым фоном.'}
      </Hint>
    </div>
  );
}
