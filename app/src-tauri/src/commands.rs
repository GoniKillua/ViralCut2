//! Команды Tauri, которые вызывает интерфейс.
//!
//! Тяжёлая работа (анализ, экспорт, скачивание, распознавание) идёт в фоновом
//! потоке, а интерфейс опрашивает `job_status`. Так прогресс виден по-настоящему,
//! а IPC остаётся коротким: push-сообщения из команды в этом WebView оказались
//! ненадёжными.

pub mod catalog;
pub mod preview;

use crate::analyze::{self, Analysis};
pub use catalog::{BuiltinLibraryItem, BuiltinMusicItem, CacheStats};
pub use preview::PreviewMedia;
use crate::duration::{self, LengthPreset, MomentLimits};
use crate::export::{self, ExportOptions, ExportResult, ExportTick};
use crate::ffmpeg::{ensure_file, Toolchain};
use crate::media::{self, MediaInfo};
use crate::platform;
use crate::resources::{self, ResourceLimit, SystemStats};
use crate::subs::{self, Transcript};
use crate::ytdlp::{self, DownloadRequest};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedMedia {
    pub path: String,
    pub info: MediaInfo,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSnapshot {
    pub path: String,
    pub size_bytes: u64,
    pub title: String,
    pub quality: u32,
    pub info: MediaInfo,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSnapshot {
    pub phase: String,
    pub message: String,
    pub percent: f64,
    pub done: bool,
    pub error: Option<String>,
    pub analysis: Option<Analysis>,
    pub export: Option<ExportResult>,
    pub download: Option<DownloadSnapshot>,
    pub subs: Option<Transcript>,
    /// Прогресс текущего клипа пачки: экран экспорта рисует по нему отдельные
    /// полоски, не выводя их из общего процента.
    pub clip_percent: Option<f64>,
    pub clip_index: Option<usize>,
    pub clip_total: Option<usize>,
}

#[derive(Debug, Clone)]
struct Job {
    phase: String,
    message: String,
    percent: f64,
    done: bool,
    error: Option<String>,
    analysis: Option<Analysis>,
    export: Option<ExportResult>,
    download: Option<DownloadSnapshot>,
    subs: Option<Transcript>,
    clip_percent: Option<f64>,
    clip_index: Option<usize>,
    clip_total: Option<usize>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);

/// Идёт ли задача, запущенная из интерфейса (для Telegram-бота).
pub fn gui_busy() -> bool {
    JOB.lock()
        .ok()
        .is_some_and(|slot| slot.as_ref().is_some_and(|job| !job.done))
}

/// Текст текущей задачи интерфейса, если она идёт.
pub fn gui_job_message() -> Option<String> {
    let slot = JOB.lock().ok()?;
    slot.as_ref()
        .filter(|job| !job.done)
        .map(|job| format!("{} · {:.0}%", job.message, job.percent))
}

fn begin_job(phase: &str, message: &str) -> Result<(), String> {
    if crate::bot::is_busy() {
        return Err("Сейчас работает Telegram-бот — дождитесь окончания (или /cancel в боте)".into());
    }
    crate::ffmpeg::clear_cancel();
    let mut slot = JOB.lock().map_err(|_| "Статус задачи недоступен")?;
    if slot.as_ref().is_some_and(|job| !job.done) {
        return Err("Дождитесь завершения текущей операции".into());
    }
    *slot = Some(Job {
        phase: phase.to_string(),
        message: message.to_string(),
        percent: 0.0,
        done: false,
        error: None,
        analysis: None,
        export: None,
        download: None,
        subs: None,
        clip_percent: None,
        clip_index: None,
        clip_total: None,
    });
    Ok(())
}

fn update_job(phase: &str, message: String, percent: f64) {
    if let Ok(mut slot) = JOB.lock() {
        if let Some(job) = slot.as_mut() {
            if job.done {
                return;
            }
            job.phase = phase.to_string();
            job.message = message;
            job.percent = (percent.clamp(0.0, 99.9) * 10.0).round() / 10.0;
        }
    }
}

fn update_job_clip(
    phase: &str,
    message: String,
    percent: f64,
    completed: usize,
    total: usize,
    clip_percent: f64,
) {
    if let Ok(mut slot) = JOB.lock() {
        if let Some(job) = slot.as_mut() {
            if job.done {
                return;
            }
            job.phase = phase.to_string();
            job.message = message;
            job.percent = (percent.clamp(0.0, 99.9) * 10.0).round() / 10.0;
            job.clip_percent = Some((clip_percent.clamp(0.0, 100.0) * 10.0).round() / 10.0);
            job.clip_index = Some(completed);
            job.clip_total = Some(total);
        }
    }
}

fn finish_analysis(result: Result<Analysis, String>) {
    if let Ok(mut slot) = JOB.lock() {
        if let Some(job) = slot.as_mut() {
            job.done = true;
            match result {
                Ok(analysis) => {
                    job.phase = "done".to_string();
                    job.percent = 100.0;
                    job.message = format!(
                        "Анализ готов: найдено {}, показано {}",
                        analysis.found, analysis.returned
                    );
                    job.analysis = Some(analysis);
                }
                Err(err) => {
                    job.phase = "error".to_string();
                    job.message = format!("Анализ не удался: {err}");
                    job.error = Some(err);
                }
            }
        }
    }
}

fn finish_export(result: Result<ExportResult, String>) {
    if let Ok(mut slot) = JOB.lock() {
        if let Some(job) = slot.as_mut() {
            job.done = true;
            match result {
                Ok(export) => {
                    job.phase = "done".to_string();
                    job.percent = 100.0;
                    job.message = format!("Готово: {} клипов", export.files.len());
                    job.export = Some(export);
                }
                Err(err) => {
                    job.phase = "error".to_string();
                    job.message = format!("Экспорт не удался: {err}");
                    job.error = Some(err);
                }
            }
        }
    }
}

fn finish_download(result: Result<DownloadSnapshot, String>) {
    if let Ok(mut slot) = JOB.lock() {
        if let Some(job) = slot.as_mut() {
            job.done = true;
            match result {
                Ok(download) => {
                    job.phase = "done".to_string();
                    job.percent = 100.0;
                    job.message = format!("Скачано: {}", download.title);
                    job.download = Some(download);
                }
                Err(err) => {
                    job.phase = "error".to_string();
                    job.message = format!("Скачивание не удалось: {err}");
                    job.error = Some(err);
                }
            }
        }
    }
}

fn finish_transcribe(result: Result<Transcript, String>) {
    if let Ok(mut slot) = JOB.lock() {
        if let Some(job) = slot.as_mut() {
            job.done = true;
            match result {
                Ok(transcript) => {
                    job.phase = "done".to_string();
                    job.percent = 100.0;
                    job.message = format!("Распознано реплик: {}", transcript.segments);
                    job.subs = Some(transcript);
                }
                Err(err) => {
                    job.phase = "error".to_string();
                    job.message = format!("Распознавание не удалось: {err}");
                    job.error = Some(err);
                }
            }
        }
    }
}

/// Кнопка «Выбрать файл». Диалог живёт на главном потоке, команда — асинхронная.
#[tauri::command]
pub async fn pick_source(app: AppHandle) -> Result<Option<PickedMedia>, String> {
    let Some(path) = dialog_pick(app, video_filters(), "Выберите файл").await? else {
        return Ok(None);
    };
    let toolchain = Toolchain::discover()?;
    let info = media::probe(&toolchain, &path)?;
    Ok(Some(PickedMedia {
        path: path.to_string_lossy().into_owned(),
        info,
    }))
}

/// Второе видео — опционально. Проверка существования будет в экспорте.
#[tauri::command]
pub async fn pick_second(app: AppHandle) -> Result<Option<String>, String> {
    Ok(
        dialog_pick(app, video_filters(), "Второе видео")
            .await?
            .map(|path| path.to_string_lossy().into_owned()),
    )
}

/// Несколько вторых видео сразу — чтобы пополнить библиотеку за один раз.
#[tauri::command]
pub async fn pick_seconds(app: AppHandle) -> Result<Vec<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app.dialog().file().set_title("Вторые видео");
        for (name, extensions) in video_filters() {
            let refs: Vec<&str> = extensions.iter().map(String::as_str).collect();
            builder = builder.add_filter(&name, &refs);
        }
        builder.blocking_pick_files()
    })
    .await
    .map_err(|e| format!("диалог не открылся: {e}"))?;

    Ok(picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|file| {
            file.into_path()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .collect())
}

