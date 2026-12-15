//! Команды ядра для функций, перенесённых из boCut:
//! автопоиск вебки, баннер с озвучкой (выбор файла и превью хромакея),
//! автопостинг Instagram Reels / TikTok / YouTube Shorts через Zernio.

use crate::ffmpeg::Toolchain;
use crate::publisher::{self, Account, PublishRequest};
use crate::webcam::{self, WebcamRegion};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// Ищет область веб-камеры стримера по нескольким кадрам видео (YuNet + рамка).
#[tauri::command]
pub async fn detect_webcam(path: String) -> Result<Option<WebcamRegion>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::commands::set_aux_status("webcam", "Ищу вебку стримера в кадре…", 40.0);
        let tc = Toolchain::discover()?;
        let clean = crate::media_server::normalize_fs_path(&path);
        let res = webcam::detect_in_file(&tc, &clean);
        crate::commands::clear_aux_status();
        res
    })
    .await
    .map_err(|e| format!("поиск вебки упал: {e}"))?
}

/// Выбор файла баннера с озвучкой: PNG / GIF / WEBM / MP4 / MOV.
#[tauri::command]
pub async fn pick_timed_banner(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("Баннер с озвучкой")
        .add_filter(
            "Баннер",
            &["png", "jpg", "jpeg", "webp", "gif", "webm", "mp4", "mov", "mkv"],
        )
        .pick_file(move |file| {
            let _ = tx.send(file);
        });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    Ok(picked
        .and_then(|f| f.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
}

/// Превью баннера после удаления фона: прозрачный PNG (data-URI).
#[tauri::command]
pub async fn banner_preview(
    path: String,
    key_mode: Option<String>,
    key_color: Option<String>,
    similarity: Option<f64>,
    blend: Option<f64>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tc = Toolchain::discover()?;
        let clean = crate::media_server::normalize_fs_path(&path);
        crate::ffmpeg::ensure_file(&clean)?;
        let mode = key_mode.unwrap_or_else(|| "none".into());
        let color = match key_color.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => crate::banner_fx::normalize_key_color(c),
            None if mode == "green" => crate::banner_fx::detect_green_key_color(&tc, &clean),
            None => crate::banner_fx::DEFAULT_GREEN.to_string(),
        };
        let key = crate::banner_fx::key_filter(&mode, &color, similarity.unwrap_or(0.22), blend.unwrap_or(0.08));
        let vf = if key.is_empty() {
            "format=rgba,scale=480:-2".to_string()
        } else {
            format!("format=rgba,{key},format=rgba,scale=480:-2")
        };
        let out = std::process::Command::new(&tc.ffmpeg)
            .args(["-nostdin", "-loglevel", "error", "-i"])
            .arg(&clean)
            .args(["-frames:v", "1", "-vf", &vf, "-f", "image2pipe", "-c:v", "png", "pipe:1"])
            .output()
            .map_err(|e| format!("ffmpeg не запустился: {e}"))?;
        if !out.status.success() || out.stdout.is_empty() {
            return Err("не удалось построить превью баннера".to_string());
        }
        use base64::Engine;
        Ok(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(out.stdout)
        ))
    })
    .await
    .map_err(|e| format!("превью баннера упало: {e}"))?
}

/// Аккаунты Instagram / TikTok / YouTube, подключённые в Zernio.
#[tauri::command]
pub async fn zernio_accounts(api_key: Option<String>) -> Result<Vec<Account>, String> {
    tauri::async_runtime::spawn_blocking(move || publisher::list_accounts(api_key.as_deref().unwrap_or("")))
        .await
        .map_err(|e| format!("запрос аккаунтов упал: {e}"))?
}

/// Публикует клип на выбранные площадки (сейчас или по расписанию).
#[tauri::command]
pub async fn zernio_publish(request: PublishRequest) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || publisher::publish(&request))
        .await
        .map_err(|e| format!("публикация упала: {e}"))?
}

/// Состояние автопилота: настройки, каналы, очередь, лента результатов и прогресс.
#[tauri::command]
pub fn autopilot_status() -> crate::autopilot::AutopilotStatus {
    crate::autopilot::status()
}

/// Сохраняет настройки автопилота (каналы, период, шаблон экспорта, вкл/выкл).
#[tauri::command]
pub fn autopilot_set_config(config: crate::autopilot::AutopilotConfig) -> Result<crate::autopilot::AutopilotStatus, String> {
    crate::autopilot::set_config(config)
}

/// Проверить каналы прямо сейчас.
#[tauri::command]
pub fn autopilot_check_now() -> crate::autopilot::AutopilotStatus {
    crate::autopilot::check_now();
    crate::autopilot::status()
}

/// Очистить ленту результатов.
#[tauri::command]
pub fn autopilot_clear_results() -> crate::autopilot::AutopilotStatus {
    crate::autopilot::clear_results()
}
