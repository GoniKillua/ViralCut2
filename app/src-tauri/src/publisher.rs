//! Автопостинг через Zernio API v1 (идея из boCut, расширено): Instagram Reels,
//! TikTok и YouTube Shorts одним запросом — сразу или по расписанию.
//!
//! Ключ `ZERNIO_API_KEY` приходит из настроек приложения (или из переменной окружения).
//! Файл загружается по presigned URL, затем создаётся пост с настройками каждой площадки.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

pub const DEFAULT_API_BASE: &str = "https://zernio.com/api/v1";
pub const PLATFORMS: [&str; 3] = ["instagram", "tiktok", "youtube"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub platform: String,
    pub username: String,
    pub display_name: String,
    pub active: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TargetAccount {
    pub platform: String,
    pub account_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeSettings {
    #[serde(default)]
    pub title: String,
    /// `public` | `unlisted` | `private`.
    #[serde(default = "default_visibility")]
    pub visibility: String,
    #[serde(default)]
    pub made_for_kids: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TiktokSettings {
    /// `PUBLIC_TO_EVERYONE` | `MUTUAL_FOLLOW_FRIENDS` | `FOLLOWER_OF_CREATOR` | `SELF_ONLY`.
    #[serde(default = "default_privacy")]
    pub privacy_level: String,
    #[serde(default = "default_true")]
    pub allow_comment: bool,
    #[serde(default = "default_true")]
    pub allow_duet: bool,
    #[serde(default = "default_true")]
    pub allow_stitch: bool,
    /// Явное согласие пользователя на публикацию (обязательно по правилам TikTok).
    #[serde(default)]
    pub consent: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishRequest {
    #[serde(default)]
    pub api_key: String,
    pub path: String,
    #[serde(default)]
    pub caption: String,
    pub accounts: Vec<TargetAccount>,
    /// ISO-8601 со смещением или `Z`; пусто — опубликовать сейчас.
    #[serde(default)]
    pub schedule_at: Option<String>,
    #[serde(default)]
    pub youtube: Option<YoutubeSettings>,
    #[serde(default)]
    pub tiktok: Option<TiktokSettings>,
    #[serde(default = "default_true")]
    pub instagram_share_to_feed: bool,
}

fn default_visibility() -> String {
    "public".into()
}
fn default_privacy() -> String {
    "PUBLIC_TO_EVERYONE".into()
}
fn default_true() -> bool {
    true
}

fn api_base() -> String {
    std::env::var("ZERNIO_API_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_API_BASE.to_string())
}

/// Запасные адреса того же API (разные IP Vercel): у части провайдеров
/// основной адрес периодически недоступен (os error 10060 / таймаут TLS).
const FALLBACK_API_BASES: [&str; 2] = ["https://api.zernio.com/api/v1", "https://getlate.dev/api/v1"];

/// Адрес, который ответил последним — с него и начинаем следующие запросы.
static PREFERRED_BASE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn api_bases() -> Vec<String> {
    if std::env::var("ZERNIO_API_URL").map(|v| !v.trim().is_empty()).unwrap_or(false) {
        return vec![api_base()];
    }
    let mut bases: Vec<String> = Vec::new();
    if let Some(p) = PREFERRED_BASE.lock().ok().and_then(|g| g.clone()) {
        bases.push(p);
    }
    for b in std::iter::once(DEFAULT_API_BASE).chain(FALLBACK_API_BASES) {
        if !bases.iter().any(|x| x == b) {
            bases.push(b.to_string());
        }
    }
    bases
}

/// Отправляет запрос к API, при сетевом сбое пробует запасные адреса.
fn call_api(
    path: &str,
    mut send: impl FnMut(&str) -> Result<ureq::Response, ureq::Error>,
) -> Result<ureq::Response, ureq::Error> {
    let mut last = None;
    for base in api_bases() {
        let url = endpoint_on(&base, path);
        match with_retry(|| send(&url)) {
            Err(e @ ureq::Error::Transport(_)) => last = Some(e),
            other => {
                if let Ok(mut g) = PREFERRED_BASE.lock() {
                    *g = Some(base);
                }
                return other;
            }
        }
    }
    Err(last.expect("api_bases() is never empty"))
}

#[cfg(test)]
fn endpoint(path: &str) -> String {
    endpoint_on(&api_base(), path)
}

fn endpoint_on(base: &str, path: &str) -> String {
    let clean = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    if base.ends_with("/v1") {
        format!("{base}{clean}")
    } else {
        format!("{base}/v1{clean}")
    }
}

/// Ключ из настроек, иначе `ZERNIO_API_KEY` / `LATE_API_KEY` из окружения.
pub fn resolve_key(from_settings: &str) -> Result<String, String> {
    let key = from_settings.trim();
    if !key.is_empty() && !key.contains('•') && !key.contains('*') {
        return Ok(key.to_string());
    }
    for var in ["ZERNIO_API_KEY", "LATE_API_KEY"] {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                return Ok(v.trim().to_string());
            }
        }
    }
    Err("Укажите ZERNIO_API_KEY в Настройках → Автопостинг".to_string())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(600))
        .redirects(0)
        .build()
}

/// Повторяет запрос при сетевых сбоях (обрыв, таймаут), до 3 попыток с паузой 2 и 4 с.
/// HTTP-ответы с ошибкой не повторяются — их разбирает `handle`.
fn with_retry(
    mut send: impl FnMut() -> Result<ureq::Response, ureq::Error>,
) -> Result<ureq::Response, ureq::Error> {
    let mut attempt = 0u64;
    loop {
        match send() {
            Err(ureq::Error::Transport(_)) if attempt < 2 => {
                attempt += 1;
                std::thread::sleep(Duration::from_secs(2 * attempt));
            }
            other => return other,
        }
    }
}

fn error_detail(body: &Value, raw: &str) -> String {
    for k in ["message", "error", "detail"] {
        if let Some(s) = body.get(k).and_then(|v| v.as_str()) {
            return s.to_string();
        }
    }
    raw.chars().take(300).collect()
}

fn handle(resp: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    match resp {
        Ok(r) => {
            let status = r.status();
            let raw = r.into_string().unwrap_or_default();
            let body: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            if status == 207 {
                // Часть площадок не приняла пост: отдаём как есть, UI покажет статусы.
                return Ok(body);
            }
            Ok(body)
        }
        Err(ureq::Error::Status(code, r)) => {
            let raw = r.into_string().unwrap_or_default();
            let body: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            let detail = error_detail(&body, &raw);
            Err(match code {
                401 | 403 => "Неверный ZERNIO_API_KEY".to_string(),
                409 => format!("Конфликт публикации (409): {}", if detail.is_empty() { "пост уже существует" } else { &detail }),
                429 => format!("Превышен лимит запросов Zernio (429): {}", if detail.is_empty() { "повторите позже" } else { &detail }),
                _ => format!("Zernio API HTTP {code}: {detail}"),
            })
        }
        Err(e) => Err(format!("Ошибка сети Zernio API: {e}")),
    }
}

fn normalize_account(raw: &Value) -> Option<Account> {
    let id = raw.get("_id").or_else(|| raw.get("id")).and_then(|v| v.as_str())?.to_string();
    let platform = raw.get("platform").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let username = raw
        .get("username")
        .or_else(|| raw.get("handle"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let display_name = ["displayName", "display_name", "name"]
        .iter()
        .find_map(|k| raw.get(*k).and_then(|v| v.as_str()))
        .map(str::to_string)
        .unwrap_or_else(|| if username.is_empty() { id.clone() } else { username.clone() });
    let active = raw
        .get("isActive")
        .or_else(|| raw.get("is_active"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    Some(Account {
        username: if username.is_empty() { display_name.clone() } else { username },
        id,
        platform,
        display_name,
        active,
    })
}

/// Подключённые аккаунты Instagram / TikTok / YouTube.
pub fn list_accounts(api_key: &str) -> Result<Vec<Account>, String> {
    let key = resolve_key(api_key)?;
    let body = handle(
        call_api("/accounts", |url| {
            agent()
                .get(url)
                .set("Authorization", &format!("Bearer {key}"))
                .set("Accept", "application/json")
                .call()
        }),
    )?;
    let list = if let Some(arr) = body.as_array() {
        arr.clone()
    } else {
        body.get("accounts")
            .or_else(|| body.get("data"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    };
    Ok(list
        .iter()
        .filter_map(normalize_account)
        .filter(|a| PLATFORMS.contains(&a.platform.as_str()))
        .collect())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        _ => "video/mp4",
    }
}

/// Загружает файл в хранилище Zernio, возвращает публичный URL.
pub fn upload_media(key: &str, path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("файл клипа недоступен: {e}"))?;
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("clip.mp4");
    let ctype = content_type(path);
    let presign = handle(call_api("/media/presign", |url| {
        agent()
            .post(url)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json")
            .send_json(json!({"filename": name, "contentType": ctype, "size": meta.len()}))
    }))?;
    let upload_url = presign.get("uploadUrl").and_then(|v| v.as_str()).ok_or("Zernio не вернул URL загрузки")?;
    let public_url = presign
        .get("publicUrl")
        .or_else(|| presign.get("url"))
        .and_then(|v| v.as_str())
        .ok_or("Zernio не вернул публичный URL медиа")?
        .to_string();
    std::fs::File::open(path).map_err(|e| format!("не удалось открыть клип: {e}"))?;
    // Без Authorization: подписанный URL уже содержит подпись.
    let resp = with_retry(|| {
        let file = std::fs::File::open(path).map_err(ureq::Error::from)?;
        agent()
            .put(upload_url)
            .set("Content-Type", ctype)
            .set("Content-Length", &meta.len().to_string())
            .send(file)
    });
    match resp {
        Ok(_) => Ok(public_url),
        Err(ureq::Error::Status(code, _)) => Err(format!("загрузка медиа не удалась: HTTP {code}")),
        Err(e) => Err(format!("ошибка загрузки файла в Zernio: {e}")),
    }
}

fn idempotency_key(path: &Path, accounts: &[TargetAccount], schedule: Option<&str>) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut ids: Vec<String> = accounts.iter().map(|a| format!("{}:{}", a.platform, a.account_id)).collect();
    ids.sort();
    let mut h = DefaultHasher::new();
    path.to_string_lossy().hash(&mut h);
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0).hash(&mut h);
    ids.hash(&mut h);
    schedule.unwrap_or("now").hash(&mut h);
    format!("viralcut2-{:016x}", h.finish())
}

/// Тело запроса `POST /posts` (отдельно — удобно проверять тестом).
pub fn build_post_body(req: &PublishRequest, media_url: &str) -> Result<Value, String> {
    if req.accounts.is_empty() {
        return Err("Выберите хотя бы один аккаунт для публикации".to_string());
    }
    let title_fallback: String = req
        .caption
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Shorts")
        .chars()
        .take(100)
        .collect();
    let mut platforms = Vec::new();
    let mut has_tiktok = false;
    for acc in &req.accounts {
        let platform = acc.platform.trim().to_ascii_lowercase();
        let data = match platform.as_str() {
            "instagram" => json!({"shareToFeed": req.instagram_share_to_feed}),
            "youtube" => {
                let yt = req.youtube.clone().unwrap_or(YoutubeSettings {
                    title: String::new(),
                    visibility: default_visibility(),
                    made_for_kids: false,
                });
                let title = if yt.title.trim().is_empty() { title_fallback.clone() } else { yt.title.trim().chars().take(100).collect() };
                let vis = match yt.visibility.as_str() {
                    "unlisted" | "private" => yt.visibility.clone(),
                    _ => "public".to_string(),
                };
                json!({"title": title, "visibility": vis, "madeForKids": yt.made_for_kids})
            }
            "tiktok" => {
                has_tiktok = true;
                json!({})
            }
            other => return Err(format!("площадка «{other}» не поддерживается")),
        };
        let mut entry = json!({"platform": platform, "accountId": acc.account_id});
        if data.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
            entry["platformSpecificData"] = data;
        }
        platforms.push(entry);
    }
    let mut body = json!({
        "content": req.caption,
        "mediaItems": [{"type": "video", "url": media_url}],
        "platforms": platforms,
    });
    if has_tiktok {
        let tt = req.tiktok.clone().ok_or("Для TikTok заполните настройки публикации")?;
        if !tt.consent {
            return Err("TikTok требует подтвердить согласие на публикацию (галочка в настройках TikTok)".to_string());
        }
        let privacy = match tt.privacy_level.as_str() {
            "MUTUAL_FOLLOW_FRIENDS" | "FOLLOWER_OF_CREATOR" | "SELF_ONLY" => tt.privacy_level.clone(),
            _ => "PUBLIC_TO_EVERYONE".to_string(),
        };
        body["tiktokSettings"] = json!({
            "privacy_level": privacy,
            "allow_comment": tt.allow_comment,
            "allow_duet": tt.allow_duet,
            "allow_stitch": tt.allow_stitch,
            "content_preview_confirmed": true,
            "express_consent_given": true,
        });
    }
    match req.schedule_at.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(at) => body["scheduledFor"] = json!(at),
        None => body["publishNow"] = json!(true),
    }
    Ok(body)
}

/// Загружает клип и создаёт пост на выбранных площадках. Возвращает ответ Zernio.
pub fn publish(req: &PublishRequest) -> Result<Value, String> {
    let key = resolve_key(&req.api_key)?;
    let path = crate::media_server::normalize_fs_path(req.path.trim());
    if !path.is_file() {
        return Err(format!("файл клипа не найден: {}", path.display()));
    }
    // Проверяем тело заранее, чтобы не грузить файл зря.
    build_post_body(req, "https://example.invalid/check.mp4")?;
    let media_url = upload_media(&key, &path)?;
    let body = build_post_body(req, &media_url)?;
    let idem = idempotency_key(&path, &req.accounts, req.schedule_at.as_deref());
    handle(call_api("/posts", |url| {
        agent()
            .post(url)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json")
            .set("Idempotency-Key", &idem)
            .send_json(body.clone())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(accounts: Vec<(&str, &str)>) -> PublishRequest {
        PublishRequest {
            api_key: "k".into(),
            path: "/tmp/x.mp4".into(),
            caption: "Заголовок клипа\n\n#shorts".into(),
            accounts: accounts
                .into_iter()
                .map(|(p, id)| TargetAccount { platform: p.into(), account_id: id.into() })
                .collect(),
            schedule_at: None,
            youtube: None,
            tiktok: Some(TiktokSettings {
                privacy_level: "SELF_ONLY".into(),
                allow_comment: true,
                allow_duet: false,
                allow_stitch: false,
                consent: true,
            }),
            instagram_share_to_feed: true,
        }
    }

    #[test]
    fn body_covers_all_three_platforms() {
        let body = build_post_body(&req(vec![("instagram", "a"), ("tiktok", "b"), ("youtube", "c")]), "https://cdn/x.mp4").unwrap();
        let p = body["platforms"].as_array().unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(p[0]["platformSpecificData"]["shareToFeed"], true);
        assert_eq!(p[2]["platformSpecificData"]["title"], "Заголовок клипа");
        assert_eq!(p[2]["platformSpecificData"]["visibility"], "public");
        assert_eq!(body["tiktokSettings"]["privacy_level"], "SELF_ONLY");
        assert_eq!(body["tiktokSettings"]["express_consent_given"], true);
        assert_eq!(body["publishNow"], true);
        assert_eq!(body["mediaItems"][0]["url"], "https://cdn/x.mp4");
    }

    #[test]
    fn tiktok_requires_consent_and_schedule_is_passed() {
        let mut r = req(vec![("tiktok", "b")]);
        r.tiktok.as_mut().unwrap().consent = false;
        assert!(build_post_body(&r, "u").is_err());
        let mut r2 = req(vec![("instagram", "a")]);
        r2.schedule_at = Some("2027-01-01T12:00:00Z".into());
        let body = build_post_body(&r2, "u").unwrap();
        assert_eq!(body["scheduledFor"], "2027-01-01T12:00:00Z");
        assert!(body.get("publishNow").is_none());
        assert!(body.get("tiktokSettings").is_none());
    }

    #[test]
    fn accounts_are_normalized() {
        let a = normalize_account(&json!({"_id": "1", "platform": "tiktok", "displayName": "Ваня", "isActive": false})).unwrap();
        assert_eq!(a.display_name, "Ваня");
        assert!(!a.active);
        assert!(normalize_account(&json!({"platform": "x"})).is_none());
    }

    #[test]
    fn endpoint_joins_v1_once() {
        assert!(endpoint("/posts").ends_with("/api/v1/posts"));
        assert_eq!(resolve_key("  abc ").unwrap(), "abc");
    }
}
