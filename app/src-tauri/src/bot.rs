//! Telegram-бот: управление ViralCut2 с телефона.
//!
//! Возможности:
//! - прислать ссылку (YouTube, Twitch, VK…) или видеофайл → скачать, найти
//!   моменты, нарезать лучшие клипы с субтитрами и прислать их в чат;
//! - выбрать другие моменты (`/export 2,5`) и опубликовать клип кнопкой
//!   в YouTube Shorts / Instagram Reels / TikTok;
//! - автопостинг, интервал между публикациями, статус и отмена задачи.
//!
//! Бот приватный: работает только с чатом, привязанным одноразовым кодом
//! из настроек приложения. Работа идёт локально на этом ПК — он должен быть
//! включён, а ViralCut2 запущен.

use crate::analyze::{self, Moment};
use crate::duration::MomentLimits;
use crate::export::{self, ExportOptions, ExportTick, SubtitleOptions};
use crate::ffmpeg::Toolchain;
use crate::integrations;
use crate::publish::{self, Platform};
use crate::resources::ResourceLimit;
use crate::subs;
use crate::ytdlp::{self, DownloadRequest};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const API: &str = "https://api.telegram.org";
/// Лимит Bot API на отправку файлов ботом.
const SEND_LIMIT: u64 = 50 * 1024 * 1024;
/// Лимит Bot API на скачивание файлов, присланных боту.
const GET_LIMIT: u64 = 20 * 1024 * 1024;
const POLL_TIMEOUT: u64 = 25;
const PRESET_FILE: &str = "bot_export_preset.json";

// ── Состояние ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotStatus {
    pub running: bool,
    pub username: String,
    pub error: Option<String>,
}

static STATUS: Mutex<BotStatus> = Mutex::new(BotStatus {
    running: false,
    username: String::new(),
    error: None,
});
static GENERATION: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static PROGRESS: Mutex<String> = Mutex::new(String::new());
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static POSTER: OnceLock<Mutex<Sender<PostJob>>> = OnceLock::new();

/// Последний обработанный исходник и нарезанные клипы.
#[derive(Debug, Clone, Default)]
struct Session {
    source: PathBuf,
    title: String,
    pool: Vec<Moment>,
    clips: Vec<Clip>,
    /// Своя подпись для следующих публикаций (`/caption`).
    caption: Option<String>,
}

#[derive(Debug, Clone)]
struct Clip {
    path: PathBuf,
    hook: String,
    start: f64,
    end: f64,
}

struct PostJob {
    chat: i64,
    token: String,
    clip_no: usize,
    path: PathBuf,
    caption: String,
    platforms: Vec<Platform>,
}

pub fn status() -> BotStatus {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Идёт ли сейчас задача бота (скачивание/анализ/экспорт).
pub fn is_busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

fn set_status(running: bool, username: Option<String>, error: Option<String>) {
    if let Ok(mut s) = STATUS.lock() {
        s.running = running;
        if let Some(name) = username {
            s.username = name;
        }
        s.error = error;
    }
}

fn set_progress(text: impl Into<String>) {
    if let Ok(mut p) = PROGRESS.lock() {
        *p = text.into();
    }
}

// ── Запуск / перезапуск ──────────────────────────────────────────────────────

/// Запускает бота, если он включён в настройках. Безопасно звать повторно.
pub fn restart() {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let cfg = integrations::load().telegram;
    if !cfg.enabled || cfg.token.trim().is_empty() {
        set_status(false, Some(String::new()), None);
        return;
    }
    ensure_poster();
    let token = cfg.token.trim().to_string();
    let spawned = std::thread::Builder::new()
        .name("viralcut2-telegram".to_string())
        .spawn(move || poll_loop(generation, token));
    if let Err(err) = spawned {
        set_status(false, None, Some(format!("поток бота не запустился: {err}")));
    }
}

fn poll_loop(generation: u64, token: String) {
    let me = match api(&token, "getMe", json!({})) {
        Ok(me) => me,
        Err(err) => {
            set_status(false, None, Some(err));
            return;
        }
    };
    let username = me["username"].as_str().unwrap_or_default().to_string();
    set_status(true, Some(username), None);
    let _ = api(&token, "setMyCommands", json!({ "commands": command_menu() }));

    let mut offset: i64 = 0;
    let mut failures = 0u32;
    while GENERATION.load(Ordering::SeqCst) == generation {
        let result = api_with_timeout(
            &token,
            "getUpdates",
            json!({ "offset": offset, "timeout": POLL_TIMEOUT, "allowed_updates": ["message", "callback_query"] }),
            Duration::from_secs(POLL_TIMEOUT + 15),
        );
        if GENERATION.load(Ordering::SeqCst) != generation {
            break;
        }
        match result {
            Ok(Value::Array(updates)) => {
                failures = 0;
                set_status(true, None, None);
                for update in updates {
                    if let Some(id) = update["update_id"].as_i64() {
                        offset = id + 1;
                    }
                    handle_update(&token, &update);
                }
            }
            Ok(_) => {}
            Err(err) => {
                failures += 1;
                // 409 — второй экземпляр ещё дочитывает getUpdates после перезапуска.
                if !err.contains("409") {
                    set_status(true, None, Some(err));
                }
                std::thread::sleep(Duration::from_secs((2 * failures as u64).min(30)));
            }
        }
    }
}

fn command_menu() -> Value {
    json!([
        { "command": "help", "description": "Что умеет бот" },
        { "command": "status", "description": "Что сейчас делает ПК" },
        { "command": "clips", "description": "Последние клипы и публикация" },
        { "command": "moments", "description": "Найденные моменты" },
        { "command": "export", "description": "Нарезать моменты: /export 2,5" },
        { "command": "post", "description": "Опубликовать: /post 1 all" },
        { "command": "caption", "description": "Своя подпись к публикациям" },
        { "command": "settings", "description": "Настройки бота" },
        { "command": "cancel", "description": "Остановить задачу" }
    ])
}

// ── Telegram Bot API ─────────────────────────────────────────────────────────

fn agent(timeout: Duration) -> ureq::Agent {
    crate::publish::net::builder()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(timeout)
        .timeout_write(Duration::from_secs(600))
        .build()
}

/// Ошибка без токена в тексте (ureq кладёт URL в описание сетевых ошибок).
fn clean_error(token: &str, err: ureq::Error) -> String {
    let text = match err {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let description = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v["description"].as_str().map(str::to_string))
                .unwrap_or(body);
            format!("Telegram {code}: {description}")
        }
        ureq::Error::Transport(t) => match crate::publish::net::effective_proxy() {
            Some(proxy) => format!(
                "нет связи с Telegram через прокси {proxy}: {t}. Проверьте, что VPN-клиент запущен"
            ),
            None => format!(
                "нет связи с Telegram: {t}. Если Telegram открывается только с VPN — включите в VPN-клиенте \"системный прокси\" или TUN, либо впишите адрес прокси в настройках"
            ),
        },
    };
    text.replace(token, "***")
}

