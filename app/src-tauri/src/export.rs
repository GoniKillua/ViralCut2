//! Экспорт нарезок через ffmpeg: H.264, yuv420p, 30 fps, AAC 192k.
//!
//! Композиция кадра:
//! - 9:16 — второе видео на нижней половине, баннер поверх;
//! - 1:1 и 16:9 — второе видео в PiP-углу (низ-право), баннер поверх.
//! Звук берётся только из основного видео; у второго дорожка не подключается.

pub mod filter_graph;
pub mod packaging;
pub mod silence;

use crate::analyze::Moment;
use crate::ffmpeg::{ensure_file, Toolchain};
use crate::media::{self, MediaInfo};
use crate::subs::{self, SubtitleStyle};
pub use filter_graph::{even, filter_graph_custom_source_with_crop, Format};
#[cfg(test)]
pub use filter_graph::{filter_graph, filter_graph_mode, filter_graph_with};
pub use packaging::{
    build_clip_description, clock_file, default_project_dir, file_stem, generate_cover_jpeg,
    png_size, sanitize_file_name,
};
pub use silence::detect_voiced_segments;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub input: String,
    #[serde(default)]
    pub project: String,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub moments: Vec<Moment>,
    #[serde(default)]
    pub second_video: Option<String>,
    /// Композиция второго видео: `clean`, `dual` (50/50), `pip` (в углу).
    /// Пусто — авто (9:16 → dual, остальные → pip) для обратной совместимости.
    #[serde(default)]
    pub composition: String,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default = "default_banner_x")]
    pub banner_x: f64,
    #[serde(default = "default_banner_y")]
    pub banner_y: f64,
    /// Ширина баннера в процентах от ширины кадра (15–90, по умолчанию 40).
    #[serde(default = "default_banner_scale")]
    pub banner_scale: f64,
    #[serde(default)]
    pub output_dir: Option<String>,
    /// Субтитры: включены ли, где SRT и какой стиль.
    #[serde(default)]
    pub subs: SubtitleOptions,
    #[serde(default)]
    pub clip_subs: std::collections::HashMap<usize, SubtitleStyle>,
    /// Лимит ресурсов 20–100 %; ffmpeg получает `-threads`.
    #[serde(default)]
    pub resource_percent: Option<u32>,
    /// Энкодер: `auto`, `libx264`, `videotoolbox`, `mf`, `nvenc`, `openh264`.
    #[serde(default)]
    pub encoder: Option<String>,
    /// Плавный авто-кроп по лицу (если выключен — статичный `crop_x`).
    #[serde(default)]
    pub crop_track: bool,
    /// Ручной горизонтальный центр кропа (0..100, по умолчанию 50).
    #[serde(default = "default_crop_x")]
    pub crop_x: f64,
    /// Ручной вертикальный центр кропа (0..100, по умолчанию 50).
    #[serde(default = "default_crop_y")]
    pub crop_y: f64,
    /// Масштаб (зум) кадра в процентах (100..250, по умолчанию 100).
    #[serde(default = "default_crop_zoom")]
    pub crop_zoom: f64,
    /// Плавность авто-кропа (10..100, по умолчанию 70).
    #[serde(default = "default_crop_smooth")]
    pub crop_smooth: f64,
    /// Мёртвая зона авто-кропа (0..25 %, по умолчанию 8).
    #[serde(default = "default_crop_dead_zone")]
    pub crop_dead_zone: f64,
    /// Разное смещение старта второго видео для каждого клипа пачки (анти-дубликат видеоряда).
    #[serde(default)]
    pub second_random_offset: bool,
    /// Вжигать ли экранный заголовок-хук на первые секунды каждого клипа.
    #[serde(default)]
    pub hook_enabled: bool,
    /// Длительность показа заголовка-хука в секундах (по умолчанию 3.0 с).
    #[serde(default = "default_hook_duration")]
    pub hook_duration: f64,
    /// Положение заголовка-хука по вертикали в % от высоты кадра (по умолчанию 18 %).
    #[serde(default = "default_hook_y")]
    pub hook_y: f64,
    /// Скорость воспроизведения клипа (0.8..=1.5, по умолчанию 1.0).
    #[serde(default = "default_speed")]
    pub speed: f64,
    /// Необязательная фоновая музыка под голос (MP3 / M4A / WAV).
    #[serde(default)]
    pub music_path: Option<String>,
    /// Громкость фоновой музыки в % (0..=100, по умолчанию 22 %).
    #[serde(default = "default_music_volume")]
    pub music_volume: f64,
    /// Автоматическое приглушение музыки во время речи (Auto-Ducking).
    #[serde(default = "default_true")]
    pub music_ducking: bool,
    /// Вырезать ли затяжные паузы тишины (> 0.6 с) внутри клипа.
    #[serde(default)]
    pub trim_silence: bool,
    /// Называть ли выходные файлы по тексту заголовка-хука (`01_Заголовок.mp4`).
    #[serde(default)]
    pub named_files: bool,
    /// Сохранять ли готовую вертикальную обложку (`*_cover.jpg`) рядом с каждым MP4.
    #[serde(default)]
    pub generate_covers: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleOptions {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub srt: Option<String>,
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default = "default_sub_size")]
    pub size: u32,
    #[serde(default = "subs::default_x")]
    pub x_percent: f64,
    #[serde(default = "default_sub_y")]
    pub y_percent: f64,
    #[serde(default = "default_sub_color")]
    pub color: String,
    #[serde(default = "default_sub_outline")]
    pub outline: f64,
    #[serde(default = "default_sub_style")]
    pub style_id: String,
    #[serde(default)]
    pub font: String,
    #[serde(default)]
    pub uppercase: bool,
}

