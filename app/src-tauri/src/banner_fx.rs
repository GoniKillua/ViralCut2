//! «Баннер с озвучкой» (перенесено из boCut): однократная рекламная вставка
//! PNG / GIF / WEBM / MP4 поверх готового клипа.
//!
//! - Фон баннера убирается хромакеем: зелёный (цвет берётся с углов кадра) или чёрный.
//! - Старт ставится в самую длинную паузу речи внутри окна 10–20 с,
//!   баннер обязан закончиться за 3 с до конца ролика.
//! - На время вставки основной звук приглушается (auto-ducking), озвучка баннера подмешивается.
//!
//! Работает вторым проходом по уже отрендеренному клипу, поэтому не трогает основной граф.

use crate::ffmpeg::Toolchain;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_GREEN: &str = "0x00B140";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimedBannerOptions {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub path: String,
    /// `none` | `green` | `black` | `black_screen`.
    #[serde(default = "default_key_mode")]
    pub key_mode: String,
    /// Цвет хромакея `#RRGGBB`; пусто — автоопределение по углам кадра.
    #[serde(default)]
    pub key_color: String,
    #[serde(default = "default_similarity")]
    pub similarity: f64,
    #[serde(default = "default_blend")]
    pub blend: f64,
    /// Центр баннера в % кадра.
    #[serde(default = "default_x")]
    pub x: f64,
    #[serde(default = "default_y")]
    pub y: f64,
    /// Ширина баннера в % ширины кадра.
    #[serde(default = "default_scale")]
    pub scale: f64,
    /// Громкость озвучки баннера, % (0..200).
    #[serde(default = "default_volume")]
    pub volume: f64,
    /// Громкость основного звука во время вставки, % (0..100).
    #[serde(default = "default_duck")]
    pub duck: f64,
    /// Длительность показа статичной картинки (PNG/JPG), с.
    #[serde(default = "default_still")]
    pub still_duration: f64,
    /// Окно старта вставки, секунды клипа.
    #[serde(default = "default_window_start")]
    pub window_start: f64,
    #[serde(default = "default_window_end")]
    pub window_end: f64,
}

fn default_key_mode() -> String {
    "none".into()
}
fn default_similarity() -> f64 {
    0.22
}
fn default_blend() -> f64 {
    0.08
}
fn default_x() -> f64 {
    50.0
}
fn default_y() -> f64 {
    50.0
}
fn default_scale() -> f64 {
    80.0
}
fn default_volume() -> f64 {
    100.0
}
fn default_duck() -> f64 {
    25.0
}
fn default_still() -> f64 {
    5.0
}
fn default_window_start() -> f64 {
    10.0
}
fn default_window_end() -> f64 {
    20.0
}

const TOLERANCE: f64 = 1.0;
const TAIL_GUARD: f64 = 3.0;

/// Нормализует цвет к виду ffmpeg `0xRRGGBB` (понимает `#00B140`, `00b140`, `0x00B140`).
pub fn normalize_key_color(raw: &str) -> String {
    let s = raw.trim().trim_start_matches('#');
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.len() >= 6 && s[..6].chars().all(|c| c.is_ascii_hexdigit()) {
        format!("0x{}", s[..6].to_ascii_uppercase())
    } else {
        DEFAULT_GREEN.to_string()
    }
}

/// Цепочка фильтров удаления фона баннера (ставится ДО scale, иначе остаётся кайма).
pub fn key_filter(mode: &str, color: &str, similarity: f64, blend: f64) -> String {
    let sim = similarity.clamp(0.01, 0.80);
    let bld = blend.clamp(0.0, 0.50);
    match mode.trim().to_ascii_lowercase().as_str() {
        "green" => format!("colorkey={}:{sim:.3}:{bld:.3}", normalize_key_color(color)),
        "black" => format!("format=yuva420p,lumakey=threshold={sim:.3}:tolerance={bld:.3}"),
        "black_screen" => {
            let thr = (sim * 0.14).clamp(0.01, 0.30);
            let tol = (sim * 0.45).clamp(0.02, 0.45);
            let soft = (bld + 0.27).clamp(0.10, 0.65);
            format!("format=yuva420p,lumakey=threshold={thr:.3}:tolerance={tol:.3}:softness={soft:.3}")
        }
        _ => String::new(),
    }
}

