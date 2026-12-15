/** Мелкие элементы управления в стиле инспектора V2 для панелей из boCut. */
import type { ReactNode } from 'react';

import { cn } from '@/lib/utils';

export function Range(props: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  digits?: number;
  disabled?: boolean;
  onChange: (v: number) => void;
}) {
  const { label, value, min, max, step = 1, suffix = '', digits = 0, disabled, onChange } = props;
  return (
    <div className="range" style={{ marginTop: 8, opacity: disabled ? 0.5 : 1 }}>
      <div className="range-top">
        <span>{label}</span>
        <b>
          {value.toFixed(digits)}
          {suffix}
        </b>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        onChange={e => onChange(Number(e.target.value))}
        style={{ width: '100%', accentColor: '#FF6B35' }}
      />
    </div>
  );
}

export function Toggle(props: {
  title: string;
  note?: ReactNode;
  on: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  const { title, note, on, disabled, onChange } = props;
  return (
    <div
      role="switch"
      aria-checked={on}
      onClick={() => !disabled && onChange(!on)}
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        marginTop: 8,
        padding: '6px 8px',
        borderRadius: 7,
        background: '#131720',
        border: '1px solid #232936',
        cursor: disabled ? 'not-allowed' : 'pointer',
        opacity: disabled ? 0.5 : 1,
      }}
    >
      <div style={{ minWidth: 0 }}>
        <div style={{ fontSize: 11, fontWeight: 600, color: 'var(--v2-text)' }}>{title}</div>
        {note ? <div style={{ fontSize: 9.5, color: 'var(--v2-text3)' }}>{note}</div> : null}
      </div>
      <span className={cn('sw', on && 'on')} />
    </div>
  );
}

export function Hint({
  children,
  tone = 'muted',
}: {
  children: ReactNode;
  tone?: 'muted' | 'warn' | 'ok';
}) {
  const color = tone === 'warn' ? '#f5a524' : tone === 'ok' ? '#3ecf8e' : 'var(--v2-text3)';
  return <div style={{ fontSize: 10, color, marginTop: 6, lineHeight: 1.4 }}>{children}</div>;
}