fn api(token: &str, method: &str, payload: Value) -> Result<Value, String> {
    api_with_timeout(token, method, payload, Duration::from_secs(60))
}

fn api_with_timeout(
    token: &str,
    method: &str,
    payload: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let response = agent(timeout)
        .post(&format!("{API}/bot{token}/{method}"))
        .send_json(payload)
        .map_err(|e| clean_error(token, e))?;
    let body: Value = response
        .into_json()
        .map_err(|e| format!("Telegram вернул не JSON: {e}"))?;
    if body["ok"].as_bool() == Some(true) {
        Ok(body["result"].clone())
    } else {
        Err(format!(
            "Telegram: {}",
            body["description"].as_str().unwrap_or("неизвестная ошибка")
        ))
    }
}

fn send(token: &str, chat: i64, text: &str) -> Option<i64> {
    send_with(token, chat, text, None)
}

fn send_with(token: &str, chat: i64, text: &str, keyboard: Option<Value>) -> Option<i64> {
    let mut payload = json!({
        "chat_id": chat,
        "text": truncate(text, 4000),
        "disable_web_page_preview": true,
    });
    if let Some(kb) = keyboard {
        payload["reply_markup"] = json!({ "inline_keyboard": kb });
    }
    api(token, "sendMessage", payload)
        .ok()
        .and_then(|m| m["message_id"].as_i64())
}

fn edit(token: &str, chat: i64, message: i64, text: &str) {
    let _ = api(
        token,
        "editMessageText",
        json!({ "chat_id": chat, "message_id": message, "text": truncate(text, 4000) }),
    );
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut cut: String = text.chars().take(max - 1).collect();
        cut.push('…');
        cut
    }
}

/// Отправка видео multipart-запросом (Bot API принимает до 50 МБ).
fn send_video(
    token: &str,
    chat: i64,
    path: &Path,
    caption: &str,
    keyboard: Value,
) -> Result<(), String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("клип не найден: {e}"))?
        .len();
    if size > SEND_LIMIT {
        send_with(
            token,
            chat,
            &format!(
                "{caption}\n\nФайл {} МБ больше лимита Telegram (50 МБ). Он сохранён на ПК:\n{}",
                size / (1024 * 1024),
                path.display()
            ),
            Some(keyboard),
        );
        return Ok(());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("не удалось прочитать клип: {e}"))?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip.mp4".to_string());
    let boundary = format!(
        "----viralcut2{}",
        integrations::random_bytes(8)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let mut body: Vec<u8> = Vec::with_capacity(bytes.len() + 2048);
    let mut field = |name: &str, value: &str| {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    };
    field("chat_id", &chat.to_string());
    field("caption", &truncate(caption, 1000));
    field("supports_streaming", "true");
    field(
        "reply_markup",
        &json!({ "inline_keyboard": keyboard }).to_string(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"video\"; filename=\"{}\"\r\nContent-Type: video/mp4\r\n\r\n",
            file_name.replace('"', "")
        )
        .as_bytes(),
    );
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let response = agent(Duration::from_secs(600))
        .post(&format!("{API}/bot{token}/sendVideo"))
        .set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send_bytes(&body)
        .map_err(|e| clean_error(token, e))?;
    let reply: Value = response
        .into_json()
        .map_err(|e| format!("Telegram вернул не JSON: {e}"))?;
    if reply["ok"].as_bool() == Some(true) {
        Ok(())
    } else {
        Err(format!(
            "Telegram не принял видео: {}",
            reply["description"].as_str().unwrap_or("")
        ))
    }
}