fn default_lang() -> String {
    "auto".to_string()
}
fn default_sub_size() -> u32 {
    subs::DEFAULT_SIZE_PX
}
fn default_sub_y() -> f64 {
    subs::DEFAULT_Y_PERCENT
}
fn default_sub_color() -> String {
    subs::DEFAULT_COLOR.to_string()
}
fn default_sub_outline() -> f64 {
    subs::DEFAULT_OUTLINE_PX
}
fn default_sub_style() -> String {
    "classic".to_string()
}

impl Default for SubtitleOptions {
    fn default() -> Self {
        Self {
            enabled: false,
            srt: None,
            lang: default_lang(),
            size: default_sub_size(),
            x_percent: subs::default_x(),
            y_percent: default_sub_y(),
            color: default_sub_color(),
            outline: default_sub_outline(),
            style_id: default_sub_style(),
            font: String::new(),
            uppercase: false,
        }
    }
}

impl SubtitleOptions {
    pub fn style(&self) -> SubtitleStyle {
        SubtitleStyle {
            size: self.size,
            x_percent: self.x_percent,
            y_percent: self.y_percent,
            color: self.color.clone(),
            outline: self.outline,
            style_id: self.style_id.clone(),
            font: self.font.clone(),
            uppercase: self.uppercase,
        }
    }
}

fn default_format() -> String {
    "9:16".to_string()
}
fn default_banner_x() -> f64 {
    50.0
}
fn default_banner_y() -> f64 {
    86.0
}
fn default_banner_scale() -> f64 {
    40.0
}
fn default_crop_x() -> f64 {
    50.0
}
fn default_crop_y() -> f64 {
    50.0
}
fn default_crop_zoom() -> f64 {
    100.0
}
fn default_crop_smooth() -> f64 {
    70.0
}
fn default_crop_dead_zone() -> f64 {
    8.0
}
fn default_hook_duration() -> f64 {
    3.0
}
fn default_hook_y() -> f64 {
    18.0
}
fn default_speed() -> f64 {
    1.0
}
fn default_music_volume() -> f64 {
    22.0
}
fn default_true() -> bool {
    true
}

/// Детерминированное смещение старта второго видео для каждого клипа пачки (совпадает 1:1 с превью).
pub fn calc_second_offset(
    clip_index: usize,
    moment_id: usize,
    moment_start: f64,
    second_duration: f64,
) -> f64 {
    let span = (second_duration - 2.0).floor();
    if !span.is_finite() || span < 2.0 {
        return 0.0;
    }
    let modulus = span as u64;
    let seed = (clip_index as u64)
        .wrapping_mul(37)
        .wrapping_add((moment_id as u64).wrapping_mul(19))
        .wrapping_add((moment_start.max(0.0).round() as u64).wrapping_mul(7));
    (seed % modulus) as f64
}

