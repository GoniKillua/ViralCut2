//! YouTube Shorts через YouTube Data API v3 (OAuth «Приложение для ПК»).
//!
//! Вертикальное видео до 3 минут YouTube сам относит к Shorts; в заголовок
//! добавляем `#shorts`.

use super::{agent, http_error, oauth, read_file, read_json, title_from_caption};
use crate::integrations;
use serde_json::json;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPES: &str =
    "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.readonly";

/// Кэш access_token: (токен, unix-время истечения).
static ACCESS: Mutex<Option<(String, u64)>> = Mutex::new(None);

pub fn connect() -> Result<(), String> {
    let cfg = integrations::load().youtube;
    if cfg.client_id.trim().is_empty() || cfg.client_secret.trim().is_empty() {
        return Err("укажите Client ID и Client Secret из Google Cloud Console".to_string());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("не удалось открыть локальный порт: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("локальный порт недоступен: {e}"))?
        .port();
    let redirect = format!("http://127.0.0.1:{port}");
    let pkce = oauth::pkce();
    let state = oauth::random_state();
    let url = format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}&code_challenge={}&code_challenge_method=S256",
        oauth::encode(cfg.client_id.trim()),
        oauth::encode(&redirect),
        oauth::encode(SCOPES),
        state,
        pkce.challenge_b64
    );
    oauth::open_browser(&url)?;
    let code = oauth::wait_for_code(listener, &state)?;

    let response = agent()
        .post(TOKEN_URL)
        .send_form(&[
            ("client_id", cfg.client_id.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("code", code.as_str()),
            ("code_verifier", pkce.verifier.as_str()),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect.as_str()),
        ])
        .map_err(|e| http_error("Google не выдал токен", e))?;
    let body = read_json("Google токен", response)?;
    let refresh = body["refresh_token"]
        .as_str()
        .ok_or("Google не вернул refresh_token — удалите доступ приложения в аккаунте Google и подключите заново")?
        .to_string();
    let access = body["access_token"].as_str().unwrap_or_default().to_string();
    let expires = body["expires_in"].as_u64().unwrap_or(3600);
    if let Ok(mut slot) = ACCESS.lock() {
        *slot = Some((access.clone(), integrations::now_unix() + expires.saturating_sub(60)));
    }
    let channel = channel_title(&access).unwrap_or_default();
    integrations::update(|c| {
        c.youtube.refresh_token = refresh;
        c.youtube.channel_title = channel;
        c.youtube.enabled = true;
    })?;
    Ok(())
}

fn channel_title(access: &str) -> Result<String, String> {
    let response = agent()
        .get("https://www.googleapis.com/youtube/v3/channels?part=snippet&mine=true")
        .set("Authorization", &format!("Bearer {access}"))
        .call()
        .map_err(|e| http_error("канал YouTube", e))?;
    let body = read_json("канал YouTube", response)?;
    Ok(body["items"][0]["snippet"]["title"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

fn access_token() -> Result<String, String> {
    if let Ok(slot) = ACCESS.lock() {
        if let Some((token, until)) = slot.as_ref() {
            if *until > integrations::now_unix() {
                return Ok(token.clone());
            }
        }
    }
    let cfg = integrations::load().youtube;
    if cfg.refresh_token.is_empty() {
        return Err("YouTube не подключён — нажмите «Подключить YouTube» в настройках".to_string());
    }
    let response = agent()
        .post(TOKEN_URL)
        .send_form(&[
            ("client_id", cfg.client_id.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("refresh_token", cfg.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .map_err(|e| http_error("не удалось обновить доступ YouTube", e))?;
    let body = read_json("Google токен", response)?;
    let token = body["access_token"]
        .as_str()
        .ok_or("Google не вернул access_token")?
        .to_string();
    let expires = body["expires_in"].as_u64().unwrap_or(3600);
    if let Ok(mut slot) = ACCESS.lock() {
        *slot = Some((token.clone(), integrations::now_unix() + expires.saturating_sub(60)));
    }
    Ok(token)
}

/// Загружает ролик, возвращает ссылку на Shorts.
pub fn upload(file: &Path, caption: &str) -> Result<String, String> {
    let token = access_token()?;
    let privacy = match integrations::load().youtube.privacy.as_str() {
        "unlisted" => "unlisted",
        "private" => "private",
        _ => "public",
    };
    let bytes = read_file(file)?;
    let meta = json!({
        "snippet": {
            "title": title_from_caption(caption),
            "description": caption,
            "categoryId": "22",
        },
        "status": {
            "privacyStatus": privacy,
            "selfDeclaredMadeForKids": false,
        }
    });
    let init = agent()
        .post("https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status")
        .set("Authorization", &format!("Bearer {token}"))
        .set("X-Upload-Content-Type", "video/mp4")
        .set("X-Upload-Content-Length", &bytes.len().to_string())
        .send_json(meta)
        .map_err(|e| http_error("YouTube не принял загрузку", e))?;
    let location = init
        .header("Location")
        .ok_or("YouTube не вернул адрес загрузки")?
        .to_string();
    let response = agent()
        .put(&location)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "video/mp4")
        .send_bytes(&bytes)
        .map_err(|e| http_error("YouTube: загрузка файла не удалась", e))?;
    let body = read_json("YouTube", response)?;
    let id = body["id"].as_str().ok_or("YouTube не вернул ID ролика")?;
    Ok(format!("https://youtube.com/shorts/{id}"))
}
