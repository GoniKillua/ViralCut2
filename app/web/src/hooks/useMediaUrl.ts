import { useEffect, useState } from 'react';

import { invoke, isTauri } from '@/lib/tauri';

export function normalizeMediaPath(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('file://localhost')) {
    try {
      return decodeURIComponent(trimmed.slice('file://localhost'.length));
    } catch {
      return trimmed.slice('file://localhost'.length);
    }
  }
  if (trimmed.startsWith('file://')) {
    const rest = trimmed.slice('file://'.length);
    try {
      return decodeURIComponent(rest);
    } catch {
      return rest;
    }
  }
  return trimmed;
}

export function useMediaUrl(rawPath: string | null): string | null {
  const path = normalizeMediaPath(rawPath);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!path || !isTauri()) {
      setUrl(null);
      return;
    }
    let alive = true;
    void (async () => {
      const value = await invoke<string>('media_url', { path }).catch(() => null);
      if (alive) setUrl(value);
    })();
    return () => {
      alive = false;
    };
  }, [path]);
  return url;
}