#[derive(Debug, Clone)]
pub struct ExportTick {
    /// Индекс текущего клипа, 0-based.
    pub completed: usize,
    pub total: usize,
    /// Процент внутри текущего клипа, 0–100.
    pub clip_percent: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedFile {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub size_bytes: u64,
    pub index: usize,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub folder: String,
    pub files: Vec<ExportedFile>,
    /// SRT, которым вжигали субтитры (если они включены).
    pub srt_path: Option<String>,
    /// В сколько клипов субтитры реально попали (были реплики).
    pub subtitled_clips: usize,
}

/// Безопасные границы клипа: `clamp` не должен получить min > max.
///
/// Раньше вызов `moment.end.clamp(start + 0.2, duration)` паниковал, если
/// момент начинался ближе 0,2 с к концу файла: фоновый поток умирал, а задача
/// навсегда оставалась «в работе».
fn clip_bounds(start: f64, end: f64, duration: f64) -> Result<(f64, f64, f64), String> {
    if !start.is_finite() || !end.is_finite() {
        return Err("некорректные таймкоды".to_string());
    }
    if !duration.is_finite() || duration < 0.2 {
        return Err("видео короче 0,2 с — экспорт невозможен".to_string());
    }
    let latest_start = (duration - 0.2).max(0.0);
    let start = start.clamp(0.0, latest_start);
    let end = end.clamp(start + 0.2, duration);
    let length = end - start;
    if length + 1e-9 < 0.2 {
        return Err("клип короче 0,2 с".to_string());
    }
    Ok((start, end, length))
}

/// Режет выбранные моменты в отдельные mp4.
pub fn export(
    tc: &Toolchain,
    options: &ExportOptions,
    progress: &mut dyn FnMut(ExportTick),
) -> Result<ExportResult, String> {
    if options.moments.is_empty() {
        return Err("не выбрано ни одного момента".to_string());
    }

    let input = PathBuf::from(&options.input);
    ensure_file(&input)?;
    // Лимит ресурсов из настроек главнее того, с которым создан Toolchain:
    // так `-threads` и nice действуют на каждый клип, откуда бы ни позвали.
    let requested = crate::resources::ResourceLimit::from_option(options.resource_percent)?;
    let toolchain = if requested.percent() == tc.limits.percent() {
        tc.clone()
    } else {
        Toolchain::discover_with(requested)?
    };
    let tc = &toolchain;
    let media = media::probe(tc, &input)?;
    let format = Format::parse(&options.format)?;

    let comp_norm = options.composition.trim().to_ascii_lowercase();
    let second = if comp_norm == "blur" || comp_norm == "clean" {
        None
    } else {
        optional_file(options.second_video.as_deref(), "второе видео")?
    };
    let second_duration = second
        .as_deref()
        .and_then(|p| media::probe(tc, p).ok())
        .map(|m| m.duration)
        .unwrap_or(0.0);
    let music = optional_file(options.music_path.as_deref(), "фоновая музыка")?;
    let eff_speed = if options.speed.is_finite() {
        options.speed.clamp(0.8, 1.5)
    } else {
        1.0
    };
    let banner = optional_file(options.banner.as_deref(), "баннер")?;
    let banner_size = match &banner {
        Some(path) => Some(png_size(path)?),
        None => None,
    };
    if !options.banner_x.is_finite() || !options.banner_y.is_finite() {
        return Err("координаты баннера должны быть числами".to_string());
    }

    let srt_cues = prepare_subtitles(&options.subs)?;
    let encoder = encoder_name(options.encoder.as_deref())?;

    let project = sanitize_file_name(&options.project);
    let project = if project == "clip" && options.project.trim().is_empty() {
        sanitize_file_name(&file_stem(&input))
    } else {
        project
    };
    let folder = match options
        .output_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(custom) => PathBuf::from(custom),
        None => default_project_dir(&project)?,
    };
    fs::create_dir_all(&folder)
        .map_err(|e| format!("не удалось создать папку {}: {e}", folder.display()))?;

    let stem = sanitize_file_name(&file_stem(&input));
    let total = options.moments.len();
    let mut files: Vec<ExportedFile> = Vec::with_capacity(total);
    let mut subtitled_clips = 0usize;

    let mut passport_blocks: Vec<String> = Vec::with_capacity(total);

