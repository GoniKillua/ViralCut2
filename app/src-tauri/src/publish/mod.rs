//! Автопостинг готовых клипов: YouTube Shorts, Instagram Reels, TikTok.
//!
//! Все площадки — через официальные API и токены пользователя. Сетевые вызовы
//! блокирующие (ureq): их зовут из фоновых потоков бота или `spawn_blocking`.

pub mod instagram;
pub mod net;
pub mod oauth;
pub mod tiktok;
pub mod youtube;

use serde::Serialize;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Youtube,
    Instagram,
    Tiktok,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Youtube, Platform::Instagram, Platform::Tiktok];

    pub fn id(self) -> &'static str {
        match self {
            Platform::Youtube => "youtube",
            Platform::Instagram => "instagram",
            Platform::Tiktok => "tiktok",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Platform::Youtube => "YouTube Shorts",
            Platform::Instagram => "Instagram Reels",
            Platform::Tiktok => "TikTok",
        }
    }

    pub fn parse(raw: &str) -> Option<Platform> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "youtube" | "yt" | "shorts" => Some(Platform::Youtube),
            "instagram" | "ig" | "insta" | "reels" => Some(Platform::Instagram),
            "tiktok" | "tt" => Some(Platform::Tiktok),
            _ => None,
        }
    }

    /// Площадка включена в настройках и к ней есть доступ.
    pub fn ready(self, cfg: &crate::integrations::Integrations) -> bool {
        match self {
            Platform::Youtube => cfg.youtube.enabled && !cfg.youtube.refresh_token.is_empty(),
            Platform::Instagram => {
                cfg.instagram.enabled
                    && !cfg.instagram.access_token.is_empty()
                    && !cfg.instagram.user_id.is_empty()
            }
            Platform::Tiktok => cfg.tiktok.enabled && !cfg.tiktok.refresh_token.is_empty(),
        }
    }
}

pub fn parse_platforms(raw: &[String]) -> Vec<Platform> {
    let mut out = Vec::new();
    for item in raw {
        if item.eq_ignore_ascii_case("all") {
            let cfg = crate::integrations::load();
            for platform in Platform::ALL {
                if platform.ready(&cfg) && !out.contains(&platform) {
                    out.push(platform);
                }
            }
        } else if let Some(platform) = Platform::parse(item) {
            if !out.contains(&platform) {
                out.push(platform);
            }
        }
    }
    out
}

pub fn ready_platforms() -> Vec<Platform> {
    let cfg = crate::integrations::load();
    Platform::ALL
        .into_iter()
        .filter(|platform| platform.ready(&cfg))
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishOutcome {
    pub platform: Platform,
    pub ok: bool,
    /// Ссылка на опубликованный ролик или текст ошибки.
    pub message: String,
}

pub fn publish_one(platform: Platform, file: &Path, caption: &str) -> PublishOutcome {
    let result = match platform {
        Platform::Youtube => youtube::upload(file, caption),
        Platform::Instagram => instagram::upload(file, caption),
        Platform::Tiktok => tiktok::upload(file, caption),
    };
    match result {
        Ok(link) => PublishOutcome {
            platform,
            ok: true,
            message: link,
        },
        Err(err) => PublishOutcome {
            platform,
            ok: false,
            message: err,
        },
    }
}

pub fn publish_many(file: &Path, caption: &str, platforms: &[Platform]) -> Vec<PublishOutcome> {
    if platforms.is_empty() {
        return vec![];
    }
    if !file.is_file() {
        return platforms
            .iter()
            .map(|&platform| PublishOutcome {
                platform,
                ok: false,
                message: format!("файл не найден: {}", file.display()),
            })
            .collect();
    }
    platforms
        .iter()
        .map(|&platform| publish_one(platform, file, caption))
        .collect()
}

/// Подпись к ролику по шаблону из настроек.
pub fn build_caption(template: &str, hashtags: &str, title: &str, hook: &str) -> String {
    let template = if template.trim().is_empty() {
        "{hook}"
    } else {
        template
    };
    let hook = if hook.trim().is_empty() { title } else { hook };
    let mut text = template
        .replace("{title}", title.trim())
        .replace("{hook}", hook.trim())
        .trim()
        .to_string();
    let tags = hashtags.trim();
    if !tags.is_empty() {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(tags);
    }
    text
}

/// Первая строка подписи без хэштегов — заголовок для YouTube (до 100 символов).
pub fn title_from_caption(caption: &str) -> String {
    let first = caption
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or("ViralCut2 clip");
    let mut title: String = first.chars().take(95).collect();
    if !caption.to_lowercase().contains("#shorts") && title.chars().count() < 88 {
        title.push_str(" #shorts");
    }
    title
}

// ── HTTP-помощники ───────────────────────────────────────────────────────────

pub fn agent() -> ureq::Agent {
    net::builder()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(300))
        .timeout_write(Duration::from_secs(600))
        .user_agent("ViralCut2/1.0")
        .build()
}

/// Текст ошибки HTTP: код + тело ответа (обрезанное), без токенов.
pub fn http_error(context: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let body: String = body.chars().take(600).collect();
            format!("{context}: HTTP {code} {body}")
        }
        ureq::Error::Transport(transport) => format!("{context}: сеть недоступна ({transport})"),
    }
}

pub fn read_json(context: &str, response: ureq::Response) -> Result<serde_json::Value, String> {
    response
        .into_json::<serde_json::Value>()
        .map_err(|e| format!("{context}: ответ не JSON ({e})"))
}

pub fn read_file(file: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|e| format!("не удалось прочитать {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_template() {
        let text = build_caption("{hook}", "#shorts #viral", "Подкаст", "Вот почему");
        assert_eq!(text, "Вот почему\n\n#shorts #viral");
        let text = build_caption("{title}: {hook}", "", "Подкаст", "");
        assert_eq!(text, "Подкаст: Подкаст");
        let text = build_caption("", "", "Видео", "");
        assert_eq!(text, "Видео");
    }

    #[test]
    fn title_adds_shorts_tag() {
        assert_eq!(title_from_caption("Привет\n\n#reels"), "Привет #shorts");
        assert_eq!(title_from_caption("Привет\n\n#shorts"), "Привет");
        assert_eq!(title_from_caption("#a #b"), "ViralCut2 clip #shorts");
    }

    #[test]
    fn parses_platform_names() {
        assert_eq!(Platform::parse("YT"), Some(Platform::Youtube));
        assert_eq!(Platform::parse("reels"), Some(Platform::Instagram));
        assert_eq!(Platform::parse("tiktok"), Some(Platform::Tiktok));
        assert_eq!(Platform::parse("vk"), None);
    }
}