/// Скачивает файл, присланный боту (Bot API отдаёт до 20 МБ).
fn download_telegram_file(token: &str, file_id: &str, name: &str) -> Result<PathBuf, String> {
    let info = api(token, "getFile", json!({ "file_id": file_id }))?;
    let remote = info["file_path"]
        .as_str()
        .ok_or("Telegram не отдал файл (больше 20 МБ? Пришлите ссылку)")?;
    let response = agent(Duration::from_secs(600))
        .get(&format!("{API}/file/bot{token}/{remote}"))
        .call()
        .map_err(|e| clean_error(token, e))?;
    let dir = ytdlp::default_download_dir().join("telegram");
    std::fs::create_dir_all(&dir).map_err(|e| format!("папка загрузок недоступна: {e}"))?;
    let safe = export::sanitize_file_name(name);
    let target = dir.join(format!("{}_{safe}", integrations::now_unix()));
    let target = if target.extension().is_none() {
        target.with_extension("mp4")
    } else {
        target
    };
    let mut file =
        std::fs::File::create(&target).map_err(|e| format!("не удалось сохранить файл: {e}"))?;
    std::io::copy(&mut response.into_reader(), &mut file)
        .map_err(|e| format!("файл скачан не полностью: {e}"))?;
    Ok(target)
}

// ── Обработка входящих ───────────────────────────────────────────────────────

fn handle_update(token: &str, update: &Value) {
    if let Some(callback) = update.get("callback_query") {
        let chat = callback["message"]["chat"]["id"].as_i64().unwrap_or(0);
        let id = callback["id"].as_str().unwrap_or_default();
        if !authorized(chat) {
            let _ = api(token, "answerCallbackQuery", json!({ "callback_query_id": id, "text": "Нет доступа" }));
            return;
        }
        let data = callback["data"].as_str().unwrap_or_default();
        let _ = api(token, "answerCallbackQuery", json!({ "callback_query_id": id }));
        handle_callback(token, chat, data);
        return;
    }
    let Some(message) = update.get("message") else {
        return;
    };
    let chat = message["chat"]["id"].as_i64().unwrap_or(0);
    let text = message["text"]
        .as_str()
        .or_else(|| message["caption"].as_str())
        .unwrap_or_default()
        .trim()
        .to_string();

    if text.starts_with("/start") {
        handle_start(token, chat, text.trim_start_matches("/start").trim());
        return;
    }
    if !authorized(chat) {
        let owner = integrations::load().telegram.owner_chat_id;
        if owner.is_none() {
            send(
                token,
                chat,
                "🔒 Бот ещё не привязан. Откройте ViralCut2 → Настройки → Telegram-бот и отправьте сюда команду /start с кодом привязки, например: /start 123456",
            );
        }
        return;
    }

    if let Some(file) = message.get("video").or_else(|| {
        message
            .get("document")
            .filter(|d| d["mime_type"].as_str().is_some_and(|m| m.starts_with("video/")))
    }) {
        let file_id = file["file_id"].as_str().unwrap_or_default().to_string();
        let size = file["file_size"].as_u64().unwrap_or(0);
        let name = file["file_name"].as_str().unwrap_or("video.mp4").to_string();
        if size > GET_LIMIT {
            send(token, chat, "📦 Telegram не отдаёт ботам файлы больше 20 МБ. Загрузите видео на YouTube/диск и пришлите ссылку — я скачаю сам.");
            return;
        }
        start_pipeline(token, chat, Input::TelegramFile { file_id, name });
        return;
    }

    let (command, rest) = split_command(&text);
    match command.as_str() {
        "/help" => send(token, chat, &help_text()),
        "/status" => send(token, chat, &status_text()),
        "/cancel" => {
            crate::ffmpeg::request_cancel();
            send(token, chat, "⏹ Останавливаю текущую задачу…")
        }
        "/settings" => send(token, chat, &settings_text()),
        "/top" | "/len" | "/subs" | "/auto" | "/interval" | "/tags" => {
            send(token, chat, &change_setting(&command, &rest))
        }
        "/caption" => {
            let caption = rest.trim().to_string();
            with_session(|s| {
                s.caption = if caption.is_empty() { None } else { Some(caption.clone()) }
            });
            send(
                token,
                chat,
                if caption.is_empty() {
                    "✏️ Своя подпись сброшена — беру шаблон из настроек."
                } else {
                    "✏️ Подпись сохранена для следующих публикаций."
                },
            )
        }
        "/moments" => send(token, chat, &moments_text()),
        "/clips" => {
            show_clips(token, chat);
            None
        }
        "/export" => {
            match parse_selection(&rest) {
                Ok(selection) => start_pipeline(token, chat, Input::Reexport(selection)),
                Err(err) => {
                    send(token, chat, &err);
                }
            }
            None
        }
        "/post" => {
            handle_post_command(token, chat, &rest);
            None
        }
        _ => {
            if let Some(url) = find_url(&text) {
                start_pipeline(token, chat, Input::Url(url));
                None
            } else {
                send(token, chat, "Пришлите ссылку на видео или сам видеофайл (до 20 МБ). Список команд — /help")
            }
        }
    };
}

