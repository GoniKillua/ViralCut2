import { clsx, type ClassValue } from 'clsx';
import { extendTailwindMerge } from 'tailwind-merge';

/**
 * Наши кегли названы по шкале 1.6 (cap, body, lead, h1…), а не по дефолту
 * Tailwind. Без этого twMerge считает `text-cap` цветом и выкидывает его,
 * когда рядом стоит `text-vc-muted`, — текст вырастает до 14 px.
 * Поэтому регистрируем свои ключи fontSize явно.
 */
const twMerge = extendTailwindMerge({
  extend: {
    classGroups: {
      'font-size': [{ text: ['cap', 'body', 'lead', 'h3', 'h2', 'h1', 'display'] }],
    },
  },
});

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
