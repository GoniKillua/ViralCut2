import type {
  BannerState,
  ClipLook,
  Composition,
  CropState,
  Cue,
  Format,
  HookState,
  Moment,
  MusicState,
  SecondVideo,
  Source,
  SubsState,
  TranscriptState,
} from '@/types';

export const PROJECT_VERSION = 1;
const KEY_PREFIX = 'vc.project.v1:';
const INDEX_KEY = 'vc.projects.v1';
const MAX_RECENT = 8;

export type SavedProject = {
  version: number;
  id: string;
  name: string;
  updatedAt: number;
  source: Source;
  analysisShown: Moment[];
  manual: Moment[];
  pool: Moment[];
  found: number;
  returned: number;
  basis: string;
  selected: number[];
  count: number;
  length: { id: string; min: number; max: number };
  format: Format;
  composition: Composition;
  second: SecondVideo | null;
  banner: BannerState | null;
  subs: SubsState;
  safe: boolean;
  clipLooks: Record<number, Partial<ClipLook>>;
  transcript: TranscriptState;
  focusId: number | null;
  cues?: Cue[];
  hookConfig?: HookState;
  secondRandomOffset?: boolean;
  outputDir?: string | null;
  speed?: number;
  trimSilence?: boolean;
  namedFiles?: boolean;
  generateCovers?: boolean;
  music?: MusicState;
  crop?: CropState;
};

export type RecentProject = {
  id: string;
  name: string;
  title: string;
  path: string;
  updatedAt: number;
};

function storage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function projectKey(id: string): string {
  return `${KEY_PREFIX}${id}`;
}

function readIndex(): RecentProject[] {
  const store = storage();
  if (!store) return [];
  try {
    const raw = store.getItem(INDEX_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as RecentProject[];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeIndex(entries: RecentProject[]): void {
  const store = storage();
  if (!store) return;
  try {
    store.setItem(INDEX_KEY, JSON.stringify(entries.slice(0, MAX_RECENT)));
  } catch {
    /* приватный режим */
  }
}

export function saveProject(project: SavedProject): void {
  const store = storage();
  if (!store) return;
  try {
    store.setItem(projectKey(project.id), JSON.stringify(project));
  } catch {
    return;
  }
  const entry: RecentProject = {
    id: project.id,
    name: project.name,
    title: project.source.title || project.source.path.split(/[\\/]/).pop() || project.name,
    path: project.source.path,
    updatedAt: project.updatedAt,
  };
  writeIndex([entry, ...readIndex().filter(item => item.id !== project.id)]);
}

export function loadProject(id: string): SavedProject | null {
  const store = storage();
  if (!store) return null;
  try {
    const raw = store.getItem(projectKey(id));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as SavedProject;
    if (!parsed || parsed.version !== PROJECT_VERSION) return null;
    if (!parsed.source || typeof parsed.source.path !== 'string') return null;
    if (!Array.isArray(parsed.analysisShown) || !Array.isArray(parsed.manual)) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function listProjects(): RecentProject[] {
  const store = storage();
  if (!store) return [];
  const entries = readIndex();
  const alive = entries.filter(entry => Boolean(store.getItem(projectKey(entry.id))));
  if (alive.length !== entries.length) writeIndex(alive);
  return alive;
}

export function deleteProject(id: string): void {
  const store = storage();
  if (!store) return;
  try {
    store.removeItem(projectKey(id));
  } catch {
    /* ignore */
  }
  writeIndex(readIndex().filter(entry => entry.id !== id));
}