    for (index, moment) in options.moments.iter().enumerate() {
        if !moment.start.is_finite() || !moment.end.is_finite() {
            return Err(format!("момент {} содержит некорректные таймкоды", index + 1));
        }
        let (start, end, duration) = clip_bounds(moment.start, moment.end, media.duration)
            .map_err(|err| format!("момент {}: {err}", index + 1))?;

        let raw_hook_title = moment
            .hook
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                srt_cues.as_deref().and_then(|list| {
                    list.iter()
                        .find(|c| c.end > start + 0.1 && c.start < end)
                        .map(|c| {
                            c.text
                                .split_whitespace()
                                .take(6)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                })
            });

        let file_stem_part = if options.named_files {
            if let Some(ref title) = raw_hook_title {
                let slug: String = sanitize_file_name(title).chars().take(42).collect();
                let slug = slug.trim_matches('_').to_string();
                if !slug.is_empty() {
                    format!("{:02}_{slug}", index + 1)
                } else {
                    format!("{stem}_{:02}_{}", index + 1, clock_file(start))
                }
            } else {
                format!("{stem}_{:02}_{}", index + 1, clock_file(start))
            }
        } else {
            format!("{stem}_{:02}_{}", index + 1, clock_file(start))
        };

        let mut output = folder.join(format!("{file_stem_part}.mp4"));
        if files.iter().any(|f| Path::new(&f.path) == output) {
            output = folder.join(format!("{file_stem_part}_{}.mp4", clock_file(start)));
        }

        progress(ExportTick {
            completed: index,
            total,
            clip_percent: 0.0,
        });

        // Автовырезка длинных пауз (> 0.6 с), если включена и есть звук.
        let keep_segments: Vec<(f64, f64)> = if options.trim_silence && media.has_audio {
            detect_voiced_segments(tc, &input, start, duration)
        } else {
            vec![(0.0, duration)]
        };
        let has_jump_cuts = keep_segments.len() > 1;
        let kept_dur: f64 = keep_segments.iter().map(|(a, b)| (b - a).max(0.0)).sum();
        let out_duration = (kept_dur.max(0.2) / eff_speed).max(0.2);

        // Субтитры клипа + опциональный заголовок-хук (с точным пересчётом под вырезанные паузы и скорость).
        let mut clip_ass: Option<PathBuf> = None;
        let mut subs_filter: Option<String> = None;
        let hook_overlay = if options.hook_enabled {
            moment
                .hook
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .or_else(|| raw_hook_title.clone())
                .map(|t| subs::HookOverlay {
                    text: t,
                    duration: options.hook_duration.clamp(1.0, 8.0),
                    y_percent: options.hook_y.clamp(8.0, 90.0),
                })
        } else {
            None
        };
        if srt_cues.is_some() || hook_overlay.is_some() {
            let (width, height) = format.dims();
            let style = options.clip_subs.get(&moment.id).cloned().unwrap_or_else(|| options.subs.style());
            match subs::write_clip_ass_transformed(
                srt_cues.as_deref(),
                start,
                duration,
                &keep_segments,
                eff_speed,
                out_duration,
                &style,
                hook_overlay.as_ref(),
                width,
                height,
            ) {
                Ok(Some(path)) => {
                    subs_filter = Some(subs::burn_filter(&path));
                    clip_ass = Some(path);
                    if srt_cues.is_some() {
                        subtitled_clips += 1;
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    return Err(format!("не удалось подготовить субтитры клипа: {err}"));
                }
            }
        }

        // Плавный авто-кроп по лицу (для режимов с обрезкой кадра; в режиме blur кадр виден целиком).
        let crop_x_expr: Option<String> = if options.crop_track && comp_norm != "blur" && !has_jump_cuts {
            let (out_w, out_h) = format.dims();
            let split_dual = second.is_some()
                && match comp_norm.as_str() {
                    "dual" => true,
                    "pip" => false,
                    _ => format == Format::Vertical,
                };
            let base_h = if split_dual { even(out_h / 2) } else { out_h };
            let slot_aspect = out_w as f64 / (base_h.max(1) as f64);
            match crate::facecrop::analyze_clip_for_slot(
                tc,
                &input,
                start,
                duration,
                options.crop_smooth,
                options.crop_dead_zone,
                slot_aspect,
                options.crop_zoom,
            ) {
                Ok(traj) if traj.available && traj.face_coverage_pct > 5.0 => {
                    Some(crate::facecrop::ffmpeg_crop_x_expr(&traj.points, out_w))
                }
                _ => None,
            }
        } else {
            None
        };

        let second_offset = if options.second_random_offset {
            calc_second_offset(index, moment.id, start, second_duration)
        } else {
            0.0
        };

        let build_for_encoder = |enc: &str| -> Vec<String> {
            if !has_jump_cuts && (eff_speed - 1.0).abs() < 0.005 && music.is_none() {
                build_args_with_offset_crop(
                    &input,
                    &media,
                    format,
                    start,
                    duration,
                    second.as_deref(),
                    second_offset,
                    &options.composition,
                    banner.as_deref(),
                    banner_size,
                    options.banner_x,
                    options.banner_y,
                    options.banner_scale,
                    options.crop_x,
                    options.crop_y,
                    options.crop_zoom,
                    crop_x_expr.as_deref(),
                    subs_filter.as_deref(),
                    enc,
                    &output,
                )
            } else {
                build_args_advanced(
                    &input,
                    &media,
                    format,
                    start,
                    duration,
                    out_duration,
                    &keep_segments,
                    eff_speed,
                    second.as_deref(),
                    second_offset,
                    &options.composition,
                    banner.as_deref(),
                    banner_size,
                    options.banner_x,
                    options.banner_y,
                    options.banner_scale,
                    options.crop_x,
                    options.crop_y,
                    options.crop_zoom,
                    crop_x_expr.as_deref(),
                    subs_filter.as_deref(),
                    music.as_deref(),
                    options.music_volume,
                    options.music_ducking,
                    enc,
                    &output,
                )
            }
        };
        let args = build_for_encoder(encoder);
        let output_display = output.to_string_lossy().into_owned();
        let is_auto_encoder = options
            .encoder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.eq_ignore_ascii_case("auto"))
            .unwrap_or(true);

        let mut rendered = tc.run_with_progress(&args, out_duration, &mut |percent| {
            progress(ExportTick {
                completed: index,
                total,
                clip_percent: percent,
            });
        });
        if rendered.is_err() && is_auto_encoder && encoder != "libx264" && !crate::ffmpeg::cancel_requested() {
            let _ = fs::remove_file(&output);
            let sw_args = build_for_encoder("libx264");
            rendered = tc.run_with_progress(&sw_args, out_duration, &mut |percent| {
                progress(ExportTick {
                    completed: index,
                    total,
                    clip_percent: percent,
                });
            });
        }
        if let Some(path) = clip_ass {
            let _ = fs::remove_file(path);
        }
        rendered?;

        let size_bytes = fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
        if size_bytes < 1024 {
            return Err(format!(
                "ffmpeg создал пустой файл: {} — проверьте исходник и наложения",
                output.display()
            ));
        }

        let cover_path = if options.generate_covers {
            let cov = output.with_file_name(format!(
                "{}_cover.jpg",
                output.file_stem().and_then(|s| s.to_str()).unwrap_or("clip")
            ));
            generate_cover_jpeg(
                tc,
                &output,
                out_duration,
                if !options.hook_enabled { raw_hook_title.as_deref() } else { None },
                format,
                &cov,
            )
            .ok()
            .map(|_| cov.to_string_lossy().into_owned())
        } else {
            None
        };

        let description = build_clip_description(
            index,
            raw_hook_title.as_deref(),
            srt_cues.as_deref(),
            start,
            end,
            &options.project,
        );
        passport_blocks.push(format!(
            "=== Клип {:02}: {} ({} – {}) ===\nФайл: {}\n{}\n",
            index + 1,
            raw_hook_title.as_deref().unwrap_or("Момент"),
            clock_file(start).replace('-', ":"),
            clock_file(end).replace('-', ":"),
            output.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            description
        ));

        files.push(ExportedFile {
            path: output_display,
            cover_path,
            description: Some(description),
            size_bytes,
            index,
            start: round(start, 2),
            end: round(end, 2),
        });
    }

