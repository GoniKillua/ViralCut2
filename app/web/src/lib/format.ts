/** Форматирование чисел и времени — те же правила, что в app/ui/alpha.js. */

export function clampNumber(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

export function fmtClock(seconds: number): string {
  const total = Math.max(0, Math.round(Number(seconds) || 0));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const rest = total % 60;
  const pad = (value: number) => String(value).padStart(2, '0');
  return hours ? `${hours}:${pad(minutes)}:${pad(rest)}` : `${minutes}:${pad(rest)}`;
}

export function fmtDuration(seconds: number): string {
  const value = Math.max(0, Number(seconds) || 0);
  if (value < 60) return `${value.toFixed(1)} с`;
  return fmtClock(value);
}

export function fmtBytes(bytes: number): string {
  const value = Number(bytes) || 0;
  const gb = 1024 * 1024 * 1024;
  const mb = 1024 * 1024;
  const kb = 1024;
  if (value >= gb) return `${(value / gb).toFixed(2)} ГБ`;
  if (value >= mb) return `${(value / mb).toFixed(1)} МБ`;
  if (value >= kb) return `${Math.round(value / kb)} КБ`;
  return `${Math.round(value)} Б`;
}

export function plural(count: number, one: string, few: string, many: string): string {
  const n = Math.abs(count) % 100;
  const n1 = n % 10;
  if (n > 10 && n < 20) return many;
  if (n1 === 1) return one;
  if (n1 >= 2 && n1 <= 4) return few;
  return many;
}

export function basename(path: string): string {
  const parts = String(path || '').split(/[\\/]/);
  return parts[parts.length - 1] || String(path || '');
}

/** Таймкод с десятыми — как в app/ui/alpha.js: 00:42.5 */
export function fmtTime(seconds: number): string {
  const value = Math.max(0, Number(seconds) || 0);
  const minutes = Math.floor(value / 60);
  const rest = value - minutes * 60;
  return `${String(minutes).padStart(2, '0')}:${rest.toFixed(1).padStart(4, '0')}`;
}

export function momentRange(start: number, end: number): string {
  return `${fmtTime(start)} – ${fmtTime(end)}`;
}

/** Пересэмплирование реальной звуковой волны (0..100) под нужное число столбиков с сохранением пиков речи. */
export function resampleWaveform(wave: number[], bins: number): number[] {
  const count = Math.max(8, Math.floor(bins));
  if (!wave || wave.length === 0) {
    return Array.from({ length: count }, () => 12);
  }
  return Array.from({ length: count }, (_, i) => {
    const a = Math.floor((i * wave.length) / count);
    const b = Math.max(a + 1, Math.floor(((i + 1) * wave.length) / count));
    let peak = 4;
    for (let j = a; j < b && j < wave.length; j += 1) {
      if (wave[j] > peak) peak = wave[j];
    }
    return Math.max(4, Math.min(100, Math.round(peak)));
  });
}