/// Баннер — только PNG (у него должна быть альфа).
#[tauri::command]
pub async fn pick_banner(app: AppHandle) -> Result<Option<String>, String> {
    let filters = vec![("PNG с прозрачностью".to_string(), vec!["png".to_string()])];
    Ok(
        dialog_pick(app, filters, "PNG-баннер с прозрачностью")
            .await?
            .map(|path| path.to_string_lossy().into_owned()),
    )
}

/// Cookies.txt для площадок, которым нужен вход.
#[tauri::command]
pub async fn pick_cookies(app: AppHandle) -> Result<Option<String>, String> {
    let filters = vec![(
        "Cookies".to_string(),
        vec!["txt".to_string(), "json".to_string()],
    )];
    Ok(
        dialog_pick(app, filters, "Файл cookies.txt")
            .await?
            .map(|path| path.to_string_lossy().into_owned()),
    )
}

/// Выбор папки сохранения готовых клипов.
#[tauri::command]
pub async fn pick_output_dir(app: AppHandle) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Папка для сохранения клипов")
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| format!("диалог выбора папки не открылся: {e}"))?;

    Ok(picked.and_then(|f| f.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

/// Быстрое извлечение реальной звуковой волны (0..=100, до 720 столбцов) для таймлайна.
#[tauri::command]
pub async fn audio_waveform(path: String) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tc = Toolchain::discover()?;
        let src = crate::media_server::normalize_fs_path(&path);
        ensure_file(&src)?;
        analyze::quick_waveform(&tc, &src, 720)
    })
    .await
    .map_err(|e| format!("не удалось построить звуковую волну: {e}"))?
}

