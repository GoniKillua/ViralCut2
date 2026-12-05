import { Bot, Check, Send, TriangleAlert } from 'lucide-react';
import { useCallback, useEffect, useState, type ReactNode } from 'react';

import { invoke, isTauri } from '@/lib/tauri';
import { cn } from '@/lib/utils';

/* Telegram-бот и автопостинг. Секреты хранятся только локально
   (%APPDATA%/ViralCut2/integrations.json); ядро отдаёт их замаскированными. */

type Posting = {
  captionTemplate: string;
  hashtags: string;
  intervalMinutes: number;
  autoPost: boolean;
  botTop: number;
  botLength: string;
  botSubs: boolean;
};

type View = {
  telegramEnabled: boolean;
  telegramTokenSet: boolean;
  telegramTokenHint: string;
  telegramOwner: number | null;
  telegramPairCode: string;
  telegramRunning: boolean;
  telegramBotName: string;
  telegramError: string | null;
  youtubeEnabled: boolean;
  youtubeClientId: string;
  youtubeSecretSet: boolean;
  youtubeConnected: boolean;
  youtubeChannel: string;
  youtubePrivacy: string;
  instagramEnabled: boolean;
  instagramTokenSet: boolean;
  instagramUserId: string;
  instagramUsername: string;
  instagramShareToFeed: boolean;
  tiktokEnabled: boolean;
  tiktokClientKey: string;
  tiktokSecretSet: boolean;
  tiktokConnected: boolean;
  tiktokUsername: string;
  tiktokRedirectUri: string;
  posting: Posting;
  proxy: string;
  proxyActive: string | null;
};

const LENGTHS = ['15-30', '30-60', '30-90', '60-90', '90-180'];

const inputStyle: React.CSSProperties = {
  width: '100%',
  height: 32,
  borderRadius: 7,
  border: '1px solid #2e3644',
  background: '#0e1116',
  color: 'var(--v2-text)',
  padding: '0 10px',
  fontSize: 12,
  outline: 'none',
};

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label style={{ display: 'grid', gap: 4, marginTop: 8 }}>
      <span className="sec-sub" style={{ margin: 0 }}>
        {label}
      </span>
      {children}
    </label>
  );
}