fn split_command(text: &str) -> (String, String) {
    if !text.starts_with('/') {
        return (String::new(), text.to_string());
    }
    let (head, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    // /export@MyBot → /export
    let head = head.split('@').next().unwrap_or(head).to_lowercase();
    (head, rest.trim().to_string())
}

fn authorized(chat: i64) -> bool {
    chat != 0 && integrations::load().telegram.owner_chat_id == Some(chat)
}

fn handle_start(token: &str, chat: i64, code: &str) {
    let cfg = integrations::load().telegram;
    match cfg.owner_chat_id {
        Some(owner) if owner == chat => {
            send(token, chat, &help_text());
        }
        Some(_) => {
            send(token, chat, "🔒 Этот бот уже привязан к другому пользователю.");
        }
        None => {
            if !code.is_empty() && code == cfg.pair_code {
                let saved = integrations::update(|c| {
                    c.telegram.owner_chat_id = Some(chat);
                    c.telegram.pair_code = integrations::new_pair_code();
                });
                match saved {
                    Ok(_) => {
                        send(token, chat, &format!("✅ Бот привязан к этому чату.\n\n{}", help_text()));
                    }
                    Err(err) => {
                        send(token, chat, &format!("Не удалось сохранить привязку: {err}"));
                    }
                }
            } else {
                send(token, chat, "🔑 Отправьте /start и код привязки из ViralCut2 → Настройки → Telegram-бот, например: /start 123456");
            }
        }
    }
}

fn help_text() -> String {
    "🎬 ViralCut2 — нарезка вертикальных клипов на вашем ПК\n\n\
     Пришлите ссылку на видео (YouTube, Twitch, VK, Rutube…) или видеофайл до 20 МБ — я скачаю его, найду лучшие моменты, нарежу клипы с субтитрами и пришлю сюда. Под каждым клипом — кнопки публикации.\n\n\
     Команды:\n\
     /status — прогресс и загрузка ПК\n\
     /moments — все найденные моменты\n\
     /export 2,5 — нарезать выбранные моменты (или /export top 5, /export all)\n\
     /clips — последние клипы с кнопками публикации\n\
     /post 1 all — опубликовать клип 1 во все сети (или youtube / instagram / tiktok)\n\
     /caption текст — своя подпись к публикациям\n\
     /settings — настройки бота\n\
     /top 3 · /len 30-60 · /subs on|off · /auto on|off · /interval 30 · /tags #shorts #viral\n\
     /cancel — остановить задачу"
        .to_string()
}

fn status_text() -> String {
    let stats = crate::resources::stats();
    let busy = is_busy();
    let progress = PROGRESS.lock().map(|p| p.clone()).unwrap_or_default();
    let gui = crate::commands::gui_job_message();
    let mut text = String::new();
    if busy {
        text.push_str(&format!("⏳ Бот работает: {progress}\n"));
    } else if let Some(gui) = gui {
        text.push_str(&format!("🖥 В приложении идёт задача: {gui}\n"));
    } else {
        text.push_str("✅ Свободен — пришлите ссылку или видео.\n");
    }
    text.push_str(&format!(
        "\nCPU {:.0}% · RAM {:.1}/{:.0} ГБ · диск свободно {:.0} ГБ",
        stats.cpu_percent,
        stats.ram_used_mb as f64 / 1024.0,
        stats.ram_total_mb as f64 / 1024.0,
        stats.disk_free_gb
    ));
    let ready: Vec<&str> = publish::ready_platforms().iter().map(|p| p.label()).collect();
    text.push_str(&format!(
        "\nАвтопостинг: {}",
        if ready.is_empty() {
            "сети не подключены".to_string()
        } else {
            ready.join(", ")
        }
    ));
    text
}

fn settings_text() -> String {
    let cfg = integrations::load();
    let p = &cfg.posting;
    let ready: Vec<&str> = publish::ready_platforms().iter().map(|p| p.label()).collect();
    format!(
        "⚙️ Настройки бота\n\n\
         Клипов за раз: {} (/top N)\n\
         Длина клипа: {} с (/len 15-30 | 30-60 | 30-90 | 60-90 | 90-180)\n\
         Субтитры: {} (/subs on|off)\n\
         Автопостинг после нарезки: {} (/auto on|off)\n\
         Пауза между публикациями: {} мин (/interval N)\n\
         Хэштеги: {} (/tags …)\n\
         Подключённые сети: {}\n\n\
         Оформление клипов (формат, стиль субтитров, музыка, баннер) бот берёт из последнего экспорта в приложении.",
        p.bot_top,
        p.bot_length,
        on_off(p.bot_subs),
        on_off(p.auto_post),
        p.interval_minutes,
        if p.hashtags.trim().is_empty() { "—" } else { p.hashtags.trim() },
        if ready.is_empty() { "нет (подключите в настройках приложения)".to_string() } else { ready.join(", ") }
    )
}

fn on_off(value: bool) -> &'static str {
    if value {
        "вкл"
    } else {
        "выкл"
    }
}

fn change_setting(command: &str, value: &str) -> String {
    let value = value.trim();
    let result = integrations::update(|cfg| {
        let p = &mut cfg.posting;
        match command {
            "/top" => {
                if let Ok(n) = value.parse::<usize>() {
                    p.bot_top = n.clamp(1, 20);
                }
            }
            "/len" => {
                if MomentLimits::from_preset(value).is_ok() {
                    p.bot_length = value.replace('–', "-");
                }
            }
            "/subs" => p.bot_subs = parse_on(value).unwrap_or(p.bot_subs),
            "/auto" => p.auto_post = parse_on(value).unwrap_or(p.auto_post),
            "/interval" => {
                if let Ok(n) = value.parse::<u32>() {
                    p.interval_minutes = n.min(24 * 60);
                }
            }
            "/tags" => p.hashtags = value.to_string(),
            _ => {}
        }
    });
    match result {
        Ok(_) => settings_text(),
        Err(err) => format!("Не удалось сохранить: {err}"),
    }
}

fn parse_on(value: &str) -> Option<bool> {
    match value.to_lowercase().as_str() {
        "on" | "вкл" | "да" | "1" | "yes" => Some(true),
        "off" | "выкл" | "нет" | "0" | "no" => Some(false),
        _ => None,
    }
}

pub fn find_url(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(|w| w.trim_end_matches(|c: char| ",.;)»\"'".contains(c)).to_string())
}

/// `2,5` · `1-3` · `top 5` · `all` → номера моментов (с 1).
#[derive(Debug, Clone, PartialEq)]
enum Selection {
    Top(usize),
    All,
    List(Vec<usize>),
}