/// Запускает анализ в фоне и сразу возвращает управление интерфейсу.
///
/// `top` — сколько моментов показать: `0` = все найденные (но не больше
/// [`analyze::HARD_TOP`]), `None` = [`analyze::DEFAULT_TOP`] (20).
/// Интерфейс присылает это же значение при повторном анализе после смены
/// селектора «Сколько клипов».
#[tauri::command]
pub fn start_analysis(
    path: String,
    min_len: Option<f64>,
    max_len: Option<f64>,
    resource_percent: Option<u32>,
    top: Option<usize>,
    use_speech: Option<bool>,
    subs_lang: Option<String>,
) -> Result<(), String> {
    ensure_file(Path::new(&path))?;
    let limits = limits_from_options(min_len, max_len)?;
    let top = top_from_option(top);
    let limit = ResourceLimit::from_option(resource_percent)?;
    let toolchain = Toolchain::discover_with(limit)?;
    let speech = use_speech.unwrap_or(false);
    let lang = subs_lang.unwrap_or_else(|| "auto".to_string());
    begin_job("analyze", "Анализ…")?;
    let spawned = std::thread::Builder::new()
        .name("viralcut2-analysis".to_string())
        .spawn(move || {
            let mut progress = |percent: f64, message: &str| {
                update_job("analyze", format!("Анализ · {message}"), percent);
            };
            let result = analyze::analyze_with_options(
                &toolchain,
                Path::new(&path),
                limits,
                top,
                speech,
                &lang,
                &mut progress,
            );
            finish_analysis(result);
        });
    if let Err(err) = spawned {
        finish_analysis(Err(format!(
            "не удалось запустить поток анализа: {err}"
        )));
    }
    Ok(())
}

/// Значение `top` из интерфейса: `None` — 20 по умолчанию, `0` — все найденные
/// (не больше предохранителя), больше [`analyze::HARD_TOP`] — обрезаем.
fn top_from_option(top: Option<usize>) -> usize {
    analyze::normalize_top(top.unwrap_or(analyze::DEFAULT_TOP))
}

fn limits_from_options(min_len: Option<f64>, max_len: Option<f64>) -> Result<MomentLimits, String> {
    match (min_len, max_len) {
        (None, None) => Ok(MomentLimits::default()),
        (Some(min), Some(max)) => MomentLimits::new(min, max),
        _ => Err("укажите обе границы длины: минимум и максимум".to_string()),
    }
}

/// Запускает экспорт в фоне. Если субтитры включены, а SRT ещё нет — сначала
/// распознаёт речь, потом режет.
#[tauri::command]
pub fn start_export(mut options: ExportOptions) -> Result<(), String> {
    if options.moments.is_empty() {
        return Err("не выбрано ни одного момента".to_string());
    }
    ensure_file(Path::new(&options.input))?;
    let limit = ResourceLimit::from_option(options.resource_percent)?;
    let toolchain = Toolchain::discover_with(limit)?;
    begin_job("export", "Экспорт…")?;
    /* Бот режет клипы в том же оформлении, что и последний экспорт из интерфейса. */
    crate::bot::remember_export_preset(&options);
    let spawned = std::thread::Builder::new()
        .name("viralcut2-export".to_string())
        .spawn(move || {
            let missing_srt = options
                .subs
                .srt
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .is_none();
            if options.subs.enabled && missing_srt {
                let win_list: Vec<(f64, f64)> = options
                    .moments
                    .iter()
                    .map(|m| (m.start, m.end))
                    .collect();
                let mut progress = |percent: f64, message: &str| {
                    update_job("transcribe", message.to_string(), percent * 0.85);
                };
                match subs::transcribe_with_options(
                    &toolchain,
                    Path::new(&options.input),
                    &options.subs.lang,
                    Some(&win_list),
                    false,
                    &mut progress,
                ) {
                    Ok(transcript) => {
                        options.subs.srt = Some(transcript.srt_path);
                    }
                    Err(err) => {
                        finish_export(Err(format!(
                            "не удалось распознать речь для субтитров: {err}"
                        )));
                        return;
                    }
                }
            }

            let mut progress = |tick: ExportTick| {
                let overall = (tick.completed as f64 + tick.clip_percent / 100.0)
                    / tick.total.max(1) as f64
                    * 100.0;
                update_job_clip(
                    "export",
                    format!("Экспорт {} из {}", tick.completed + 1, tick.total),
                    overall,
                    tick.completed,
                    tick.total,
                    tick.clip_percent,
                );
            };
            let result = export::export(&toolchain, &options, &mut progress);
            finish_export(result);
        });
    if let Err(err) = spawned {
        finish_export(Err(format!(
            "не удалось запустить поток экспорта: {err}"
        )));
    }
    Ok(())
}

