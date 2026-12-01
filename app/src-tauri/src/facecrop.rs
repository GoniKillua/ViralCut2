//! Плавный авто-кроп по лицу.
//!
//! На macOS использует лёгкий встроенный бинарник `vision_scan` (114 КБ, Apple Vision).
//! На Windows/Linux при отсутствии детектора честно откатывается к ручному `crop_x`
//! без падений. Сглаживание (мёртвая зона + EMA + лимит скорости ≤ 12 %/с)
//! гарантирует отсутствие «тряски» по порогам брифа §6.

use crate::ffmpeg::Toolchain;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropPoint {
    /// Время от начала клипа, секунды.
    pub t: f64,
    /// Центр кадра по горизонтали в процентах (0 = левый край, 50 = центр, 100 = правый).
    pub x_percent: f64,
    /// Найдено ли лицо на этом кадре.
    pub detected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceTrajectory {
    pub points: Vec<CropPoint>,
    pub avg_x_percent: f64,
    pub face_coverage_pct: f64,
    pub max_speed_pct_per_sec: f64,
    pub jumps: usize,
    pub available: bool,
}

#[derive(Debug, Deserialize)]
struct VisionScanItem {
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    faces: Vec<VisionFace>,
}

#[derive(Debug, Deserialize)]
struct VisionFace {
    x: f64,
    #[allow(dead_code)]
    y: f64,
    w: f64,
    h: f64,
    #[serde(default)]
    conf: f64,
}

/// Ищет бинарник детектора лиц (на macOS — `vision_scan`).
pub fn find_vision_scan() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    if let Some(raw) = std::env::var_os("VIRALCUT2_VISION_SCAN") {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../Resources/vision_scan"));
            candidates.push(dir.join("Resources/vision_scan"));
            let mut cur = Some(dir);
            for _ in 0..8 {
                if let Some(node) = cur {
                    candidates.push(node.join("app/src-tauri/resources/vision_scan"));
                    candidates.push(node.join("resources/vision_scan"));
                    candidates.push(node.join("tools/bin/vision_scan"));
                    cur = node.parent();
                } else {
                    break;
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("app/src-tauri/resources/vision_scan"));
        candidates.push(cwd.join("resources/vision_scan"));
        candidates.push(cwd.join("tools/bin/vision_scan"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Анализирует отрезок видео и строит плавную траекторию кропа по лицу (для 9:16 без зума).
#[allow(dead_code)]
pub fn analyze_clip(
    tc: &Toolchain,
    input: &Path,
    start: f64,
    duration: f64,
    smooth_pct: f64,
    dead_zone_pct: f64,
) -> Result<FaceTrajectory, String> {
    analyze_clip_for_slot(
        tc,
        input,
        start,
        duration,
        smooth_pct,
        dead_zone_pct,
        9.0 / 16.0,
        100.0,
    )
}

/// Переводит нормализованную X-координату центра лица в исходнике (`cx` 0..1)
/// в процент кропа (`0..100`) для `object-position: X%` и `crop=(iw-W)*(X/100)`,
/// чтобы лицо спикера оказывалось ровно по центру целевого слота.
pub fn face_cx_to_crop_percent(cx: f64, src_aspect: f64, slot_aspect: f64, zoom_pct: f64) -> f64 {
    let cx = cx.clamp(0.0, 1.0);
    let src_ar = if src_aspect.is_finite() && src_aspect > 0.05 { src_aspect } else { 16.0 / 9.0 };
    let slot_ar = if slot_aspect.is_finite() && slot_aspect > 0.05 { slot_aspect } else { 9.0 / 16.0 };
    let z = if zoom_pct.is_finite() { (zoom_pct / 100.0).clamp(1.0, 2.5) } else { 1.0 };
    let k = z * (src_ar / slot_ar).max(1.0);
    if k <= 1.02 {
        (cx * 100.0).clamp(0.0, 100.0)
    } else {
        (((cx * k - 0.5) / (k - 1.0)).clamp(0.0, 1.0)) * 100.0
    }
}

/// Анализирует отрезок видео с учётом пропорций слота (`slot_aspect = W/H`) и зума (`zoom_pct`, %).
#[allow(clippy::too_many_arguments)]
pub fn analyze_clip_for_slot(
    tc: &Toolchain,
    input: &Path,
    start: f64,
    duration: f64,
    smooth_pct: f64,
    dead_zone_pct: f64,
    slot_aspect: f64,
    zoom_pct: f64,
) -> Result<FaceTrajectory, String> {
    let Some(scanner) = find_vision_scan() else {
        return Ok(FaceTrajectory {
            points: vec![CropPoint { t: 0.0, x_percent: 50.0, detected: false }],
            avg_x_percent: 50.0,
            face_coverage_pct: 0.0,
            max_speed_pct_per_sec: 0.0,
            jumps: 0,
            available: false,
        });
    };

    let dur = duration.clamp(0.5, 600.0);
    // До 20 ключевых кадров равномерно по длине клипа (не чаще 1 кадра в секунду).
    let target_frames = (dur / 2.0).ceil().clamp(2.0, 20.0);
    let step = dur / target_frames;
    let fps = (1.0 / step).clamp(0.05, 1.0);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(format!(
        "viralcut2-face-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("не удалось создать папку для анализа лица: {e}"))?;

    let pattern = tmp_dir.join("frame_%03d.jpg");
    let raw_ff: Vec<String> = vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
        "-ss".into(),
        format!("{start:.3}"),
        "-t".into(),
        format!("{dur:.3}"),
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-vf".into(),
        format!("fps={fps:.4},scale=480:-2"),
        "-q:v".into(),
        "5".into(),
        "-frames:v".into(),
        (target_frames as usize).to_string(),
        pattern.to_string_lossy().into_owned(),
    ];
    let capped_ff = tc.apply_ffmpeg_limits(&raw_ff);
    let status = crate::resources::command(&tc.ffmpeg, tc.limits)
        .args(&capped_ff)
        .status()
        .map_err(|e| format!("ffmpeg не извлёк кадры для трекинга лица: {e}"))?;

    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err("не удалось извлечь кадры для анализа лица".to_string());
    }

    let mut frame_paths: Vec<PathBuf> = fs::read_dir(&tmp_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("jpg"))
        .collect();
    frame_paths.sort();

    if frame_paths.is_empty() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Ok(FaceTrajectory {
            points: vec![CropPoint { t: 0.0, x_percent: 50.0, detected: false }],
            avg_x_percent: 50.0,
            face_coverage_pct: 0.0,
            max_speed_pct_per_sec: 0.0,
            jumps: 0,
            available: true,
        });
    }

    let output = crate::resources::command(&scanner, tc.limits)
        .arg("--faces-only")
        .args(&frame_paths)
        .output()
        .map_err(|e| format!("vision_scan не запустился: {e}"))?;
    let _ = fs::remove_dir_all(&tmp_dir);

    if !output.status.success() {
        return Err("vision_scan завершился с ошибкой".to_string());
    }

    let scans: Vec<VisionScanItem> = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("ошибка разбора ответа vision_scan: {e}"))?;

    let mut raw: Vec<(f64, Option<f64>)> = Vec::with_capacity(scans.len());
    let mut prev_cx = 0.5_f64;
    for (idx, item) in scans.iter().enumerate() {
        let t = (idx as f64 * step).min(dur);
        let src_ar = if item.width > 0 && item.height > 0 {
            item.width as f64 / item.height as f64
        } else {
            16.0 / 9.0
        };
        let picked = pick_primary_face(&item.faces, prev_cx);
        if let Some(cx) = picked {
            prev_cx = cx;
            let x_pct = face_cx_to_crop_percent(cx, src_ar, slot_aspect, zoom_pct);
            raw.push((t, Some(x_pct)));
        } else {
            raw.push((t, None));
        }
    }

    Ok(smooth_trajectory(&raw, smooth_pct, dead_zone_pct, 12.0))
}

/// Выбирает главное лицо в кадре: приоритет крупному лицу ближе к прошлой позиции.
fn pick_primary_face(faces: &[VisionFace], prev_cx: f64) -> Option<f64> {
    faces
        .iter()
        .filter(|f| f.w > 0.03 && f.h > 0.03 && f.conf >= 0.25)
        .max_by(|a, b| {
            let score = |f: &VisionFace| {
                let area = f.w * f.h;
                let cx = f.x + f.w * 0.5;
                let proximity = 1.0 - (cx - prev_cx).abs().min(1.0) * 0.4;
                area * proximity * f.conf.max(0.5)
            };
            score(a)
                .partial_cmp(&score(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|f| (f.x + f.w * 0.5).clamp(0.0, 1.0))
}

/// Сглаживает сырую последовательность координат лица:
/// 1) мёртвая зона (`dead_zone_pct`, например 8%): мелкие покачивания игнорируются;
/// 2) EMA-фильтр по параметру плавности (`smooth_pct`, 10..100);
/// 3) жёсткое ограничение скорости (`max_speed_pct_per_sec`, ≤ 12 %/с).
pub fn smooth_trajectory(
    raw: &[(f64, Option<f64>)],
    smooth_pct: f64,
    dead_zone_pct: f64,
    max_speed_pct_per_sec: f64,
) -> FaceTrajectory {
    if raw.is_empty() {
        return FaceTrajectory {
            points: vec![CropPoint { t: 0.0, x_percent: 50.0, detected: false }],
            avg_x_percent: 50.0,
            face_coverage_pct: 0.0,
            max_speed_pct_per_sec: 0.0,
            jumps: 0,
            available: true,
        };
    }

    let first_x = raw.iter().find_map(|(_, x)| *x).unwrap_or(50.0);
    let dead = dead_zone_pct.clamp(0.0, 25.0);
    let alpha = (1.0 - smooth_pct.clamp(10.0, 98.0) / 100.0).clamp(0.08, 0.85);
    let max_speed = max_speed_pct_per_sec.clamp(2.0, 30.0);

    let mut points: Vec<CropPoint> = Vec::with_capacity(raw.len());
    let mut cur_x = first_x;
    let mut prev_t = raw[0].0;
    let mut detected_count = 0usize;
    let mut max_obs_speed = 0.0_f64;
    let mut jumps = 0usize;

    for (idx, &(t, maybe_x)) in raw.iter().enumerate() {
        let dt = (t - prev_t).max(0.1);
        let detected = maybe_x.is_some();
        if detected {
            detected_count += 1;
        }
        let target = maybe_x.unwrap_or(cur_x);
        let next_x = if idx == 0 {
            cur_x
        } else {
            let diff = target - cur_x;
            if diff.abs() <= dead {
                cur_x
            } else {
                let desired_step = diff * alpha;
                let max_step = max_speed * dt;
                (cur_x + desired_step.clamp(-max_step, max_step)).clamp(0.0, 100.0)
            }
        };
        if idx > 0 {
            let speed = (next_x - cur_x).abs() / dt;
            if speed > max_obs_speed {
                max_obs_speed = speed;
            }
            if (next_x - cur_x).abs() > max_speed * dt + 0.5 {
                jumps += 1;
            }
        }
        cur_x = next_x;
        prev_t = t;
        points.push(CropPoint {
            t: (t * 100.0).round() / 100.0,
            x_percent: (cur_x * 10.0).round() / 10.0,
            detected,
        });
    }

    let avg = points.iter().map(|p| p.x_percent).sum::<f64>() / points.len() as f64;
    let coverage = (detected_count as f64 / raw.len() as f64) * 100.0;

    FaceTrajectory {
        points,
        avg_x_percent: (avg * 10.0).round() / 10.0,
        face_coverage_pct: (coverage * 10.0).round() / 10.0,
        max_speed_pct_per_sec: (max_obs_speed * 10.0).round() / 10.0,
        jumps,
        available: true,
    }
}

/// Строит выражение `x` для фильтра ffmpeg `crop=W:H:'<expr>':(ih-H)/2`.
/// Если траектория почти статична (разброс < 2 %), возвращает константу;
/// иначе — кусочно-линейную интерполяцию между ключевыми точками.
pub fn ffmpeg_crop_x_expr(points: &[CropPoint], out_w: u32) -> String {
    if points.is_empty() {
        return format!("(iw-{out_w})/2");
    }
    let min_x = points.iter().map(|p| p.x_percent).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x_percent).fold(f64::NEG_INFINITY, f64::max);
    if max_x - min_x < 2.0 || points.len() == 1 {
        let ratio = (points[0].x_percent.clamp(0.0, 100.0)) / 100.0;
        return format!("(iw-{out_w})*{ratio:.4}");
    }

    // Прореживаем до ≤ 10 сегментов, чтобы строка фильтра оставалась короткой и быстрой.
    let stride = (points.len() / 10).max(1);
    let mut keys: Vec<&CropPoint> = points.iter().step_by(stride).collect();
    if let Some(last) = points.last() {
        if keys.last().map(|p| p.t) != Some(last.t) {
            keys.push(last);
        }
    }

    let last_ratio = keys.last().unwrap().x_percent.clamp(0.0, 100.0) / 100.0;
    let mut expr = format!("{last_ratio:.4}");
    for pair in keys.windows(2).rev() {
        let a = pair[0];
        let b = pair[1];
        let dt = (b.t - a.t).max(0.05);
        let ra = a.x_percent.clamp(0.0, 100.0) / 100.0;
        let rb = b.x_percent.clamp(0.0, 100.0) / 100.0;
        let seg = if (rb - ra).abs() < 0.001 {
            format!("{ra:.4}")
        } else {
            format!("{ra:.4}+({:.4})*(t-{:.2})/{dt:.2}", rb - ra, a.t)
        };
        expr = format!("if(lt(t,{:.2}),{seg},{expr})", b.t);
    }
    format!("(iw-{out_w})*({expr})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_zone_holds_steady_and_speed_is_capped() {
        let raw = vec![
            (0.0, Some(50.0)),
            (1.0, Some(54.0)), // внутри мёртвой зоны 8% → не двигаем
            (2.0, Some(47.0)), // внутри мёртвой зоны → не двигаем
            (3.0, Some(90.0)), // резкий уход → скорость ограничена 12%/с
            (4.0, Some(90.0)),
        ];
        let tr = smooth_trajectory(&raw, 60.0, 8.0, 12.0);
        assert_eq!(tr.points.len(), 5);
        assert_eq!(tr.points[1].x_percent, 50.0, "мёртвая зона держит кадр");
        assert_eq!(tr.points[2].x_percent, 50.0);
        assert!(
            tr.points[3].x_percent <= 62.1,
            "лимит скорости ≤ 12%/с: {}",
            tr.points[3].x_percent
        );
        assert_eq!(tr.jumps, 0);
        assert!(tr.max_speed_pct_per_sec <= 12.1);
    }

    #[test]
    fn crop_expr_builds_piecewise_interpolation() {
        let pts = vec![
            CropPoint { t: 0.0, x_percent: 25.0, detected: true },
            CropPoint { t: 4.0, x_percent: 75.0, detected: true },
        ];
        let expr = ffmpeg_crop_x_expr(&pts, 1080);
        assert!(expr.contains("iw-1080"));
        assert!(expr.contains("if(lt(t,4.00)"));
    }

    #[test]
    fn face_cx_centers_speaker_in_target_slot() {
        // В 16:9 -> 9:16 (k ≈ 3.1605) лицо в центре (0.5) даёт 50%, а на 0.25 даёт ~13.43%.
        let center = face_cx_to_crop_percent(0.5, 16.0 / 9.0, 9.0 / 16.0, 100.0);
        assert!((center - 50.0).abs() < 0.05);
        let left_speaker = face_cx_to_crop_percent(0.25, 16.0 / 9.0, 9.0 / 16.0, 100.0);
        assert!((left_speaker - 13.43).abs() < 0.2, "left_speaker={left_speaker}");
    }
}