fn parse_selection(raw: &str) -> Result<Selection, String> {
    let raw = raw.trim().to_lowercase();
    if raw.is_empty() {
        return Err("Укажите, какие моменты нарезать: /export 2,5 · /export 1-3 · /export top 5 · /export all. Список — /moments".to_string());
    }
    if raw == "all" || raw == "все" {
        return Ok(Selection::All);
    }
    if let Some(n) = raw.strip_prefix("top").or_else(|| raw.strip_prefix("топ")) {
        let n = n.trim().parse::<usize>().map_err(|_| "Пример: /export top 5".to_string())?;
        return Ok(Selection::Top(n.clamp(1, 50)));
    }
    let mut list = Vec::new();
    for part in raw.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            let a = a.trim().parse::<usize>().map_err(|_| format!("Не понял «{part}»"))?;
            let b = b.trim().parse::<usize>().map_err(|_| format!("Не понял «{part}»"))?;
            for n in a.min(b)..=a.max(b) {
                if !list.contains(&n) {
                    list.push(n);
                }
            }
        } else {
            let n = part.parse::<usize>().map_err(|_| format!("Не понял «{part}»"))?;
            if !list.contains(&n) {
                list.push(n);
            }
        }
    }
    if list.is_empty() || list.contains(&0) {
        return Err("Номера моментов начинаются с 1. Список — /moments".to_string());
    }
    if list.len() > 50 {
        return Err("За один раз — не больше 50 клипов".to_string());
    }
    Ok(Selection::List(list))
}

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    let mut slot = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let session = slot.get_or_insert_with(Session::default);
    f(session)
}

fn session() -> Option<Session> {
    SESSION.lock().ok().and_then(|s| s.clone())
}

fn timecode(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn moments_text() -> String {
    let Some(s) = session().filter(|s| !s.pool.is_empty()) else {
        return "Моментов пока нет — пришлите ссылку или видео.".to_string();
    };
    let mut text = format!("🎯 «{}» — найдено {}:\n", s.title, s.pool.len());
    for (i, m) in s.pool.iter().take(30).enumerate() {
        text.push_str(&format!(
            "\n{}. {}–{} · {:.0} с · {}/100",
            i + 1,
            timecode(m.start),
            timecode(m.end),
            m.duration,
            m.score
        ));
        if let Some(hook) = m.hook.as_deref().filter(|h| !h.trim().is_empty()) {
            text.push_str(&format!(" · «{}»", truncate(hook.trim(), 60)));
        }
    }
    text.push_str("\n\nНарезать: /export 2,5 · /export top 5");
    text
}

fn post_keyboard(clip_no: usize) -> Value {
    json!([
        [
            { "text": "▶️ YouTube", "callback_data": format!("post:{clip_no}:youtube") },
            { "text": "📸 Instagram", "callback_data": format!("post:{clip_no}:instagram") },
            { "text": "🎵 TikTok", "callback_data": format!("post:{clip_no}:tiktok") }
        ],
        [ { "text": "🚀 Во все сети", "callback_data": format!("post:{clip_no}:all") } ]
    ])
}

fn show_clips(token: &str, chat: i64) {
    let Some(s) = session().filter(|s| !s.clips.is_empty()) else {
        send(token, chat, "Клипов пока нет — пришлите ссылку или видео.");
        return;
    };
    for (i, clip) in s.clips.iter().enumerate() {
        send_with(
            token,
            chat,
            &format!(
                "🎞 Клип {} · {}–{}{}\n{}",
                i + 1,
                timecode(clip.start),
                timecode(clip.end),
                if clip.hook.is_empty() { String::new() } else { format!(" · «{}»", clip.hook) },
                clip.path.display()
            ),
            Some(post_keyboard(i + 1)),
        );
    }
}

fn handle_callback(token: &str, chat: i64, data: &str) {
    let parts: Vec<&str> = data.split(':').collect();
    match parts.as_slice() {
        ["post", clip, target] => {
            let clip_no = clip.parse::<usize>().unwrap_or(0);
            queue_post(token, chat, clip_no, &[target.to_string()]);
        }
        ["exp", "top", n] => {
            let n = n.parse::<usize>().unwrap_or(3);
            start_pipeline(token, chat, Input::Reexport(Selection::Top(n)));
        }
        _ => {}
    }
}

fn handle_post_command(token: &str, chat: i64, rest: &str) {
    let mut words = rest.split_whitespace();
    let Some(first) = words.next() else {
        send(token, chat, "Пример: /post 1 all · /post 2 youtube tiktok");
        return;
    };
    let targets: Vec<String> = words.map(str::to_string).collect();
    let targets = if targets.is_empty() { vec!["all".to_string()] } else { targets };
    if first.eq_ignore_ascii_case("all") || first == "все" {
        let count = session().map(|s| s.clips.len()).unwrap_or(0);
        if count == 0 {
            send(token, chat, "Клипов пока нет.");
            return;
        }
        for clip_no in 1..=count {
            queue_post(token, chat, clip_no, &targets);
        }
        return;
    }
    match first.parse::<usize>() {
        Ok(clip_no) => queue_post(token, chat, clip_no, &targets),
        Err(_) => {
            send(token, chat, "Пример: /post 1 all · /post all youtube");
        }
    }
}

// ── Публикация (очередь с интервалом) ────────────────────────────────────────

fn ensure_poster() {
    POSTER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<PostJob>();
        let _ = std::thread::Builder::new()
            .name("viralcut2-poster".to_string())
            .spawn(move || poster_loop(rx));
        Mutex::new(tx)
    });
}