/// Скачивание по ссылке: прогресс идёт в тот же `job_status`.
#[tauri::command]
pub fn start_download(
    url: String,
    quality: u32,
    cookies: Option<String>,
    cookies_from_browser: Option<String>,
    outdir: Option<String>,
    resource_percent: Option<u32>,
) -> Result<(), String> {
    ytdlp::validate_url(&url)?;
    ytdlp::validate_quality(quality)?;
    let limit = ResourceLimit::from_option(resource_percent)?;
    let toolchain = Toolchain::discover_with(limit)?;
    let outdir = outdir
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(ytdlp::default_download_dir);
    let request = DownloadRequest {
        url,
        quality,
        cookies_from_browser,
        cookies: cookies
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .map(PathBuf::from),
        outdir,
    };

    begin_job("download", "Скачивание…")?;
    let spawned = std::thread::Builder::new()
        .name("viralcut2-download".to_string())
        .spawn(move || {
            let mut progress = |percent: f64, message: &str| {
                update_job("download", message.to_string(), percent);
            };
            let downloaded = ytdlp::download(&toolchain, &request, &mut progress);
            match downloaded {
                Ok(result) => match media::probe(&toolchain, Path::new(&result.path)) {
                    Ok(info) => finish_download(Ok(DownloadSnapshot {
                        path: result.path,
                        size_bytes: result.size_bytes,
                        title: result.title,
                        quality: result.quality,
                        info,
                    })),
                    Err(err) => finish_download(Err(format!(
                        "файл скачан, но не читается как видео: {err}"
                    ))),
                },
                Err(err) => finish_download(Err(err)),
            }
        });
    if let Err(err) = spawned {
        finish_download(Err(format!(
            "не удалось запустить поток скачивания: {err}"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeWindow {
    pub start: f64,
    pub end: f64,
}

/// Локальное офлайн-распознавание речи: по выбранным клипам пачки (за секунды) или по всему файлу.
#[tauri::command]
pub fn start_transcribe(
    path: String,
    lang: String,
    resource_percent: Option<u32>,
    windows: Option<Vec<TranscribeWindow>>,
    force: Option<bool>,
) -> Result<(), String> {
    ensure_file(Path::new(&path))?;
    let lang = subs::normalize_lang(&lang)?;
    let limit = ResourceLimit::from_option(resource_percent)?;
    let toolchain = Toolchain::discover_with(limit)?;
    let win_pairs: Option<Vec<(f64, f64)>> = windows
        .filter(|w| !w.is_empty())
        .map(|w| w.into_iter().map(|item| (item.start, item.end)).collect());
    let force_run = force.unwrap_or(false);
    begin_job("transcribe", "Запускаю локальное распознавание речи…")?;
    let spawned = std::thread::Builder::new()
        .name("viralcut2-subs".to_string())
        .spawn(move || {
            let mut progress = |percent: f64, message: &str| {
                update_job("transcribe", message.to_string(), percent);
            };
            let result = subs::transcribe_with_options(
                &toolchain,
                Path::new(&path),
                &lang,
                win_pairs.as_deref(),
                force_run,
                &mut progress,
            );
            finish_transcribe(result);
        });
    if let Err(err) = spawned {
        finish_transcribe(Err(format!(
            "не удалось запустить поток распознавания: {err}"
        )));
    }
    Ok(())
}

/// Подхватывает уже готовый локальный SRT из кэша для выбранного видео, если он есть.
#[tauri::command]
pub fn cached_transcript(path: String, lang: Option<String>) -> Option<subs::Transcript> {
    subs::cached_transcript(Path::new(path.trim()), lang.as_deref().unwrap_or("auto"))
}

/// Импорт готового файла субтитров `.srt` с диска.
#[tauri::command]
pub async fn pick_srt(app: AppHandle) -> Result<Option<subs::Transcript>, String> {
    let filters = vec![("Субтитры SRT".to_string(), vec!["srt".to_string()])];
    let Some(chosen) = dialog_pick(app, filters, "Выбрать файл субтитров .srt").await? else {
        return Ok(None);
    };
    let raw = std::fs::read_to_string(&chosen)
        .map_err(|e| format!("не удалось прочитать {}: {e}", chosen.display()))?;
    let cues = subs::parse_srt(&raw);
    if cues.is_empty() {
        return Err("в выбранном файле .srt не найдено реплик с таймкодами".to_string());
    }
    let saved = subs::write_edited_srt(&subs::format_srt(&cues))?;
    Ok(Some(subs::Transcript {
        srt_path: saved.to_string_lossy().into_owned(),
        lines: cues.iter().take(3).map(|c| c.text.clone()).collect(),
        segments: cues.len(),
        cached: false,
        language: "auto".to_string(),
    }))
}

/// Реплики SRT для живых субтитров в превью: тайминги реплик + точные тайминги слов.
#[tauri::command]
pub fn subtitle_cues(path: String) -> Result<Vec<subs::Cue>, String> {
    let clean = path.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let target = std::path::Path::new(clean);
    crate::ffmpeg::ensure_file(target)?;
    subs::load_cues_from_path(target)
}

/// Сохраняет отредактированный текст субтитров в SRT и возвращает путь.
#[tauri::command]
pub fn save_srt(text: String) -> Result<String, String> {
    subs::write_edited_srt(&text).map(|path| path.to_string_lossy().into_owned())
}

/// URL локального предпросмотра: сервер слушает только 127.0.0.1 и отдаёт
/// файл с поддержкой Range, чтобы работала перемотка.
#[tauri::command]
pub fn media_url(path: String) -> Result<String, String> {
    crate::media_server::register(&path)
}

/// Диагностика: предзагрузка источника и автостарт анализа.
/// Читается только из окружения (`VIRALCUT2_BOOT`), в обычной работе пусто.
#[tauri::command]
pub fn boot_info() -> Option<String> {
    std::env::var("VIRALCUT2_BOOT").ok().filter(|v| !v.trim().is_empty())
}

/// Остановить текущую задачу: ffmpeg убивается, статус закрывается ошибкой.
#[tauri::command]
pub fn cancel_job() -> Result<bool, String> {
    let running = {
        let slot = JOB
            .lock()
            .map_err(|_| "состояние задачи повреждено".to_string())?;
        slot.as_ref().is_some_and(|job| !job.done)
    };
    let aux_running = AUX_JOB.lock().ok().is_some_and(|slot| slot.is_some());
    if !running && !aux_running {
        return Ok(false);
    }
    crate::ffmpeg::request_cancel();
    if running {
        update_job("cancel", "Останавливаю…".to_string(), 0.0);
    }
    clear_aux_status();
    Ok(true)
}

/// Текущее состояние фоновой задачи. Опрос раз в ~150 мс из интерфейса.
#[tauri::command]
pub fn job_snapshot() -> Option<JobSnapshot> {
    let slot = JOB.lock().ok()?;
    slot.as_ref().map(|job| JobSnapshot {
        phase: job.phase.clone(),
        message: job.message.clone(),
        percent: job.percent,
        done: job.done,
        error: job.error.clone(),
        analysis: job.analysis.clone(),
        export: job.export.clone(),
        download: job.download.clone(),
        subs: job.subs.clone(),
        clip_percent: job.clip_percent,
        clip_index: job.clip_index,
        clip_total: job.clip_total,
    })
}

#[tauri::command]
pub fn job_status() -> Result<Option<JobSnapshot>, String> {
    Ok(job_snapshot())
}

/// Траектория плавного авто-кропа по лицу для превью и проверки на вкладке «Кадр».
#[tauri::command]
pub async fn analyze_face_crop(
    path: String,
    start: f64,
    duration: f64,
    smooth: Option<f64>,
    dead_zone: Option<f64>,
    slot_aspect: Option<f64>,
    crop_zoom: Option<f64>,
) -> Result<crate::facecrop::FaceTrajectory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        set_aux_status("facecrop", "Анализ лица в кадре и расчёт плавной траектории…", 35.0);
        let tc = Toolchain::discover()?;
        let clean = crate::media_server::normalize_fs_path(&path);
        let res = crate::facecrop::analyze_clip_for_slot(
            &tc,
            &clean,
            start.max(0.0),
            duration.max(0.5),
            smooth.unwrap_or(70.0),
            dead_zone.unwrap_or(8.0),
            slot_aspect.unwrap_or(9.0 / 16.0),
            crop_zoom.unwrap_or(100.0),
        );
        clear_aux_status();
        res
    })
    .await
    .map_err(|e| {
        clear_aux_status();
        format!("анализ лица упал: {e}")
    })?
}

/// QA-дамп для автотестов: пишет JSON в temp, только если задан VIRALCUT2_QA.
#[tauri::command]
pub fn qa_dump(name: String, body: String) -> Result<String, String> {
    if std::env::var_os("VIRALCUT2_QA").is_none() {
        return Err("QA-дамп выключен".into());
    }
    let dir = std::env::temp_dir().join("viralcut2-qa");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{name}.json"));
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuxSnapshot {
    pub active: bool,
    pub phase: String,
    pub message: String,
    pub percent: f64,
}

static AUX_JOB: Mutex<Option<AuxSnapshot>> = Mutex::new(None);

pub fn set_aux_status(phase: &str, message: impl Into<String>, percent: f64) {
    if let Ok(mut slot) = AUX_JOB.lock() {
        *slot = Some(AuxSnapshot {
            active: true,
            phase: phase.to_string(),
            message: message.into(),
            percent: (percent.clamp(0.0, 100.0) * 10.0).round() / 10.0,
        });
    }
}

pub fn clear_aux_status() {
    if let Ok(mut slot) = AUX_JOB.lock() {
        *slot = None;
    }
}

#[tauri::command]
pub fn aux_status() -> Option<AuxSnapshot> {
    AUX_JOB.lock().ok().and_then(|slot| slot.clone())
}

/// Быстрая подготовка видео для WKWebView / WebView2:
/// прямая отдача Range, мгновенный remux H.264/HEVC или быстрый прокси отрезка.
#[tauri::command]
pub async fn prepare_preview(
    path: String,
    start: Option<f64>,
    duration: Option<f64>,
    force_transcode: Option<bool>,
) -> Result<PreviewMedia, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let res = preview::build_preview_media(
            &path,
            start.unwrap_or(0.0),
            duration,
            force_transcode.unwrap_or(false),
        );
        clear_aux_status();
        res
    })
    .await
    .map_err(|e| {
        clear_aux_status();
        format!("подготовка предпросмотра упала: {e}")
    })?
}

