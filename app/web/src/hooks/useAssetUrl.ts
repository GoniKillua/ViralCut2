import { useEffect, useState } from 'react';

import { invoke, isTauri } from '@/lib/tauri';

/**
 * Локальный файл для <img>: в Tauri — через media_url (тот же локальный
 * HTTP-сервер, что у видео), в браузере — как есть (демо/разработка).
 */
export function useAssetUrl(path: string | null): string | null {
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    if (!path) {
      setUrl(null);
      return;
    }
    if (!isTauri()) {
      setUrl(path);
      return;
    }
    let alive = true;
    void invoke<string>('media_url', { path })
      .then(value => {
        if (alive) setUrl(value);
      })
      .catch(() => {
        if (alive) setUrl(null);
      });
    return () => {
      alive = false;
    };
  }, [path]);

  return url;
}

/** Натуральный размер картинки: нужен, чтобы баннер в превью совпал с mp4. */
export function useImageSize(url: string | null): { width: number; height: number } | null {
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);

  useEffect(() => {
    if (!url) {
      setSize(null);
      return;
    }
    let alive = true;
    const image = new Image();
    image.onload = () => {
      if (alive && image.naturalWidth > 0 && image.naturalHeight > 0) {
        setSize({ width: image.naturalWidth, height: image.naturalHeight });
      }
    };
    image.onerror = () => {
      if (alive) setSize(null);
    };
    image.src = url;
    return () => {
      alive = false;
    };
  }, [url]);

  return size;
}
