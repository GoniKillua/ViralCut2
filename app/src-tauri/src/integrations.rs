//! Настройки интеграций: Telegram-бот и автопостинг (YouTube, Instagram, TikTok).
//!
//! Хранятся локально в JSON рядом с профилем пользователя
//! (`%APPDATA%\ViralCut2\integrations.json` / `~/Library/Application Support/ViralCut2`).
//! Токены никогда не попадают в репозиторий и не уходят никуда, кроме API
//! соответствующей площадки.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TelegramSettings {
    pub enabled: bool,
    pub token: String,
    /// Чат владельца. Пусто — бот ждёт `/start <код привязки>`.
    pub owner_chat_id: Option<i64>,
    /// Одноразовый код привязки, показывается в настройках приложения.
    pub pair_code: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct YoutubeSettings {
    pub enabled: bool,
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    pub channel_title: String,
    /// public | unlisted | private
    pub privacy: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstagramSettings {
    pub enabled: bool,
    /// Долгоживущий токен (Instagram API with Instagram Login или Facebook Login).
    pub access_token: String,
    /// ID профиля Instagram (IG User ID).
    pub user_id: String,
    pub username: String,
    /// Unix-время последнего обновления токена (для авто-продления).
    pub token_refreshed_at: u64,
    pub share_to_feed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TiktokSettings {
    pub enabled: bool,
    pub client_key: String,
    pub client_secret: String,
    pub access_token: String,
    pub refresh_token: String,
    pub open_id: String,
    pub username: String,
    /// Unix-время, когда истекает access_token.
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PostingSettings {
    /// Шаблон подписи: `{title}` — название исходника, `{hook}` — заголовок клипа.
    pub caption_template: String,
    pub hashtags: String,
    /// Пауза между публикациями пачки, минуты (0 — сразу подряд).
    pub interval_minutes: u32,
    /// Публиковать готовые клипы, присланные через бота, сразу во все включённые сети.
    pub auto_post: bool,
    /// Сколько клипов бот режет по умолчанию.
    pub bot_top: usize,
    /// Пресет длины для бота: 15-30, 30-60, 30-90, 60-90, 90-180, unlimited.
    pub bot_length: String,
    /// Вжигать субтитры в клипы бота.
    pub bot_subs: bool,
}

impl Default for PostingSettings {
    fn default() -> Self {
        Self {
            caption_template: "{hook}".to_string(),
            hashtags: "#shorts #reels #viral".to_string(),
            interval_minutes: 0,
            auto_post: false,
            bot_top: 3,
            bot_length: "30-60".to_string(),
            bot_subs: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Integrations {
    pub telegram: TelegramSettings,
    pub youtube: YoutubeSettings,
    pub instagram: InstagramSettings,
    pub tiktok: TiktokSettings,
    pub posting: PostingSettings,
    /// Прокси вручную (`http://127.0.0.1:7890`, `socks5://…`, `direct`).
    /// Пусто — системный прокси Windows / переменные окружения.
    pub proxy: String,
}

static CACHE: Mutex<Option<Integrations>> = Mutex::new(None);

pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("ViralCut2");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/ViralCut2");
        }
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| PathBuf::from(home).join(".viralcut2"))
        .unwrap_or_else(|| std::env::temp_dir().join("ViralCut2"))
}

fn config_path() -> PathBuf {
    config_dir().join("integrations.json")
}

pub fn load() -> Integrations {
    if let Ok(slot) = CACHE.lock() {
        if let Some(cached) = slot.as_ref() {
            return cached.clone();
        }
    }
    let mut loaded: Integrations = fs::read_to_string(config_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    if loaded.telegram.pair_code.is_empty() {
        loaded.telegram.pair_code = new_pair_code();
        let _ = write_file(&loaded);
    }
    if let Ok(mut slot) = CACHE.lock() {
        *slot = Some(loaded.clone());
    }
    loaded
}

fn write_file(value: &Integrations) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("не удалось создать папку настроек {}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| format!("не удалось сохранить настройки: {e}"))?;
    let tmp = dir.join("integrations.json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("не удалось записать настройки: {e}"))?;
    fs::rename(&tmp, config_path()).map_err(|e| format!("не удалось записать настройки: {e}"))
}

pub fn save(value: &Integrations) -> Result<(), String> {
    write_file(value)?;
    if let Ok(mut slot) = CACHE.lock() {
        *slot = Some(value.clone());
    }
    Ok(())
}

/// Атомарно меняет настройки и сохраняет их.
pub fn update<F: FnOnce(&mut Integrations)>(change: F) -> Result<Integrations, String> {
    let mut current = load();
    change(&mut current);
    save(&current)?;
    Ok(current)
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    if getrandom::getrandom(&mut buf).is_err() {
        // Запасной вариант: хешируем время и адрес буфера.
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        for chunk in buf.chunks_mut(8) {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u64(now_unix());
            let bytes = hasher.finish().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
    buf
}

pub fn new_pair_code() -> String {
    let bytes = random_bytes(4);
    let number = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % 900_000 + 100_000;
    number.to_string()
}

/// Состояние для интерфейса: секреты не отдаём целиком, только признак «задано».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationsView {
    pub telegram_enabled: bool,
    pub telegram_token_set: bool,
    pub telegram_token_hint: String,
    pub telegram_owner: Option<i64>,
    pub telegram_pair_code: String,
    pub telegram_running: bool,
    pub telegram_bot_name: String,
    pub telegram_error: Option<String>,

    pub youtube_enabled: bool,
    pub youtube_client_id: String,
    pub youtube_secret_set: bool,
    pub youtube_connected: bool,
    pub youtube_channel: String,
    pub youtube_privacy: String,

    pub instagram_enabled: bool,
    pub instagram_token_set: bool,
    pub instagram_user_id: String,
    pub instagram_username: String,
    pub instagram_share_to_feed: bool,

    pub tiktok_enabled: bool,
    pub tiktok_client_key: String,
    pub tiktok_secret_set: bool,
    pub tiktok_connected: bool,
    pub tiktok_username: String,
    pub tiktok_redirect_uri: String,

    pub posting: PostingSettings,
    pub proxy: String,
    /// Прокси, который реально используется (с учётом системного).
    pub proxy_active: Option<String>,
}

fn hint(token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.len() <= 6 {
        return String::new();
    }
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        format!("…{}", &trimmed[trimmed.len() - 4..])
    } else {
        format!("{digits}:…")
    }
}

pub fn view() -> IntegrationsView {
    let cfg = load();
    let bot = crate::bot::status();
    IntegrationsView {
        telegram_enabled: cfg.telegram.enabled,
        telegram_token_set: !cfg.telegram.token.trim().is_empty(),
        telegram_token_hint: hint(&cfg.telegram.token),
        telegram_owner: cfg.telegram.owner_chat_id,
        telegram_pair_code: cfg.telegram.pair_code.clone(),
        telegram_running: bot.running,
        telegram_bot_name: bot.username,
        telegram_error: bot.error,

        youtube_enabled: cfg.youtube.enabled,
        youtube_client_id: cfg.youtube.client_id.clone(),
        youtube_secret_set: !cfg.youtube.client_secret.trim().is_empty(),
        youtube_connected: !cfg.youtube.refresh_token.trim().is_empty(),
        youtube_channel: cfg.youtube.channel_title.clone(),
        youtube_privacy: if cfg.youtube.privacy.is_empty() {
            "public".to_string()
        } else {
            cfg.youtube.privacy.clone()
        },

        instagram_enabled: cfg.instagram.enabled,
        instagram_token_set: !cfg.instagram.access_token.trim().is_empty(),
        instagram_user_id: cfg.instagram.user_id.clone(),
        instagram_username: cfg.instagram.username.clone(),
        instagram_share_to_feed: cfg.instagram.share_to_feed,

        tiktok_enabled: cfg.tiktok.enabled,
        tiktok_client_key: cfg.tiktok.client_key.clone(),
        tiktok_secret_set: !cfg.tiktok.client_secret.trim().is_empty(),
        tiktok_connected: !cfg.tiktok.refresh_token.trim().is_empty(),
        tiktok_username: cfg.tiktok.username.clone(),
        tiktok_redirect_uri: crate::publish::tiktok::REDIRECT_URI.to_string(),

        posting: cfg.posting.clone(),
        proxy: cfg.proxy.clone(),
        proxy_active: crate::publish::net::effective_proxy(),
    }
}

/// Изменения из интерфейса. `None` — поле не трогаем; пустая строка у секрета —
/// тоже не трогаем (чтобы не стирать токен, который интерфейс не видит).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IntegrationsPatch {
    pub telegram_enabled: Option<bool>,
    pub telegram_token: Option<String>,
    pub telegram_unlink: Option<bool>,

    pub youtube_enabled: Option<bool>,
    pub youtube_client_id: Option<String>,
    pub youtube_client_secret: Option<String>,
    pub youtube_privacy: Option<String>,
    pub youtube_disconnect: Option<bool>,

    pub instagram_enabled: Option<bool>,
    pub instagram_access_token: Option<String>,
    pub instagram_user_id: Option<String>,
    pub instagram_share_to_feed: Option<bool>,
    pub instagram_disconnect: Option<bool>,

    pub tiktok_enabled: Option<bool>,
    pub tiktok_client_key: Option<String>,
    pub tiktok_client_secret: Option<String>,
    pub tiktok_disconnect: Option<bool>,

    pub posting: Option<PostingSettings>,
    pub proxy: Option<String>,
}

fn set_secret(target: &mut String, value: Option<String>) {
    if let Some(value) = value {
        let value = value.trim().to_string();
        if !value.is_empty() {
            *target = value;
        }
    }
}

pub fn apply_patch(patch: IntegrationsPatch) -> Result<Integrations, String> {
    let token_changed = patch
        .telegram_token
        .as_deref()
        .map(str::trim)
        .is_some_and(|t| !t.is_empty());
    let updated = update(|cfg| {
        if let Some(v) = patch.telegram_enabled {
            cfg.telegram.enabled = v;
        }
        if token_changed {
            set_secret(&mut cfg.telegram.token, patch.telegram_token.clone());
            cfg.telegram.owner_chat_id = None;
            cfg.telegram.pair_code = new_pair_code();
        }
        if patch.telegram_unlink == Some(true) {
            cfg.telegram.owner_chat_id = None;
            cfg.telegram.pair_code = new_pair_code();
        }

        if let Some(v) = patch.youtube_enabled {
            cfg.youtube.enabled = v;
        }
        if let Some(v) = patch.youtube_client_id {
            cfg.youtube.client_id = v.trim().to_string();
        }
        set_secret(&mut cfg.youtube.client_secret, patch.youtube_client_secret);
        if let Some(v) = patch.youtube_privacy {
            cfg.youtube.privacy = match v.as_str() {
                "public" | "unlisted" | "private" => v,
                _ => "public".to_string(),
            };
        }
        if patch.youtube_disconnect == Some(true) {
            cfg.youtube.refresh_token.clear();
            cfg.youtube.channel_title.clear();
        }

        if let Some(v) = patch.instagram_enabled {
            cfg.instagram.enabled = v;
        }
        if patch
            .instagram_access_token
            .as_deref()
            .map(str::trim)
            .is_some_and(|t| !t.is_empty())
        {
            set_secret(&mut cfg.instagram.access_token, patch.instagram_access_token);
            cfg.instagram.token_refreshed_at = now_unix();
        }
        if let Some(v) = patch.instagram_user_id {
            cfg.instagram.user_id = v.trim().to_string();
        }
        if let Some(v) = patch.instagram_share_to_feed {
            cfg.instagram.share_to_feed = v;
        }
        if patch.instagram_disconnect == Some(true) {
            cfg.instagram.access_token.clear();
            cfg.instagram.username.clear();
        }

        if let Some(v) = patch.tiktok_enabled {
            cfg.tiktok.enabled = v;
        }
        if let Some(v) = patch.tiktok_client_key {
            cfg.tiktok.client_key = v.trim().to_string();
        }
        set_secret(&mut cfg.tiktok.client_secret, patch.tiktok_client_secret);
        if patch.tiktok_disconnect == Some(true) {
            cfg.tiktok.access_token.clear();
            cfg.tiktok.refresh_token.clear();
            cfg.tiktok.username.clear();
            cfg.tiktok.open_id.clear();
        }

        if let Some(proxy) = patch.proxy {
            cfg.proxy = proxy.trim().to_string();
        }
        if let Some(mut posting) = patch.posting {
            posting.bot_top = posting.bot_top.clamp(1, 20);
            posting.interval_minutes = posting.interval_minutes.min(24 * 60);
            if crate::duration::MomentLimits::from_preset(&posting.bot_length).is_err() {
                posting.bot_length = PostingSettings::default().bot_length;
            }
            cfg.posting = posting;
        }
    })?;
    Ok(updated)
}

// ── Команды Tauri ────────────────────────────────────────────────────────────

#[tauri::command]
pub fn integrations_get() -> IntegrationsView {
    view()
}

#[tauri::command]
pub fn integrations_save(patch: IntegrationsPatch) -> Result<IntegrationsView, String> {
    apply_patch(patch)?;
    crate::bot::restart();
    Ok(view())
}

#[tauri::command]
pub async fn youtube_connect() -> Result<IntegrationsView, String> {
    tauri::async_runtime::spawn_blocking(crate::publish::youtube::connect)
        .await
        .map_err(|e| format!("подключение YouTube прервано: {e}"))??;
    Ok(view())
}

#[tauri::command]
pub async fn tiktok_connect() -> Result<IntegrationsView, String> {
    tauri::async_runtime::spawn_blocking(crate::publish::tiktok::connect)
        .await
        .map_err(|e| format!("подключение TikTok прервано: {e}"))??;
    Ok(view())
}

#[tauri::command]
pub async fn instagram_check() -> Result<IntegrationsView, String> {
    tauri::async_runtime::spawn_blocking(crate::publish::instagram::check)
        .await
        .map_err(|e| format!("проверка Instagram прервана: {e}"))??;
    Ok(view())
}

/// Публикация готового клипа из интерфейса (кнопка у клипа на экране экспорта).
#[tauri::command]
pub async fn publish_clip(
    path: String,
    platforms: Vec<String>,
    caption: Option<String>,
) -> Result<Vec<crate::publish::PublishOutcome>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let caption = caption.unwrap_or_default();
        let targets = crate::publish::parse_platforms(&platforms);
        Ok(crate::publish::publish_many(
            std::path::Path::new(&path),
            &caption,
            &targets,
        ))
    })
    .await
    .map_err(|e| format!("публикация прервана: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_code_is_six_digits() {
        for _ in 0..50 {
            let code = new_pair_code();
            assert_eq!(code.len(), 6, "{code}");
            assert!(code.chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn hint_hides_secret() {
        assert_eq!(hint("123456:ABCDEFGHIJ"), "123456:…");
        assert_eq!(hint("abcdefghij"), "…ghij");
        assert_eq!(hint("abc"), "");
    }

    #[test]
    fn defaults_are_sane() {
        let cfg = Integrations::default();
        assert_eq!(cfg.posting.bot_top, 3);
        assert!(cfg.posting.bot_subs);
        assert!(crate::duration::MomentLimits::from_preset(&cfg.posting.bot_length).is_ok());
    }
}