/// Совместимая обёртка для полного прокси.
#[tauri::command]
pub async fn preview_proxy(path: String) -> Result<String, String> {
    let media = prepare_preview(path, None, None, Some(true)).await?;
    Ok(media.url)
}

/// Готов ли whisper: фронт решает, включать ли субтитры в экспорт.
#[tauri::command]
pub fn whisper_available() -> bool {
    subs::whisper_available()
}

/// Проверка существования файла: фронт чистит устаревший путь cookies.
#[tauri::command]
pub fn path_exists(path: String) -> bool {
    std::path::Path::new(&path).is_file()
}

/// Встроенная офлайн-библиотека вторых видео (Игры, Насыщение, Фоны), поставляемая внутри приложения.
#[tauri::command]
pub fn builtin_library() -> Vec<BuiltinLibraryItem> {
    catalog::load_builtin_library()
}

/// Встроенные фоновые треки (Lo-Fi, Synth, Phonk, Ambient, Piano) с авто-приглушением под голос.
#[tauri::command]
pub fn builtin_music() -> Vec<BuiltinMusicItem> {
    catalog::load_builtin_music()
}

/// Выбор своего аудиофайла (MP3 / M4A / WAV / AAC / FLAC) для фоновой музыки.
#[tauri::command]
pub async fn pick_music(app: AppHandle) -> Result<Option<String>, String> {
    let filters = vec![(
        "Аудиофайлы".to_string(),
        vec![
            "mp3".into(),
            "m4a".into(),
            "wav".into(),
            "aac".into(),
            "ogg".into(),
            "flac".into(),
        ],
    )];
    let chosen = dialog_pick(app, filters, "Выбрать фоновую музыку").await?;
    Ok(chosen.map(|p| p.to_string_lossy().into_owned()))
}

