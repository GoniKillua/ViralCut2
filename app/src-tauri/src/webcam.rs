//! Автопоиск области веб-камеры стримера (идея и алгоритм — из boCut, перенесено на Rust).
//!
//! 1. Берём 4 кадра из разных частей видео и ищем лица YuNet.
//! 2. Кластеризуем лица между кадрами: случайные лица (NPC, катсцены) отсекаются,
//!    кадр в духе Just Chatting (крупное лицо в центре) — это не вебка.
//! 3. На медианном кадре ищем чёткую прямоугольную рамку вокруг лица (Sobel X/Y).
//!    Нет рамки (хромакей, вебка без обводки) — пропорциональные отступы вокруг лица.

use crate::ffmpeg::Toolchain;
use crate::yunet::{self, Frame};
use serde::Serialize;
use std::path::Path;

const MAX_PROBE_WIDTH: usize = 960;
const CLUSTER_DIST: f32 = 0.08;
const BORDER_MIN_SCORE: f32 = 45.0;
const EDGE_SNAP_BORDER: f32 = 0.04;
const EDGE_SNAP_PAD: f32 = 0.05;

/// Регион вебки в долях кадра 0..1.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebcamRegion {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// `border` — найдена рамка; `face_pad` — отступы вокруг лица.
    pub method: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Copy)]
struct NFace {
    fx: f32,
    fy: f32,
    fw: f32,
    fh: f32,
    cx: f32,
    cy: f32,
    score: f32,
}

/// Моменты для пробных кадров: середина ролика, без первых 2 минут у длинных стримов.
pub fn probe_timestamps(duration: f64, count: usize) -> Vec<f64> {
    let count = count.clamp(1, 5);
    if duration <= 0.0 {
        return (0..count).map(|i| 150.0 + i as f64 * 150.0).collect();
    }
    let fracs: Vec<f64> = match count {
        1 => vec![0.35],
        2 => vec![0.25, 0.60],
        3 => vec![0.20, 0.45, 0.70],
        n => (0..n).map(|i| 0.15 + i as f64 * (0.60 / (n - 1) as f64)).collect(),
    };
    let min_t = if duration > 1200.0 { 120.0 } else { 0.0 };
    let max_t = (duration - 1.0).max(min_t);
    fracs.into_iter().map(|f| (duration * f).clamp(min_t, max_t)).collect()
}

/// Полный цикл: кадры → поиск вебки. `None`, если вебка не найдена.
pub fn detect_in_file(tc: &Toolchain, input: &Path) -> Result<Option<WebcamRegion>, String> {
    let info = crate::media::probe(tc, input)?;
    let times = probe_timestamps(info.duration, 4);
    let frames = yunet::grab_frames_at(tc, input, info.width, info.height, &times, MAX_PROBE_WIDTH);
    if frames.is_empty() {
        return Err("не удалось получить кадры для поиска вебки".to_string());
    }
    detect_local(&frames)
}

