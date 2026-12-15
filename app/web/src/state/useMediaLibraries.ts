import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { normalizeMediaPath } from '@/hooks/useMediaUrl';
import { DEMO } from '@/lib/demo';
import { guessTag } from '@/lib/secondLibrary';
import { invoke, isTauri } from '@/lib/tauri';
import type {
  BannerState,
  Composition,
  Format,
  MediaInfo,
  MusicItem,
  MusicState,
  SecondLibItem,
  SecondVideo,
} from '@/types';
import { DEFAULT_MUSIC } from './sessionTypes';

export function useMediaLibraries(setNotice: (msg: string | null) => void) {
  const [format, setFormatState] = useState<Format>('9:16');
  const formatRef = useRef(format);
  formatRef.current = format;

  const [composition, setCompositionState] = useState<Composition>('clean');
  const compositionRef = useRef(composition);
  compositionRef.current = composition;

  const [second, setSecond] = useState<SecondVideo | null>(null);
  const secondRef = useRef<SecondVideo | null>(second);
  secondRef.current = second;

  const [secondRandomOffset, setSecondRandomOffsetState] = useState<boolean>(() => {
    try {
      const raw = window.localStorage.getItem('vc.secondRandom.v1');
      return raw === null ? true : raw === '1';
    } catch {
      return true;
    }
  });
  const secondRandomRef = useRef(secondRandomOffset);
  secondRandomRef.current = secondRandomOffset;

  const [banner, setBanner] = useState<BannerState | null>(null);
  const bannerRef = useRef<BannerState | null>(banner);
  bannerRef.current = banner;

  const [music, setMusicState] = useState<MusicState>({ ...DEFAULT_MUSIC });
  const musicRef = useRef<MusicState>(music);
  musicRef.current = music;

  const [userMusicLibrary, setUserMusicLibrary] = useState<MusicItem[]>(() => {
    try {
      const raw = window.localStorage.getItem('vc.music.lib');
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed)
        ? (parsed as MusicItem[]).filter(
            m => m && !m.builtin && typeof m.path === 'string' && m.path
          )
        : [];
    } catch {
      return [];
    }
  });
  const [builtinMusicLibrary, setBuiltinMusicLibrary] = useState<MusicItem[]>([]);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<MusicItem[]>('builtin_music')
      .then(items => {
        if (Array.isArray(items) && items.length > 0) {
          setBuiltinMusicLibrary(
            items.map(item => ({
              ...item,
              path: normalizeMediaPath(item.path) || item.path,
              builtin: true,
            }))
          );
        }
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    try {
      window.localStorage.setItem('vc.music.lib', JSON.stringify(userMusicLibrary));
    } catch {
      /* ignore */
    }
  }, [userMusicLibrary]);

  const musicLibrary = useMemo<MusicItem[]>(() => {
    const seen = new Set(userMusicLibrary.map(m => m.path));
    return [...userMusicLibrary, ...builtinMusicLibrary.filter(m => !seen.has(m.path))];
  }, [userMusicLibrary, builtinMusicLibrary]);

  const [userSecondLibrary, setUserSecondLibrary] = useState<SecondLibItem[]>(() => {
    try {
      const raw = window.localStorage.getItem('vc.second.lib');
      const list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list)
        ? (list as SecondLibItem[])
            .filter(item => item && !item.builtin && typeof item.path === 'string' && item.path)
            .map(item => {
              const clean = normalizeMediaPath(item.path) || item.path;
              return {
                ...item,
                builtin: false,
                path: clean,
                title: clean.split(/[\\/]/).pop() || item.title,
              };
            })
        : [];
    } catch {
      return [];
    }
  });

  const [builtinSecondLibrary, setBuiltinSecondLibrary] = useState<SecondLibItem[]>(() =>
    DEMO
      ? [
          {
            path: '/demo/01-voxel-parkour.mp4',
            title: 'Воксель-паркур',
            tag: 'game',
            duration: 16,
            builtin: true,
          },
          {
            path: '/demo/02-neon-surf.mp4',
            title: 'CS Сёрф · Неон',
            tag: 'game',
            duration: 16,
            builtin: true,
          },
          {
            path: '/demo/06-kinetic-slice.mp4',
            title: 'Кинетическая резка',
            tag: 'satisfying',
            duration: 16,
            builtin: true,
          },
          {
            path: '/demo/09-night-highway.mp4',
            title: 'Ночной хайвей Боке',
            tag: 'bg',
            duration: 16,
            builtin: true,
          },
        ]
      : []
  );

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<SecondLibItem[]>('builtin_library')
      .then(items => {
        if (Array.isArray(items) && items.length > 0) {
          setBuiltinSecondLibrary(
            items.map(item => ({
              ...item,
              path: normalizeMediaPath(item.path) || item.path,
              builtin: true,
            }))
          );
        }
      })
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    try {
      window.localStorage.setItem('vc.second.lib', JSON.stringify(userSecondLibrary));
    } catch {
      /* ignore */
    }
  }, [userSecondLibrary]);

  const secondLibrary = useMemo<SecondLibItem[]>(() => {
    const userPaths = new Set(userSecondLibrary.map(item => item.path));
    return [
      ...userSecondLibrary,
      ...builtinSecondLibrary.filter(item => !userPaths.has(item.path)),
    ];
  }, [userSecondLibrary, builtinSecondLibrary]);

  const setFormat = useCallback((next: Format) => {
    setFormatState(next);
    formatRef.current = next;
  }, []);

  const pickSecondVideo = useCallback(
    async (layout?: Composition) => {
      setNotice(null);
      if (!isTauri() && !DEMO) {
        setNotice('Выбор второго видео доступен только в приложении.');
        return;
      }
      try {
        const rawPath = await invoke<string>('pick_second');
        const path = normalizeMediaPath(rawPath);
        if (!path) return;
        const info = await invoke<MediaInfo>('probe_media', { path }).catch(() => null);
        const file = { path, duration: info?.duration };
        setSecond(file);
        secondRef.current = file;
        const item: SecondLibItem = {
          path,
          title: path.split(/[\\/]/).pop() || path,
          tag: guessTag(path),
          duration: info?.duration ?? 0,
          builtin: false,
        };
        setUserSecondLibrary(prev => (prev.some(x => x.path === path) ? prev : [item, ...prev]));
        const nextComp =
          layout ??
          (compositionRef.current === 'clean'
            ? formatRef.current === '9:16'
              ? 'dual'
              : 'pip'
            : compositionRef.current);
        setCompositionState(nextComp);
        compositionRef.current = nextComp;
      } catch (error) {
        setNotice(
          `Не удалось выбрать второе видео: ${error instanceof Error ? error.message : String(error)}`
        );
      }
    },
    [setNotice]
  );

  const setComposition = useCallback(
    (next: Composition) => {
      setNotice(null);
      setCompositionState(next);
      compositionRef.current = next;
      if (next === 'clean' || next === 'blur' || next === 'webcam') return;
      if (!secondRef.current) {
        if (secondLibrary.length > 0) {
          const first = secondLibrary[0];
          const file = { path: first.path, duration: first.duration };
          setSecond(file);
          secondRef.current = file;
        } else {
          void pickSecondVideo(next);
        }
      }
    },
    [pickSecondVideo, secondLibrary, setNotice]
  );

  const clearSecondVideo = useCallback(() => {
    setSecond(null);
    secondRef.current = null;
    setCompositionState('clean');
    compositionRef.current = 'clean';
  }, []);

  const applySecondItem = useCallback((item: SecondLibItem) => {
    const clean = normalizeMediaPath(item.path) || item.path;
    const file = { path: clean, duration: item.duration };
    setSecond(file);
    secondRef.current = file;
    const cur = compositionRef.current;
    const nextComp: Composition =
      cur === 'pip' || cur === 'full' || cur === 'webcam' ? cur : 'dual';
    setCompositionState(nextComp);
    compositionRef.current = nextComp;
  }, []);

  const addSecondToLibrary = useCallback(
    async (paths: string[]) => {
      const fresh: SecondLibItem[] = [];
      for (const raw of paths) {
        const path = normalizeMediaPath(raw);
        if (!path) continue;
        const info = await invoke<MediaInfo>('probe_media', { path }).catch(() => null);
        fresh.push({
          path,
          title: path.split(/[\\/]/).pop() || path,
          tag: guessTag(path),
          duration: info?.duration ?? 0,
          builtin: false,
        });
      }
      if (!fresh.length) return;
      setUserSecondLibrary(prev => {
        const known = new Set(prev.map(item => item.path));
        return [...fresh.filter(item => !known.has(item.path)), ...prev];
      });
      applySecondItem(fresh[0]);
    },
    [applySecondItem]
  );

  const removeSecondFromLibrary = useCallback((path: string) => {
    setUserSecondLibrary(prev => prev.filter(item => item.path !== path));
    if (secondRef.current?.path === path) {
      setSecond(null);
      secondRef.current = null;
      setCompositionState('clean');
      compositionRef.current = 'clean';
    }
  }, []);

  const setSecondRandomOffset = useCallback((val: boolean) => {
    setSecondRandomOffsetState(val);
    secondRandomRef.current = val;
    try {
      window.localStorage.setItem('vc.secondRandom.v1', val ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, []);

  const patchMusic = useCallback(
    (patch: Partial<MusicState>) => {
      setMusicState(prev => {
        const next = { ...prev, ...patch };
        if (next.enabled && !next.path && musicLibrary.length > 0) {
          next.path = musicLibrary[0].path;
        }
        musicRef.current = next;
        return next;
      });
    },
    [musicLibrary]
  );

  const applyMusicItem = useCallback((item: MusicItem) => {
    const clean = normalizeMediaPath(item.path) || item.path;
    setMusicState(prev => {
      const next: MusicState = { ...prev, enabled: true, path: clean };
      musicRef.current = next;
      return next;
    });
  }, []);

  const pickMusicFile = useCallback(async () => {
    if (!isTauri()) return;
    try {
      const raw = await invoke<string | null>('pick_music');
      const clean = normalizeMediaPath(raw);
      if (!clean) return;
      const item: MusicItem = {
        path: clean,
        title: clean.split(/[\\/]/).pop() || clean,
        subtitle: 'Свой аудиофайл',
        duration: 0,
        builtin: false,
      };
      setUserMusicLibrary(prev => (prev.some(x => x.path === clean) ? prev : [item, ...prev]));
      setMusicState(prev => {
        const next: MusicState = { ...prev, enabled: true, path: clean };
        musicRef.current = next;
        return next;
      });
    } catch (error) {
      setNotice(
        `Не удалось выбрать музыку: ${error instanceof Error ? error.message : String(error)}`
      );
    }
  }, [setNotice]);

  const pickBanner = useCallback(async () => {
    setNotice(null);
    if (!isTauri() && !DEMO) {
      setNotice('Выбор баннера доступен только в приложении.');
      return;
    }
    try {
      const path = await invoke<string>('pick_banner');
      if (!path) return;
      setBanner(prev => ({
        path,
        x: prev ? prev.x : 50,
        y: prev ? prev.y : 86,
        enabled: true,
      }));
    } catch (error) {
      setNotice(
        `Не удалось выбрать баннер: ${error instanceof Error ? error.message : String(error)}`
      );
    }
  }, [setNotice]);

  const clearBanner = useCallback(() => setBanner(null), []);

  const patchBanner = useCallback((patch: Partial<BannerState>) => {
    setBanner(prev => (prev ? { ...prev, ...patch } : prev));
  }, []);

  return {
    format,
    setFormatState,
    formatRef,
    setFormat,
    composition,
    setCompositionState,
    compositionRef,
    setComposition,
    second,
    setSecond,
    secondRef,
    secondLibrary,
    pickSecondVideo,
    clearSecondVideo,
    applySecondItem,
    addSecondToLibrary,
    removeSecondFromLibrary,
    secondRandomOffset,
    setSecondRandomOffsetState,
    secondRandomRef,
    setSecondRandomOffset,
    music,
    setMusicState,
    musicRef,
    musicLibrary,
    patchMusic,
    applyMusicItem,
    pickMusicFile,
    banner,
    setBanner,
    bannerRef,
    pickBanner,
    clearBanner,
    patchBanner,
  };
}