fn poster_loop(rx: Receiver<PostJob>) {
    let mut last_post: Option<Instant> = None;
    while let Ok(job) = rx.recv() {
        let interval = integrations::load().posting.interval_minutes as u64 * 60;
        if let Some(last) = last_post {
            let elapsed = last.elapsed().as_secs();
            if interval > elapsed {
                let wait = interval - elapsed;
                send(
                    &job.token,
                    job.chat,
                    &format!("🕒 Клип {} опубликую через {} мин (пауза между публикациями).", job.clip_no, wait.div_ceil(60)),
                );
                std::thread::sleep(Duration::from_secs(wait));
            }
        }
        let names: Vec<&str> = job.platforms.iter().map(|p| p.label()).collect();
        send(&job.token, job.chat, &format!("📤 Публикую клип {} → {}…", job.clip_no, names.join(", ")));
        let outcomes = publish::publish_many(&job.path, &job.caption, &job.platforms);
        let mut text = format!("Клип {}:", job.clip_no);
        for outcome in outcomes {
            text.push_str(&format!(
                "\n{} {}: {}",
                if outcome.ok { "✅" } else { "❌" },
                outcome.platform.label(),
                outcome.message
            ));
        }
        send(&job.token, job.chat, &text);
        last_post = Some(Instant::now());
    }
}

fn queue_post(token: &str, chat: i64, clip_no: usize, targets: &[String]) {
    let Some(s) = session() else {
        send(token, chat, "Клипов пока нет.");
        return;
    };
    let Some(clip) = clip_no.checked_sub(1).and_then(|i| s.clips.get(i)).cloned() else {
        send(token, chat, &format!("Клипа {clip_no} нет. Список — /clips"));
        return;
    };
    let mut platforms = publish::parse_platforms(targets);
    let cfg = integrations::load();
    let not_ready: Vec<&str> = platforms
        .iter()
        .filter(|p| !p.ready(&cfg))
        .map(|p| p.label())
        .collect();
    platforms.retain(|p| p.ready(&cfg));
    if !not_ready.is_empty() {
        send(
            token,
            chat,
            &format!("⚠️ Не подключено: {} — подключите в ViralCut2 → Настройки.", not_ready.join(", ")),
        );
    }
    if platforms.is_empty() {
        if not_ready.is_empty() {
            send(token, chat, "Ни одна соцсеть не подключена — откройте ViralCut2 → Настройки → Автопостинг.");
        }
        return;
    }
    let caption = s.caption.clone().unwrap_or_else(|| {
        publish::build_caption(&cfg.posting.caption_template, &cfg.posting.hashtags, &s.title, &clip.hook)
    });
    ensure_poster();
    let job = PostJob {
        chat,
        token: token.to_string(),
        clip_no,
        path: clip.path,
        caption,
        platforms,
    };
    if let Some(poster) = POSTER.get() {
        if let Ok(tx) = poster.lock() {
            let _ = tx.send(job);
        }
    }
}

// ── Конвейер: скачать → найти моменты → нарезать → прислать ─────────────────

enum Input {
    Url(String),
    TelegramFile { file_id: String, name: String },
    Reexport(Selection),
}

fn start_pipeline(token: &str, chat: i64, input: Input) {
    if crate::commands::gui_busy() {
        send(token, chat, "🖥 В приложении сейчас идёт задача — дождитесь её окончания и повторите.");
        return;
    }
    if BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        send(token, chat, "⏳ Уже работаю над предыдущим видео. Прогресс — /status, остановить — /cancel");
        return;
    }
    crate::ffmpeg::clear_cancel();
    let fallback_token = token.to_string();
    let token = token.to_string();
    let spawned = std::thread::Builder::new()
        .name("viralcut2-bot-job".to_string())
        .spawn(move || {
            let status = send(&token, chat, "⏳ Принял, начинаю…");
            let result = run_pipeline(&token, chat, status, input);
            if let Err(err) = result {
                let text = if crate::ffmpeg::cancel_requested() {
                    "⏹ Задача остановлена.".to_string()
                } else {
                    format!("❌ {err}")
                };
                match status {
                    Some(id) => edit(&token, chat, id, &text),
                    None => {
                        send(&token, chat, &text);
                    }
                }
            }
            set_progress("");
            BUSY.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        BUSY.store(false, Ordering::SeqCst);
        send(&fallback_token, chat, "Не удалось запустить задачу.");
    }
}

/// Обновляет статусное сообщение не чаще раза в 4 секунды.
struct Reporter<'a> {
    token: &'a str,
    chat: i64,
    message: Option<i64>,
    last: Instant,
    last_text: String,
}

impl<'a> Reporter<'a> {
    fn update(&mut self, stage: &str, percent: f64, detail: &str) {
        let text = format!("⏳ {stage}: {percent:.0}%\n{detail}");
        set_progress(format!("{stage} {percent:.0}% · {detail}"));
        if text == self.last_text || self.last.elapsed() < Duration::from_secs(4) {
            return;
        }
        if let Some(id) = self.message {
            edit(self.token, self.chat, id, &text);
        }
        self.last = Instant::now();
        self.last_text = text;
    }

    fn say(&mut self, text: &str) {
        set_progress(text.to_string());
        if let Some(id) = self.message {
            edit(self.token, self.chat, id, text);
        }
        self.last = Instant::now();
        self.last_text = text.to_string();
    }
}

