//! Instagram Reels через Instagram Graph API (профиль Business/Creator).
//!
//! Поддерживаются оба вида токенов:
//! - «Instagram API with Instagram Login» (токен начинается с `IG…`) → graph.instagram.com;
//! - «Instagram API with Facebook Login» (токен страницы/пользователя `EAA…`) → graph.facebook.com.
//!
//! Видео отправляется напрямую с ПК (resumable upload), публичный URL не нужен.

use super::{agent, http_error, read_file, read_json};
use crate::integrations;
use std::path::Path;
use std::time::Duration;

const VERSION: &str = "v24.0";
/// Токен Instagram Login живёт 60 дней; продлеваем раз в 20 дней.
const REFRESH_AFTER_SECS: u64 = 20 * 24 * 3600;

fn is_instagram_login(token: &str) -> bool {
    token.trim().starts_with("IG")
}

fn host(token: &str) -> String {
    if is_instagram_login(token) {
        format!("https://graph.instagram.com/{VERSION}")
    } else {
        format!("https://graph.facebook.com/{VERSION}")
    }
}

/// Продлевает долгоживущий токен Instagram Login, если пора.
fn refresh_if_needed() -> Result<(), String> {
    let cfg = integrations::load().instagram;
    if !is_instagram_login(&cfg.access_token) {
        return Ok(());
    }
    if integrations::now_unix().saturating_sub(cfg.token_refreshed_at) < REFRESH_AFTER_SECS {
        return Ok(());
    }
    let response = agent()
        .get("https://graph.instagram.com/refresh_access_token")
        .query("grant_type", "ig_refresh_token")
        .query("access_token", cfg.access_token.trim())
        .call()
        .map_err(|e| http_error("не удалось продлить токен Instagram", e))?;
    let body = read_json("Instagram", response)?;
    if let Some(token) = body["access_token"].as_str() {
        let token = token.to_string();
        integrations::update(|c| {
            c.instagram.access_token = token;
            c.instagram.token_refreshed_at = integrations::now_unix();
        })?;
    }
    Ok(())
}

/// Проверяет токен и подтягивает ID/имя профиля.
pub fn check() -> Result<(), String> {
    let cfg = integrations::load().instagram;
    let token = cfg.access_token.trim().to_string();
    if token.is_empty() {
        return Err("вставьте токен доступа Instagram".to_string());
    }
    let base = host(&token);
    let (user_id, username) = if cfg.user_id.trim().is_empty() {
        if !is_instagram_login(&token) {
            return Err(
                "для токена Facebook Login укажите Instagram User ID (числовой ID профиля)"
                    .to_string(),
            );
        }
        let response = agent()
            .get(&format!("{base}/me"))
            .query("fields", "user_id,username")
            .query("access_token", &token)
            .call()
            .map_err(|e| http_error("Instagram отклонил токен", e))?;
        let body = read_json("Instagram", response)?;
        let id = body["user_id"]
            .as_str()
            .map(str::to_string)
            .or_else(|| body["user_id"].as_u64().map(|n| n.to_string()))
            .or_else(|| body["id"].as_str().map(str::to_string))
            .ok_or("Instagram не вернул ID профиля")?;
        (id, body["username"].as_str().unwrap_or_default().to_string())
    } else {
        let id = cfg.user_id.trim().to_string();
        let response = agent()
            .get(&format!("{base}/{id}"))
            .query("fields", "username")
            .query("access_token", &token)
            .call()
            .map_err(|e| http_error("Instagram отклонил токен или ID профиля", e))?;
        let body = read_json("Instagram", response)?;
        (id, body["username"].as_str().unwrap_or_default().to_string())
    };
    integrations::update(|c| {
        c.instagram.user_id = user_id;
        c.instagram.username = username;
        c.instagram.enabled = true;
        if c.instagram.token_refreshed_at == 0 {
            c.instagram.token_refreshed_at = integrations::now_unix();
        }
    })?;
    Ok(())
}

pub fn upload(file: &Path, caption: &str) -> Result<String, String> {
    let _ = refresh_if_needed();
    let cfg = integrations::load().instagram;
    let token = cfg.access_token.trim().to_string();
    if token.is_empty() || cfg.user_id.trim().is_empty() {
        return Err("Instagram не подключён — укажите токен в настройках".to_string());
    }
    let base = host(&token);
    let user = cfg.user_id.trim();
    let bytes = read_file(file)?;

    // 1. Контейнер Reels с загрузкой по частям.
    let share = if cfg.share_to_feed { "true" } else { "false" };
    let response = agent()
        .post(&format!("{base}/{user}/media"))
        .send_form(&[
            ("media_type", "REELS"),
            ("upload_type", "resumable"),
            ("caption", caption),
            ("share_to_feed", share),
            ("access_token", token.as_str()),
        ])
        .map_err(|e| http_error("Instagram не создал контейнер Reels", e))?;
    let body = read_json("Instagram", response)?;
    let container = body["id"]
        .as_str()
        .ok_or("Instagram не вернул ID контейнера")?
        .to_string();
    let upload_uri = body["uri"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://rupload.facebook.com/ig-api-upload/{VERSION}/{container}"));

    // 2. Сам файл.
    agent()
        .post(&upload_uri)
        .set("Authorization", &format!("OAuth {token}"))
        .set("offset", "0")
        .set("file_size", &bytes.len().to_string())
        .send_bytes(&bytes)
        .map_err(|e| http_error("Instagram: загрузка файла не удалась", e))?;

    // 3. Ждём обработки (до ~10 минут).
    let mut finished = false;
    for _ in 0..120 {
        std::thread::sleep(Duration::from_secs(5));
        let response = agent()
            .get(&format!("{base}/{container}"))
            .query("fields", "status_code,status")
            .query("access_token", &token)
            .call()
            .map_err(|e| http_error("Instagram: статус обработки", e))?;
        let body = read_json("Instagram", response)?;
        match body["status_code"].as_str().unwrap_or("") {
            "FINISHED" => {
                finished = true;
                break;
            }
            "ERROR" | "EXPIRED" => {
                return Err(format!(
                    "Instagram не смог обработать видео: {}",
                    body["status"].as_str().unwrap_or("неизвестная ошибка")
                ))
            }
            _ => {}
        }
    }
    if !finished {
        return Err("Instagram обрабатывает видео дольше 10 минут — попробуйте позже".to_string());
    }

    // 4. Публикация.
    let response = agent()
        .post(&format!("{base}/{user}/media_publish"))
        .send_form(&[("creation_id", container.as_str()), ("access_token", token.as_str())])
        .map_err(|e| http_error("Instagram не опубликовал Reels", e))?;
    let body = read_json("Instagram", response)?;
    let media_id = body["id"].as_str().unwrap_or_default().to_string();
    let permalink = agent()
        .get(&format!("{base}/{media_id}"))
        .query("fields", "permalink")
        .query("access_token", &token)
        .call()
        .ok()
        .and_then(|r| r.into_json::<serde_json::Value>().ok())
        .and_then(|v| v["permalink"].as_str().map(str::to_string));
    Ok(permalink.unwrap_or_else(|| format!("опубликовано (media id {media_id})")))
}