/// Выбор окна вставки: `(start, end)` или причина отказа.
///
/// Правила: ролик ≥ 20 с, старт в окне 10–20 с (допуск −1 с), конец не позже чем за 3 с
/// до финала. Старт — в самую длинную паузу речи (ближе к центру окна), иначе середина окна.
/// Для коротких роликов окно сдвигается: от 2 с до (длина − 3 с − баннер).
pub fn compute_window(
    clip_duration: f64,
    banner_duration: f64,
    speech: &[(f64, f64)],
    window_start: f64,
    window_end: f64,
) -> Result<(f64, f64), String> {
    let bd = banner_duration.max(0.3);
    let (mut min_start, mut max_start) = (window_start.max(0.0), window_end.max(window_start));
    max_start = max_start.min(clip_duration - TAIL_GUARD - bd);
    if max_start < min_start {
        if max_start >= min_start - TOLERANCE {
            min_start -= TOLERANCE;
        } else {
            // Короткий ролик: окно от 2 с до последнего допустимого старта.
            min_start = 2.0_f64.min(max_start.max(0.0));
        }
    }
    if max_start < 0.0 || min_start + bd > clip_duration - TAIL_GUARD + 1e-6 || max_start < min_start {
        return Err(format!(
            "баннер {bd:.1} с не помещается в клип {clip_duration:.1} с (нужно ещё 3 с в конце)"
        ));
    }
    let center = (min_start + max_start) / 2.0;
    let mut best: Option<((f64, f64), f64)> = None;
    for pair in speech.windows(2) {
        let (gap_start, gap_end) = (pair[0].1, pair[1].0);
        if gap_end <= gap_start {
            continue;
        }
        let lo = gap_start.max(min_start);
        let hi = gap_end.min(max_start);
        if hi < lo {
            continue;
        }
        let key = (gap_end - gap_start, -((gap_start + gap_end) / 2.0 - center).abs());
        if best.map(|(k, _)| key > k).unwrap_or(true) {
            best = Some((key, lo));
        }
    }
    let start = best.map(|(_, lo)| lo).unwrap_or(center);
    let start = (start.clamp(min_start, max_start) * 10.0).round() / 10.0;
    Ok((start, ((start + bd) * 1000.0).round() / 1000.0))
}

/// Громкость основного звука: `duck` на `[s, e]` с плавными рампами 0,15 с.
pub fn duck_filter(start: f64, end: f64, duck: f64) -> String {
    let ramp = 0.15;
    let (s, e, d) = (format!("{start:.3}"), format!("{end:.3}"), format!("{:.3}", duck.clamp(0.0, 1.0)));
    format!(
        "volume=volume='if(between(t,{s},{e}),{d}+(1-{d})*max(1-min(1,(t-{s})/{ramp}),min(1,(t-{e}+{ramp})/{ramp})),1)':eval=frame"
    )
}

#[derive(Debug, Clone)]
struct BannerMedia {
    is_still: bool,
    is_gif: bool,
    duration: f64,
    has_audio: bool,
    codec: String,
    width: u32,
    height: u32,
}

