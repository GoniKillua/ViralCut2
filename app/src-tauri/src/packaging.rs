//! Упаковка готовых клипов под публикацию: JPEG-обложки, описания с хэштегами, имена и папки.

use super::filter_graph::Format;
use crate::ffmpeg::Toolchain;
use crate::subs::{self, SubtitleStyle};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Папка по умолчанию: ~/Movies/ViralCut2/<проект>.
pub fn default_project_dir(project: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| "не удалось определить домашнюю папку".to_string())?;
    let home = PathBuf::from(home);
    let name = sanitize_file_name(project);
    let preferred = home.join("Movies").join("ViralCut2").join(&name);
    if let Some(dir) = crate::ytdlp::ensure_writable(preferred) {
        return Ok(dir);
    }
    if let Some(dir) =
        crate::ytdlp::ensure_writable(home.join("Downloads").join("ViralCut2").join(&name))
    {
        return Ok(dir);
    }
    Ok(std::env::temp_dir().join("ViralCut2").join(name))
}

/// Извлекает готовую вертикальную JPEG-обложку ролика (и при необходимости накладывает заголовок-хук).
pub fn generate_cover_jpeg(
    tc: &Toolchain,
    rendered_mp4: &Path,
    out_duration: f64,
    extra_title: Option<&str>,
    format: Format,
    out_jpg: &Path,
) -> Result<(), String> {
    let sample_t = (0.35_f64).min((out_duration * 0.4).max(0.05));
    let mut temp_ass: Option<PathBuf> = None;
    let mut vf_arg: Option<String> = None;
    if let Some(title) = extra_title.map(str::trim).filter(|s| !s.is_empty()) {
        let (w, h) = format.dims();
        let hook = subs::HookOverlay {
            text: title.to_string(),
            duration: 5.0,
            y_percent: 22.0,
        };
        if let Ok(Some(ass_path)) = subs::write_clip_ass_with_hook(
            None,
            0.0,
            5.0,
            &SubtitleStyle::default(),
            Some(&hook),
            w,
            h,
        ) {
            vf_arg = Some(subs::burn_filter(&ass_path));
            temp_ass = Some(ass_path);
        }
    }

    let mut cmd = crate::resources::command(&tc.ffmpeg, tc.limits);
    cmd.args([
        "-nostdin",
        "-hide_banner",
        "-y",
        "-loglevel",
        "error",
        "-ss",
        &format!("{sample_t:.2}"),
        "-i",
    ])
    .arg(rendered_mp4);
    if let Some(ref vf) = vf_arg {
        cmd.args(["-vf", vf]);
    }
    cmd.args(["-frames:v", "1", "-q:v", "2"]).arg(out_jpg);
    let st = cmd.status().map_err(|e| e.to_string());
    if let Some(ass) = temp_ass {
        let _ = fs::remove_file(ass);
    }
    let st = st?;
    if !st.success() || !out_jpg.is_file() {
        return Err("не удалось сохранить обложку".to_string());
    }
    Ok(())
}

/// Собирает готовое описание и хэштеги для публикации в TikTok / Reels / Shorts.
pub fn build_clip_description(
    index: usize,
    hook_title: Option<&str>,
    all_cues: Option<&[subs::Cue]>,
    start: f64,
    end: f64,
    project: &str,
) -> String {
    let headline = hook_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{} · часть {}", project.trim(), index + 1));

    let mut excerpt_words: Vec<String> = Vec::new();
    let mut tag_candidates: Vec<String> = Vec::new();
    if let Some(cues) = all_cues {
        for cue in cues.iter().filter(|c| c.end > start + 0.1 && c.start < end) {
            if excerpt_words.len() < 22 {
                for w in cue.text.split_whitespace() {
                    excerpt_words.push(w.to_string());
                }
            }
            for w in cue.text.split(|ch: char| !ch.is_alphanumeric()) {
                let low = w.to_lowercase();
                if low.chars().count() >= 5
                    && tag_candidates.len() < 4
                    && !tag_candidates.contains(&low)
                {
                    tag_candidates.push(low);
                }
            }
        }
    }

    let mut hashtags: Vec<String> = tag_candidates.into_iter().map(|t| format!("#{t}")).collect();
    for base in ["#shorts", "#reels", "#tiktok", "#рек"] {
        hashtags.push(base.to_string());
    }

    if excerpt_words.is_empty() {
        format!("{headline}\n\n{}", hashtags.join(" "))
    } else {
        let body: String = excerpt_words.into_iter().take(20).collect::<Vec<_>>().join(" ");
        format!("{headline}\n\n«{body}…»\n\n{}", hashtags.join(" "))
    }
}

pub fn png_size(path: &Path) -> Result<(u32, u32), String> {
    let mut file = File::open(path)
        .map_err(|e| format!("не удалось открыть баннер {}: {e}", path.display()))?;
    let mut header = [0u8; 24];
    file.read_exact(&mut header)
        .map_err(|_| "баннер меньше 24 байт — это не PNG".to_string())?;
    if &header[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("баннер должен быть PNG с прозрачностью".to_string());
    }
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    if width == 0 || height == 0 {
        return Err("у PNG нулевой размер".to_string());
    }
    Ok((width, height))
}

pub fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clip".to_string())
}

pub fn sanitize_file_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        let mapped = if ch.is_alphanumeric() || ch == '-' || ch == '.' {
            Some(ch)
        } else if ch == ' ' || !ch.is_control() {
            Some('_')
        } else {
            None
        };
        if let Some(value) = mapped {
            if value == '_' && out.ends_with('_') {
                continue;
            }
            out.push(value);
        }
    }
    let trimmed = out.trim_matches(['_', '.']).to_string();
    let limited: String = trimmed.chars().take(60).collect();
    if limited.is_empty() {
        "clip".to_string()
    } else {
        limited
    }
}

pub fn clock_file(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    format!(
        "{:02}-{:02}-{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    )
}