/// Поиск вебки на 1–5 кадрах одинакового размера.
pub fn detect_local(frames: &[Frame]) -> Result<Option<WebcamRegion>, String> {
    if frames.is_empty() {
        return Ok(None);
    }
    let mut per_frame: Vec<Vec<NFace>> = Vec::with_capacity(frames.len());
    for frame in frames {
        let sw = frame.width as f32;
        let sh = frame.height as f32;
        let faces = yunet::detect(frame)?
            .into_iter()
            .filter(|f| f.score >= 0.5 && f.w >= 10.0)
            .map(|f| {
                let fw = (f.w / sw).max(0.0);
                let fh = (f.h / sh).max(0.0);
                let cx = f.cx() / sw;
                let cy = f.cy() / sh;
                NFace {
                    fx: (cx - fw / 2.0).clamp(0.0, (1.0 - fw).max(0.0)),
                    fy: (cy - fh / 2.0).clamp(0.0, (1.0 - fh).max(0.0)),
                    fw,
                    fh,
                    cx,
                    cy,
                    score: f.score,
                }
            })
            .collect();
        per_frame.push(faces);
    }
    let Some(cluster) = pick_streamer_cluster(&per_frame, frames.len()) else {
        return Ok(None);
    };
    let fx = median(cluster.iter().map(|f| f.fx).collect());
    let fy = median(cluster.iter().map(|f| f.fy).collect());
    let fw = median(cluster.iter().map(|f| f.fw).collect());
    let fh = median(cluster.iter().map(|f| f.fh).collect());
    let confidence = median(cluster.iter().map(|f| f.score).collect());
    if is_just_chatting(fx, fy, fw, fh) {
        return Ok(None);
    }
    let reference = median_frame(frames);
    let (rect, method) = match find_border_box(&reference, (fx, fy, fw, fh)) {
        Some(r) => (r, "border"),
        None => (face_padded_box((fx, fy, fw, fh)), "face_pad"),
    };
    Ok(Some(WebcamRegion {
        x: round4(rect.0),
        y: round4(rect.1),
        w: round4(rect.2),
        h: round4(rect.3),
        method: method.to_string(),
        confidence: round4(confidence),
    }))
}

fn round4(v: f32) -> f64 {
    (v as f64 * 10000.0).round() / 10000.0
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

fn pick_streamer_cluster(per_frame: &[Vec<NFace>], num_frames: usize) -> Option<Vec<NFace>> {
    struct Cluster {
        items: Vec<(usize, NFace)>,
        cx: f32,
        cy: f32,
    }
    let mut clusters: Vec<Cluster> = Vec::new();
    for (fi, faces) in per_frame.iter().enumerate() {
        for face in faces {
            let mut best: Option<usize> = None;
            let mut best_dist = CLUSTER_DIST;
            for (ci, cl) in clusters.iter().enumerate() {
                if cl.items.iter().any(|(idx, _)| *idx == fi) {
                    continue;
                }
                let d = (face.cx - cl.cx).hypot(face.cy - cl.cy);
                if d <= best_dist {
                    best_dist = d;
                    best = Some(ci);
                }
            }
            match best {
                Some(ci) => {
                    let cl = &mut clusters[ci];
                    cl.items.push((fi, *face));
                    let n = cl.items.len() as f32;
                    cl.cx = cl.items.iter().map(|(_, f)| f.cx).sum::<f32>() / n;
                    cl.cy = cl.items.iter().map(|(_, f)| f.cy).sum::<f32>() / n;
                }
                None => clusters.push(Cluster { items: vec![(fi, *face)], cx: face.cx, cy: face.cy }),
            }
        }
    }
    let hits = |cl: &Cluster| {
        let mut idx: Vec<usize> = cl.items.iter().map(|(i, _)| *i).collect();
        idx.dedup();
        idx.len()
    };
    if num_frames >= 2 {
        clusters.retain(|cl| hits(cl) >= 2);
    }
    let rank = |cl: &Cluster| {
        let edge = (cl.cx - 0.5).hypot(cl.cy - 0.5);
        let mean_score = cl.items.iter().map(|(_, f)| f.score).sum::<f32>() / cl.items.len() as f32;
        (hits(cl), edge, mean_score)
    };
    clusters
        .into_iter()
        .max_by(|a, b| {
            let (ha, ea, sa) = rank(a);
            let (hb, eb, sb) = rank(b);
            ha.cmp(&hb)
                .then(ea.partial_cmp(&eb).unwrap_or(std::cmp::Ordering::Equal))
                .then(sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal))
        })
        .map(|cl| cl.items.into_iter().map(|(_, f)| f).collect())
}

fn is_just_chatting(fx: f32, fy: f32, fw: f32, fh: f32) -> bool {
    let cx = fx + fw / 2.0;
    let cy = fy + fh / 2.0;
    fw > 0.25 && (0.25..=0.75).contains(&cx) && (0.20..=0.80).contains(&cy)
}

