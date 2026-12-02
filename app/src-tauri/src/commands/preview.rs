//! Подготовка видео для локального предпросмотра в WKWebView / WebView2:
//! прямая отдача Range, мгновенный remux H.264/HEVC или быстрый прокси отрезка.

use super::set_aux_status;
use crate::ffmpeg::Toolchain;
use crate::media;
use serde::Serialize;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewMedia {
    pub url: String,
    /// Смещение начала прокси-файла относительно исходника (секунды).
    /// 0.0 — файл целиком; >0 — быстрый прокси конкретного отрезка.
    pub offset: f64,
    pub proxied: bool,
}

static PROXY_LOCK: Mutex<()> = Mutex::new(());

pub fn build_preview_media(
    raw_path: &str,
    start: f64,
    duration: Option<f64>,
    force_transcode: bool,
) -> Result<PreviewMedia, String> {
    let src = crate::media_server::normalize_fs_path(raw_path);
    if !src.is_file() {
        return Err(format!("файл для предпросмотра не найден: {}", src.display()));
    }
    let meta = std::fs::metadata(&src).map_err(|e| e.to_string())?;
    let tc = Toolchain::discover()?;
    let info = media::probe(&tc, &src)?;

    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let codec = info.video_codec.to_ascii_lowercase();
    let is_8bit = info
        .pix_fmt
        .as_deref()
        .map(|p| p == "yuv420p" || p == "yuvj420p" || p == "nv12")
        .unwrap_or(true);

    if !force_transcode && matches!(ext.as_str(), "mp4" | "m4v" | "mov") && codec == "h264" && is_8bit {
        let url = crate::media_server::register(&src.to_string_lossy())?;
        return Ok(PreviewMedia {
            url,
            offset: 0.0,
            proxied: false,
        });
    }

    let mut base_hasher = std::collections::hash_map::DefaultHasher::new();
    src.to_string_lossy().hash(&mut base_hasher);
    meta.len().hash(&mut base_hasher);
    if let Ok(modified) = meta.modified() {
        let secs = modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        secs.hash(&mut base_hasher);
    }
    let file_key = format!("{:016x}", base_hasher.finish());
    let dir = std::env::temp_dir().join("viralcut2-proxy");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let full_out = dir.join(format!("{file_key}-full.mp4"));
    if full_out.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
        let url = crate::media_server::register(&full_out.to_string_lossy())?;
        return Ok(PreviewMedia {
            url,
            offset: 0.0,
            proxied: true,
        });
    }

    // Попытка №1: мгновенная перепаковка без перекодирования видео (`-c:v copy`) для H.264 и HEVC.
    if !force_transcode && is_8bit && (codec == "h264" || codec == "hevc") {
        let _guard = PROXY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if full_out.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
            let url = crate::media_server::register(&full_out.to_string_lossy())?;
            return Ok(PreviewMedia {
                url,
                offset: 0.0,
                proxied: true,
            });
        }
        set_aux_status("proxy", "Быстрая перепаковка контейнера для предпросмотра…", 15.0);
        let part = dir.join(format!("{file_key}-remux.{}.part.mp4", std::process::id()));
        let _ = std::fs::remove_file(&part);
        let mut cmd = crate::resources::command(&tc.ffmpeg, tc.limits);
        cmd.args(["-y", "-nostdin", "-loglevel", "error"]);
        cmd.args(tc.thread_args());
        cmd.arg("-i").arg(&src);
        cmd.args(["-map", "0:v:0", "-c:v", "copy"]);
        if codec == "hevc" {
            cmd.args(["-tag:v", "hvc1"]);
        }
        if info.has_audio {
            cmd.args(["-map", "0:a:0?", "-c:a", "aac", "-b:a", "128k", "-ac", "2"]);
        } else {
            cmd.arg("-an");
        }
        cmd.args(["-movflags", "+faststart"]).arg(&part);
        if let Ok(st) = cmd.status() {
            if st.success() && part.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
                let _ = std::fs::rename(&part, &full_out);
                let url = crate::media_server::register(&full_out.to_string_lossy())?;
                return Ok(PreviewMedia {
                    url,
                    offset: 0.0,
                    proxied: true,
                });
            }
        }
        let _ = std::fs::remove_file(&part);
    }

    // Попытка №2: если запрошен конкретный клип/отрезок (≤ 240 с) — кодируем только его.
    let clip_slice = duration.filter(|&d| d > 0.2 && d <= 240.0 && info.duration > d + 5.0);
    if let Some(clip_dur) = clip_slice {
        let clip_start = (start.max(0.0) * 10.0).round() / 10.0;
        let clip_len = ((clip_dur + 0.5).min(info.duration - clip_start).max(0.5) * 10.0).round() / 10.0;
        let seg_name = format!(
            "{file_key}-seg-{}-{}.mp4",
            (clip_start * 10.0) as u64,
            (clip_len * 10.0) as u64
        );
        let seg_out = dir.join(seg_name);
        if seg_out.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
            let url = crate::media_server::register(&seg_out.to_string_lossy())?;
            return Ok(PreviewMedia {
                url,
                offset: clip_start,
                proxied: true,
            });
        }

        let _guard = PROXY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if seg_out.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
            let url = crate::media_server::register(&seg_out.to_string_lossy())?;
            return Ok(PreviewMedia {
                url,
                offset: clip_start,
                proxied: true,
            });
        }

        set_aux_status(
            "proxy",
            format!("Подготовка предпросмотра клипа ({})…", codec.to_uppercase()),
            10.0,
        );
        let part = dir.join(format!("{file_key}-seg.{}.part.mp4", std::process::id()));
        let _ = std::fs::remove_file(&part);
        transcode_segment_with_progress(
            &tc,
            &src,
            Some((clip_start, clip_len)),
            480,
            &part,
            clip_len,
            &codec,
        )?;
        std::fs::rename(&part, &seg_out).map_err(|e| e.to_string())?;
        let url = crate::media_server::register(&seg_out.to_string_lossy())?;
        return Ok(PreviewMedia {
            url,
            offset: clip_start,
            proxied: true,
        });
    }

    // Попытка №3: полный прокси (360p @ 24fps).
    let _guard = PROXY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if full_out.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
        let url = crate::media_server::register(&full_out.to_string_lossy())?;
        return Ok(PreviewMedia {
            url,
            offset: 0.0,
            proxied: true,
        });
    }

    let part = dir.join(format!("{file_key}-full.{}.part.mp4", std::process::id()));
    let _ = std::fs::remove_file(&part);
    transcode_segment_with_progress(&tc, &src, None, 360, &part, info.duration, &codec)?;
    std::fs::rename(&part, &full_out).map_err(|e| e.to_string())?;
    let url = crate::media_server::register(&full_out.to_string_lossy())?;
    Ok(PreviewMedia {
        url,
        offset: 0.0,
        proxied: true,
    })
}

