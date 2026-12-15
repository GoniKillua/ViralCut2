//! Автопилот: следит за каналами YouTube и Twitch и сам режет каждое новое видео.
//!
//! Идея взята из «отслеживания стримеров» boCut. Фоновый поток раз в N минут
//! спрашивает у yt-dlp последние видео каждого канала (YouTube — вкладка «Видео»,
//! без Shorts; Twitch — архивы трансляций). Новое видео проходит весь конвейер без
//! участия пользователя: скачивание → поиск моментов → (субтитры) → экспорт
//! с настройками последнего ручного экспорта. Результаты копятся в ленте.
//!
//! Работает собственным потоком и не занимает общий слот задач интерфейса,
//! поэтому ручная работа в приложении не прерывается.

use crate::analyze::{self, Moment};
use crate::duration::MomentLimits;
use crate::export::{self, ExportOptions};
use crate::ffmpeg::Toolchain;
use crate::ytdlp::{self, DownloadRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_RESULTS: usize = 200;
const MAX_SEEN_PER_CHANNEL: usize = 300;
const PLAYLIST_PEEK: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelConfig {
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub channels: Vec<ChannelConfig>,
    /// Период проверки каналов, минуты (5..=720).
    #[serde(default = "default_interval")]
    pub interval_min: u64,
    /// Сколько лучших моментов резать с каждого видео.
    #[serde(default = "default_top")]
    pub top: usize,
    #[serde(default)]
    pub min_len: Option<f64>,
    #[serde(default)]
    pub max_len: Option<f64>,
    /// Пропускать видео короче, секунды.
    #[serde(default = "default_min_video")]
    pub min_video_sec: f64,
    #[serde(default = "default_quality")]
    pub quality: u32,
    #[serde(default)]
    pub use_speech: bool,
    #[serde(default)]
    pub cookies_from_browser: Option<String>,
    /// Удалять скачанный исходник после нарезки (экономит диск).
    #[serde(default = "default_true")]
    pub delete_source: bool,
    /// Папка для результатов; пусто — `~/Videos/ViralCut2/Автопилот`.
    #[serde(default)]
    pub output_dir: Option<String>,
    /// Шаблон `ExportOptions` (JSON последнего ручного экспорта).
    #[serde(default)]
    pub template: Value,
}

fn default_true() -> bool {
    true
}
fn default_interval() -> u64 {
    15
}
fn default_top() -> usize {
    5
}
fn default_min_video() -> f64 {
    120.0
}
fn default_quality() -> u32 {
    1080
}

impl Default for AutopilotConfig {
    fn default() -> Self {
        serde_json::from_value(serde_json::json!({})).expect("defaults")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoRef {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    #[serde(default)]
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultItem {
    pub video: VideoRef,
    pub finished_at: u64,
    pub ok: bool,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub skipped: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChannelState {
    #[serde(default)]
    pub title: String,
    /// Уже известные id видео (новыми считаются только те, что появились позже).
    #[serde(default)]
    pub seen: Vec<String>,
    /// Первая проверка канала прошла: всё, что было до неё, не режем.
    #[serde(default)]
    pub baselined: bool,
    /// Twitch: VOD кандидат → длительность на прошлой проверке (ждём, пока стрим закончится).
    #[serde(default)]
    pub pending: HashMap<String, f64>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_check: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Persisted {
    config: AutopilotConfig,
    channels: HashMap<String, ChannelState>,
    queue: VecDeque<VideoRef>,
    results: Vec<ResultItem>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotStatus {
    pub config: AutopilotConfig,
    pub channels: HashMap<String, ChannelState>,
    pub queue: Vec<VideoRef>,
    pub results: Vec<ResultItem>,
    pub busy: bool,
    pub phase: String,
    pub message: String,
    pub percent: f64,
    pub current: Option<VideoRef>,
    pub last_check: Option<u64>,
    pub next_check: Option<u64>,
}

struct Runtime {
    data: Persisted,
    busy: bool,
    phase: String,
    message: String,
    percent: f64,
    current: Option<VideoRef>,
    last_check: Option<u64>,
    next_check: Option<u64>,
    check_now: bool,
}

static STATE: OnceLock<Mutex<Runtime>> = OnceLock::new();
static WORKER: OnceLock<()> = OnceLock::new();

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn state_path() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("ViralCut2").join("autopilot.json")
}

fn state() -> &'static Mutex<Runtime> {
    STATE.get_or_init(|| {
        let data: Persisted = std::fs::read(state_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Mutex::new(Runtime {
            data,
            busy: false,
            phase: "idle".into(),
            message: String::new(),
            percent: 0.0,
            current: None,
            last_check: None,
            next_check: None,
            check_now: false,
        })
    })
}

fn lock() -> std::sync::MutexGuard<'static, Runtime> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

fn save(data: &Persisted) {
    let path = state_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(data) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn set_progress(phase: &str, message: impl Into<String>, percent: f64) {
    let mut rt = lock();
    rt.phase = phase.to_string();
    rt.message = message.into();
    rt.percent = percent.clamp(0.0, 100.0);
}

/// Снимок состояния для интерфейса.
pub fn status() -> AutopilotStatus {
    ensure_worker();
    let rt = lock();
    AutopilotStatus {
        config: rt.data.config.clone(),
        channels: rt.data.channels.clone(),
        queue: rt.data.queue.iter().cloned().collect(),
        results: rt.data.results.clone(),
        busy: rt.busy,
        phase: rt.phase.clone(),
        message: rt.message.clone(),
        percent: rt.percent,
        current: rt.current.clone(),
        last_check: rt.last_check,
        next_check: rt.next_check,
    }
}

/// Сохраняет настройки; включение автопилота сразу запускает проверку.
pub fn set_config(mut config: AutopilotConfig) -> Result<AutopilotStatus, String> {
    config.interval_min = config.interval_min.clamp(5, 720);
    config.top = config.top.clamp(1, 30);
    for ch in &mut config.channels {
        ch.url = normalize_channel_url(&ch.url)?;
    }
    config.channels.dedup_by(|a, b| a.url == b.url);
    {
        let mut rt = lock();
        let was_enabled = rt.data.config.enabled;
        // Шаблон не затираем пустым: интерфейс мог ещё не делать ручной экспорт.
        if config.template.is_null() {
            config.template = rt.data.config.template.clone();
        }
        let urls: Vec<String> = config.channels.iter().map(|c| c.url.clone()).collect();
        rt.data.channels.retain(|url, _| urls.contains(url));
        rt.data.queue.retain(|v| urls.contains(&v.channel));
        rt.data.config = config;
        if rt.data.config.enabled && !was_enabled {
            rt.check_now = true;
        }
        save(&rt.data);
    }
    Ok(status())
}

pub fn check_now() {
    ensure_worker();
    lock().check_now = true;
}

pub fn clear_results() -> AutopilotStatus {
    {
        let mut rt = lock();
        rt.data.results.clear();
        save(&rt.data);
    }
    status()
}

/// Канал: `https://www.youtube.com/@name`, `/channel/UC…`, `/c/…`, `twitch.tv/login`.
pub fn normalize_channel_url(raw: &str) -> Result<String, String> {
    let s = raw.trim().trim_end_matches('/');
    if s.is_empty() {
        return Err("пустая ссылка на канал".into());
    }
    let with_scheme = if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://{s}")
    };
    let low = with_scheme.to_ascii_lowercase();
    if low.contains("twitch.tv/") {
        let login = with_scheme
            .split("twitch.tv/")
            .nth(1)
            .unwrap_or("")
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .to_string();
        if login.is_empty() || login.eq_ignore_ascii_case("videos") {
            return Err(format!("не понял ник Twitch в ссылке «{raw}»"));
        }
        return Ok(format!("https://www.twitch.tv/{}", login.to_ascii_lowercase()));
    }
    if low.contains("youtube.com/") {
        let tail = with_scheme.split("youtube.com/").nth(1).unwrap_or("");
        let mut parts = tail.split(['?', '#']).next().unwrap_or("").split('/');
        let first = parts.next().unwrap_or("");
        let base = if first.starts_with('@') {
            first.to_string()
        } else if matches!(first, "channel" | "c" | "user") {
            format!("{first}/{}", parts.next().unwrap_or(""))
        } else {
            return Err(format!("это ссылка не на канал YouTube: «{raw}»"));
        };
        if base.ends_with('/') || base.len() < 2 {
            return Err(format!("не понял канал в ссылке «{raw}»"));
        }
        return Ok(format!("https://www.youtube.com/{base}"));
    }
    if s.starts_with('@') {
        return Ok(format!("https://www.youtube.com/{s}"));
    }
    Err(format!("поддерживаются каналы YouTube и Twitch: «{raw}»"))
}

fn is_twitch(url: &str) -> bool {
    url.contains("twitch.tv/")
}

fn listing_url(channel: &str) -> String {
    if is_twitch(channel) {
        format!("{channel}/videos?filter=archives&sort=time")
    } else {
        // Вкладка «Видео»: без Shorts и прямых эфиров.
        format!("{channel}/videos")
    }
}

/// Последние видео канала через yt-dlp `--flat-playlist -J` (новые — первыми).
pub fn list_latest(channel: &str, cookies_from_browser: Option<&str>) -> Result<(String, Vec<VideoRef>), String> {
    let bin = ytdlp::resolve_bin()?;
    let mut cmd = std::process::Command::new(&bin);
    cmd.args(["--flat-playlist", "-J", "--no-warnings", "--playlist-end"])
        .arg(PLAYLIST_PEEK.to_string());
    if let Some(browser) = cookies_from_browser.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.args(["--cookies-from-browser", browser]);
    }
    cmd.arg(listing_url(channel));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("yt-dlp не запустился: {e}"))?;
    if !out.status.success() {
        return Err(ytdlp::classify_error(&String::from_utf8_lossy(&out.stderr)));
    }
    parse_listing(channel, &out.stdout)
}

fn parse_listing(channel: &str, json: &[u8]) -> Result<(String, Vec<VideoRef>), String> {
    let v: Value = serde_json::from_slice(json).map_err(|e| format!("yt-dlp вернул не JSON: {e}"))?;
    let title = v["channel"]
        .as_str()
        .or_else(|| v["uploader"].as_str())
        .or_else(|| v["title"].as_str())
        .unwrap_or(channel);
    // yt-dlp: «канал - Videos», «ник - Past Broadcasts sorted by Date».
    let title = title.split(" - ").next().unwrap_or(title).trim().to_string();
    let entries = v["entries"].as_array().cloned().unwrap_or_default();
    let mut videos = Vec::new();
    for e in entries {
        let Some(id) = e["id"].as_str().map(str::to_string) else { continue };
        let live = e["live_status"].as_str().unwrap_or("");
        if matches!(live, "is_live" | "is_upcoming") {
            continue;
        }
        let url = e["url"]
            .as_str()
            .filter(|u| u.starts_with("http"))
            .map(str::to_string)
            .unwrap_or_else(|| {
                if is_twitch(channel) {
                    format!("https://www.twitch.tv/videos/{}", id.trim_start_matches('v'))
                } else {
                    format!("https://www.youtube.com/watch?v={id}")
                }
            });
        if url.contains("/shorts/") {
            continue;
        }
        videos.push(VideoRef {
            id,
            url,
            title: e["title"].as_str().unwrap_or("Без названия").to_string(),
            channel: channel.to_string(),
            duration: e["duration"].as_f64(),
        });
    }
    Ok((title, videos))
}

/// Какие из найденных видео ставить в очередь (и обновлённое состояние канала).
pub fn pick_new(state: &mut ChannelState, videos: &[VideoRef], twitch: bool, min_video_sec: f64) -> Vec<VideoRef> {
    let mut fresh = Vec::new();
    if !state.baselined {
        // Первая проверка: запоминаем всё, что уже есть, и ничего не режем.
        state.seen = videos.iter().map(|v| v.id.clone()).collect();
        state.baselined = true;
        return fresh;
    }
    let mut still_pending = HashMap::new();
    for v in videos.iter().rev() {
        if state.seen.contains(&v.id) {
            continue;
        }
        if twitch {
            // Идущий стрим тоже лежит в архивах: режем, только когда длительность перестала расти.
            let dur = v.duration.unwrap_or(-1.0);
            match state.pending.get(&v.id) {
                Some(prev) if (prev - dur).abs() < 1.0 => {}
                _ => {
                    still_pending.insert(v.id.clone(), dur);
                    continue;
                }
            }
        }
        state.seen.push(v.id.clone());
        if v.duration.map(|d| d > 0.0 && d < min_video_sec).unwrap_or(false) {
            continue;
        }
        fresh.push(v.clone());
    }
    state.pending = still_pending;
    if state.seen.len() > MAX_SEEN_PER_CHANNEL {
        let cut = state.seen.len() - MAX_SEEN_PER_CHANNEL;
        state.seen.drain(..cut);
    }
    fresh
}

fn check_channels() {
    let (channels, cookies, min_video) = {
        let rt = lock();
        (
            rt.data.config.channels.clone(),
            rt.data.config.cookies_from_browser.clone(),
            rt.data.config.min_video_sec,
        )
    };
    let total = channels.iter().filter(|c| c.enabled).count().max(1);
    for (i, ch) in channels.iter().filter(|c| c.enabled).enumerate() {
        set_progress("check", format!("Проверяю каналы {}/{total}: {}", i + 1, ch.url), (i as f64 / total as f64) * 100.0);
        let res = list_latest(&ch.url, cookies.as_deref());
        let mut rt = lock();
        let mut cs = rt.data.channels.remove(&ch.url).unwrap_or_default();
        cs.last_check = Some(now());
        match res {
            Ok((title, videos)) => {
                cs.title = title;
                cs.last_error = if videos.is_empty() && is_twitch(&ch.url) {
                    Some("у канала нет публичных записей трансляций (VOD скрыты или удаляются)".into())
                } else {
                    None
                };
                let fresh = pick_new(&mut cs, &videos, is_twitch(&ch.url), min_video);
                for v in fresh {
                    if !rt.data.queue.iter().any(|q| q.id == v.id) {
                        rt.data.queue.push_back(v);
                    }
                }
            }
            Err(err) => cs.last_error = Some(err),
        }
        rt.data.channels.insert(ch.url.clone(), cs);
        save(&rt.data);
    }
    let mut rt = lock();
    rt.last_check = Some(now());
    rt.next_check = Some(now() + rt.data.config.interval_min * 60);
    rt.phase = "idle".into();
    rt.message.clear();
}

fn sanitize(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        let c = if ch.is_alphanumeric() || ch == '-' { ch } else { '_' };
        if c == '_' && out.ends_with('_') {
            continue;
        }
        out.push(c);
    }
    let t: String = out.trim_matches('_').chars().take(50).collect();
    if t.is_empty() { "video".into() } else { t }
}

fn output_root(config: &AutopilotConfig) -> PathBuf {
    match config.output_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => export::default_project_dir("Автопилот").unwrap_or_else(|_| std::env::temp_dir().join("ViralCut2-autopilot")),
    }
}

/// Собирает `ExportOptions` из шаблона ручного экспорта.
pub fn options_from_template(
    template: &Value,
    input: &Path,
    project: &str,
    moments: &[Moment],
    output_dir: &Path,
) -> Result<ExportOptions, String> {
    let mut v = if template.is_object() {
        template.clone()
    } else {
        serde_json::json!({ "format": "9:16", "composition": "blur" })
    };
    v["input"] = Value::from(input.to_string_lossy().into_owned());
    v["project"] = Value::from(project);
    v["moments"] = serde_json::to_value(moments).map_err(|e| e.to_string())?;
    v["outputDir"] = Value::from(output_dir.to_string_lossy().into_owned());
    v["clipSubs"] = serde_json::json!({});
    if let Some(subs) = v.get_mut("subs").and_then(|s| s.as_object_mut()) {
        subs.insert("srt".into(), Value::Null);
    }
    // Сплит вебки без области из шаблона нельзя — откатываемся к размытию.
    if v["composition"] == "webcam" && v["webcam"].is_null() {
        v["composition"] = Value::from("blur");
    }
    serde_json::from_value(v).map_err(|e| format!("шаблон экспорта не подходит: {e}"))
}

fn process(video: &VideoRef) -> ResultItem {
    let config = lock().data.config.clone();
    let mut item = ResultItem {
        video: video.clone(),
        finished_at: 0,
        ok: false,
        folder: None,
        files: Vec::new(),
        skipped: None,
        error: None,
    };
    let result = (|| -> Result<(), String> {
        let tc = Toolchain::discover()?;
        let dl_dir = ytdlp::default_download_dir().join("autopilot");
        let request = DownloadRequest {
            url: video.url.clone(),
            quality: config.quality.clamp(144, 2160),
            cookies: None,
            cookies_from_browser: config.cookies_from_browser.clone(),
            outdir: dl_dir,
        };
        let short_title: String = video.title.chars().take(40).collect();
        let mut dl_progress = |p: f64, _m: &str| set_progress("download", format!("Скачиваю «{short_title}»"), p);
        let downloaded = ytdlp::download(&tc, &request, &mut dl_progress)?;
        let path = PathBuf::from(&downloaded.path);
        let outcome = (|| -> Result<(), String> {
            let info = crate::media::probe(&tc, &path)?;
            if info.duration < config.min_video_sec {
                item.skipped = Some(format!("видео короче {:.0} с", config.min_video_sec));
                return Ok(());
            }
            let limits = match (config.min_len, config.max_len) {
                (Some(a), Some(b)) => MomentLimits::new(a, b)?,
                _ => MomentLimits::default(),
            };
            let lang = config
                .template
                .get("subs")
                .and_then(|s| s.get("lang"))
                .and_then(|l| l.as_str())
                .unwrap_or("auto")
                .to_string();
            let mut an_progress = |p: f64, m: &str| set_progress("analyze", format!("Ищу моменты · {m}"), p);
            let analysis = analyze::analyze_with_options(
                &tc, &path, limits, analyze::normalize_top(config.top), config.use_speech, &lang, &mut an_progress,
            )?;
            if analysis.moments.is_empty() {
                item.skipped = Some("не нашлось подходящих моментов".into());
                return Ok(());
            }
            let channel_title = lock()
                .data
                .channels
                .get(&video.channel)
                .map(|c| c.title.clone())
                .unwrap_or_else(|| video.channel.clone());
            let folder = output_root(&config)
                .join(sanitize(&channel_title))
                .join(sanitize(&video.title));
            let mut options = options_from_template(&config.template, &path, &sanitize(&video.title), &analysis.moments, &folder)?;
            if options.subs.enabled {
                let windows: Vec<(f64, f64)> = options.moments.iter().map(|m| (m.start, m.end)).collect();
                let mut tr_progress = |p: f64, m: &str| set_progress("transcribe", format!("Субтитры · {m}"), p);
                let tr = crate::subs::transcribe_with_options(&tc, &path, &options.subs.lang, Some(&windows), false, &mut tr_progress)?;
                options.subs.srt = Some(tr.srt_path);
            }
            let mut ex_progress = |t: export::ExportTick| {
                let overall = (t.completed as f64 + t.clip_percent / 100.0) / t.total.max(1) as f64 * 100.0;
                set_progress("export", format!("Режу клип {} из {}", t.completed + 1, t.total), overall);
            };
            let res = export::export(&tc, &options, &mut ex_progress)?;
            item.folder = Some(res.folder);
            item.files = res.files.into_iter().map(|f| f.path).collect();
            Ok(())
        })();
        if config.delete_source {
            let _ = std::fs::remove_file(&path);
        }
        outcome
    })();
    item.finished_at = now();
    match result {
        Ok(()) => item.ok = item.skipped.is_none(),
        Err(e) => item.error = Some(e),
    }
    item
}

fn ensure_worker() {
    WORKER.get_or_init(|| {
        let _ = std::thread::Builder::new().name("viralcut2-autopilot".into()).spawn(worker_loop);
    });
}

fn worker_loop() {
    loop {
        std::thread::sleep(Duration::from_secs(3));
        let (enabled, due) = {
            let mut rt = lock();
            let enabled = rt.data.config.enabled && !rt.data.config.channels.is_empty();
            let due = rt.check_now || rt.next_check.map(|t| now() >= t).unwrap_or(true);
            if enabled && due {
                rt.check_now = false;
                rt.busy = true;
            }
            (enabled, due)
        };
        if !enabled {
            continue;
        }
        if due {
            check_channels();
            lock().busy = false;
        }
        let next = {
            let mut rt = lock();
            if !rt.data.config.enabled {
                None
            } else {
                let v = rt.data.queue.front().cloned();
                if v.is_some() {
                    rt.busy = true;
                    rt.current = v.clone();
                }
                v
            }
        };
        if let Some(video) = next {
            let item = process(&video);
            let mut rt = lock();
            rt.data.queue.retain(|q| q.id != video.id);
            rt.data.results.insert(0, item);
            rt.data.results.truncate(MAX_RESULTS);
            rt.current = None;
            rt.busy = false;
            rt.phase = "idle".into();
            rt.message.clear();
            rt.percent = 0.0;
            save(&rt.data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(id: &str, dur: Option<f64>) -> VideoRef {
        VideoRef { id: id.into(), url: format!("https://x/{id}"), title: id.into(), channel: "c".into(), duration: dur }
    }

    #[test]
    fn channel_urls_are_normalized() {
        assert_eq!(normalize_channel_url("youtube.com/@Paradeevich/videos").unwrap(), "https://www.youtube.com/@Paradeevich");
        assert_eq!(normalize_channel_url("@paradeevich").unwrap(), "https://www.youtube.com/@paradeevich");
        assert_eq!(
            normalize_channel_url("https://www.youtube.com/channel/UCabc123/featured").unwrap(),
            "https://www.youtube.com/channel/UCabc123"
        );
        assert_eq!(normalize_channel_url("https://twitch.tv/Paradeevich").unwrap(), "https://www.twitch.tv/paradeevich");
        assert!(normalize_channel_url("https://www.youtube.com/watch?v=xyz").is_err());
        assert!(normalize_channel_url("https://vk.com/abc").is_err());
    }

    #[test]
    fn first_check_only_remembers_existing_videos() {
        let mut st = ChannelState::default();
        assert!(pick_new(&mut st, &[v("a", Some(600.0)), v("b", Some(600.0))], false, 120.0).is_empty());
        assert!(st.baselined);
        let fresh = pick_new(&mut st, &[v("c", Some(900.0)), v("short", Some(50.0)), v("a", Some(600.0))], false, 120.0);
        assert_eq!(fresh.len(), 1, "новое длинное видео в очередь, Shorts-короткое пропущено");
        assert_eq!(fresh[0].id, "c");
        assert!(pick_new(&mut st, &[v("c", Some(900.0))], false, 120.0).is_empty(), "повторно не режем");
    }

    #[test]
    fn twitch_waits_until_stream_finished() {
        let mut st = ChannelState { baselined: true, ..Default::default() };
        assert!(pick_new(&mut st, &[v("v1", Some(3600.0))], true, 120.0).is_empty(), "первое появление — ждём");
        assert!(pick_new(&mut st, &[v("v1", Some(5400.0))], true, 120.0).is_empty(), "длительность растёт — стрим идёт");
        let fresh = pick_new(&mut st, &[v("v1", Some(5400.0))], true, 120.0);
        assert_eq!(fresh.len(), 1, "длительность стабильна — режем");
    }

    #[test]
    fn listing_skips_live_and_shorts() {
        let json = r#"{"channel":"Paradeevich","entries":[
            {"id":"aaa","title":"Новый ролик","duration":1200.0},
            {"id":"bbb","title":"Эфир","live_status":"is_live"},
            {"id":"ccc","title":"Шортс","url":"https://www.youtube.com/shorts/ccc"}
        ]}"#;
        let (title, vids) = parse_listing("https://www.youtube.com/@p", json.as_bytes()).unwrap();
        assert_eq!(title, "Paradeevich");
        assert_eq!(vids.len(), 1);
        assert_eq!(vids[0].url, "https://www.youtube.com/watch?v=aaa");
    }

    #[test]
    fn template_becomes_export_options() {
        let tpl = serde_json::json!({"format": "9:16", "composition": "webcam", "subs": {"enabled": false, "srt": "/old.srt"}});
        let m = vec![Moment {
            id: 1, start: 10.0, end: 40.0, duration: 30.0, score: 90, loudness: -20.0,
            speech_ratio: 0.8, basis: "speech".into(), hook: None, reason: None,
        }];
        let opts = options_from_template(&tpl, Path::new("/in.mp4"), "proj", &m, Path::new("/out")).unwrap();
        assert_eq!(opts.input, "/in.mp4");
        assert_eq!(opts.moments.len(), 1);
        assert_eq!(opts.composition, "blur", "без области вебки — откат к размытию");
        assert!(opts.subs.srt.is_none());
        let empty = options_from_template(&Value::Null, Path::new("/in.mp4"), "p", &m, Path::new("/o")).unwrap();
        assert_eq!(empty.format, "9:16");
    }
}
