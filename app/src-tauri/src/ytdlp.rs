//! Скачивание по ссылке через yt-dlp.
//!
//! Бинарник ищем по правилам: env `VIRALCUT2_YTDLP` → бандл
//! `Contents/Resources/yt-dlp` → dev-путь `.tools/bin/yt-dlp` → cwd.
//! ffmpeg отдаём yt-dlp через `--ffmpeg-location`, иначе он не склеит
//! видео и звук и оставит два файла (проверено на этой машине).
//!
//! Прогресс yt-dlp печатает только с `--progress` (без TTY молчит) —
//! строки вида `[download]  42.3%` разбираем и отдаём в интерфейс.

use crate::ffmpeg::Toolchain;
use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub url: String,
    pub quality: u32,
    pub cookies: Option<PathBuf>,
    /// Браузер, откуда взять cookies: chrome, safari, firefox, edge, brave, chromium, opera, vivaldi.
    pub cookies_from_browser: Option<String>,
    pub outdir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub path: String,
    pub size_bytes: u64,
    pub title: String,
    pub quality: u32,
}

pub fn validate_quality(quality: u32) -> Result<u32, String> {
    if (144..=2160).contains(&quality) {
        Ok(quality)
    } else {
        Err(format!(
            "качество должно быть от 144 до 2160 (обычно 1080, 720 или 480), получено {quality}"
        ))
    }
}

pub fn validate_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("вставьте ссылку на видео".to_string());
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("ссылка должна начинаться с http:// или https://".to_string());
    }
    Ok(trimmed.to_string())
}

/// Папка для скачивания. Если Movies недоступна (песочница, права, TCC),
/// берём Downloads, затем временную — но никогда не молчим об этом.
pub fn default_download_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    ensure_writable(home.join("Movies").join("ViralCut2").join("Скачанное"))
        .or_else(|| ensure_writable(home.join("Downloads").join("ViralCut2").join("Скачанное")))
        .unwrap_or_else(|| std::env::temp_dir().join("ViralCut2").join("Скачанное"))
}

/// Создаёт папку и проверяет запись настоящим файлом: create_dir_all мало.
pub fn ensure_writable(dir: PathBuf) -> Option<PathBuf> {
    fs::create_dir_all(&dir).ok()?;
    let probe = dir.join(".vc-write-test");
    match fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Some(dir)
        }
        Err(_) => None,
    }
}

/// Разбор строки прогресса: `[download]  42.3% of ...` → 42.3.
pub fn parse_progress(line: &str) -> Option<f64> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with("[download]") {
        return None;
    }
    let rest = trimmed["[download]".len()..].trim_start();
    let number: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
        .collect();
    if number.is_empty() {
        return None;
    }
    number
        .parse::<f64>()
        .ok()
        .map(|value| value.clamp(0.0, 100.0))
}

/// Счётчик прогресса: склеивает два потока (видео, звук) в один процент.
#[derive(Debug)]
pub struct ProgressTracker {
    last_percent: f64,
    streams: u32,
    monotonic: f64,
    /// Сколько потоков качает yt-dlp: 2 для `bestvideo+bestaudio`, 1 для `best`.
    expected_streams: u32,
}

impl Default for ProgressTracker {
    fn default() -> Self {
        Self {
            last_percent: 0.0,
            streams: 0,
            monotonic: 0.0,
            expected_streams: 2,
        }
    }
}

impl ProgressTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Уточняет число потоков из строки yt-dlp `Downloading N format(s)`.
    /// Без этого одиночный `best` навсегда застревал на 47,5 %.
    pub fn set_expected_streams(&mut self, count: u32) {
        self.expected_streams = count.clamp(1, 3);
    }

    /// Возвращает общий прогресс 0–95: 100 оставляем на склейку и проверку.
    pub fn feed(&mut self, line: &str) -> Option<f64> {
        let percent = parse_progress(line)?;
        if percent + 5.0 < self.last_percent {
            // Начался следующий поток: видео скачано, пошёл звук.
            self.streams += 1;
        }
        self.last_percent = percent;

        let total_streams = self.expected_streams.max(1) as f64;
        let done_streams = self.streams.min(self.expected_streams.saturating_sub(1)) as f64;
        let overall = ((done_streams + percent / 100.0) / total_streams * 95.0).min(95.0);
        if overall > self.monotonic {
            self.monotonic = overall;
        }
        Some(self.monotonic)
    }

    pub fn mark_merging(&mut self) -> f64 {
        self.monotonic = self.monotonic.max(96.0);
        self.monotonic
    }
}