fn run_pipeline(token: &str, chat: i64, status: Option<i64>, input: Input) -> Result<(), String> {
    let cfg = integrations::load();
    let posting = cfg.posting.clone();
    let limit = ResourceLimit::from_option(None)?;
    let tc = Toolchain::discover_with(limit)?;
    let mut reporter = Reporter {
        token,
        chat,
        message: status,
        last: Instant::now() - Duration::from_secs(10),
        last_text: String::new(),
    };
    let selection = match &input {
        Input::Reexport(selection) => selection.clone(),
        _ => Selection::Top(posting.bot_top.max(1)),
    };

    // 1. Источник.
    let (source, title, fresh) = match input {
        Input::Url(url) => {
            let request = DownloadRequest {
                url: ytdlp::validate_url(&url)?,
                quality: 1080,
                cookies: None,
                cookies_from_browser: None,
                outdir: ytdlp::default_download_dir(),
            };
            let mut progress = |p: f64, msg: &str| reporter.update("Скачиваю", p, msg);
            let result = ytdlp::download(&tc, &request, &mut progress)?;
            (PathBuf::from(result.path), result.title, true)
        }
        Input::TelegramFile { file_id, name } => {
            reporter.say("⏳ Скачиваю файл из Telegram…");
            let path = download_telegram_file(token, &file_id, &name)?;
            let title = Path::new(&name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Видео".to_string());
            (path, title, true)
        }
        Input::Reexport(_) => {
            let s = session()
                .filter(|s| !s.pool.is_empty())
                .ok_or("Сначала пришлите ссылку или видео — моментов пока нет.")?;
            (s.source, s.title, false)
        }
    };
    if !source.is_file() {
        return Err(format!("исходник не найден: {}", source.display()));
    }

    // 2. Моменты.
    let pool: Vec<Moment> = if fresh {
        let limits = MomentLimits::from_preset(&posting.bot_length).unwrap_or_default();
        let use_speech = posting.bot_subs && subs::whisper_available();
        let mut progress = |p: f64, msg: &str| reporter.update("Ищу моменты", p, msg);
        let analysis = analyze::analyze_with_options(
            &tc,
            &source,
            limits,
            0,
            use_speech,
            "auto",
            &mut progress,
        )?;
        if analysis.pool.is_empty() {
            return Err("в видео не нашлось подходящих моментов — попробуйте другую длину: /len 15-30".to_string());
        }
        with_session(|s| {
            s.source = source.clone();
            s.title = title.clone();
            s.pool = analysis.pool.clone();
            s.clips.clear();
        });
        analysis.pool
    } else {
        session().map(|s| s.pool).unwrap_or_default()
    };

    let picked = pick_moments(&pool, &selection)?;

    if fresh {
        send(token, chat, &moments_text());
    }

    // 3. Экспорт.
    let mut options = export_options(&source, &title, picked.clone(), posting.bot_subs);
    if options.subs.enabled && subs::whisper_available() {
        let windows: Vec<(f64, f64)> = picked.iter().map(|m| (m.start, m.end)).collect();
        let mut progress = |p: f64, msg: &str| reporter.update("Распознаю речь", p, msg);
        match subs::transcribe_with_options(&tc, &source, &options.subs.lang, Some(&windows), false, &mut progress) {
            Ok(transcript) => options.subs.srt = Some(transcript.srt_path),
            Err(err) => {
                options.subs.enabled = false;
                send(token, chat, &format!("⚠️ Субтитры пропущены: {err}"));
            }
        }
    } else {
        options.subs.enabled = false;
    }
    let total = picked.len();
    let mut progress = |tick: ExportTick| {
        let overall = (tick.completed as f64 + tick.clip_percent / 100.0) / tick.total.max(1) as f64 * 100.0;
        reporter.update("Нарезаю", overall, &format!("клип {} из {}", tick.completed + 1, tick.total));
    };
    let result = export::export(&tc, &options, &mut progress)?;
    reporter.say(&format!("✅ Готово: {} клипов. Отправляю…\nПапка: {}", result.files.len(), result.folder));

    // 4. Отправка и автопостинг.
    let clips: Vec<Clip> = result
        .files
        .iter()
        .enumerate()
        .map(|(i, file)| Clip {
            path: PathBuf::from(&file.path),
            hook: picked
                .get(i)
                .and_then(|m| m.hook.clone())
                .unwrap_or_default()
                .trim()
                .to_string(),
            start: file.start,
            end: file.end,
        })
        .collect();
    let first_no = with_session(|s| {
        if fresh {
            s.clips.clear();
        }
        let start = s.clips.len() + 1;
        s.clips.extend(clips.iter().cloned());
        start
    });
    for (offset, clip) in clips.iter().enumerate() {
        let no = first_no + offset;
        let caption = format!(
            "🎞 Клип {no} · {}–{}{}",
            timecode(clip.start),
            timecode(clip.end),
            if clip.hook.is_empty() { String::new() } else { format!("\n«{}»", clip.hook) }
        );
        if let Err(err) = send_video(token, chat, &clip.path, &caption, post_keyboard(no)) {
            send(token, chat, &format!("Клип {no} не отправился: {err}\n{}", clip.path.display()));
        }
    }
    if total > 0 && posting.auto_post {
        for offset in 0..clips.len() {
            queue_post(token, chat, first_no + offset, &["all".to_string()]);
        }
    }
    Ok(())
}

fn pick_moments(pool: &[Moment], selection: &Selection) -> Result<Vec<Moment>, String> {
    let picked: Vec<Moment> = match selection {
        Selection::All => pool.to_vec(),
        Selection::Top(n) => pool.iter().take(*n).cloned().collect(),
        Selection::List(list) => {
            let mut out = Vec::new();
            for &n in list {
                let moment = pool
                    .get(n - 1)
                    .ok_or_else(|| format!("момента {n} нет — всего {}. Список — /moments", pool.len()))?;
                out.push(moment.clone());
            }
            out
        }
    };
    if picked.is_empty() {
        return Err("не выбрано ни одного момента".to_string());
    }
    Ok(picked.into_iter().take(50).collect())
}

// ── Оформление клипов: как в последнем экспорте из приложения ────────────────

fn preset_path() -> PathBuf {
    integrations::config_dir().join(PRESET_FILE)
}

/// Запоминает оформление последнего экспорта из интерфейса (без исходника и моментов).
pub fn remember_export_preset(options: &ExportOptions) {
    let mut template = options.clone();
    template.input = String::new();
    template.moments = Vec::new();
    template.project = String::new();
    template.subs.srt = None;
    template.clip_subs.clear();
    if let Ok(text) = serde_json::to_string_pretty(&template) {
        let _ = std::fs::create_dir_all(integrations::config_dir());
        let _ = std::fs::write(preset_path(), text);
    }
}

fn export_options(source: &Path, title: &str, moments: Vec<Moment>, subs_enabled: bool) -> ExportOptions {
    let saved: Option<ExportOptions> = std::fs::read_to_string(preset_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let mut options = saved.unwrap_or_else(default_export_options);
    options.input = source.to_string_lossy().into_owned();
    options.project = export::sanitize_file_name(title);
    options.moments = moments;
    options.subs.srt = None;
    options.subs.enabled = subs_enabled;
    options.clip_subs.clear();
    // Файлы из пресета могли удалить — тогда просто без них.
    let exists = |p: &Option<String>| p.as_deref().is_some_and(|p| Path::new(p).is_file());
    if !exists(&options.second_video) {
        options.second_video = None;
    }
    if !exists(&options.banner) {
        options.banner = None;
    }
    if !exists(&options.music_path) {
        options.music_path = None;
    }
    if let Some(dir) = options.output_dir.as_deref() {
        if !Path::new(dir).is_dir() {
            options.output_dir = None;
        }
    }
    options
}

fn default_export_options() -> ExportOptions {
    ExportOptions {
        input: String::new(),
        project: String::new(),
        format: "9:16".to_string(),
        moments: Vec::new(),
        second_video: None,
        composition: "clean".to_string(),
        banner: None,
        banner_x: 50.0,
        banner_y: 86.0,
        banner_scale: 40.0,
        output_dir: None,
        subs: SubtitleOptions {
            enabled: true,
            style_id: "karaoke".to_string(),
            ..SubtitleOptions::default()
        },
        clip_subs: Default::default(),
        resource_percent: None,
        encoder: None,
        crop_track: false,
        crop_x: 50.0,
        crop_y: 50.0,
        crop_zoom: 100.0,
        crop_smooth: 70.0,
        crop_dead_zone: 8.0,
        second_random_offset: false,
        hook_enabled: false,
        hook_duration: 3.0,
        hook_y: 18.0,
        speed: 1.0,
        music_path: None,
        music_volume: 22.0,
        music_ducking: true,
        trim_silence: false,
        named_files: false,
        generate_covers: false,
    }
}

// ── Команды Tauri ────────────────────────────────────────────────────────────

#[tauri::command]
pub fn bot_status() -> BotStatus {
    status()
}

#[tauri::command]
pub fn bot_restart() -> BotStatus {
    restart();
    std::thread::sleep(Duration::from_millis(800));
    status()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(id: usize) -> Moment {
        Moment {
            id,
            start: id as f64 * 60.0,
            end: id as f64 * 60.0 + 30.0,
            duration: 30.0,
            score: 90,
            loudness: -20.0,
            speech_ratio: 0.8,
            basis: "audio".to_string(),
            hook: None,
            reason: None,
        }
    }

    #[test]
    fn selection_parsing() {
        assert_eq!(parse_selection("all").unwrap(), Selection::All);
        assert_eq!(parse_selection("top 5").unwrap(), Selection::Top(5));
        assert_eq!(parse_selection("2,5").unwrap(), Selection::List(vec![2, 5]));
        assert_eq!(parse_selection("1-3, 5").unwrap(), Selection::List(vec![1, 2, 3, 5]));
        assert!(parse_selection("0").is_err());
        assert!(parse_selection("").is_err());
        assert!(parse_selection("abc").is_err());
    }

    #[test]
    fn picks_moments() {
        let pool: Vec<Moment> = (0..6).map(moment).collect();
        assert_eq!(pick_moments(&pool, &Selection::Top(2)).unwrap().len(), 2);
        assert_eq!(pick_moments(&pool, &Selection::All).unwrap().len(), 6);
        let list = pick_moments(&pool, &Selection::List(vec![2, 4])).unwrap();
        assert_eq!(list[0].id, 1);
        assert_eq!(list[1].id, 3);
        assert!(pick_moments(&pool, &Selection::List(vec![9])).is_err());
    }

    #[test]
    fn finds_urls_and_commands() {
        assert_eq!(
            find_url("глянь https://youtu.be/abc, круто").as_deref(),
            Some("https://youtu.be/abc")
        );
        assert_eq!(find_url("без ссылки"), None);
        assert_eq!(split_command("/export@MyBot 2,5"), ("/export".to_string(), "2,5".to_string()));
        assert_eq!(split_command("привет"), (String::new(), "привет".to_string()));
    }

    #[test]
    fn default_preset_is_vertical_with_subs() {
        let o = default_export_options();
        assert_eq!(o.format, "9:16");
        assert!(o.subs.enabled);
    }
}
