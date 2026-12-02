import { Clapperboard, Download, Layers, Link2, Scissors } from 'lucide-react';
import type { Format, ViewId } from '@/types';

export const STEPS: { id: ViewId; label: string; icon: typeof Link2 }[] = [
  { id: 'source', label: 'Источник', icon: Link2 },
  { id: 'moments', label: 'Моменты', icon: Clapperboard },
  { id: 'editor', label: 'Редактор', icon: Scissors },
  { id: 'composition', label: 'Композиция', icon: Layers },
  { id: 'export', label: 'Экспорт', icon: Download },
];

export type FormatSpec = {
  id: Format;
  label: string;
  dims: string;
  preview: [number, number];
};

export const FORMATS: FormatSpec[] = [
  { id: '9:16', label: '9:16', dims: '1080×1920', preview: [270, 480] },
  { id: '4:5', label: '4:5', dims: '1080×1350', preview: [312, 390] },
  { id: '1:1', label: '1:1', dims: '1080×1080', preview: [360, 360] },
  { id: '3:4', label: '3:4', dims: '1080×1440', preview: [306, 408] },
  { id: '2:3', label: '2:3', dims: '1080×1620', preview: [292, 438] },
  { id: '4:3', label: '4:3', dims: '1440×1080', preview: [420, 315] },
  { id: '16:9', label: '16:9', dims: '1920×1080', preview: [464, 261] },
  { id: '21:9', label: '21:9', dims: '2560×1080', preview: [490, 210] },
];

export const TABS = [
  { id: 'comp', label: 'Композиция' },
  { id: 'subs', label: 'Субтитры' },
  { id: 'crop', label: 'Кадр' },
  { id: 'banner', label: 'Баннер' },
] as const;

export type TabId = (typeof TABS)[number]['id'];
