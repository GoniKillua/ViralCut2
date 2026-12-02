import { useState } from 'react';
import { FolderOpen, Plus, Save, Sparkles } from 'lucide-react';

import { fmtClock, plural } from '@/lib/format';
import { SUB_FONTS, SUB_STYLES, cuesToSrt } from '@/lib/subtitles';
import { cn } from '@/lib/utils';
import { useSession } from '@/state/session';
import type { Cue, Moment } from '@/types';

export function SubsTab({
  selectedCount,
  active,
  time,
  whisperReady,
  projectName,
  clipCues,
  onSeekCue,
}: {
  selectedCount: number;
  active: Moment | null;
  time: number;
  whisperReady: boolean | null;
  projectName: string;
  clipCues: { cue: Cue; index: number }[];
  onSeekCue: (sec: number) => void;
}) {
  const s = useSession();
  const [showCueEditor, setShowCueEditor] = useState(true);

  const downloadSrtFile = () => {
    const content = cuesToSrt(s.cues);
    if (!content.trim()) return;
    const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${projectName.replace(/\s+/g, '_')}.srt`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="panel" style={{ display: 'flex', overflowY: 'auto' }}>
      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Локальные субтитры (офлайн)</div>
          <span
            className={cn('sw', s.subs.enabled && 'on')}
            onClick={() => s.patchSubs({ enabled: !s.subs.enabled })}
            style={{ cursor: 'pointer' }}
          />
        </div>
        <div className="chips">
          {(
            [
              { id: 'auto', label: 'Авто' },
              { id: 'ru', label: 'Русский' },
              { id: 'en', label: 'English' },
            ] as const
          ).map(lng => (
            <button
              key={lng.id}
              className={cn('chip', s.subsLang === lng.id && 'on')}
              onClick={() => s.setSubsLang(lng.id)}
            >
              {lng.label}
            </button>
          ))}
          <span className="sec-note" style={{ marginLeft: 'auto', alignSelf: 'center' }}>
            {s.cues.length ? `${s.cues.length} реплик` : 'не распознано'}
          </span>
        </div>

        <div style={{ display: 'grid', gap: 6, marginTop: 9 }}>
          <button
            className="btn-accent btn-wide"
            onClick={() => {
              setShowCueEditor(true);
              void s.transcribe({ force: s.cues.length > 0 });
            }}
            disabled={!s.source || s.transcript.status === 'running'}
          >
            <Sparkles size={14} />
            {s.transcript.status === 'running'
              ? `Локально распознаю · ${Math.round(s.transcript.percent)}%`
              : s.cues.length
                ? selectedCount > 0
                  ? 'Перераспознать клипы локально'
                  : 'Перераспознать речь локально'
                : selectedCount > 0
                  ? `Сделать субтитры локально (${selectedCount} ${plural(selectedCount, 'клип', 'клипа', 'клипов')})`
                  : 'Сделать субтитры локально'}
          </button>

          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            {selectedCount > 0 && (s.source?.info.duration ?? 0) > 90 ? (
              <button
                className="btn sm"
                style={{ flex: 1, justifyContent: 'center' }}
                disabled={!s.source || s.transcript.status === 'running'}
                onClick={() => {
                  setShowCueEditor(true);
                  void s.transcribe({ full: true, force: true });
                }}
                title="Распознать речь сразу во всём длинном исходнике"
              >
                Весь исходник
              </button>
            ) : null}
            <button
              className="btn sm"
              style={{ flex: 1, justifyContent: 'center' }}
              disabled={!s.source}
              onClick={() => {
                const startAt = Math.max(active?.start ?? 0, time || (active?.start ?? 0));
                const endAt = active ? Math.min(active.end, startAt + 2.5) : startAt + 2.5;
                setShowCueEditor(true);
                void s.addCue(startAt, Math.max(startAt + 0.6, endAt), 'Введите текст субтитров');
              }}
              title="Добавить свою реплику в текущей точке таймлайна"
            >
              <Plus size={12} />
              Своя реплика
            </button>
            <button
              className="btn sm"
              style={{ flex: 1, justifyContent: 'center' }}
              onClick={() => {
                setShowCueEditor(true);
                void s.importSrt();
              }}
              title="Загрузить готовый файл субтитров .srt с диска"
            >
              <FolderOpen size={12} />
              .SRT
            </button>
          </div>
        </div>

        {s.transcript.status === 'running' ? (
          <div style={{ marginTop: 8 }}>
            <div className="sec-note" style={{ marginBottom: 4 }}>
              {s.transcript.message || 'Идёт локальное распознавание…'}
            </div>
            <div className="progress" style={{ marginTop: 0 }}>
              <i style={{ width: `${Math.max(3, Math.round(s.transcript.percent))}%` }} />
            </div>
          </div>
        ) : null}

        {s.transcript.status === 'error' && s.transcript.error ? (
          <div className="callout" style={{ marginTop: 9 }}>
            <p>{s.transcript.error}</p>
          </div>
        ) : null}

        {whisperReady === true && s.transcript.status !== 'error' ? (
          <div className="sec-sub" style={{ marginTop: 8, color: '#7BE3AE' }}>
            ✓ Встроена локальная модель Whisper Small (работает на вашем Mac без интернета и
            облака).
          </div>
        ) : whisperReady === false ? (
          <div className="callout" style={{ marginTop: 8 }}>
            <p>
              Локальная модель Whisper не найдена в ресурсах приложения. Вы всё равно можете
              добавить реплики кнопкой «+ Своя реплика» или загрузить <code>.srt</code>.
            </p>
          </div>
        ) : null}
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Стиль субтитров</div>
          <span className="sec-note">12 стилей</span>
        </div>
        <div className="styles">
          {SUB_STYLES.map(style => {
            const on = (s.subs.style || 'classic') === style.id;
            return (
              <button
                key={style.id}
                className={cn('style-card', on && 'on')}
                onClick={() =>
                  s.patchSubs({
                    style: style.id,
                    size: style.size,
                    color: style.color,
                    outline: style.outline,
                    font: style.font,
                    uppercase: Boolean(style.uppercase),
                  })
                }
              >
                <span
                  className={cn('st-prev', style.id)}
                  style={{ fontFamily: `"${style.font}", sans-serif` }}
                >
                  <span>{style.sample}</span>
                </span>
                <span className="st-name">{style.name}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Шрифт (кириллица)</div>
          <span className="sec-note">{SUB_FONTS.length} шт</span>
        </div>
        <select
          value={s.subs.font || 'Montserrat'}
          onChange={e => s.patchSubs({ font: e.target.value })}
          style={{
            width: '100%',
            height: 34,
            borderRadius: 7,
            border: '1px solid #2A303B',
            background: '#141821',
            color: 'var(--v2-text)',
            padding: '0 10px',
            fontSize: 12,
            fontFamily: `"${s.subs.font || 'Montserrat'}", sans-serif`,
          }}
        >
          {SUB_FONTS.map(f => (
            <option key={f.family} value={f.family}>
              {f.label} · {f.group}
            </option>
          ))}
        </select>

        <div className="range" style={{ marginTop: 12 }}>
          <div className="range-top">
            <span>Размер</span>
            <b>{Math.round(s.subs.size)} px</b>
          </div>
          <input
            type="range"
            min={40}
            max={140}
            value={Math.round(s.subs.size)}
            onChange={e => s.patchSubs({ size: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
            aria-label="Размер субтитров"
          />
        </div>

        <div className="range" style={{ marginTop: 8 }}>
          <div className="range-top">
            <span>Обводка</span>
            <b>{s.subs.outline.toFixed(1)} px</b>
          </div>
          <input
            type="range"
            min={0}
            max={8}
            step={0.5}
            value={s.subs.outline}
            onChange={e => s.patchSubs({ outline: Number(e.target.value) })}
            style={{ width: '100%', accentColor: '#FF6B35' }}
            aria-label="Обводка субтитров"
          />
        </div>

        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginTop: 10,
          }}
        >
          <span style={{ fontSize: 11, color: 'var(--v2-text2)' }}>ВСЕ ЗАГЛАВНЫЕ (КАПС)</span>
          <span
            className={cn('sw', s.subs.uppercase && 'on')}
            style={{ cursor: 'pointer' }}
            onClick={() => s.patchSubs({ uppercase: !s.subs.uppercase })}
          />
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Цвет текста</div>
          <span className="sec-note">{s.subs.color}</span>
        </div>
        <div className="swatches">
          {['#FFFFFF', '#FFE66D', '#FF6B35', '#35D07F', '#5AA9FF', '#FF5C7A', '#C084FC'].map(
            color => (
              <button
                key={color}
                className={cn('swatch', s.subs.color.toUpperCase() === color && 'on')}
                style={{ background: color }}
                onClick={() => s.patchSubs({ color })}
              />
            )
          )}
          <label
            className="swatch more"
            title="Свой цвет"
            style={{ cursor: 'pointer', position: 'relative', overflow: 'hidden' }}
          >
            +
            <input
              type="color"
              value={s.subs.color}
              onChange={e => s.patchSubs({ color: e.target.value.toUpperCase() })}
              style={{ position: 'absolute', inset: 0, opacity: 0, cursor: 'pointer' }}
            />
          </label>
        </div>
      </div>

      <div className="sec">
        <div className="sec-h">
          <div className="sec-t">Свободное размещение</div>
          <span className="sec-note">тяните прямо на видео</span>
        </div>
        <div className="pos-row">
          <div className="pad">
            {[18, 50, 62].map(y =>
              [20, 50, 80].map(x => (
                <button
                  key={`${x}-${y}`}
                  className={Math.abs(s.subs.x - x) < 9 && Math.abs(s.subs.y - y) < 9 ? 'on' : ''}
                  onClick={() => s.patchSubs({ x, y })}
                  title={`X ${x}% · Y ${y}%`}
                />
              ))
            )}
          </div>
          <div className="pos-fields">
            <label className="field">
              <span>X</span>
              <input
                type="number"
                min={5}
                max={95}
                value={Math.round(s.subs.x)}
                onChange={e =>
                  s.patchSubs({ x: Math.max(5, Math.min(95, Number(e.target.value) || 50)) })
                }
                style={{
                  width: 48,
                  background: 'none',
                  border: 0,
                  outline: 0,
                  color: 'var(--v2-text)',
                  fontWeight: 600,
                }}
              />
              <span className="u">%</span>
            </label>
            <label className="field">
              <span>Y</span>
              <input
                type="number"
                min={5}
                max={95}
                value={Math.round(s.subs.y)}
                onChange={e =>
                  s.patchSubs({ y: Math.max(5, Math.min(95, Number(e.target.value) || 60)) })
                }
                style={{
                  width: 48,
                  background: 'none',
                  border: 0,
                  outline: 0,
                  color: 'var(--v2-text)',
                  fontWeight: 600,
                }}
              />
              <span className="u">%</span>
            </label>
          </div>
        </div>
      </div>

      <div className="sec" style={{ borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">Текст реплик ({clipCues.length})</div>
          <div style={{ display: 'flex', gap: 8 }}>
            {s.cues.length > 0 ? (
              <button className="link" onClick={downloadSrtFile}>
                SRT ↓
              </button>
            ) : null}
            <button className="link" onClick={() => setShowCueEditor(v => !v)}>
              {showCueEditor ? 'скрыть' : 'править'}
            </button>
          </div>
        </div>
        {showCueEditor ? (
          clipCues.length ? (
            <div style={{ display: 'grid', gap: 6, maxHeight: 240, overflowY: 'auto' }}>
              {clipCues.map(({ cue, index }) => (
                <div key={index} style={{ display: 'grid', gap: 3 }}>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                    }}
                  >
                    <button
                      className="sec-note"
                      style={{ textAlign: 'left' }}
                      onClick={() => onSeekCue(cue.start)}
                    >
                      {fmtClock(cue.start)} – {fmtClock(cue.end)}
                    </button>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                      <button
                        className="sec-note"
                        title="Сдвинуть фразу на 0.2с раньше"
                        onClick={() => s.nudgeCue(index, -0.2, -0.2)}
                        style={{
                          padding: '1px 4px',
                          borderRadius: 4,
                          border: '1px solid #252B36',
                          background: '#141821',
                        }}
                      >
                        −0.2с
                      </button>
                      <button
                        className="sec-note"
                        title="Сдвинуть фразу на 0.2с позже"
                        onClick={() => s.nudgeCue(index, 0.2, 0.2)}
                        style={{
                          padding: '1px 4px',
                          borderRadius: 4,
                          border: '1px solid #252B36',
                          background: '#141821',
                        }}
                      >
                        +0.2с
                      </button>
                      <button
                        className="sec-note"
                        title="Продлить конец фразы на 0.2с"
                        onClick={() => s.nudgeCue(index, 0, 0.2)}
                        style={{
                          padding: '1px 4px',
                          borderRadius: 4,
                          border: '1px solid #252B36',
                          background: '#141821',
                        }}
                      >
                        длиннее
                      </button>
                      <button
                        className="sec-note"
                        title="Удалить реплику"
                        onClick={() => s.removeCue(index)}
                        style={{ padding: '0 4px' }}
                      >
                        ×
                      </button>
                    </div>
                  </div>
                  <input
                    value={cue.text}
                    onChange={e => s.updateCue(index, e.target.value)}
                    style={{
                      width: '100%',
                      padding: '5px 8px',
                      borderRadius: 6,
                      border: '1px solid #2A303B',
                      background: '#101319',
                      color: 'var(--v2-text)',
                      fontSize: 11,
                    }}
                  />
                </div>
              ))}
              <button className="btn sm" onClick={() => void s.saveCues()}>
                <Save size={12} />
                Сохранить правки в SRT
              </button>
            </div>
          ) : (
            <div className="sec-sub">
              Нажмите «Сделать субтитры локально» выше или добавьте текст кнопкой «+ Своя реплика».
            </div>
          )
        ) : null}
      </div>
    </div>
  );
}