    if !passport_blocks.is_empty() {
        let _ = fs::write(
            folder.join("ПАСПОРТ_ПАЧКИ.txt"),
            passport_blocks.join("\n"),
        );
    }

    Ok(ExportResult {
        folder: folder.to_string_lossy().into_owned(),
        files,
        srt_path: options.subs.srt.clone(),
        subtitled_clips,
    })
}

/// Имя энкодера ffmpeg. `auto` — аппаратный на macOS/Windows, CPU на остальных.
fn encoder_name(raw: Option<&str>) -> Result<&'static str, String> {
    let value = raw.map(str::trim).filter(|value| !value.is_empty()).unwrap_or("auto");
    match value.to_ascii_lowercase().as_str() {
        "auto" => {
            if cfg!(target_os = "macos") {
                Ok("h264_videotoolbox")
            } else if cfg!(target_os = "windows") {
                Ok("h264_mf")
            } else {
                Ok("libx264")
            }
        }
        "cpu" | "x264" | "libx264" => Ok("libx264"),
        "videotoolbox" | "h264_videotoolbox" => Ok("h264_videotoolbox"),
        "mf" | "mediafoundation" | "h264_mf" => Ok("h264_mf"),
        "nvenc" | "h264_nvenc" => Ok("h264_nvenc"),
        "openh264" | "libopenh264" => Ok("libopenh264"),
        other => Err(format!(
            "неизвестный энкодер «{other}»: допустимы auto, cpu/libx264, videotoolbox, mf, nvenc, openh264"
        )),
    }
}

