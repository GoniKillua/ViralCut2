/** Режим экрана «Источник»: ручная ссылка/файл или автопилот по каналам. */
const MODE_KEY = 'viralcut2.sourceMode';

export type SourceMode = 'manual' | 'auto';

export function loadSourceMode(): SourceMode {
  try {
    return localStorage.getItem(MODE_KEY) === 'auto' ? 'auto' : 'manual';
  } catch {
    return 'manual';
  }
}

export function saveSourceMode(mode: SourceMode) {
  try {
    localStorage.setItem(MODE_KEY, mode);
  } catch {
    /* без сохранения режима */
  }
}