/// Размер временного кэша прокси предпросмотра, звуковых волн и черновиков SRT.
#[tauri::command]
pub fn cache_info() -> CacheStats {
    catalog::compute_cache_info()
}

/// Очистка временного кэша на диске в один клик.
#[tauri::command]
pub fn clear_cache() -> Result<CacheStats, String> {
    Ok(catalog::run_clear_cache())
}

/// CPU и RAM для шапки.
#[tauri::command]
pub fn system_stats() -> Result<SystemStats, String> {
    Ok(resources::stats())
}

/// Мгновенно синхронизирует ползунок мощности (20..=100 %) с ядром для всех фоновых задач.
#[tauri::command]
pub fn set_resource_limit(percent: u32) -> Result<usize, String> {
    let limit = resources::set_active_percent(percent)?;
    Ok(limit.threads())
}


#[tauri::command]
pub async fn probe_media(path: String) -> Result<MediaInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let clean = crate::media_server::normalize_fs_path(&path);
        media::probe(&Toolchain::discover()?, &clean)
    })
    .await
    .map_err(|e| format!("не удалось проверить видео: {e}"))?
}

/// Кадр-превью момента: отдаёт data-URI JPEG, чтобы UI показал, что именно вырезает.
#[tauri::command]
pub async fn preview_frame(path: String, time: f64) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tc = Toolchain::discover()?;
        let clean = crate::media_server::normalize_fs_path(&path);
        let output = std::process::Command::new(&tc.ffmpeg)
            .args([
                "-nostdin", "-loglevel", "error",
                "-ss", &format!("{:.3}", time.max(0.0)), "-i",
            ])
            .arg(&clean)
            .args([
                "-frames:v", "1", "-vf", "scale=480:-2",
                "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1",
            ])
            .output()
            .map_err(|e| format!("ffmpeg не запустился: {e}"))?;
        if !output.status.success() || output.stdout.is_empty() {
            return Err("не удалось получить кадр превью".to_string());
        }
        use base64::Engine;
        Ok::<String, String>(format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(output.stdout)
        ))
    })
    .await
    .map_err(|e| format!("превью упало: {e}"))?
}

