/**
 * Автопостинг через Zernio (из boCut, расширено): Instagram Reels, TikTok и YouTube Shorts.
 * Публикация сейчас, по расписанию или пачкой с интервалом между клипами.
 */
import { useCallback, useEffect, useState } from 'react';

import { batchSchedule, setPublish, useBocut, type PublishPlatform } from '@/lib/bocut';
import { invoke, isTauri } from '@/lib/tauri';
import { cn } from '@/lib/utils';
import type { ExportedFile } from '@/types';

import { Hint, Range, Toggle } from './bocutUi';

type Account = {
  id: string;
  platform: PublishPlatform;
  username: string;
  displayName: string;
  active: boolean;
};

type Mode = 'now' | 'schedule' | 'batch';

const PLATFORM_LABEL: Record<PublishPlatform, string> = {
  instagram: 'Instagram Reels',
  tiktok: 'TikTok',
  youtube: 'YouTube Shorts',
};

const inputStyle = {
  background: '#0f1218',
  border: '1px solid #232936',
  borderRadius: 6,
  color: 'var(--v2-text)',
  padding: '5px 8px',
  fontSize: 11,
} as const;

function localInputValue(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function postStatus(res: unknown): string {
  const post = (
    res as {
      post?: {
        status?: string;
        platforms?: { platform?: string; status?: string; errorMessage?: string }[];
      };
    }
  )?.post;
  if (!post) return 'отправлено';
  const failed = (post.platforms ?? []).filter(p => p.status === 'failed' || p.errorMessage);
  if (failed.length) {
    return `частично: ${failed.map(p => `${p.platform}: ${p.errorMessage ?? 'ошибка'}`).join('; ')}`;
  }
  return post.status === 'scheduled' ? 'запланировано' : (post.status ?? 'отправлено');
}

export function PublishPanel({ files }: { files: ExportedFile[] }) {
  const pub = useBocut().publish;
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>('now');
  const [when, setWhen] = useState(() => localInputValue(new Date(Date.now() + 60 * 60_000)));
  const [ytTitle, setYtTitle] = useState('');
  const [tiktokConsent, setTiktokConsent] = useState(false);
  const [statuses, setStatuses] = useState<Record<number, string>>({});
  const [busy, setBusy] = useState(false);

  const selected = accounts.filter(a => pub.accountIds.includes(a.id));
  const platforms = new Set(selected.map(a => a.platform));

  const loadAccounts = useCallback(async () => {
    if (!isTauri()) {
      setError('Автопостинг доступен только в приложении.');
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list =
        (await invoke<Account[]>('zernio_accounts', { apiKey: pub.apiKey || null })) ?? [];
      setAccounts(list.filter(a => a.active));
      if (!list.length)
        setError('В Zernio нет подключённых аккаунтов Instagram / TikTok / YouTube.');
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [pub.apiKey]);

  useEffect(() => {
    if (pub.apiKey && isTauri()) void loadAccounts();
    // ключ меняется редко — грузим при появлении/смене ключа
  }, [pub.apiKey, loadAccounts]);

  const toggleAccount = (id: string) => {
    const next = pub.accountIds.includes(id)
      ? pub.accountIds.filter(x => x !== id)
      : [...pub.accountIds, id];
    setPublish({ accountIds: next });
  };

  const publishFiles = async (targets: { file: ExportedFile; idx: number }[]) => {
    if (!selected.length) {
      setError('Выберите хотя бы один аккаунт.');
      return;
    }
    if (platforms.has('tiktok') && !tiktokConsent) {
      setError('Для TikTok отметьте согласие на публикацию.');
      return;
    }
    let schedule: (string | null)[] = targets.map(() => null);
    if (mode !== 'now') {
      const first = new Date(when);
      if (Number.isNaN(first.getTime()) || first.getTime() < Date.now() - 60_000) {
        setError('Время публикации уже прошло — выберите будущее время.');
        return;
      }
      schedule =
        mode === 'batch'
          ? batchSchedule(first, targets.length, pub.batchIntervalMin)
          : targets.map(() => first.toISOString());
    }
    setError(null);
    setBusy(true);
    for (let k = 0; k < targets.length; k++) {
      const { file, idx } = targets[k];
      setStatuses(prev => ({ ...prev, [idx]: 'загрузка…' }));
      try {
        const res = await invoke<unknown>('zernio_publish', {
          request: {
            apiKey: pub.apiKey,
            path: file.path,
            caption: file.description ?? '',
            accounts: selected.map(a => ({ platform: a.platform, accountId: a.id })),
            scheduleAt: schedule[k],
            instagramShareToFeed: pub.instagramShareToFeed,
            youtube: {
              title: ytTitle,
              visibility: pub.youtubeVisibility,
              madeForKids: pub.youtubeMadeForKids,
            },
            tiktok: {
              privacyLevel: pub.tiktokPrivacy,
              allowComment: pub.tiktokAllowComment,
              allowDuet: pub.tiktokAllowDuet,
              allowStitch: pub.tiktokAllowStitch,
              consent: tiktokConsent,
            },
          },
        });
        setStatuses(prev => ({ ...prev, [idx]: `✓ ${postStatus(res)}` }));
      } catch (e) {
        setStatuses(prev => ({
          ...prev,
          [idx]: `✗ ${e instanceof Error ? e.message : String(e)}`,
        }));
      }
    }
    setBusy(false);
  };

  return (
    <div className="sec">
      <div className="sec-h">
        <div className="sec-t">Автопостинг · Zernio</div>
        <span className="sec-note">Reels · TikTok · Shorts</span>
      </div>
      {!pub.apiKey ? (
        <Hint tone="warn">Укажите ZERNIO_API_KEY в «Настройках» → «Автопостинг».</Hint>
      ) : null}
      <div style={{ display: 'flex', gap: 6, marginTop: 6 }}>
        <button className="btn sm" disabled={loading} onClick={() => void loadAccounts()}>
          {loading ? 'Загрузка…' : accounts.length ? 'Обновить аккаунты' : 'Загрузить аккаунты'}
        </button>
      </div>
      {accounts.length ? (
        <div className="chips" style={{ marginTop: 8 }}>
          {accounts.map(a => (
            <button
              key={a.id}
              className={cn('chip', pub.accountIds.includes(a.id) && 'on')}
              onClick={() => toggleAccount(a.id)}
              title={PLATFORM_LABEL[a.platform]}
            >
              {a.platform === 'instagram' ? 'IG' : a.platform === 'tiktok' ? 'TT' : 'YT'} ·{' '}
              {a.displayName}
            </button>
          ))}
        </div>
      ) : null}
      {error ? <Hint tone="warn">{error}</Hint> : null}

      {platforms.has('youtube') ? (
        <>
          <div className="sec-h" style={{ marginTop: 10 }}>
            <div className="sec-t" style={{ fontSize: 11 }}>
              YouTube Shorts
            </div>
          </div>
          <input
            value={ytTitle}
            placeholder="Заголовок (пусто — первая строка описания клипа)"
            onChange={e => setYtTitle(e.target.value)}
            style={{ ...inputStyle, width: '100%' }}
          />
          <div className="chips" style={{ marginTop: 6 }}>
            {(['public', 'unlisted', 'private'] as const).map(v => (
              <button
                key={v}
                className={cn('chip', pub.youtubeVisibility === v && 'on')}
                onClick={() => setPublish({ youtubeVisibility: v })}
              >
                {v === 'public' ? 'Публично' : v === 'unlisted' ? 'По ссылке' : 'Приватно'}
              </button>
            ))}
          </div>
          <Toggle
            title="Видео для детей"
            on={pub.youtubeMadeForKids}
            onChange={on => setPublish({ youtubeMadeForKids: on })}
          />
        </>
      ) : null}

      {platforms.has('tiktok') ? (
        <>
          <div className="sec-h" style={{ marginTop: 10 }}>
            <div className="sec-t" style={{ fontSize: 11 }}>
              TikTok
            </div>
          </div>
          <select
            value={pub.tiktokPrivacy}
            onChange={e =>
              setPublish({ tiktokPrivacy: e.target.value as typeof pub.tiktokPrivacy })
            }
            style={{ ...inputStyle, width: '100%' }}
          >
            <option value="PUBLIC_TO_EVERYONE">Видно всем</option>
            <option value="MUTUAL_FOLLOW_FRIENDS">Только друзья</option>
            <option value="FOLLOWER_OF_CREATOR">Подписчики</option>
            <option value="SELF_ONLY">Только я</option>
          </select>
          <Toggle
            title="Разрешить комментарии"
            on={pub.tiktokAllowComment}
            onChange={on => setPublish({ tiktokAllowComment: on })}
          />
          <Toggle
            title="Разрешить дуэты"
            on={pub.tiktokAllowDuet}
            onChange={on => setPublish({ tiktokAllowDuet: on })}
          />
          <Toggle
            title="Разрешить стежки (stitch)"
            on={pub.tiktokAllowStitch}
            onChange={on => setPublish({ tiktokAllowStitch: on })}
          />
          <Toggle
            title="Я подтверждаю публикацию в TikTok"
            note="Обязательно по правилам TikTok: контент проверен, согласие на публикацию дано"
            on={tiktokConsent}
            onChange={setTiktokConsent}
          />
        </>
      ) : null}

      {platforms.has('instagram') ? (
        <Toggle
          title="Instagram: показывать Reels в ленте"
          on={pub.instagramShareToFeed}
          onChange={on => setPublish({ instagramShareToFeed: on })}
        />
      ) : null}

      <div className="sec-h" style={{ marginTop: 10 }}>
        <div className="sec-t" style={{ fontSize: 11 }}>
          Когда
        </div>
      </div>
      <div className="chips">
        <button className={cn('chip', mode === 'now' && 'on')} onClick={() => setMode('now')}>
          Сейчас
        </button>
        <button
          className={cn('chip', mode === 'schedule' && 'on')}
          onClick={() => setMode('schedule')}
        >
          В одно время
        </button>
        <button className={cn('chip', mode === 'batch' && 'on')} onClick={() => setMode('batch')}>
          Пачкой с интервалом
        </button>
      </div>
      {mode !== 'now' ? (
        <input
          type="datetime-local"
          value={when}
          onChange={e => setWhen(e.target.value)}
          style={{ ...inputStyle, width: '100%', marginTop: 6 }}
        />
      ) : null}
      {mode === 'batch' ? (
        <Range
          label="Интервал между клипами"
          value={pub.batchIntervalMin}
          min={10}
          max={720}
          step={10}
          suffix=" мин"
          onChange={v => setPublish({ batchIntervalMin: v })}
        />
      ) : null}

      {files.length ? (
        <>
          <div style={{ display: 'grid', gap: 4, marginTop: 10 }}>
            {files.map((f, i) => (
              <div
                key={f.path}
                style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 10.5 }}
              >
                <span style={{ color: 'var(--v2-text3)', width: 18 }}>
                  {String(i + 1).padStart(2, '0')}
                </span>
                <span
                  style={{
                    flex: 1,
                    minWidth: 0,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    // Ошибку показываем целиком и даём выделить/скопировать.
                    whiteSpace: statuses[i]?.startsWith('✗') ? 'normal' : 'nowrap',
                    wordBreak: 'break-word',
                    userSelect: 'text',
                    color: statuses[i]?.startsWith('✗') ? '#f5a524' : 'var(--v2-text2)',
                  }}
                  title={statuses[i] ?? f.path}
                >
                  {statuses[i] ?? f.path.split(/[\\/]/).pop()}
                </span>
                <button
                  className="btn sm"
                  disabled={busy || !selected.length}
                  onClick={() => void publishFiles([{ file: f, idx: i }])}
                >
                  ↑
                </button>
              </div>
            ))}
          </div>
          <button
            className="btn-accent btn-wide"
            style={{ marginTop: 8 }}
            disabled={busy || !selected.length}
            onClick={() => void publishFiles(files.map((file, idx) => ({ file, idx })))}
          >
            {busy
              ? 'Публикую…'
              : mode === 'now'
                ? `Опубликовать все (${files.length})`
                : `Запланировать все (${files.length})`}
          </button>
          <Hint>
            Описание и хэштеги берутся из готового описания клипа (как в «ПАСПОРТ_ПАЧКИ.txt»).
          </Hint>
        </>
      ) : (
        <Hint>Сначала экспортируйте пачку — готовые клипы появятся здесь для публикации.</Hint>
      )}
    </div>
  );
}

/** Ключ Zernio в настройках. */
export function ZernioSettingsSection() {
  const pub = useBocut().publish;
  const [show, setShow] = useState(false);
  return (
    <div className="sec">
      <div className="sec-h">
        <div className="sec-t">Автопостинг · Zernio</div>
        <span className="sec-note">{pub.apiKey ? 'ключ сохранён' : 'не настроено'}</span>
      </div>
      <div style={{ display: 'flex', gap: 6 }}>
        <input
          type={show ? 'text' : 'password'}
          value={pub.apiKey}
          placeholder="ZERNIO_API_KEY"
          onChange={e => setPublish({ apiKey: e.target.value.trim() })}
          style={{ ...inputStyle, flex: 1, minWidth: 0 }}
        />
        <button className="btn sm" onClick={() => setShow(v => !v)}>
          {show ? 'Скрыть' : 'Показать'}
        </button>
      </div>
      <Hint>
        Ключ — в личном кабинете zernio.com. Там же подключите аккаунты Instagram, TikTok и YouTube.
        Ключ хранится только на этом компьютере.
      </Hint>
      <button
        className="link"
        style={{ marginTop: 4 }}
        onClick={() => void invoke('open_url', { url: 'https://zernio.com' })}
      >
        Открыть zernio.com
      </button>
    </div>
  );
}