function Switch({
  on,
  onChange,
  label,
}: {
  on: boolean;
  onChange: (v: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      className="avail"
      style={{ width: '100%', cursor: 'pointer', background: 'transparent', border: 0 }}
      onClick={() => onChange(!on)}
      aria-pressed={on}
    >
      <span>{label}</span>
      <span className={cn('sw', on && 'on')} />
    </button>
  );
}

function Status({ ok, text }: { ok: boolean; text: string }) {
  return (
    <span className={cn('st', ok && 'ok')} style={{ display: 'inline-flex', gap: 4 }}>
      {ok ? <Check size={11} /> : <TriangleAlert size={11} />}
      {text}
    </span>
  );
}

export function IntegrationsSection() {
  const [view, setView] = useState<View | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  /* Черновики секретов: пустая строка = «не менять». */
  const [tgToken, setTgToken] = useState('');
  const [ytId, setYtId] = useState('');
  const [ytSecret, setYtSecret] = useState('');
  const [igToken, setIgToken] = useState('');
  const [igUser, setIgUser] = useState('');
  const [ttKey, setTtKey] = useState('');
  const [ttSecret, setTtSecret] = useState('');
  const [proxy, setProxy] = useState('');
  const [posting, setPosting] = useState<Posting | null>(null);

  const adopt = useCallback((v: View | null) => {
    if (!v) return;
    setView(v);
    setYtId(v.youtubeClientId);
    setIgUser(v.instagramUserId);
    setTtKey(v.tiktokClientKey);
    setPosting(v.posting);
    setProxy(v.proxy);
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<View>('integrations_get').then(adopt);
    /* Статус бота меняется сам (подключение, привязка) — обновляем раз в 3 с. */
    const id = window.setInterval(() => {
      void invoke<View>('integrations_get').then(v => {
        if (v) setView(v);
      });
    }, 3000);
    return () => window.clearInterval(id);
  }, [adopt]);

  const run = async (key: string, cmd: string, args?: Record<string, unknown>) => {
    setBusy(key);
    setError(null);
    setSaved(false);
    try {
      const v = await invoke<View>(cmd, args);
      adopt(v);
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    } finally {
      setBusy(null);
    }
  };

  const save = (patch: Record<string, unknown>) => run('save', 'integrations_save', { patch });

  const saveAll = async () => {
    const ok = await save({
      telegramToken: tgToken,
      youtubeClientId: ytId,
      youtubeClientSecret: ytSecret,
      instagramAccessToken: igToken,
      instagramUserId: igUser,
      tiktokClientKey: ttKey,
      tiktokClientSecret: ttSecret,
      posting,
      proxy,
    });
    if (ok) {
      setTgToken('');
      setYtSecret('');
      setIgToken('');
      setTtSecret('');
      setSaved(true);
    }
  };

  if (!isTauri()) {
    return (
      <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">Telegram-бот и автопостинг</div>
        </div>
        <div className="sec-sub">Доступно в настольном приложении.</div>
      </div>
    );
  }
  if (!view || !posting) return null;

  const setP = (patch: Partial<Posting>) => setPosting({ ...posting, ...patch });

  return (
    <>
      <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">
            <Bot size={13} style={{ verticalAlign: -2, marginRight: 6 }} />
            Telegram-бот
          </div>
          <span className="sec-note">управление с телефона</span>
        </div>
        <Switch
          label="Бот включён"
          on={view.telegramEnabled}
          onChange={v => void save({ telegramEnabled: v })}
        />
        <div className="avail">
          <span>Состояние</span>
          {view.telegramRunning ? (
            <Status ok text={`работает · @${view.telegramBotName}`} />
          ) : (
            <Status ok={false} text={view.telegramError ?? 'остановлен'} />
          )}
        </div>
        <Field
          label={
            view.telegramTokenSet
              ? `Токен бота (сохранён: ${view.telegramTokenHint}) — оставьте пустым, чтобы не менять`
              : 'Токен бота от @BotFather'
          }
        >
          <input
            type="password"
            style={inputStyle}
            value={tgToken}
            onChange={e => setTgToken(e.target.value)}
            placeholder="123456789:AA…"
            autoComplete="off"
          />
        </Field>
        <div className="avail" style={{ marginTop: 8 }}>
          {view.telegramOwner ? (
            <>
              <span>Бот привязан к вашему чату</span>
              <button
                className="btn sm"
                disabled={busy !== null}
                onClick={() => void save({ telegramUnlink: true })}
              >
                Отвязать
              </button>
            </>
          ) : (
            <span>
              Откройте бота в Telegram и отправьте: <b>/start {view.telegramPairCode}</b>
            </span>
          )}
        </div>
        <Field label="Прокси / VPN (пусто — как в Windows; direct — без прокси)">
          <input
            style={inputStyle}
            value={proxy}
            onChange={e => setProxy(e.target.value)}
            placeholder="http://127.0.0.1:7890 или socks5://127.0.0.1:7891"
            autoComplete="off"
          />
        </Field>
        <div className="sec-sub" style={{ marginTop: 6 }}>
          Сейчас соединение идёт{' '}
          {view.proxyActive ? <b>через {view.proxyActive}</b> : <b>напрямую</b>}. Если Telegram у
          вас работает только с VPN, держите VPN-клиент запущенным.
        </div>
      </div>

      <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">YouTube Shorts</div>
          <span className="sec-note">
            {view.youtubeConnected
              ? `канал: ${view.youtubeChannel || 'подключён'}`
              : 'не подключён'}
          </span>
        </div>
        <Switch
          label="Публиковать в YouTube"
          on={view.youtubeEnabled}
          onChange={v => void save({ youtubeEnabled: v })}
        />
        <Field label="OAuth Client ID (Google Cloud, тип «Desktop app»)">
          <input style={inputStyle} value={ytId} onChange={e => setYtId(e.target.value)} />
        </Field>
        <Field label={view.youtubeSecretSet ? 'Client secret (сохранён)' : 'Client secret'}>
          <input
            type="password"
            style={inputStyle}
            value={ytSecret}
            onChange={e => setYtSecret(e.target.value)}
            autoComplete="off"
          />
        </Field>
        <div className="chips" style={{ marginTop: 8 }}>
          {(
            [
              ['public', 'Открытый'],
              ['unlisted', 'По ссылке'],
              ['private', 'Скрытый'],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              className={cn('chip', view.youtubePrivacy === id && 'on')}
              onClick={() => void save({ youtubePrivacy: id })}
            >
              {label}
            </button>
          ))}
        </div>
        <div className="chips" style={{ marginTop: 8 }}>
          <button
            className="btn sm"
            disabled={busy !== null}
            onClick={async () => {
              if (await save({ youtubeClientId: ytId, youtubeClientSecret: ytSecret })) {
                setYtSecret('');
                await run('yt', 'youtube_connect');
              }
            }}
          >
            {busy === 'yt'
              ? 'Ждём вход в браузере…'
              : view.youtubeConnected
                ? 'Переподключить'
                : 'Подключить'}
          </button>
          {view.youtubeConnected && (
            <button className="btn sm" onClick={() => void save({ youtubeDisconnect: true })}>
              Отключить
            </button>
          )}
        </div>
      </div>

      <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">Instagram Reels</div>
          <span className="sec-note">
            {view.instagramUsername ? `@${view.instagramUsername}` : 'не подключён'}
          </span>
        </div>
        <Switch
          label="Публиковать в Instagram"
          on={view.instagramEnabled}
          onChange={v => void save({ instagramEnabled: v })}
        />
        <Field
          label={
            view.instagramTokenSet
              ? 'Access token (сохранён) — оставьте пустым, чтобы не менять'
              : 'Access token (бизнес- или авторский аккаунт)'
          }
        >
          <input
            type="password"
            style={inputStyle}
            value={igToken}
            onChange={e => setIgToken(e.target.value)}
            autoComplete="off"
          />
        </Field>
        <Field label="Instagram user ID (необязательно — определится сам)">
          <input style={inputStyle} value={igUser} onChange={e => setIgUser(e.target.value)} />
        </Field>
        <Switch
          label="Показывать Reels и в ленте профиля"
          on={view.instagramShareToFeed}
          onChange={v => void save({ instagramShareToFeed: v })}
        />
        <div className="chips" style={{ marginTop: 8 }}>
          <button
            className="btn sm"
            disabled={busy !== null}
            onClick={async () => {
              if (await save({ instagramAccessToken: igToken, instagramUserId: igUser })) {
                setIgToken('');
                await run('ig', 'instagram_check');
              }
            }}
          >
            {busy === 'ig' ? 'Проверяем…' : 'Сохранить и проверить'}
          </button>
          {view.instagramTokenSet && (
            <button className="btn sm" onClick={() => void save({ instagramDisconnect: true })}>
              Отключить
            </button>
          )}
        </div>
      </div>

      <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">TikTok</div>
          <span className="sec-note">
            {view.tiktokConnected ? `@${view.tiktokUsername || 'подключён'}` : 'не подключён'}
          </span>
        </div>
        <Switch
          label="Публиковать в TikTok"
          on={view.tiktokEnabled}
          onChange={v => void save({ tiktokEnabled: v })}
        />
        <Field label="Client key (TikTok for Developers)">
          <input style={inputStyle} value={ttKey} onChange={e => setTtKey(e.target.value)} />
        </Field>
        <Field label={view.tiktokSecretSet ? 'Client secret (сохранён)' : 'Client secret'}>
          <input
            type="password"
            style={inputStyle}
            value={ttSecret}
            onChange={e => setTtSecret(e.target.value)}
            autoComplete="off"
          />
        </Field>
        <div className="sec-sub" style={{ marginTop: 6 }}>
          Redirect URI для приложения TikTok: <b>{view.tiktokRedirectUri}</b>. Пока приложение не
          прошло проверку TikTok, видео публикуются как «Только я».
        </div>
        <div className="chips" style={{ marginTop: 8 }}>
          <button
            className="btn sm"
            disabled={busy !== null}
            onClick={async () => {
              if (await save({ tiktokClientKey: ttKey, tiktokClientSecret: ttSecret })) {
                setTtSecret('');
                await run('tt', 'tiktok_connect');
              }
            }}
          >
            {busy === 'tt'
              ? 'Ждём вход в браузере…'
              : view.tiktokConnected
                ? 'Переподключить'
                : 'Подключить'}
          </button>
          {view.tiktokConnected && (
            <button className="btn sm" onClick={() => void save({ tiktokDisconnect: true })}>
              Отключить
            </button>
          )}
        </div>
      </div>

      <div className="sec" style={{ padding: 0, borderBottom: 0 }}>
        <div className="sec-h">
          <div className="sec-t">
            <Send size={13} style={{ verticalAlign: -2, marginRight: 6 }} />
            Автопостинг и клипы из бота
          </div>
        </div>
        <Switch
          label="Сразу публиковать готовые клипы из бота"
          on={posting.autoPost}
          onChange={v => setP({ autoPost: v })}
        />
        <Field label="Интервал между публикациями, минут (0 — подряд)">
          <input
            type="number"
            min={0}
            max={1440}
            style={inputStyle}
            value={posting.intervalMinutes}
            onChange={e => setP({ intervalMinutes: Math.max(0, Number(e.target.value) || 0) })}
          />
        </Field>
        <Field label="Подпись: {hook} — фраза-крючок, {title} — название видео">
          <input
            style={inputStyle}
            value={posting.captionTemplate}
            onChange={e => setP({ captionTemplate: e.target.value })}
          />
        </Field>
        <Field label="Хэштеги">
          <input
            style={inputStyle}
            value={posting.hashtags}
            onChange={e => setP({ hashtags: e.target.value })}
          />
        </Field>
        <Field label="Сколько клипов делает бот по ссылке">
          <input
            type="number"
            min={1}
            max={20}
            style={inputStyle}
            value={posting.botTop}
            onChange={e => setP({ botTop: Math.min(20, Math.max(1, Number(e.target.value) || 1)) })}
          />
        </Field>
        <div className="chips" style={{ marginTop: 8 }}>
          {LENGTHS.map(len => (
            <button
              key={len}
              className={cn('chip', posting.botLength === len && 'on')}
              onClick={() => setP({ botLength: len })}
            >
              {len} с
            </button>
          ))}
        </div>
        <Switch
          label="Субтитры в клипах из бота"
          on={posting.botSubs}
          onChange={v => setP({ botSubs: v })}
        />
        <div className="sec-sub" style={{ marginTop: 6 }}>
          Оформление клипов (субтитры, композиция, баннер) бот берёт из вашего последнего экспорта в
          приложении. Бот работает, пока ПК включён и ViralCut2 запущен.
        </div>
      </div>

      <div className="chips" style={{ alignItems: 'center' }}>
        <button className="btn-accent" disabled={busy !== null} onClick={() => void saveAll()}>
          {busy === 'save' ? 'Сохраняем…' : 'Сохранить настройки'}
        </button>
        {saved && <Status ok text="сохранено" />}
      </div>
      {error && (
        <div className="note-warn" style={{ whiteSpace: 'pre-wrap' }}>
          {error}
        </div>
      )}
    </>
  );
}
