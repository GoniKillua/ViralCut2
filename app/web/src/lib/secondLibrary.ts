import type { SecondTag } from '@/types';

const GAME = [
  'subway',
  'surfers',
  'сабвей',
  'minecraft',
  'майнкрафт',
  'parkour',
  'паркур',
  'gta',
  'roblox',
  'gameplay',
  'game',
  'игр',
  'геймплей',
  'fortnite',
  'fps',
];
const SATISFYING = [
  'satisfying',
  'satisfy',
  'asmr',
  'насыщ',
  'slime',
  'слизь',
  'kinetic',
  'sand',
  'hydraulic',
  'restoration',
  'pressure',
  'гидравлик',
  'песок',
];
const BACKGROUND = [
  'gradient',
  'background',
  'фон',
  'loop',
  'луп',
  'particles',
  'частицы',
  'waves',
  'волны',
  'abstract',
  'абстракт',
  'neon',
];

function hasAny(lower: string, words: string[]): boolean {
  return words.some(word => lower.includes(word));
}

/** Категория по имени файла: угадываем, но пользователь может не согласиться. */
export function guessTag(path: string): SecondTag {
  const lower = path.toLowerCase();
  if (hasAny(lower, GAME)) return 'game';
  if (hasAny(lower, SATISFYING)) return 'satisfying';
  if (hasAny(lower, BACKGROUND)) return 'bg';
  return 'own';
}

export const TAG_LABELS: Record<SecondTag, string> = {
  game: 'Игры',
  satisfying: 'Насыщение',
  bg: 'Фоны',
  own: 'Своё',
};

export const TAG_ORDER: SecondTag[] = ['game', 'satisfying', 'bg', 'own'];