fn parse_stream_count(line: &str) -> Option<u32> {
    let before = &line[..line.find("format(s)")?];
    before
        .split_whitespace()
        .rev()
        .find_map(|part| part.trim_matches(|ch: char| !ch.is_ascii_digit()).parse::<u32>().ok())
        .map(|count| count.clamp(1, 3))
}

pub fn resolve_bin() -> Result<PathBuf, String> {
    let mut tried: Vec<PathBuf> = Vec::new();
    if let Some(raw) = std::env::var_os("VIRALCUT2_YTDLP") {
        let path = PathBuf::from(raw);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "VIRALCUT2_YTDLP указывает на несуществующий файл: {}",
            path.display()
        ));
    }

    let bin = if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };

    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !out.contains(&path) {
            tried.push(path.clone());
            out.push(path);
        }
    };

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            push(dir.join("../Resources").join(bin));
            push(dir.join("Resources").join(bin));
            push(dir.join(bin));
            let mut current = Some(dir);
            for _ in 0..10 {
                if let Some(node) = current {
                    push(node.join("app/src-tauri/resources").join(bin));
                    push(node.join("resources").join(bin));
                    push(node.join("tools/bin").join(bin));
                    push(node.join(".tools/bin").join(bin));
                    current = node.parent();
                } else {
                    break;
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        push(cwd.join("app/src-tauri/resources").join(bin));
        push(cwd.join("tools/bin").join(bin));
        push(cwd.join(".tools/bin").join(bin));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }

    for candidate in &out {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    Err(format!(
        "yt-dlp не найден. Задайте VIRALCUT2_YTDLP или положите бинарник в .tools/bin.\nПроверены пути:\n{}",
        tried
            .iter()
            .map(|p| format!("  {}", p.display()))
            .collect::<Vec<_>>()
            .join("\n")
    ))
}

/// WKWebView на Apple Silicon не играет AV1/VP9, поэтому качаем H.264/AAC:
/// такой файл сразу показывается в предпросмотре и быстро рендерится.
fn format_selector(quality: u32) -> String {
    format!(
        "bestvideo[height<=?{quality}][vcodec^=avc1]+bestaudio[acodec^=mp4a]/\
         bestvideo[height<=?{quality}][vcodec^=avc1]+bestaudio/\
         best[height<=?{quality}][vcodec^=avc1]/best[height<=?{quality}]/best"
    )
}

/// Понятный текст вместо кода возврата yt-dlp.
pub fn classify_error(stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("unable to open for writing") || lower.contains("operation not permitted") {
        return "Нет прав на запись в папку загрузки. Приложение запущено в ограниченной среде — откройте его из Finder или выберите другую папку.".to_string();
    }
    if lower.contains("sign in to confirm") || lower.contains("cookies") || lower.contains("login") {
        return "Площадка требует входа: укажите cookies.txt (кнопка «Cookies.txt…») и повторите."
            .to_string();
    }
    if lower.contains("http error 403") || lower.contains("403: forbidden") {
        return "Площадка вернула 403 Forbidden: нужен вход или файл cookies.".to_string();
    }
    if lower.contains("http error 429") {
        return "Площадка ограничила запросы (429). Подождите и повторите.".to_string();
    }
    if lower.contains("private video") || lower.contains("video unavailable") {
        return "Видео недоступно: удалено, приватное или с региональной блокировкой.".to_string();
    }
    if lower.contains("unsupported url") {
        return "Ссылка не поддерживается: нужна страница видео, не плейлист и не профиль."
            .to_string();
    }
    if lower.contains("age-restricted") || lower.contains("confirm your age") {
        return "Видео с возрастным ограничением: без cookies.txt не скачать.".to_string();
    }
    if lower.contains("no space left") {
        return "На диске нет места для скачивания.".to_string();
    }
    let tail: Vec<&str> = stderr
        .lines()
        .filter(|line| !line.trim().is_empty())
        .rev()
        .take(4)
        .collect();
    if tail.is_empty() {
        "yt-dlp завершился с ошибкой без пояснений".to_string()
    } else {
        format!("yt-dlp: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" / "))
    }
}

/// Скачивает видео и возвращает путь к готовому mp4.

/// Deno нужен yt-dlp, чтобы решать JS-задачи YouTube (n-sig). Без него
/// площадка отдаёт урезанный список форматов.
pub fn resolve_deno() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("VIRALCUT2_DENO") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let candidates = [
        exe_dir.join("deno"),
        exe_dir.join("../Resources/deno"),
        PathBuf::from(".tools/bin/deno"),
        PathBuf::from("../../.tools/bin/deno"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// После «Стоп» убираем недокачанные куски: .part/.ytdl и свежие медиафайлы,
/// появившиеся в папке за время этой загрузки. Иначе на диске остаётся мусор.
fn cleanup_partial(outdir: &Path, started: Instant) -> usize {
    let Ok(entries) = fs::read_dir(outdir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let is_partial = name.ends_with(".part") || name.ends_with(".ytdl");
        let fresh = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(|time| time >= started_file_time(started))
            .unwrap_or(false);
        let is_media = [".mp4", ".mkv", ".webm", ".m4a", ".mov", ".ts"]
            .iter()
            .any(|ext| name.ends_with(ext));
        if is_partial || (fresh && is_media) {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn started_file_time(started: Instant) -> SystemTime {
    let elapsed = started.elapsed();
    SystemTime::now()
        .checked_sub(elapsed)
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

pub fn download(
    tc: &Toolchain,
    request: &DownloadRequest,
    progress: &mut dyn FnMut(f64, &str),
) -> Result<DownloadResult, String> {
    let url = validate_url(&request.url)?;
    let quality = validate_quality(request.quality)?;
    let bin = resolve_bin()?;

    fs::create_dir_all(&request.outdir).map_err(|e| {
        format!(
            "не удалось создать папку для скачивания {}: {e}",
            request.outdir.display()
        )
    })?;

    let ffmpeg_dir = tc
        .ffmpeg
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let template = request
        .outdir
        .join("%(title).80s [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--no-playlist".into(),
        "--newline".into(),
        "--no-color".into(),
        "--no-part".into(),
        "--progress".into(),
        "--progress-template".into(),
        "download:[download] %(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s".into(),
        "--ffmpeg-location".into(),
        ffmpeg_dir.to_string_lossy().into_owned(),
        "-f".into(),
        format_selector(quality),
        "--merge-output-format".into(),
        "mp4".into(),
        "-o".into(),
        template,
        "--print".into(),
        "after_move:filepath".into(),
    ];
    if let Some(deno) = resolve_deno() {
        args.push("--js-runtimes".into());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }
    if let Some(browser) = &request.cookies_from_browser {
        let b = browser.trim().to_lowercase();
        const ALLOWED: [&str; 8] = ["chrome", "safari", "firefox", "edge", "brave", "chromium", "opera", "vivaldi"];
        if !ALLOWED.contains(&b.as_str()) {
            return Err(format!(
                "неизвестный браузер «{}». Доступно: {}",
                browser,
                ALLOWED.join(", ")
            ));
        }
        args.push("--cookies-from-browser".into());
        args.push(b);
    } else if let Some(cookies) = &request.cookies {
        /* Файл могли удалить после выбора в настройках: не валим скачивание,
           просто идём без cookies — площадка сама скажет, если вход обязателен. */
        if cookies.is_file() {
            args.push("--cookies".into());
            args.push(cookies.to_string_lossy().into_owned());
        } else {
            eprintln!("yt-dlp: файл cookies не найден, качаю без него: {}", cookies.display());
        }
    }
    args.push(url.clone());

    progress(0.0, "Подключаюсь к источнику…");
    let started = Instant::now();
    let mut child = crate::resources::command(&bin, tc.limits)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("не удалось запустить yt-dlp ({}): {e}", bin.display()))?;

    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "yt-dlp не отдал поток ошибок".to_string())?;
    // With --print yt-dlp can send progress to stderr and the final path to stdout.
    // Drain both pipes concurrently so progress is delivered before the process exits.
    let stdout = child.stdout.take().ok_or("yt-dlp не отдал поток вывода")?;
    let (sender, lines) = std::sync::mpsc::sync_channel(64);
    let errors = sender.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if errors.send((true, line)).is_err() { break; }
        }
    });
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if sender.send((false, line)).is_err() { break; }
        }
    });

    let mut tracker = ProgressTracker::new();
    let mut reported_path = None;
    let mut err = String::new();
    for (is_error_stream, line) in lines {
        if crate::ffmpeg::cancel_requested() {
            let _ = child.kill();
            let _ = child.wait();
            let removed = cleanup_partial(&request.outdir, started);
            return Err(if removed > 0 {
                format!("скачивание остановлено, удалено файлов: {removed}")
            } else {
                "скачивание остановлено".to_string()
            });
        }
        if let Some(count) = parse_stream_count(&line) {
            tracker.set_expected_streams(count);
        }
        if line.starts_with("[download]") {
            let percent = tracker.feed(&line).unwrap_or(tracker.monotonic);
            let mut fields = line.split('|').skip(1);
            let downloaded = fields.next().and_then(|s| s.parse::<u64>().ok());
            let total = fields.next().and_then(|s| s.parse::<u64>().ok());
            let message = match (downloaded, total) {
                (Some(done), Some(total)) => format!("Получено {:.1} из {:.1} МБ", done as f64 / 1e6, total as f64 / 1e6),
                (Some(done), None) => format!("Получено {:.1} МБ", done as f64 / 1e6),
                _ => "Скачиваю по ссылке…".to_string(),
            };
            progress(percent, &message);
        } else if line.starts_with("[Merger]") || line.starts_with("[FixupM3u8]") {
            progress(tracker.mark_merging(), "Склеиваю видео и звук…");
        } else if is_error_stream {
            err.push_str(&line);
            err.push('\n');
        } else if !line.trim().is_empty() && !line.starts_with('[') {
            let path = PathBuf::from(line.trim());
            if path.is_file() { reported_path = Some(path); }
        }
    }
    let status = child.wait().map_err(|e| format!("не удалось дождаться yt-dlp: {e}"))?;
    if !status.success() {
        return Err(classify_error(&err));
    }

    progress(97.0, "Проверяю скачанный файл…");
    let path = match reported_path.filter(|path| path.is_file()) {
        Some(path) => path,
        None => newest_media(&request.outdir, started)
            .ok_or_else(|| "yt-dlp не сообщил путь к файлу, и в папке нет нового видео".to_string())?,
    };

    let size_bytes = fs::metadata(&path)
        .map(|meta| meta.len())
        .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
    if size_bytes < 10_000 {
        return Err(format!(
            "скачанный файл подозрительно мал ({} Б): {}",
            size_bytes,
            path.display()
        ));
    }

    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| url.clone());

    progress(100.0, "Скачивание готово");
    Ok(DownloadResult {
        path: path.to_string_lossy().into_owned(),
        size_bytes,
        title,
        quality,
    })
}

