//! TikTok через Content Posting API (Direct Post, загрузка файла с ПК).
//!
//! Пока приложение разработчика не прошло аудит TikTok, площадка разрешает
//! публиковать только с приватностью «Только я» (SELF_ONLY) — это ограничение
//! TikTok, а не ViralCut2. После аудита ролики уходят публично.

use super::{agent, http_error, oauth, read_file, read_json};
use crate::integrations;
use serde_json::{json, Value};
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;

/// Этот адрес нужно один раз добавить в Redirect URI приложения TikTok (Login Kit → Desktop).
pub const REDIRECT_URI: &str = "http://localhost:53682/callback/";
const REDIRECT_PORT: u16 = 53682;
const API: &str = "https://open.tiktokapis.com/v2";
const SINGLE_CHUNK_MAX: usize = 64 * 1024 * 1024;
const CHUNK: usize = 10 * 1024 * 1024;

pub fn connect() -> Result<(), String> {
    let cfg = integrations::load().tiktok;
    if cfg.client_key.trim().is_empty() || cfg.client_secret.trim().is_empty() {
        return Err("укажите Client Key и Client Secret из TikTok for Developers".to_string());
    }
    let listener = TcpListener::bind(("127.0.0.1", REDIRECT_PORT)).map_err(|e| {
        format!("порт {REDIRECT_PORT} занят другой программой — закройте её и повторите ({e})")
    })?;
    let pkce = oauth::pkce();
    let state = oauth::random_state();
    let url = format!(
        "https://www.tiktok.com/v2/auth/authorize/?client_key={}&scope={}&response_type=code&redirect_uri={}&state={}&code_challenge={}&code_challenge_method=S256",
        oauth::encode(cfg.client_key.trim()),
        oauth::encode("user.info.basic,video.publish,video.upload"),
        oauth::encode(REDIRECT_URI),
        state,
        pkce.challenge_hex
    );
    oauth::open_browser(&url)?;
    let code = oauth::wait_for_code(listener, &state)?;

    let response = agent()
        .post(&format!("{API}/oauth/token/"))
        .send_form(&[
            ("client_key", cfg.client_key.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("code", code.as_str()),
            ("grant_type", "authorization_code"),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", pkce.verifier.as_str()),
        ])
        .map_err(|e| http_error("TikTok не выдал токен", e))?;
    let body = read_json("TikTok токен", response)?;
    let tokens = parse_tokens(&body)?;
    let name = display_name(&tokens.access).unwrap_or_default();
    integrations::update(|c| {
        c.tiktok.access_token = tokens.access;
        c.tiktok.refresh_token = tokens.refresh;
        c.tiktok.open_id = tokens.open_id;
        c.tiktok.expires_at = tokens.expires_at;
        c.tiktok.username = name;
        c.tiktok.enabled = true;
    })?;
    Ok(())
}

struct Tokens {
    access: String,
    refresh: String,
    open_id: String,
    expires_at: u64,
}

fn parse_tokens(body: &Value) -> Result<Tokens, String> {
    let access = body["access_token"].as_str().ok_or_else(|| {
        format!(
            "TikTok отказал: {} {}",
            body["error"].as_str().unwrap_or(""),
            body["error_description"].as_str().unwrap_or("")
        )
    })?;
    Ok(Tokens {
        access: access.to_string(),
        refresh: body["refresh_token"].as_str().unwrap_or_default().to_string(),
        open_id: body["open_id"].as_str().unwrap_or_default().to_string(),
        expires_at: integrations::now_unix()
            + body["expires_in"].as_u64().unwrap_or(86_400).saturating_sub(120),
    })
}

fn display_name(access: &str) -> Result<String, String> {
    let response = agent()
        .get(&format!("{API}/user/info/?fields=open_id,display_name"))
        .set("Authorization", &format!("Bearer {access}"))
        .call()
        .map_err(|e| http_error("профиль TikTok", e))?;
    let body = read_json("TikTok", response)?;
    Ok(body["data"]["user"]["display_name"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

fn access_token() -> Result<String, String> {
    let cfg = integrations::load().tiktok;
    if cfg.refresh_token.is_empty() {
        return Err("TikTok не подключён — нажмите «Подключить TikTok» в настройках".to_string());
    }
    if cfg.expires_at > integrations::now_unix() && !cfg.access_token.is_empty() {
        return Ok(cfg.access_token);
    }
    let response = agent()
        .post(&format!("{API}/oauth/token/"))
        .send_form(&[
            ("client_key", cfg.client_key.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("grant_type", "refresh_token"),
            ("refresh_token", cfg.refresh_token.as_str()),
        ])
        .map_err(|e| http_error("не удалось обновить доступ TikTok", e))?;
    let body = read_json("TikTok токен", response)?;
    let tokens = parse_tokens(&body)?;
    let access = tokens.access.clone();
    integrations::update(|c| {
        c.tiktok.access_token = tokens.access;
        if !tokens.refresh.is_empty() {
            c.tiktok.refresh_token = tokens.refresh;
        }
        c.tiktok.expires_at = tokens.expires_at;
    })?;
    Ok(access)
}

fn api_post(token: &str, path: &str, payload: Value, context: &str) -> Result<Value, String> {
    let response = agent()
        .post(&format!("{API}{path}"))
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json; charset=UTF-8")
        .send_json(payload)
        .map_err(|e| http_error(context, e))?;
    let body = read_json(context, response)?;
    let code = body["error"]["code"].as_str().unwrap_or("ok");
    if code != "ok" {
        return Err(format!(
            "{context}: {code} {}",
            body["error"]["message"].as_str().unwrap_or("")
        ));
    }
    Ok(body)
}

/// Разбиение на части по правилам TikTok: до 64 МБ — одним куском,
/// иначе куски по 10 МБ, остаток присоединяется к последнему.
pub fn chunk_plan(size: usize) -> (usize, usize) {
    if size <= SINGLE_CHUNK_MAX {
        (size, 1)
    } else {
        (CHUNK, size / CHUNK)
    }
}

pub fn upload(file: &Path, caption: &str) -> Result<String, String> {
    let token = access_token()?;
    let info = api_post(
        &token,
        "/post/publish/creator_info/query/",
        json!({}),
        "TikTok: данные автора",
    )?;
    let options: Vec<String> = info["data"]["privacy_level_options"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let privacy = if options.iter().any(|o| o == "PUBLIC_TO_EVERYONE") {
        "PUBLIC_TO_EVERYONE".to_string()
    } else if options.iter().any(|o| o == "SELF_ONLY") {
        "SELF_ONLY".to_string()
    } else {
        options
            .first()
            .cloned()
            .unwrap_or_else(|| "SELF_ONLY".to_string())
    };

    let bytes = read_file(file)?;
    let size = bytes.len();
    let (chunk_size, chunks) = chunk_plan(size);
    let title: String = caption.chars().take(2100).collect();
    let init = api_post(
        &token,
        "/post/publish/video/init/",
        json!({
            "post_info": {
                "title": title,
                "privacy_level": privacy,
                "disable_duet": false,
                "disable_comment": false,
                "disable_stitch": false,
            },
            "source_info": {
                "source": "FILE_UPLOAD",
                "video_size": size,
                "chunk_size": chunk_size,
                "total_chunk_count": chunks,
            }
        }),
        "TikTok не принял публикацию",
    )?;
    let publish_id = init["data"]["publish_id"]
        .as_str()
        .ok_or("TikTok не вернул publish_id")?
        .to_string();
    let upload_url = init["data"]["upload_url"]
        .as_str()
        .ok_or("TikTok не вернул адрес загрузки")?
        .to_string();

    for index in 0..chunks {
        let start = index * chunk_size;
        let end = if index + 1 == chunks {
            size
        } else {
            start + chunk_size
        };
        agent()
            .put(&upload_url)
            .set("Content-Type", "video/mp4")
            .set(
                "Content-Range",
                &format!("bytes {}-{}/{}", start, end - 1, size),
            )
            .send_bytes(&bytes[start..end])
            .map_err(|e| http_error("TikTok: загрузка файла не удалась", e))?;
    }

    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(5));
        let status = api_post(
            &token,
            "/post/publish/status/fetch/",
            json!({ "publish_id": publish_id }),
            "TikTok: статус публикации",
        )?;
        match status["data"]["status"].as_str().unwrap_or("") {
            "PUBLISH_COMPLETE" => {
                return Ok(if privacy == "SELF_ONLY" {
                    "опубликовано как «Только я» (TikTok разрешит публичные ролики после аудита приложения)".to_string()
                } else {
                    "опубликовано в TikTok".to_string()
                });
            }
            "FAILED" => {
                return Err(format!(
                    "TikTok отклонил ролик: {}",
                    status["data"]["fail_reason"].as_str().unwrap_or("причина не указана")
                ))
            }
            _ => {}
        }
    }
    Ok("загружено, TikTok ещё обрабатывает ролик".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_rules() {
        assert_eq!(chunk_plan(5_000_000), (5_000_000, 1));
        assert_eq!(chunk_plan(SINGLE_CHUNK_MAX), (SINGLE_CHUNK_MAX, 1));
        let big = 95 * 1024 * 1024;
        let (size, count) = chunk_plan(big);
        assert_eq!(size, CHUNK);
        assert_eq!(count, 9);
        // Последний кусок вбирает остаток и не превышает 128 МБ.
        assert!(big - (count - 1) * size <= 128 * 1024 * 1024);
    }
}