fn transcode_segment_with_progress(
    tc: &Toolchain,
    src: &Path,
    range: Option<(f64, f64)>,
    height: u32,
    part: &Path,
    expected_dur: f64,
    codec_label: &str,
) -> Result<(), String> {
    let label = if range.is_some() {
        format!("Подготовка предпросмотра клипа ({} → H.264)", codec_label.to_uppercase())
    } else {
        format!("Перекодирование предпросмотра ({} → H.264 {height}p)", codec_label.to_uppercase())
    };
    set_aux_status("proxy", format!("{label} · 0%"), 1.0);

    let build_ff_args = |use_hw: bool| -> Vec<String> {
        let mut args: Vec<String> = vec![
            "-nostdin".into(),
            "-hide_banner".into(),
            "-y".into(),
            "-loglevel".into(),
            "error".into(),
        ];
        if let Some((ss, dur)) = range {
            args.push("-ss".into());
            args.push(format!("{ss:.3}"));
            args.push("-t".into());
            args.push(format!("{dur:.3}"));
        }
        args.push("-i".into());
        args.push(src.to_string_lossy().into_owned());
        args.push("-vf".into());
        args.push(format!("scale=-2:{height},fps=24"));
        if use_hw {
            args.extend(
                [
                    "-c:v",
                    "h264_videotoolbox",
                    "-b:v",
                    "1500k",
                    "-allow_sw",
                    "1",
                    "-pix_fmt",
                    "yuv420p",
                ]
                .into_iter()
                .map(String::from),
            );
        } else {
            args.extend(
                ["-c:v", "libx264", "-preset", "ultrafast", "-crf", "30", "-pix_fmt", "yuv420p"]
                    .into_iter()
                    .map(String::from),
            );
        }
        args.extend(
            [
                "-c:a",
                "aac",
                "-b:a",
                "96k",
                "-ac",
                "2",
                "-movflags",
                "+faststart",
                "-progress",
                "pipe:1",
                "-nostats",
            ]
            .into_iter()
            .map(String::from),
        );
        args.push(part.to_string_lossy().into_owned());
        args
    };

    if cfg!(target_os = "macos") {
        let hw_args = build_ff_args(true);
        let mut cb = |pct: f64| {
            set_aux_status("proxy", format!("{label} · {:.0}%", pct), pct);
        };
        if tc.run_with_progress(&hw_args, expected_dur.max(1.0), &mut cb).is_ok()
            && part.metadata().map(|m| m.len() > 1024).unwrap_or(false)
        {
            return Ok(());
        }
        let _ = std::fs::remove_file(part);
    }

    let sw_args = build_ff_args(false);
    let mut cb = |pct: f64| {
        set_aux_status("proxy", format!("{label} · {:.0}%", pct), pct);
    };
    tc.run_with_progress(&sw_args, expected_dur.max(1.0), &mut cb)?;
    if !part.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(part);
        return Err("не удалось перекодировать предпросмотр".to_string());
    }
    Ok(())
}