fn newest_media(dir: &Path, since: Instant) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let is_video = path
            .extension()
            .map(|ext| {
                let ext = ext.to_string_lossy().to_lowercase();
                matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "mov")
            })
            .unwrap_or(false);
        if !is_video {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(UNIX_EPOCH);
        if since.elapsed().as_secs() > 3 {
            // Файл мог быть перезаписан поверх существующего — тогда mtime старый.
            if let Ok(age) = SystemTime::now().duration_since(modified) {
                if age.as_secs() > 6 * 3600 {
                    continue;
                }
            }
        }
        if best.as_ref().map_or(true, |(time, _)| modified > *time) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_removes_only_partial_and_fresh_files() {
        let dir = std::env::temp_dir().join(format!("vc-cleanup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("video.mp4.part");
        let ytdl = dir.join("video.mp4.ytdl");
        let fresh = dir.join("video.mp4");
        let old = dir.join("старое-видео.mp4");
        for path in [&part, &ytdl, &fresh] {
            std::fs::write(path, b"x").unwrap();
        }
        std::fs::write(&old, b"x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        // «старый» файл должен быть явно старше старта загрузки
        let started = Instant::now();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(&fresh, b"y").unwrap();

        let removed = cleanup_partial(&dir, started);
        assert!(!part.exists(), ".part удаляется всегда");
        assert!(old.exists(), "старые файлы не трогаем");
        assert_eq!(removed, 3, "part + ytdl + свежий медиафайл");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_download_progress_lines() {
        assert_eq!(
            parse_progress("[download]  42.3% of  ~ 12.34MiB at 1.20MiB/s ETA 00:08"),
            Some(42.3)
        );
        assert_eq!(
            parse_progress("[download] 100% of  9.42MiB in 00:10"),
            Some(100.0)
        );
        assert_eq!(parse_progress("[download]   0.0% of 9.42MiB"), Some(0.0));
        assert_eq!(parse_progress("[info] Downloading 1 format(s): 137+140"), None);
        assert_eq!(parse_progress("WARNING: something"), None);
    }

    #[test]
    fn mock_flow_is_monotonic_across_two_streams() {
        let mut tracker = ProgressTracker::new();
        let lines = [
            "[download]   0.0% of    9.42MiB at  1.00MiB/s ETA 00:09",
            "[download]  50.0% of    9.42MiB at  2.00MiB/s ETA 00:04",
            "[download] 100.0% of    9.42MiB in 00:05",
            "[download]   0.0% of    1.20MiB at  3.00MiB/s ETA 00:01",
            "[download]  50.0% of    1.20MiB at  3.00MiB/s ETA 00:00",
            "[download] 100.0% of    1.20MiB in 00:01",
        ];
        let mut seen: Vec<f64> = Vec::new();
        for line in lines {
            if let Some(percent) = tracker.feed(line) {
                seen.push(percent);
            }
        }
        assert!(!seen.is_empty());
        for pair in seen.windows(2) {
            assert!(pair[1] >= pair[0] - 0.001, "прогресс откатился: {seen:?}");
        }
        assert!(seen.last().copied().unwrap() <= 95.0);
        assert_eq!(tracker.mark_merging(), 96.0);
    }

    #[test]
    fn single_stream_progress_reaches_ninety_five() {
        let mut tracker = ProgressTracker::new();
        assert_eq!(parse_stream_count("[info] Downloading 1 format(s): 18"), Some(1));
        assert_eq!(parse_stream_count("[info] Downloading 2 format(s): 137+140"), Some(2));
        tracker.set_expected_streams(1);
        let lines = [
            "[download]   0.0% of    9.42MiB at  1.00MiB/s ETA 00:09",
            "[download]  50.0% of    9.42MiB at  2.00MiB/s ETA 00:04",
            "[download] 100.0% of    9.42MiB in 00:05",
        ];
        let mut last = 0.0;
        for line in lines {
            last = tracker.feed(line).unwrap_or(last);
        }
        assert!((last - 95.0).abs() < 0.001, "одиночный поток: {last}");
    }

    #[test]
    fn quality_and_url_are_validated() {
        assert!(validate_quality(720).is_ok());
        assert!(validate_quality(0).is_err());
        assert!(validate_url("https://youtu.be/x").is_ok());
        assert!(validate_url("youtu.be/x").is_err());
        assert!(validate_url("  ").is_err());
    }

    #[test]
    fn platform_errors_become_human_text() {
        let login = classify_error("ERROR: Sign in to confirm your age. Use --cookies");
        assert!(login.contains("cookies"), "{login}");
        let forbidden = classify_error("ERROR: HTTP Error 403: Forbidden");
        assert!(forbidden.contains("403"), "{forbidden}");
        let private = classify_error("ERROR: Private video. Sign in");
        assert!(private.to_lowercase().contains("недоступно"), "{private}");
        let unknown = classify_error("ERROR: something odd happened");
        assert!(unknown.contains("something odd"), "{unknown}");
    }

    #[test]
    fn selector_mentions_quality() {
        let selector = format_selector(720);
        assert!(selector.contains("height<=?720"));
    }
}