/// Целевая громкость для лент: TikTok/Reels/Shorts ждут около −14 LUFS.
/// Однопроходный loudnorm держит интеграл ±1 LU на речи; пик ограничен −1,5 dBTP.
pub const LOUDNORM: &str = "loudnorm=I=-14:TP=-1.5:LRA=11";

#[allow(dead_code, clippy::too_many_arguments)]
fn build_args(
    input: &Path,
    media: &MediaInfo,
    format: Format,
    start: f64,
    duration: f64,
    second: Option<&Path>,
    composition: &str,
    banner: Option<&Path>,
    banner_size: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
    encoder: &str,
    output: &Path,
) -> Vec<String> {
    build_args_with_offset(
        input,
        media,
        format,
        start,
        duration,
        second,
        0.0,
        composition,
        banner,
        banner_size,
        banner_x,
        banner_y,
        banner_scale,
        crop_x,
        crop_x_expr,
        subs_filter,
        encoder,
        output,
    )
}

#[allow(dead_code, clippy::too_many_arguments)]
fn build_args_with_offset(
    input: &Path,
    media: &MediaInfo,
    format: Format,
    start: f64,
    duration: f64,
    second: Option<&Path>,
    second_offset: f64,
    composition: &str,
    banner: Option<&Path>,
    banner_size: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
    encoder: &str,
    output: &Path,
) -> Vec<String> {
    build_args_with_offset_crop(
        input,
        media,
        format,
        start,
        duration,
        second,
        second_offset,
        composition,
        banner,
        banner_size,
        banner_x,
        banner_y,
        banner_scale,
        crop_x,
        50.0,
        100.0,
        crop_x_expr,
        subs_filter,
        encoder,
        output,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_args_with_offset_crop(
    input: &Path,
    media: &MediaInfo,
    format: Format,
    start: f64,
    duration: f64,
    second: Option<&Path>,
    second_offset: f64,
    composition: &str,
    banner: Option<&Path>,
    banner_size: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_y: f64,
    crop_zoom: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
    encoder: &str,
    output: &Path,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
        "-ss".into(),
        secs(start),
        "-i".into(),
        input.to_string_lossy().into_owned(),
    ];

    if let Some(path) = second {
        args.push("-stream_loop".into());
        args.push("-1".into());
        if second_offset > 0.05 {
            args.push("-ss".into());
            args.push(secs(second_offset));
        }
        args.push("-i".into());
        args.push(path.to_string_lossy().into_owned());
    }
    if let Some(path) = banner {
        args.push("-loop".into());
        args.push("1".into());
        args.push("-i".into());
        args.push(path.to_string_lossy().into_owned());
    }

    let graph = filter_graph_custom_source_with_crop(
        "0:v",
        format,
        second.is_some(),
        composition,
        banner_size,
        banner_x,
        banner_y,
        banner_scale,
        crop_x,
        crop_y,
        crop_zoom,
        crop_x_expr,
        subs_filter,
    );
    args.push("-filter_complex".into());
    args.push(graph);
    args.push("-map".into());
    args.push("[v]".into());

    if media.has_audio {
        args.push("-map".into());
        args.push("0:a:0?".into());
        // −14 LUFS — норма площадок: ролик не будет тише или громче соседей в ленте.
        args.push("-af".into());
        args.push(LOUDNORM.into());
        args.push("-c:a".into());
        args.push("aac".into());
        args.push("-b:a".into());
        args.push("192k".into());
        args.push("-ar".into());
        args.push("48000".into());
    } else {
        args.push("-an".into());
    }

    args.push("-c:v".into());
    args.push(encoder.to_string());
    if encoder == "libx264" {
        for value in ["-preset", "veryfast", "-crf", "20"] {
            args.push(value.into());
        }
    } else {
        if encoder == "h264_videotoolbox" {
            for value in ["-allow_sw", "1"] {
                args.push(value.into());
            }
        }
        // Аппаратные энкодеры и OpenH264 работают в режиме битрейта.
        for value in ["-b:v", "8M", "-maxrate", "10M", "-bufsize", "16M"] {
            args.push(value.into());
        }
    }
    for value in [
        "-pix_fmt",
        "yuv420p",
        "-r",
        "30",
        "-movflags",
        "+faststart",
        "-t",
        &secs(duration),
        "-progress",
        "pipe:1",
        "-nostats",
    ] {
        args.push(value.into());
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

#[allow(clippy::too_many_arguments)]
fn build_args_advanced(
    input: &Path,
    media: &MediaInfo,
    format: Format,
    start: f64,
    raw_duration: f64,
    out_duration: f64,
    keep_segments: &[(f64, f64)],
    speed: f64,
    second: Option<&Path>,
    second_offset: f64,
    composition: &str,
    banner: Option<&Path>,
    banner_size: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_y: f64,
    crop_zoom: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
    music: Option<&Path>,
    music_volume: f64,
    music_ducking: bool,
    encoder: &str,
    output: &Path,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
        "-ss".into(),
        secs(start),
        "-t".into(),
        secs((raw_duration + 0.35).max(0.4)),
        "-i".into(),
        input.to_string_lossy().into_owned(),
    ];

    let mut next_input = 1usize;
    let comp_norm = composition.trim().to_ascii_lowercase();
    let use_second = second.is_some() && comp_norm != "blur";
    if use_second {
        if let Some(path) = second {
            args.push("-stream_loop".into());
            args.push("-1".into());
            if second_offset > 0.05 {
                args.push("-ss".into());
                args.push(secs(second_offset));
            }
            args.push("-i".into());
            args.push(path.to_string_lossy().into_owned());
            next_input += 1;
        }
    }
    if let Some(path) = banner {
        args.push("-loop".into());
        args.push("1".into());
        args.push("-i".into());
        args.push(path.to_string_lossy().into_owned());
        next_input += 1;
    }
    let music_idx = if let Some(path) = music {
        let idx = next_input;
        args.push("-stream_loop".into());
        args.push("-1".into());
        args.push("-i".into());
        args.push(path.to_string_lossy().into_owned());
        Some(idx)
    } else {
        None
    };

    let mut graph_parts: Vec<String> = Vec::new();
    let has_cuts = keep_segments.len() > 1;
    let mut v_src = "0:v".to_string();
    let mut a_src = "0:a".to_string();

    if has_cuts {
        let mut v_labels = Vec::with_capacity(keep_segments.len());
        let mut a_labels = Vec::with_capacity(keep_segments.len());
        for (i, &(s, e)) in keep_segments.iter().enumerate() {
            let s_cl = s.max(0.0);
            let e_cl = e.max(s_cl + 0.08);
            graph_parts.push(format!(
                "[0:v]trim=start={s_cl:.3}:end={e_cl:.3},setpts=PTS-STARTPTS[vj{i}]"
            ));
            v_labels.push(format!("[vj{i}]"));
            if media.has_audio {
                graph_parts.push(format!(
                    "[0:a]atrim=start={s_cl:.3}:end={e_cl:.3},asetpts=PTS-STARTPTS[aj{i}]"
                ));
                a_labels.push(format!("[aj{i}]"));
            }
        }
        graph_parts.push(format!(
            "{}concat=n={}:v=1:a=0[vcat]",
            v_labels.join(""),
            keep_segments.len()
        ));
        v_src = "vcat".to_string();
        if media.has_audio {
            graph_parts.push(format!(
                "{}concat=n={}:v=0:a=1[acat]",
                a_labels.join(""),
                keep_segments.len()
            ));
            a_src = "acat".to_string();
        }
    }

    if !has_cuts {
        graph_parts.push(format!(
            "[0:v]trim=start=0:end={raw_duration:.3},setpts=PTS-STARTPTS[vtrim]"
        ));
        v_src = "vtrim".to_string();
        if media.has_audio {
            graph_parts.push(format!(
                "[0:a]atrim=start=0:end={raw_duration:.3},asetpts=PTS-STARTPTS[atrim]"
            ));
            a_src = "atrim".to_string();
        }
    }

    let spd = speed.clamp(0.8, 1.5);
    if (spd - 1.0).abs() >= 0.005 {
        graph_parts.push(format!("[{v_src}]setpts=PTS/{spd:.4},fps=30[vspd]"));
        v_src = "vspd".to_string();
        if media.has_audio {
            graph_parts.push(format!("[{a_src}]atempo={spd:.4}[aspd]"));
            a_src = "aspd".to_string();
        }
    }

    let v_graph = filter_graph_custom_source_with_crop(
        &v_src,
        format,
        use_second,
        composition,
        banner_size,
        banner_x,
        banner_y,
        banner_scale,
        crop_x,
        crop_y,
        crop_zoom,
        crop_x_expr,
        subs_filter,
    );
    graph_parts.push(v_graph);

    let has_audio_out = if let Some(m_idx) = music_idx {
        let vol = (music_volume.clamp(0.0, 100.0) / 100.0).clamp(0.01, 1.0);
        if media.has_audio {
            if music_ducking {
                graph_parts.push(format!(
                    "[{a_src}]aformat=sample_rates=48000:channel_layouts=stereo,asplit=2[voice][sc];\
                     [{m_idx}:a:0]aformat=sample_rates=48000:channel_layouts=stereo,volume={vol:.3}[bgm];\
                     [bgm][sc]sidechaincompress=threshold=0.025:ratio=6:attack=25:release=320[ducked];\
                     [voice][ducked]amix=inputs=2:duration=first:dropout_transition=0:normalize=0,{LOUDNORM}[aout]"
                ));
            } else {
                graph_parts.push(format!(
                    "[{a_src}]aformat=sample_rates=48000:channel_layouts=stereo[voice];\
                     [{m_idx}:a:0]aformat=sample_rates=48000:channel_layouts=stereo,volume={vol:.3}[bgm];\
                     [voice][bgm]amix=inputs=2:duration=first:dropout_transition=0:normalize=0,{LOUDNORM}[aout]"
                ));
            }
        } else {
            graph_parts.push(format!(
                "[{m_idx}:a:0]aformat=sample_rates=48000:channel_layouts=stereo,volume={vol:.3},atrim=0:{:.3},asetpts=PTS-STARTPTS[aout]",
                out_duration.max(0.2)
            ));
        }
        true
    } else if media.has_audio {
        graph_parts.push(format!(
            "[{a_src}]aformat=sample_rates=48000:channel_layouts=stereo,{LOUDNORM}[aout]"
        ));
        true
    } else {
        false
    };

    args.push("-filter_complex".into());
    args.push(graph_parts.join(";"));
    args.push("-map".into());
    args.push("[v]".into());

    if has_audio_out {
        args.push("-map".into());
        args.push("[aout]".into());
        args.push("-c:a".into());
        args.push("aac".into());
        args.push("-b:a".into());
        args.push("192k".into());
        args.push("-ar".into());
        args.push("48000".into());
    } else {
        args.push("-an".into());
    }

    args.push("-c:v".into());
    args.push(encoder.to_string());
    if encoder == "libx264" {
        for value in ["-preset", "veryfast", "-crf", "20"] {
            args.push(value.into());
        }
    } else {
        if encoder == "h264_videotoolbox" {
            for value in ["-allow_sw", "1"] {
                args.push(value.into());
            }
        }
        for value in ["-b:v", "8M", "-maxrate", "10M", "-bufsize", "16M"] {
            args.push(value.into());
        }
    }
    for value in [
        "-pix_fmt",
        "yuv420p",
        "-r",
        "30",
        "-movflags",
        "+faststart",
        "-t",
        &secs(out_duration.max(0.2)),
        "-progress",
        "pipe:1",
        "-nostats",
    ] {
        args.push(value.into());
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Читает SRT (вместе с пословными таймкодами `.words.json`), если субтитры включены.
fn prepare_subtitles(options: &SubtitleOptions) -> Result<Option<Vec<subs::Cue>>, String> {
    if !options.enabled {
        return Ok(None);
    }
    let raw = options
        .srt
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "субтитры включены, но текст ещё не распознан: нажмите «Сделать субтитры локально» или повторите экспорт".to_string()
        })?;
    let path = Path::new(raw);
    ensure_file(path)?;
    let cues = subs::load_cues_from_path(path)?;
    if cues.is_empty() {
        return Err("SRT пуст: в нём нет ни одной реплики".to_string());
    }
    Ok(Some(cues))
}

fn optional_file(raw: Option<&str>, label: &str) -> Result<Option<PathBuf>, String> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(path) => {
            let path = crate::media_server::normalize_fs_path(path);
            ensure_file(&path).map_err(|err| format!("{label}: {err}"))?;
            Ok(Some(path))
        }
        None => Ok(None),
    }
}

fn secs(value: f64) -> String {
    format!("{value:.3}")
}

fn round(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    (value * factor).round() / factor
}

#[cfg(test)]
mod tests;