/// Попиксельная медиана кадров: убирает движущийся геймплей, рамка вебки остаётся.
fn median_frame(frames: &[Frame]) -> Frame {
    let base = &frames[0];
    let same: Vec<&Frame> = frames
        .iter()
        .filter(|f| f.width == base.width && f.height == base.height)
        .collect();
    if same.len() < 2 {
        return base.clone();
    }
    let mut data = vec![0u8; base.data.len()];
    let mut buf: Vec<u8> = Vec::with_capacity(same.len());
    for (i, slot) in data.iter_mut().enumerate() {
        buf.clear();
        buf.extend(same.iter().map(|f| f.data[i]));
        buf.sort_unstable();
        *slot = buf[buf.len() / 2];
    }
    Frame { width: base.width, height: base.height, data }
}

/// |Sobel| по X и Y, максимум по каналам RGB.
fn sobel(frame: &Frame) -> (Vec<f32>, Vec<f32>) {
    let (w, h) = (frame.width, frame.height);
    let mut gx = vec![0f32; w * h];
    let mut gy = vec![0f32; w * h];
    if w < 3 || h < 3 {
        return (gx, gy);
    }
    let px = |x: usize, y: usize, c: usize| frame.data[(y * w + x) * 3 + c] as f32;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let mut bx = 0f32;
            let mut by = 0f32;
            for c in 0..3 {
                let sx = (px(x + 1, y - 1, c) + 2.0 * px(x + 1, y, c) + px(x + 1, y + 1, c))
                    - (px(x - 1, y - 1, c) + 2.0 * px(x - 1, y, c) + px(x - 1, y + 1, c));
                let sy = (px(x - 1, y + 1, c) + 2.0 * px(x, y + 1, c) + px(x + 1, y + 1, c))
                    - (px(x - 1, y - 1, c) + 2.0 * px(x, y - 1, c) + px(x + 1, y - 1, c));
                bx = bx.max(sx.abs());
                by = by.max(sy.abs());
            }
            gx[y * w + x] = bx;
            gy[y * w + x] = by;
        }
    }
    (gx, gy)
}

/// Сила прямой линии: 0.45·p25 + 0.55·mean по столбцу (vertical=true) или строке.
fn line_scores(grad: &[f32], width: usize, x0: usize, x1: usize, y0: usize, y1: usize, vertical: bool) -> Vec<f32> {
    if x1 <= x0 || y1 <= y0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut buf: Vec<f32> = Vec::new();
    let (outer, inner) = if vertical { ((x0, x1), (y0, y1)) } else { ((y0, y1), (x0, x1)) };
    for o in outer.0..outer.1 {
        buf.clear();
        for i in inner.0..inner.1 {
            let (x, y) = if vertical { (o, i) } else { (i, o) };
            buf.push(grad[y * width + x]);
        }
        let mean = buf.iter().sum::<f32>() / buf.len() as f32;
        buf.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p25 = buf[((buf.len() - 1) as f32 * 0.25).round() as usize];
        out.push(0.45 * p25 + 0.55 * mean);
    }
    out
}

fn best_pos(scores: &[f32], offset: usize) -> (Option<usize>, f32) {
    scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, s)| (Some(offset + i), *s))
        .unwrap_or((None, 0.0))
}

fn snap(val: f32, low: bool, eps: f32) -> f32 {
    if low && val < eps {
        0.0
    } else if !low && 1.0 - val < eps {
        1.0
    } else {
        val
    }
}

