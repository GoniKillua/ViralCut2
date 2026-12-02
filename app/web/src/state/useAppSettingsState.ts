import { useCallback, useEffect, useRef, useState } from 'react';

import { DEMO } from '@/lib/demo';
import { clampLimit, loadSettings, saveSettings, type AppSettings } from '@/lib/settings';
import { invoke, isTauri } from '@/lib/tauri';
import type { CropState, HookState, SubsLang } from '@/types';
import { DEFAULT_CROP } from './sessionTypes';

export function useAppSettingsState(subsLang: SubsLang, setNotice: (msg: string | null) => void) {
  const [settings, setSettings] = useState<AppSettings>(() => {
    const stored = loadSettings();
    return DEMO ? { ...stored, limit: 60 } : stored;
  });
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  const [hookConfig, setHookConfig] = useState<HookState>(() => {
    try {
      const raw = window.localStorage.getItem('vc.hook.v1');
      if (raw) {
        const parsed = JSON.parse(raw) as Partial<HookState>;
        return {
          enabled: Boolean(parsed.enabled),
          duration: Number(parsed.duration) || 3.0,
          y: Number(parsed.y) || 18,
        };
      }
    } catch {
      /* ignore */
    }
    return { enabled: false, duration: 3.0, y: 18 };
  });
  const hookConfigRef = useRef(hookConfig);
  hookConfigRef.current = hookConfig;

  const [crop, setCropState] = useState<CropState>(() => {
    try {
      const raw = window.localStorage.getItem('vc.crop.v1');
      if (raw) {
        const parsed = JSON.parse(raw) as Partial<CropState>;
        return {
          track: parsed.track !== undefined ? Boolean(parsed.track) : true,
          smooth: Number.isFinite(Number(parsed.smooth)) ? Number(parsed.smooth) : 70,
          dead: Number.isFinite(Number(parsed.dead)) ? Number(parsed.dead) : 8,
          panX: Number.isFinite(Number(parsed.panX)) ? Number(parsed.panX) : 50,
          panY: Number.isFinite(Number(parsed.panY)) ? Number(parsed.panY) : 50,
          zoom: Number.isFinite(Number(parsed.zoom))
            ? Math.max(100, Math.min(250, Number(parsed.zoom)))
            : 100,
        };
      }
    } catch {
      /* ignore */
    }
    return { ...DEFAULT_CROP };
  });
  const cropRef = useRef(crop);
  cropRef.current = crop;

  const [useSpeechSearch, setUseSpeechSearchState] = useState<boolean>(() => {
    try {
      const raw = window.localStorage.getItem('vc.useSpeech.v1');
      return raw === null ? true : raw === '1';
    } catch {
      return true;
    }
  });
  const useSpeechRef = useRef(useSpeechSearch);
  useSpeechRef.current = useSpeechSearch;

  const [outputDir, setOutputDir] = useState<string | null>(() => {
    try {
      return window.localStorage.getItem('vc.outputDir.v1') || null;
    } catch {
      return null;
    }
  });
  const outputDirRef = useRef(outputDir);
  outputDirRef.current = outputDir;

  const [speed, setSpeedState] = useState<number>(1.0);
  const speedRef = useRef(speed);
  speedRef.current = speed;

  const [trimSilence, setTrimSilenceState] = useState<boolean>(false);
  const trimSilenceRef = useRef(trimSilence);
  trimSilenceRef.current = trimSilence;

  const [namedFiles, setNamedFilesState] = useState<boolean>(() => {
    try {
      const raw = window.localStorage.getItem('vc.namedFiles.v1');
      return raw === null ? true : raw === '1';
    } catch {
      return true;
    }
  });
  const namedFilesRef = useRef(namedFiles);
  namedFilesRef.current = namedFiles;

  const [generateCovers, setGenerateCoversState] = useState<boolean>(() => {
    try {
      const raw = window.localStorage.getItem('vc.covers.v1');
      return raw === null ? true : raw === '1';
    } catch {
      return true;
    }
  });
  const generateCoversRef = useRef(generateCovers);
  generateCoversRef.current = generateCovers;

  const [safe, setSafeState] = useState(true);
  const setSafe = useCallback((value: boolean) => setSafeState(value), []);

  /* Сохраняем настройки и мгновенно синхронизируем лимит мощности CPU с Rust-ядром. */
  useEffect(() => {
    saveSettings({
      limit: settings.limit,
      uiLang: settings.uiLang,
      cookiesPath: settings.cookiesPath,
      project: settings.project,
      subsLang,
      encoder: settings.encoder,
    });
    if (isTauri()) {
      void invoke('set_resource_limit', { percent: settings.limit }).catch(() => undefined);
    }
  }, [
    settings.limit,
    settings.uiLang,
    settings.cookiesPath,
    settings.project,
    settings.encoder,
    subsLang,
  ]);

  /* Автоочистка устаревшего пути cookies.txt при старте. */
  useEffect(() => {
    if (!isTauri()) return;
    const path = settingsRef.current.cookiesPath;
    if (!path) return;
    void invoke<boolean>('path_exists', { path })
      .then(exists => {
        if (exists) return;
        setSettings(prev => ({ ...prev, cookiesPath: null }));
        setNotice(`Файл cookies не найден: ${path}. Открепил, скачивание пойдёт без него.`);
      })
      .catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const setLimit = useCallback((value: number) => {
    setSettings(prev => ({ ...prev, limit: clampLimit(value) }));
  }, []);

  const setEncoder = useCallback((encoder: AppSettings['encoder']) => {
    setSettings(prev => ({ ...prev, encoder }));
  }, []);

  const setUiLang = useCallback((lang: AppSettings['uiLang']) => {
    setSettings(prev => ({ ...prev, uiLang: lang }));
  }, []);

  const setProject = useCallback((value: string) => {
    setSettings(prev => ({ ...prev, project: value }));
  }, []);

  const pickCookies = useCallback(async () => {
    setNotice(null);
    if (!isTauri() && !DEMO) {
      setNotice('Выбор cookies.txt доступен только в приложении.');
      return;
    }
    try {
      const path = await invoke<string>('pick_cookies');
      if (!path) return;
      if (!DEMO) {
        const exists = await invoke<boolean>('path_exists', { path }).catch(() => true);
        if (!exists) {
          setNotice(`Файл cookies не найден: ${path}`);
          return;
        }
      }
      setSettings(prev => ({ ...prev, cookiesPath: path }));
    } catch (error) {
      setNotice(
        `Не удалось прикрепить cookies.txt: ${error instanceof Error ? error.message : String(error)}`
      );
    }
  }, [setNotice]);

  const setCookiesPath = useCallback((path: string | null) => {
    setSettings(prev => ({ ...prev, cookiesPath: path }));
  }, []);

  const clearCookies = useCallback(() => {
    setSettings(prev => ({ ...prev, cookiesPath: null }));
  }, []);

  const patchHookConfig = useCallback((patch: Partial<HookState>) => {
    setHookConfig(prev => {
      const next = { ...prev, ...patch };
      hookConfigRef.current = next;
      try {
        window.localStorage.setItem('vc.hook.v1', JSON.stringify(next));
      } catch {
        /* ignore */
      }
      return next;
    });
  }, []);

  const patchCrop = useCallback((patch: Partial<CropState>) => {
    setCropState(prev => {
      const next: CropState = { ...prev, ...patch };
      cropRef.current = next;
      try {
        window.localStorage.setItem('vc.crop.v1', JSON.stringify(next));
      } catch {
        /* ignore */
      }
      return next;
    });
  }, []);

  const setUseSpeechSearch = useCallback((val: boolean) => {
    setUseSpeechSearchState(val);
    useSpeechRef.current = val;
    try {
      window.localStorage.setItem('vc.useSpeech.v1', val ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, []);

  const pickOutputDir = useCallback(async () => {
    if (!isTauri()) {
      setNotice('Выбор папки доступен в приложении.');
      return;
    }
    try {
      const chosen = await invoke<string | null>('pick_output_dir');
      if (!chosen) return;
      setOutputDir(chosen);
      outputDirRef.current = chosen;
      try {
        window.localStorage.setItem('vc.outputDir.v1', chosen);
      } catch {
        /* ignore */
      }
    } catch (error) {
      setNotice(
        `Не удалось выбрать папку: ${error instanceof Error ? error.message : String(error)}`
      );
    }
  }, [setNotice]);

  const clearOutputDir = useCallback(() => {
    setOutputDir(null);
    outputDirRef.current = null;
    try {
      window.localStorage.removeItem('vc.outputDir.v1');
    } catch {
      /* ignore */
    }
  }, []);

  const setSpeed = useCallback((val: number) => {
    const cl = Math.max(0.8, Math.min(1.5, Math.round(val * 100) / 100));
    setSpeedState(cl);
    speedRef.current = cl;
  }, []);

  const setTrimSilence = useCallback((val: boolean) => {
    setTrimSilenceState(val);
    trimSilenceRef.current = val;
  }, []);

  const setNamedFiles = useCallback((val: boolean) => {
    setNamedFilesState(val);
    namedFilesRef.current = val;
    try {
      window.localStorage.setItem('vc.namedFiles.v1', val ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, []);

  const setGenerateCovers = useCallback((val: boolean) => {
    setGenerateCoversState(val);
    generateCoversRef.current = val;
    try {
      window.localStorage.setItem('vc.covers.v1', val ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, []);

  return {
    settings,
    setSettings,
    settingsRef,
    setLimit,
    setEncoder,
    setUiLang,
    setProject,
    pickCookies,
    setCookiesPath,
    clearCookies,
    hookConfig,
    setHookConfig,
    hookConfigRef,
    patchHookConfig,
    crop,
    setCropState,
    cropRef,
    patchCrop,
    useSpeechSearch,
    useSpeechRef,
    setUseSpeechSearch,
    outputDir,
    setOutputDir,
    outputDirRef,
    pickOutputDir,
    clearOutputDir,
    speed,
    setSpeedState,
    speedRef,
    setSpeed,
    trimSilence,
    setTrimSilenceState,
    trimSilenceRef,
    setTrimSilence,
    namedFiles,
    setNamedFilesState,
    namedFilesRef,
    setNamedFiles,
    generateCovers,
    setGenerateCoversState,
    generateCoversRef,
    setGenerateCovers,
    safe,
    setSafeState,
    setSafe,
  };
}
