import { useState } from 'react';
import { Layers, Plus } from 'lucide-react';

import { fmtClock } from '@/lib/format';
import { TAG_LABELS, TAG_ORDER } from '@/lib/secondLibrary';
import { invoke } from '@/lib/tauri';
import { cn } from '@/lib/utils';
import { useSession } from '@/state/session';
import type { Composition, Moment, SecondTag } from '@/types';
import { FORMATS, type FormatSpec } from '../constants';
import { LibThumb, SecondCardThumb } from '../PreviewOverlays';

export function CompTab({
  fmtSpec,
  active,
  activeIndex,
  activeSecondOffset,
  activeHookText,
  onExport,
}: {
  fmtSpec: FormatSpec;
  active: Moment | null;
  activeIndex: number;
  activeSecondOffset: number;
  activeHookText: string;
  onExport: () => void;
}) {
  const s = useSession();
  const [libTag, setLibTag] = useState<'all' | SecondTag>('all');

  const visibleLib = s.secondLibrary.filter(item => {
    if (libTag === 'all') return true;
    if (libTag === 'own') return !item.builtin;
    return item.tag === libTag;
  });

  return (
    <div className="panel" style={{ display: 'flex', overflowY: 'auto' }}>
      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Формат кадра</div>
          <span className="sec-note">{fmtSpec.dims}</span>
        </div>
        <div className="chips">
          {FORMATS.map(f => (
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

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Композиция</div>
          <span className="sec-note">одна на пачку</span>
        </div>
        <div className="comps" style={{ gridTemplateColumns: '1fr 1fr 1fr 1fr', gap: 6 }}>
          {(
            [
              { id: 'clean', title: 'Чистая', cut: false },
              { id: 'blur', title: 'Размытие', cut: false },
              { id: 'dual', title: '50 / 50', cut: true },
              { id: 'pip', title: 'PiP угол', cut: false },
            ] as { id: Composition; title: string; cut: boolean }[]
          ).map(c => (
            <button
              key={c.id}
              className={cn('comp', s.composition === c.id && 'on')}
              style={{ height: 92, padding: '8px 4px' }}
              onClick={() => s.setComposition(c.id)}
            >
              <div className={cn('dia', !c.cut && 'solo')} style={{ position: 'relative' }}>
                <div className="a" style={c.id === 'blur' ? { opacity: 0.35 } : undefined} />
                <div className="b" />
                {c.cut && <div className="cut" />}
                {c.id === 'blur' && (
                  <div
                    style={{
                      position: 'absolute',
                      left: 2,
                      right: 2,
                      top: '30%',
                      height: '40%',
                      borderRadius: 2,
                      background: 'var(--v2-accent)',
                      opacity: 0.88,
                    }}
                  />
                )}
                {c.id === 'pip' && (
                  <div
                    style={{
                      position: 'absolute',
                      right: 3,
                      bottom: 3,
                      width: 11,
                      height: 11,
                      borderRadius: 2,
                      background: 'var(--v2-accent)',
                    }}
                  />
                )}
              </div>
              <div className="comp-name" style={{ fontSize: 10 }}>
                {c.title}
              </div>
            </button>
          ))}
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Второе видео · Библиотека</div>
          <div style={{ display: 'flex', gap: 8 }}>
            <button
              className="link"
              onClick={() => void s.pickSecondVideo()}
              title="Добавить одно своё видео с диска"
            >
              + Своё видео…
            </button>
            <button
              className="link"
              title="Загрузить сразу несколько своих фоновых видео"
              onClick={async () => {
                const paths = await invoke<string[]>('pick_seconds').catch(() => []);
                if (paths?.length) await s.addSecondToLibrary(paths);
              }}
            >
              + Пачкой
            </button>
          </div>
        </div>
        <div
          className="source"
          style={{ cursor: 'pointer' }}
          onClick={() => void s.pickSecondVideo()}
          title="Нажмите, чтобы выбрать своё второе видео с диска"
        >
          <SecondCardThumb path={s.second?.path ?? null} />
          <div style={{ minWidth: 0, flex: 1 }}>
            <div className="src-name">
              {s.second
                ? (s.secondLibrary.find(x => x.path === s.second?.path)?.title ??
                  s.second.path.split(/[\\/]/).pop())
                : 'Выберите фон ниже или загрузите свой файл'}
            </div>
            <div className="src-meta">
              {s.second
                ? s.composition === 'dual'
                  ? 'в превью снизу · зациклено · без звука'
                  : s.composition === 'pip'
                    ? 'в превью PiP · без звука'
                    : 'выбрано — нажмите 50/50 или PiP выше'
                : 'готовая библиотека + поддержка любых своих MP4/MOV'}
            </div>
          </div>
          {s.second ? (
            <button
              className="link"
              style={{ marginLeft: 'auto' }}
              onClick={e => {
                e.stopPropagation();
                s.clearSecondVideo();
              }}
            >
              убрать
            </button>
          ) : null}
        </div>

        {s.second ? (
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              marginTop: 8,
              padding: '6px 8px',
              borderRadius: 7,
              background: '#131720',
              border: '1px solid #232936',
              cursor: 'pointer',
            }}
            onClick={() => s.setSecondRandomOffset(!s.secondRandomOffset)}
            title="Чтобы клипы пачки не начинались с одного и того же кадра геймплея"
          >
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 11, fontWeight: 600, color: 'var(--v2-text)' }}>
                Разный старт фона для каждого клипа
              </div>
              <div style={{ fontSize: 9.5, color: 'var(--v2-text3)' }}>
                {s.secondRandomOffset
                  ? s.second.duration && s.second.duration > 4
                    ? `клип #${activeIndex + 1} стартует с ${fmtClock(activeSecondOffset)}`
                    : 'каждый клип пачки начнёт фон со своего момента'
                  : 'все клипы пачки начинают фон с 00:00'}
              </div>
            </div>
            <span className={cn('sw', s.secondRandomOffset && 'on')} />
          </div>
        ) : null}

        <div className="lib-filters">
          <button
            className={cn('lib-filter', libTag === 'all' && 'on')}
            onClick={() => setLibTag('all')}
          >
            Все · {s.secondLibrary.length}
          </button>
          {TAG_ORDER.map(tag => {
            const cnt =
              tag === 'own'
                ? s.secondLibrary.filter(x => !x.builtin).length
                : s.secondLibrary.filter(x => x.tag === tag).length;
            return (
              <button
                key={tag}
                className={cn('lib-filter', libTag === tag && 'on')}
                onClick={() => setLibTag(tag)}
              >
                {TAG_LABELS[tag]}
                {cnt ? ` · ${cnt}` : ''}
              </button>
            );
          })}
        </div>

        <div className="lib-grid">
          {libTag === 'own' ? (
            <button
              className="lib-card"
              style={{
                borderStyle: 'dashed',
                justifyContent: 'center',
                alignItems: 'center',
                minHeight: 82,
              }}
              onClick={() => void s.pickSecondVideo()}
              title="Добавить любое своё видео с компьютера"
            >
              <Plus size={16} style={{ color: 'var(--v2-accent)', margin: '6px 0 2px' }} />
              <span className="lib-name" style={{ textAlign: 'center' }}>
                + Свой файл
              </span>
              <span className="lib-meta" style={{ textAlign: 'center' }}>
                MP4 · MOV · WebM
              </span>
            </button>
          ) : null}
          {visibleLib.map(item => (
            <button
              key={item.path}
              className={cn('lib-card', s.second?.path === item.path && 'on')}
              onClick={() => s.applySecondItem(item)}
              title={item.builtin ? `${item.title} (встроенный фон)` : item.path}
            >
              <LibThumb path={item.path} />
              <span className="lib-name">{item.title}</span>
              <span className="lib-meta">
                {item.builtin ? TAG_LABELS[item.tag] : `Своё · ${TAG_LABELS[item.tag]}`}
                {item.duration ? ` · ${fmtClock(item.duration)}` : ''}
              </span>
              {!item.builtin ? (
                <span
                  className="lib-del"
                  title="Убрать из библиотеки"
                  onClick={event => {
                    event.stopPropagation();
                    s.removeSecondFromLibrary(item.path);
                  }}
                >
                  ×
                </span>
              ) : null}
            </button>
          ))}
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Заголовок-хук (первые секунды)</div>
          <span
            className={cn('sw', s.hookConfig.enabled && 'on')}
            style={{ cursor: 'pointer' }}
            onClick={() => s.patchHookConfig({ enabled: !s.hookConfig.enabled })}
          />
        </div>
        <input
          type="text"
          disabled={!active}
          value={active?.hook ?? ''}
          placeholder={active ? `По умолчанию: ${activeHookText}` : 'Выберите клип'}
          onChange={e => {
            if (active) s.updateMomentHook(active.id, e.target.value);
          }}
          style={{
            width: '100%',
            padding: '6px 9px',
            borderRadius: 7,
            border: '1px solid #2A303B',
            background: '#101319',
            color: 'var(--v2-text)',
            fontSize: 11.5,
          }}
        />
        <div className="range" style={{ marginTop: 9 }}>
          <div className="range-top">
            <span>Длительность плашки</span>
            <b>
              {s.hookConfig.duration.toFixed(1)} с · Y {Math.round(s.hookConfig.y)}%
            </b>
          </div>
          <input
            type="range"
            min={1.5}
            max={5}
            step={0.5}
            value={s.hookConfig.duration}
            onChange={e => s.patchHookConfig({ duration: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
        <div className="sec-sub" style={{ marginTop: 5 }}>
          Вшивается в готовый MP4 поверх видео. Перетаскивайте плашку прямо по кадру.
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Фоновая музыка · Auto-Ducking</div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <button className="link" onClick={() => void s.pickMusicFile()}>
              + Своя…
            </button>
            <span
              className={cn('sw', s.music.enabled && 'on')}
              style={{ cursor: 'pointer' }}
              onClick={() => s.patchMusic({ enabled: !s.music.enabled })}
            />
          </div>
        </div>
        <div className="chips" style={{ gap: 5 }}>
          {s.musicLibrary.map(m => (
            <button
              key={m.path}
              className={cn('chip', s.music.enabled && s.music.path === m.path && 'on')}
              onClick={() => s.applyMusicItem(m)}
              title={m.subtitle || m.path}
            >
              {m.title}
            </button>
          ))}
        </div>
        <div className="range" style={{ marginTop: 9 }}>
          <div className="range-top">
            <span>Громкость фона</span>
            <b>{Math.round(s.music.volume)}%</b>
          </div>
          <input
            type="range"
            min={5}
            max={65}
            step={1}
            value={Math.round(s.music.volume)}
            onChange={e => s.patchMusic({ volume: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
          />
        </div>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginTop: 7,
            cursor: 'pointer',
          }}
          onClick={() => s.patchMusic({ ducking: !s.music.ducking })}
        >
          <span style={{ fontSize: 10.5, color: 'var(--v2-text2)' }}>
            Приглушать во время речи спикера
          </span>
          <span className={cn('sw', s.music.ducking && 'on')} />
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Темп и чистка пауз</div>
          <span className="sec-note">{s.speed.toFixed(2).replace(/\.00$/, '')}×</span>
        </div>
        <div className="chips">
          {[1, 1.05, 1.1, 1.15, 1.25].map(spd => (
            <button
              key={spd}
              className={cn('chip', Math.abs(s.speed - spd) < 0.01 && 'on')}
              onClick={() => s.setSpeed(spd)}
            >
              {spd}×
            </button>
          ))}
        </div>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginTop: 9,
            padding: '6px 8px',
            borderRadius: 7,
            background: '#131720',
            border: '1px solid #232936',
            cursor: 'pointer',
          }}
          onClick={() => s.setTrimSilence(!s.trimSilence)}
          title="Автоматически вырезает глухие паузы длиннее 0.6 с с синхронным сдвигом субтитров"
        >
          <div>
            <div style={{ fontSize: 11, fontWeight: 600, color: 'var(--v2-text)' }}>
              Вырезать паузы &gt; 0.6 с (Jump-Cut)
            </div>
            <div style={{ fontSize: 9.5, color: 'var(--v2-text3)' }}>
              убирает тишину между фразами без рассинхрона субтитров
            </div>
          </div>
          <span className={cn('sw', s.trimSilence && 'on')} />
        </div>
      </div>

      <div className="insp-foot">
        <div className="foot-note">
          <Layers size={13} />
          Настройки применятся ко всем выбранным клипам пачки.
        </div>
        <button className="btn-accent btn-wide" onClick={onExport}>
          К экспорту пачки
        </button>
      </div>
    </div>
  );
}
