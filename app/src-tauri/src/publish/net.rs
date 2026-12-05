//! Сеть для бота и публикации: прокси.
//!
//! Telegram и соцсети часто доступны только через VPN-клиент (FlClash, Hiddify,
//! v2rayN…), который работает как «системный прокси» Windows. Браузер такой прокси
//! видит, а сырой HTTP-клиент — нет, поэтому берём адрес явно:
//! 1) поле «Прокси» в настройках (`direct` — принудительно без прокси);
//! 2) переменные окружения HTTPS_PROXY / ALL_PROXY / HTTP_PROXY;
//! 3) системный прокси Windows (реестр Internet Settings).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Прокси, через который сейчас пойдут запросы (`None` — напрямую).
pub fn effective_proxy() -> Option<String> {
    let manual = crate::integrations::load().proxy.trim().to_string();
    if !manual.is_empty() {
        return match manual.to_lowercase().as_str() {
            "direct" | "none" | "off" | "нет" => None,
            _ => Some(normalize(&manual)),
        };
    }
    for key in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                return Some(normalize(&value));
            }
        }
    }
    system_proxy()
}

/// Билдер ureq с нужным прокси. Неверный адрес прокси не валит запрос —
/// просто идём напрямую (ошибку сети пользователь увидит в статусе бота).
pub fn builder() -> ureq::AgentBuilder {
    let builder = ureq::AgentBuilder::new();
    match effective_proxy().and_then(|p| ureq::Proxy::new(p).ok()) {
        Some(proxy) => builder.proxy(proxy),
        None => builder,
    }
}

/// `127.0.0.1:7890` → `http://127.0.0.1:7890`; `socks://` → `socks5://`.
pub fn normalize(raw: &str) -> String {
    let raw = raw.trim().trim_end_matches('/');
    if let Some(rest) = raw.strip_prefix("socks://") {
        return format!("socks5://{rest}");
    }
    if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    }
}

/// Значение ProxyServer из реестра: `host:port` или `http=h:p;https=h:p;socks=h:p`.
pub fn parse_proxy_server(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if !value.contains('=') {
        return Some(normalize(value));
    }
    let mut parts = std::collections::HashMap::new();
    for part in value.split(';') {
        if let Some((scheme, addr)) = part.split_once('=') {
            let addr = addr.trim();
            if !addr.is_empty() {
                parts.insert(scheme.trim().to_lowercase(), addr.to_string());
            }
        }
    }
    if let Some(addr) = parts.get("https").or_else(|| parts.get("http")) {
        return Some(normalize(addr));
    }
    parts.get("socks").map(|addr| {
        if addr.contains("://") {
            normalize(addr)
        } else {
            format!("socks5://{addr}")
        }
    })
}

static SYSTEM_CACHE: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);

fn system_proxy() -> Option<String> {
    let mut cache = SYSTEM_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, value)) = cache.as_ref() {
        if at.elapsed() < Duration::from_secs(30) {
            return value.clone();
        }
    }
    let value = read_system_proxy();
    *cache = Some((Instant::now(), value.clone()));
    value
}

#[cfg(windows)]
fn read_system_proxy() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    let query = |name: &str| -> Option<String> {
        let out = std::process::Command::new("reg")
            .args(["query", KEY, "/v", name])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        text.lines().find_map(|line| {
            let mut cols = line.split_whitespace();
            (cols.next()? == name).then_some(())?;
            let _kind = cols.next()?;
            Some(cols.collect::<Vec<_>>().join(" "))
        })
    };

    let enabled = query("ProxyEnable")?;
    let enabled = enabled.trim();
    if enabled != "0x1" && enabled != "1" {
        return None;
    }
    parse_proxy_server(&query("ProxyServer")?)
}

#[cfg(not(windows))]
fn read_system_proxy() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_addresses() {
        assert_eq!(normalize("127.0.0.1:7890"), "http://127.0.0.1:7890");
        assert_eq!(normalize("http://127.0.0.1:12334/"), "http://127.0.0.1:12334");
        assert_eq!(normalize("socks://127.0.0.1:1080"), "socks5://127.0.0.1:1080");
        assert_eq!(normalize("socks5://u:p@h:1"), "socks5://u:p@h:1");
    }

    #[test]
    fn parses_registry_proxy_server() {
        assert_eq!(
            parse_proxy_server("http://127.0.0.1:12334").as_deref(),
            Some("http://127.0.0.1:12334")
        );
        assert_eq!(
            parse_proxy_server("127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            parse_proxy_server("http=127.0.0.1:8080;https=127.0.0.1:8443").as_deref(),
            Some("http://127.0.0.1:8443")
        );
        assert_eq!(
            parse_proxy_server("socks=127.0.0.1:1080").as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert_eq!(parse_proxy_server(""), None);
    }

    #[test]
    fn proxies_are_accepted_by_ureq() {
        assert!(ureq::Proxy::new("http://127.0.0.1:12334").is_ok());
        assert!(ureq::Proxy::new("socks5://127.0.0.1:1080").is_ok());
    }
}