/// Пресеты длины клипа для селектора.
#[tauri::command]
pub fn length_presets() -> Result<Vec<LengthPreset>, String> {
    Ok(duration::presets())
}

/// Открывает папку назначения в системном файловом менеджере.
#[tauri::command]
pub async fn open_folder(path: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("папка ещё не создана: сначала выполните экспорт".to_string());
    }
    let target = PathBuf::from(path);
    tauri::async_runtime::spawn_blocking(move || platform::open_path(&target))
        .await
        .map_err(|e| format!("не удалось открыть папку: {e}"))?
}

/// Открывает ссылку в системном браузере (Telegram и т.п.).
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    platform::open_url(&url)
}

fn video_filters() -> Vec<(String, Vec<String>)> {
    vec![(
        "Видео".to_string(),
        ["mp4", "mov", "mkv", "webm", "avi", "m4v"]
            .iter()
            .map(|ext| ext.to_string())
            .collect(),
    )]
}

async fn dialog_pick(
    app: AppHandle,
    filters: Vec<(String, Vec<String>)>,
    title: &str,
) -> Result<Option<PathBuf>, String> {
    let title = title.to_string();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app.dialog().file().set_title(title);
        for (name, extensions) in &filters {
            let refs: Vec<&str> = extensions.iter().map(String::as_str).collect();
            builder = builder.add_filter(name, &refs);
        }
        builder.blocking_pick_file()
    })
    .await
    .map_err(|e| format!("диалог не открылся: {e}"))?;

    match picked {
        Some(file) => file
            .into_path()
            .map(Some)
            .map_err(|e| format!("не удалось получить путь из диалога: {e}")),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Тесты состояния задачи делят один глобальный JOB — идут по очереди.
    static JOB_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn subtitle_cues_reads_real_srt() {
        let path = std::env::temp_dir().join("vc-cues-test.srt");
        std::fs::write(
            &path,
            "1\n00:00:01,000 --> 00:00:03,000\nСлово\n\n2\n00:00:04,500 --> 00:00:06,000\nВторое\n",
        )
        .unwrap();
        let cues = subtitle_cues(path.to_string_lossy().into_owned()).expect("реплики читаются");
        assert_eq!(cues.len(), 2);
        assert!((cues[0].start - 1.0).abs() < 0.01);
        assert_eq!(cues[1].text.trim(), "Второе");
        let json = serde_json::to_string(&cues).unwrap();
        assert!(json.contains("\"start\""));
        let _ = std::fs::remove_file(path);
        assert!(subtitle_cues("   ".to_string()).unwrap().is_empty());
    }

    #[test]
    fn cancel_stops_running_job_and_reports_clip_progress() {
        let _guard = JOB_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        begin_job("export", "Экспорт").expect("задача стартует");
        update_job_clip("export", "Экспорт 1 из 2".to_string(), 25.0, 0, 2, 50.0);

        let snapshot = job_status().unwrap().expect("снимок есть");
        assert_eq!(snapshot.clip_index, Some(0));
        assert_eq!(snapshot.clip_total, Some(2));
        assert_eq!(snapshot.clip_percent, Some(50.0));
        assert!((snapshot.percent - 25.0).abs() < 0.01);

        assert!(cancel_job().unwrap(), "идущая задача должна отменяться");
        assert!(crate::ffmpeg::cancel_requested(), "ffmpeg получает сигнал");
        let snapshot = job_status().unwrap().unwrap();
        assert_eq!(snapshot.phase, "cancel");

        finish_export(Err("остановлено пользователем".to_string()));
        begin_job("export", "снова").expect("новая задача");
        assert!(!crate::ffmpeg::cancel_requested(), "флаг снимается на старте");
        finish_export(Err("прибираемся".to_string()));
        assert!(!cancel_job().unwrap(), "завершённую задачу отменять нечего");
    }

    #[test]
    fn analysis_job_runs_to_completion() {
        let _guard = JOB_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if Toolchain::discover().is_err() {
            return; // тест окружения: без ffmpeg нечего проверять
        }
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../refs/video/influencer-9x16.mp4"
        );
        if !Path::new(path).exists() {
            return; // референс не обязателен для чистой сборки
        }

        start_analysis(path.to_string(), None, None, None, None, None, None)
            .expect("задача должна стартовать");
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            let snapshot = job_status()
                .expect("состояние задачи читается")
                .expect("задача создана");
            if snapshot.done {
                assert!(snapshot.error.is_none(), "ошибка: {:?}", snapshot.error);
                let json = serde_json::to_string(&snapshot).expect("снимок сериализуется");
                assert!(json.contains("moments"));
                let analysis = snapshot.analysis.expect("результат анализа");
                assert!(!analysis.moments.is_empty());
                assert!(
                    analysis.moments.len() <= analyze::DEFAULT_TOP,
                    "по умолчанию должно быть не больше {} моментов, получено {}",
                    analyze::DEFAULT_TOP,
                    analysis.moments.len()
                );
                // Пул кандидатов не меньше показанного: из него интерфейс
                // пересчитывает «Сколько клипов» без повторного анализа.
                assert_eq!(analysis.returned, analysis.moments.len());
                assert!(analysis.found >= analysis.returned);
                assert!(analysis.pool.len() >= analysis.moments.len());
                assert!(analysis.pool.len() <= analyze::HARD_TOP);
                let limits = MomentLimits::default();
                for moment in &analysis.moments {
                    assert!(
                        limits.contains(moment.duration, analysis.media.duration),
                        "момент {moment:?} вне границ {:?}",
                        limits.label()
                    );
                }
                return;
            }
            if Instant::now() > deadline {
                panic!("анализ не завершился за 90 с");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn limits_from_options_validates_pair() {
        assert_eq!(limits_from_options(None, None).unwrap().max, 90.0);
        assert!(limits_from_options(Some(30.0), None).is_err());
        assert_eq!(
            limits_from_options(Some(15.0), Some(30.0)).unwrap().min,
            15.0
        );
    }

    #[test]
    fn top_from_ui_is_clamped_and_defaults_to_twenty() {
        assert_eq!(top_from_option(None), analyze::DEFAULT_TOP);
        assert_eq!(top_from_option(Some(5)), 5);
        assert_eq!(top_from_option(Some(0)), analyze::HARD_TOP);
        assert_eq!(top_from_option(Some(analyze::HARD_TOP + 10)), analyze::HARD_TOP);
    }

    #[test]
    fn system_stats_answers() {
        let stats = system_stats().expect("нагрузка читается");
        assert!(stats.cpu_count >= 1);
    }

    #[test]
    fn presets_for_ui_are_complete() {
        let presets = length_presets().expect("пресеты есть");
        assert_eq!(presets.len(), 6);
        assert_eq!(presets[0].id, "30-90");
        assert!(presets.iter().any(|preset| preset.id == "unlimited"));
    }

    #[test]
    fn builtin_library_loads_all_bundled_clips() {
        let list = builtin_library();
        assert_eq!(list.len(), 10, "должно быть 10 встроенных фоновых роликов");
        assert!(list.iter().all(|item| item.builtin && Path::new(&item.path).is_file()));
        assert!(list.iter().any(|item| item.tag == "game"));
        assert!(list.iter().any(|item| item.tag == "satisfying"));
        assert!(list.iter().any(|item| item.tag == "bg"));
    }

    #[test]
    fn builtin_music_loads_all_five_bundled_tracks() {
        let tracks = builtin_music();
        assert_eq!(tracks.len(), 5, "должно быть 5 встроенных музыкальных треков");
        assert!(tracks.iter().all(|t| t.builtin && Path::new(&t.path).is_file()));
        let _ = cache_info();
    }
}