fn probe_banner(tc: &Toolchain, path: &Path) -> Result<BannerMedia, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let out = std::process::Command::new(&tc.ffprobe)
        .args([
            "-v", "error", "-show_entries",
            "stream=codec_type,codec_name,width,height:format=duration",
            "-of", "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("ffprobe не запустился: {e}"))?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "не удалось прочитать файл баннера".to_string())?;
    let streams = json["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .ok_or_else(|| "в файле баннера нет изображения".to_string())?;
    let has_audio = streams.iter().any(|s| s["codec_type"] == "audio");
    let is_still = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp");
    let duration = json["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    Ok(BannerMedia {
        is_still,
        is_gif: ext == "gif",
        duration,
        has_audio: has_audio && !is_still,
        codec: video["codec_name"].as_str().unwrap_or("").to_string(),
        width: video["width"].as_u64().unwrap_or(0) as u32,
        height: video["height"].as_u64().unwrap_or(0) as u32,
    })
}

/// Цвет фона по 4 углам первого кадра; если углы не зелёные — стандартный зелёный.
pub fn detect_green_key_color(tc: &Toolchain, path: &Path) -> String {
    let frames = crate::yunet::grab_frames_at(tc, path, 160, 160, &[0.0], 160);
    let Some(f) = frames.first() else {
        return DEFAULT_GREEN.to_string();
    };
    let pw = (f.width / 8).clamp(2, 20);
    let ph = (f.height / 8).clamp(2, 20);
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();
    for (x0, y0) in [(0, 0), (f.width - pw, 0), (0, f.height - ph), (f.width - pw, f.height - ph)] {
        for y in y0..y0 + ph {
            for x in x0..x0 + pw {
                let [r, g, b] = f.rgb(x, y);
                rs.push(r);
                gs.push(g);
                bs.push(b);
            }
        }
    }
    let med = |v: &mut Vec<u8>| {
        v.sort_unstable();
        v[v.len() / 2]
    };
    let (r, g, b) = (med(&mut rs), med(&mut gs), med(&mut bs));
    if is_green(r, g, b) {
        format!("0x{r:02X}{g:02X}{b:02X}")
    } else {
        DEFAULT_GREEN.to_string()
    }
}

/// Зелёный в терминах HSV OpenCV: H∈[35,95] (из 180), S≥40, V≥40.
fn is_green(r: u8, g: u8, b: u8) -> bool {
    let (rf, gf, bf) = (r as f64, g as f64, b as f64);
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    if max < 40.0 || max <= 0.0 {
        return false;
    }
    let s = (max - min) / max * 255.0;
    if s < 40.0 {
        return false;
    }
    let d = max - min;
    let h_deg = if max == rf {
        60.0 * (((gf - bf) / d) % 6.0)
    } else if max == gf {
        60.0 * ((bf - rf) / d + 2.0)
    } else {
        60.0 * ((rf - gf) / d + 4.0)
    };
    let h = (if h_deg < 0.0 { h_deg + 360.0 } else { h_deg }) / 2.0;
    (35.0..=95.0).contains(&h)
}

fn even(v: u32) -> u32 {
    (v & !1).max(2)
}

/// Накладывает баннер на готовый клип. Возвращает окно вставки.
pub fn apply(
    tc: &Toolchain,
    clip: &Path,
    clip_duration: f64,
    out_w: u32,
    out_h: u32,
    opts: &TimedBannerOptions,
    speech: &[(f64, f64)],
    encoder: &str,
) -> Result<(f64, f64), String> {
    let banner = crate::media_server::normalize_fs_path(opts.path.trim());
    crate::ffmpeg::ensure_file(&banner).map_err(|e| format!("баннер с озвучкой: {e}"))?;
    let media = probe_banner(tc, &banner)?;
    let bd = if media.is_still || media.duration <= 0.05 {
        opts.still_duration.clamp(1.0, 30.0)
    } else {
        media.duration.min(60.0)
    };
    let (s, e) = compute_window(clip_duration, bd, speech, opts.window_start, opts.window_end)?;

    let mode = opts.key_mode.trim().to_ascii_lowercase();
    let color = if mode == "green" {
        if opts.key_color.trim().is_empty() {
            detect_green_key_color(tc, &banner)
        } else {
            normalize_key_color(&opts.key_color)
        }
    } else {
        DEFAULT_GREEN.to_string()
    };
    let key = key_filter(&mode, &color, opts.similarity, opts.blend);

    let ratio = (opts.scale.clamp(10.0, 100.0)) / 100.0;
    let mut bw = even((out_w as f64 * ratio).round() as u32);
    let mut bh = if media.width > 0 {
        even((bw as f64 * media.height as f64 / media.width as f64).round() as u32)
    } else {
        even(bw / 2)
    };
    if bh > out_h {
        let k = out_h as f64 / bh as f64;
        bw = even((bw as f64 * k) as u32);
        bh = even(out_h);
    }
    let x = ((out_w as f64 * opts.x / 100.0 - bw as f64 / 2.0).round() as i64).clamp(0, (out_w - bw.min(out_w)) as i64);
    let y = ((out_h as f64 * opts.y / 100.0 - bh as f64 / 2.0).round() as i64).clamp(0, (out_h - bh.min(out_h)) as i64);

    let mut chain = format!("[1:v]format=rgba,setpts=PTS-STARTPTS+{s:.3}/TB");
    if !key.is_empty() {
        chain.push_str(&format!(",{key},format=rgba"));
    }
    chain.push_str(&format!(",fps=30,scale={bw}:{bh},format=rgba[bn]"));
    let mut graph = vec![
        chain,
        format!(
            "[0:v][bn]overlay={x}:{y}:format=auto:eof_action=pass:enable='between(t,{s:.3},{e:.3})',format=yuv420p[v]"
        ),
    ];
    let clip_info = crate::media::probe(tc, clip)?;
    let mix_audio = media.has_audio && clip_info.has_audio;
    if mix_audio {
        let vol = (opts.volume.clamp(0.0, 200.0)) / 100.0;
        let duck = opts.duck.clamp(0.0, 100.0) / 100.0;
        let delay_ms = (s * 1000.0).round() as u64;
        graph.push(format!(
            "[0:a]aformat=sample_rates=48000:channel_layouts=stereo,{}[a0]",
            duck_filter(s, e, duck)
        ));
        graph.push(format!(
            "[1:a]aformat=sample_rates=48000:channel_layouts=stereo,atrim=0:{bd:.3},volume={vol:.3},adelay=delays={delay_ms}:all=1[a1]"
        ));
        graph.push("[a0][a1]amix=inputs=2:duration=first:dropout_transition=0:normalize=0,alimiter=limit=0.95[a]".into());
    } else if media.has_audio && !clip_info.has_audio {
        let delay_ms = (s * 1000.0).round() as u64;
        graph.push(format!(
            "[1:a]aformat=sample_rates=48000:channel_layouts=stereo,atrim=0:{bd:.3},adelay=delays={delay_ms}:all=1,apad,atrim=0:{clip_duration:.3}[a]"
        ));
    }

    let tmp: PathBuf = clip.with_extension("banner.tmp.mp4");
    let build = |enc: &str, native_alpha: bool| -> Vec<String> {
        let mut a: Vec<String> = vec!["-nostdin".into(), "-hide_banner".into(), "-y".into(), "-loglevel".into(), "error".into()];
        a.push("-i".into());
        a.push(clip.to_string_lossy().into_owned());
        if media.is_still {
            a.extend(["-loop".into(), "1".into(), "-t".into(), format!("{bd:.3}")]);
        } else if media.is_gif {
            a.extend(["-t".into(), format!("{bd:.3}")]);
        } else if native_alpha {
            // Альфа VP8/VP9 читается только родным декодером libvpx.
            match media.codec.as_str() {
                "vp9" => a.extend(["-c:v".into(), "libvpx-vp9".into()]),
                "vp8" => a.extend(["-c:v".into(), "libvpx".into()]),
                _ => {}
            }
        }
        a.push("-i".into());
        a.push(banner.to_string_lossy().into_owned());
        a.push("-filter_complex".into());
        a.push(graph.join(";"));
        a.extend(["-map".into(), "[v]".into()]);
        if mix_audio || (media.has_audio && !clip_info.has_audio) {
            a.extend(["-map".into(), "[a]".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into(), "-ar".into(), "48000".into()]);
        } else if clip_info.has_audio {
            a.extend(["-map".into(), "0:a:0".into(), "-c:a".into(), "copy".into()]);
        }
        a.extend(["-c:v".into(), enc.to_string()]);
        if enc == "libx264" {
            a.extend(["-preset".into(), "veryfast".into(), "-crf".into(), "20".into()]);
        } else {
            a.extend(["-b:v".into(), "8M".into(), "-maxrate".into(), "10M".into(), "-bufsize".into(), "16M".into()]);
        }
        a.extend([
            "-pix_fmt".into(), "yuv420p".into(), "-r".into(), "30".into(),
            "-movflags".into(), "+faststart".into(),
            "-t".into(), format!("{clip_duration:.3}"),
            tmp.to_string_lossy().into_owned(),
        ]);
        a
    };
    let enc = if encoder == "h264_vulkan" { "libx264" } else { encoder };
    let attempts: Vec<(&str, bool)> = vec![(enc, true), ("libx264", true), ("libx264", false)];
    let mut last_err = String::new();
    for (enc_try, alpha) in attempts {
        let args = tc.apply_ffmpeg_limits(&build(enc_try, alpha));
        let out = crate::resources::command(&tc.ffmpeg, tc.limits)
            .args(&args)
            .output()
            .map_err(|e| format!("ffmpeg не запустился: {e}"))?;
        if out.status.success() && fs::metadata(&tmp).map(|m| m.len() > 1024).unwrap_or(false) {
            fs::rename(&tmp, clip).map_err(|e| format!("не удалось заменить клип: {e}"))?;
            return Ok((s, e));
        }
        last_err = String::from_utf8_lossy(&out.stderr).chars().take(300).collect();
        let _ = fs::remove_file(&tmp);
    }
    Err(format!("не удалось наложить баннер с озвучкой: {last_err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_color_is_normalized() {
        assert_eq!(normalize_key_color("#00b140"), "0x00B140");
        assert_eq!(normalize_key_color("0X12aBcD"), "0x12ABCD");
        assert_eq!(normalize_key_color("мусор"), DEFAULT_GREEN);
    }

    #[test]
    fn key_filters_by_mode() {
        assert!(key_filter("green", "#00ff00", 0.2, 0.1).starts_with("colorkey=0x00FF00"));
        assert!(key_filter("black", "", 0.2, 0.1).contains("lumakey"));
        assert!(key_filter("none", "", 0.2, 0.1).is_empty());
    }

    #[test]
    fn window_prefers_longest_pause() {
        let speech = vec![(9.0, 12.0), (12.3, 14.0), (16.5, 25.0)];
        let (s, e) = compute_window(40.0, 5.0, &speech, 10.0, 20.0).unwrap();
        assert!((s - 14.0).abs() < 0.11, "s={s}");
        assert!((e - 19.0).abs() < 0.11);
    }

    #[test]
    fn window_respects_tail_guard_and_short_clips() {
        let (s, e) = compute_window(22.0, 6.0, &[], 10.0, 20.0).unwrap();
        assert!(e <= 22.0 - 3.0 + 1e-6, "s={s} e={e}");
        let (s2, e2) = compute_window(12.0, 4.0, &[], 10.0, 20.0).unwrap();
        assert!(s2 >= 2.0 - 1e-6 && e2 <= 9.0 + 1e-6, "s={s2} e={e2}");
        assert!(compute_window(5.0, 4.0, &[], 10.0, 20.0).is_err());
    }

    #[test]
    fn duck_filter_has_ramps() {
        let f = duck_filter(10.0, 15.0, 0.25);
        assert!(f.contains("between(t,10.000,15.000)"));
        assert!(f.contains("eval=frame"));
    }

    #[test]
    fn green_detection() {
        assert!(is_green(0, 177, 64));
        assert!(!is_green(200, 30, 30));
        assert!(!is_green(10, 10, 10));
    }
}
