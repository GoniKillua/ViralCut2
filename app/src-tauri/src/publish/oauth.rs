//! OAuth 2.0 для десктопа: браузер + локальный приёмник кода на 127.0.0.1.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use base64::Engine;
use sha2::{Digest, Sha256};

/// Сколько ждём, пока пользователь войдёт в браузере.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

pub struct Pkce {
    pub verifier: String,
    /// base64url(SHA256(verifier)) — для Google.
    pub challenge_b64: String,
    /// hex(SHA256(verifier)) — так требует TikTok для десктопных приложений.
    pub challenge_hex: String,
}

pub fn pkce() -> Pkce {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let raw = crate::integrations::random_bytes(64);
    let verifier: String = raw
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect();
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest);
    let challenge_hex = digest.iter().map(|b| format!("{b:02x}")).collect();
    Pkce {
        verifier,
        challenge_b64,
        challenge_hex,
    }
}

pub fn random_state() -> String {
    crate::integrations::random_bytes(16)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn encode(value: &str) -> String {
    urlencoding::encode(value).into_owned()
}

/// Открывает ссылку в браузере по умолчанию. На Windows через rundll32:
/// `cmd /C start` ломает ссылки с `&`.
pub fn open_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .status();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(url).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open").arg(url).status();
    status
        .map_err(|e| format!("не удалось открыть браузер: {e}"))
        .map(|_| ())
}

/// Ждёт редирект с `code` на локальный порт. Возвращает код авторизации.
pub fn wait_for_code(listener: TcpListener, expected_state: &str) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("локальный приёмник не запустился: {e}"))?;
    let deadline = Instant::now() + LOGIN_TIMEOUT;
    loop {
        if Instant::now() > deadline {
            return Err("вход не завершён за 5 минут — попробуйте ещё раз".to_string());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = handle_redirect(stream, expected_state) {
                    return result;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(err) => return Err(format!("ошибка локального приёмника: {err}")),
        }
    }
}

/// `None` — запрос не про OAuth (favicon и т.п.), ждём дальше.
fn handle_redirect(mut stream: TcpStream, expected_state: &str) -> Option<Result<String, String>> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    // GET /callback/?code=...&state=... HTTP/1.1
    let target = first.split_whitespace().nth(1).unwrap_or("/");
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let params = parse_query(query);
    let get = |key: &str| {
        params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };

    let outcome = if let Some(error) = get("error") {
        let description = get("error_description").unwrap_or_default();
        Some(Err(format!("площадка отказала во входе: {error} {description}")))
    } else if let Some(code) = get("code") {
        if get("state").as_deref() != Some(expected_state) {
            Some(Err("ответ входа не прошёл проверку state — попробуйте ещё раз".to_string()))
        } else {
            Some(Ok(code))
        }
    } else {
        None
    };

    let (title, text) = match &outcome {
        Some(Ok(_)) => ("Готово", "Вход выполнен. Можно закрыть вкладку и вернуться в ViralCut2."),
        Some(Err(_)) => ("Ошибка", "Вход не удался. Вернитесь в ViralCut2 — там описание ошибки."),
        None => ("ViralCut2", "Ожидание входа…"),
    };
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title></head>\
         <body style=\"font-family:system-ui;background:#111;color:#eee;display:grid;place-items:center;height:100vh;margin:0\">\
         <div style=\"text-align:center\"><h2>{title}</h2><p>{text}</p></div></body></html>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
    outcome
}

pub fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let decode = |s: &str| {
                urlencoding::decode(&s.replace('+', " "))
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| s.to_string())
            };
            (decode(k), decode(v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_shapes() {
        let p = pkce();
        assert_eq!(p.verifier.len(), 64);
        assert_eq!(p.challenge_hex.len(), 64);
        assert!(!p.challenge_b64.contains('='));
    }

    #[test]
    fn parses_query_string() {
        let q = parse_query("code=4%2F0Ab&state=xyz&scope=a+b");
        assert_eq!(q[0], ("code".to_string(), "4/0Ab".to_string()));
        assert_eq!(q[1].1, "xyz");
        assert_eq!(q[2].1, "a b");
    }

    #[test]
    fn redirect_flow_returns_code() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || wait_for_code(listener, "s1"));
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /callback/?code=abc&state=s1 HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        assert_eq!(handle.join().unwrap().unwrap(), "abc");
    }
}