fn find_border_box(reference: &Frame, face: (f32, f32, f32, f32)) -> Option<(f32, f32, f32, f32)> {
    let (fx, fy, fw, fh) = face;
    let w = reference.width as f32;
    let h = reference.height as f32;
    let clampx = |v: f32| v.round().clamp(0.0, w) as usize;
    let clampy = |v: f32| v.round().clamp(0.0, h) as usize;

    let roi_x0 = clampx((fx - 2.5 * fw) * w);
    let roi_x1 = clampx((fx + fw + 2.5 * fw) * w);
    let roi_y0 = clampy((fy - 1.2 * fh) * h);
    let roi_y1 = clampy((fy + fh + 2.5 * fh) * h);
    let fx0 = clampx(fx * w).max(roi_x0);
    let fx1 = clampx((fx + fw) * w).min(roi_x1);
    let fy0 = clampy(fy * h).max(roi_y0);
    let fy1 = clampy((fy + fh) * h).min(roi_y1);

    let (gx, gy) = sobel(reference);
    let vy0 = clampy(fy0 as f32 - 0.15 * fh * h).max(roi_y0);
    let vy1 = clampy(fy1 as f32 + 0.35 * fh * h).min(roi_y1);
    let hx0 = clampx(fx0 as f32 - 0.4 * fw * w).max(roi_x0);
    let hx1 = clampx(fx1 as f32 + 0.4 * fw * w).min(roi_x1);
    if vy1 < vy0 + 8 || hx1 < hx0 + 8 {
        return None;
    }
    let pad = 2usize;
    let width = reference.width;
    let left_end = fx0.saturating_sub(pad).max(roi_x0);
    let right_start = (fx1 + pad).min(roi_x1);
    let top_end = fy0.saturating_sub(pad).max(roi_y0);
    let bot_start = (fy1 + pad).min(roi_y1);
    let left = line_scores(&gx, width, roi_x0, left_end, vy0, vy1, true);
    let right = line_scores(&gx, width, right_start, roi_x1, vy0, vy1, true);
    let top = line_scores(&gy, width, hx0, hx1, roi_y0, top_end, false);
    let bot = line_scores(&gy, width, hx0, hx1, bot_start, roi_y1, false);

    let (lx, ls) = best_pos(&left, roi_x0);
    let (rx, rs) = best_pos(&right, right_start);
    let (ty, ts) = best_pos(&top, roi_y0);
    let (by, bs) = best_pos(&bot, bot_start);

    let strong = |s: f32| s >= BORDER_MIN_SCORE;
    let strong_h = strong(ls) as u8 + strong(rs) as u8;
    let strong_v = strong(ts) as u8 + strong(bs) as u8;
    if strong_h + strong_v < 2 || strong_h == 0 || strong_v == 0 {
        return None;
    }
    let mut x0 = lx.filter(|_| strong(ls)).map(|v| v as f32 / w);
    let mut x1 = rx.filter(|_| strong(rs)).map(|v| v as f32 / w);
    let mut y0 = ty.filter(|_| strong(ts)).map(|v| v as f32 / h);
    let mut y1 = by.filter(|_| strong(bs)).map(|v| v as f32 / h);
    // Вебка прижата к краю кадра без нарисованной линии на самой границе.
    if x0.is_none() && fx < 0.15 {
        x0 = Some(0.0);
    }
    if x1.is_none() && 1.0 - (fx + fw) < 0.15 {
        x1 = Some(1.0);
    }
    if y0.is_none() && fy < 0.15 {
        y0 = Some(0.0);
    }
    if y1.is_none() && 1.0 - (fy + fh) < 0.25 {
        y1 = Some(1.0);
    }
    let (x0, x1, y0, y1) = (x0?, x1?, y0?, y1?);
    let x0 = snap(x0, true, EDGE_SNAP_BORDER);
    let x1 = snap(x1, false, EDGE_SNAP_BORDER);
    let y0 = snap(y0, true, EDGE_SNAP_BORDER);
    let y1 = snap(y1, false, EDGE_SNAP_BORDER);
    let cw = x1 - x0;
    let ch = y1 - y0;
    if cw <= 0.0 || ch <= 0.0 {
        return None;
    }
    let area = cw * ch;
    let aspect_px = (cw * w) / (ch * h).max(1.0);
    if !(0.02..=0.45).contains(&area) || !(0.7..=2.5).contains(&aspect_px) {
        return None;
    }
    let inside = x0 <= fx + 0.1 * fw && fx + 0.9 * fw <= x1 && y0 <= fy + 0.1 * fh && fy + 0.9 * fh <= y1;
    if !inside {
        return None;
    }
    Some((x0, y0, cw, ch))
}

