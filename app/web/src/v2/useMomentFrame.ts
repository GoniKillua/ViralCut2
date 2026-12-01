import { useEffect, useState } from 'react';

import { invoke, isTauri } from '@/lib/tauri';

/** Кадры моментов: ffmpeg-вызовы ограничены тремя одновременно, результат кэшируется. */
const cache = new Map<string, string>();
let running = 0;
const queue: Array<() => void> = [];

function pump() {
  while (running < 3 && queue.length) {
    const job = queue.shift();
    if (!job) break;
    running += 1;
    job();
  }
}

export function useMomentFrame(path: string | null, time: number) {
  const key = path ? `${path}@${time.toFixed(2)}` : '';
  const [url, setUrl] = useState<string | null>(() => (key ? (cache.get(key) ?? null) : null));

  useEffect(() => {
    if (!path || !isTauri()) return;
    const cached = cache.get(key);
    if (cached) {
      setUrl(cached);
      return;
    }
    let alive = true;
    const sourcePath: string = path;
    queue.push(() => {
      void invoke<string>('preview_frame', { path: sourcePath, time })
        .then(data => {
          if (!data) return;
          if (cache.size > 80) cache.clear();
          cache.set(key, data);
          if (alive) setUrl(data);
        })
        .catch(() => undefined)
        .finally(() => {
          running -= 1;
          pump();
        });
    });
    pump();
    return () => {
      alive = false;
    };
  }, [key, path, time]);

  return url;
}