fn face_padded_box(face: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (fx, fy, fw, fh) = face;
    let x0 = snap((fx - 1.2 * fw).max(0.0), true, EDGE_SNAP_PAD);
    let x1 = snap((fx + fw + 1.2 * fw).min(1.0), false, EDGE_SNAP_PAD);
    let y0 = snap((fy - 0.6 * fh).max(0.0), true, EDGE_SNAP_PAD);
    let y1 = snap((fy + fh + 1.5 * fh).min(1.0), false, EDGE_SNAP_PAD);
    (x0, y0, (x1 - x0).max(0.01), (y1 - y0).max(0.01))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nf(cx: f32, cy: f32, w: f32) -> NFace {
        NFace { fx: cx - w / 2.0, fy: cy - w / 2.0, fw: w, fh: w, cx, cy, score: 0.9 }
    }

    #[test]
    fn timestamps_skip_stream_intro() {
        let t = probe_timestamps(3600.0, 4);
        assert_eq!(t.len(), 4);
        assert!(t.iter().all(|&v| v >= 120.0 && v < 3600.0));
        assert_eq!(probe_timestamps(0.0, 2), vec![150.0, 300.0]);
    }

    #[test]
    fn cluster_drops_one_off_faces() {
        let frames = vec![
            vec![nf(0.85, 0.8, 0.06), nf(0.4, 0.4, 0.05)],
            vec![nf(0.86, 0.8, 0.06)],
            vec![nf(0.85, 0.81, 0.06), nf(0.2, 0.3, 0.05)],
        ];
        let cl = pick_streamer_cluster(&frames, 3).expect("кластер стримера");
        assert_eq!(cl.len(), 3);
        assert!(cl.iter().all(|f| f.cx > 0.8));
    }

    #[test]
    fn just_chatting_is_not_a_webcam() {
        assert!(is_just_chatting(0.35, 0.3, 0.3, 0.3));
        assert!(!is_just_chatting(0.8, 0.75, 0.08, 0.1));
    }

    #[test]
    fn finds_drawn_webcam_frame() {
        // Синтетика: серый «геймплей», в правом нижнем углу белая рамка вебки.
        let (w, h) = (480usize, 270usize);
        let mut data = vec![60u8; w * h * 3];
        let (bx0, by0, bx1, by1) = (330usize, 160usize, 470usize, 262usize);
        for y in 0..h {
            for x in 0..w {
                let on_border = (y >= by0 && y <= by1 && (x == bx0 || x == bx0 + 1 || x == bx1 || x == bx1 - 1))
                    || (x >= bx0 && x <= bx1 && (y == by0 || y == by0 + 1 || y == by1 || y == by1 - 1));
                if on_border {
                    let i = (y * w + x) * 3;
                    data[i..i + 3].copy_from_slice(&[250, 250, 250]);
                }
            }
        }
        let frame = Frame { width: w, height: h, data };
        // Лицо внутри рамки (в долях).
        let face = (380.0 / w as f32, 185.0 / h as f32, 40.0 / w as f32, 45.0 / h as f32);
        let rect = find_border_box(&frame, face).expect("рамка должна найтись");
        assert!((rect.0 - bx0 as f32 / w as f32).abs() < 0.02, "{rect:?}");
        assert!((rect.1 - by0 as f32 / h as f32).abs() < 0.03, "{rect:?}");
    }

    #[test]
    fn padded_box_stays_in_frame() {
        let (x, y, w, h) = face_padded_box((0.9, 0.85, 0.06, 0.1));
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 1.0001 && y + h <= 1.0001);
    }
}
