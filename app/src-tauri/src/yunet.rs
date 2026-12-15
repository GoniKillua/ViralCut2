//! Кроссплатформенный детектор лиц YuNet (OpenCV Zoo, 2023mar) на чистом Rust.
//!
//! Модель (~230 КБ) вшита в бинарник, инференс идёт через `tract-onnx`,
//! поэтому на Windows/Linux не нужны ни OpenCV, ни DLL ONNX Runtime.
//! Кадры приходят из ffmpeg как сырые RGB24 (`-f rawvideo -pix_fmt rgb24`).

use crate::ffmpeg::Toolchain;
use std::path::Path;
use std::sync::OnceLock;
use tract_onnx::prelude::*;

const MODEL_BYTES: &[u8] = include_bytes!("../resources/facemodels/yunet.onnx");
const INPUT: usize = 640;
const STRIDES: [usize; 3] = [8, 16, 32];
const SCORE_THRESHOLD: f32 = 0.6;
const NMS_IOU: f32 = 0.3;

type Model = SimplePlan<TypedFact, Box<dyn TypedOp>, Graph<TypedFact, Box<dyn TypedOp>>>;

static MODEL: OnceLock<Result<Model, String>> = OnceLock::new();

/// Кадр RGB24.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Frame {
    #[inline]
    pub fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    #[inline]
    pub fn luma(&self, x: usize, y: usize) -> f32 {
        let [r, g, b] = self.rgb(x, y);
        0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
    }
}

/// Лицо в пикселях кадра, на котором запускался детектор.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
}

impl Face {
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
}

fn model() -> Result<&'static Model, String> {
    MODEL
        .get_or_init(|| {
            tract_onnx::onnx()
                .model_for_read(&mut std::io::Cursor::new(MODEL_BYTES))
                .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, INPUT, INPUT]).into()))
                .and_then(|m| m.into_optimized())
                .and_then(|m| m.into_runnable())
                .map_err(|e| format!("YuNet не загрузился: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Доступен ли детектор (модель разобрана без ошибок).
pub fn available() -> bool {
    model().is_ok()
}

/// Находит лица на кадре. Координаты — в пикселях исходного кадра.
pub fn detect(frame: &Frame) -> Result<Vec<Face>, String> {
    if frame.width < 16 || frame.height < 16 || frame.data.len() < frame.width * frame.height * 3 {
        return Ok(Vec::new());
    }
    let plan = model()?;
    // Letterbox: вписываем кадр в 640×640 с сохранением пропорций, поля — нули справа/снизу.
    let scale = (INPUT as f32 / frame.width as f32).min(INPUT as f32 / frame.height as f32);
    let new_w = ((frame.width as f32 * scale).round() as usize).clamp(1, INPUT);
    let new_h = ((frame.height as f32 * scale).round() as usize).clamp(1, INPUT);
    let mut input = tract_ndarray::Array4::<f32>::zeros((1, 3, INPUT, INPUT));
    for y in 0..new_h {
        let sy = ((y as f32 + 0.5) / scale).floor().min((frame.height - 1) as f32) as usize;
        for x in 0..new_w {
            let sx = ((x as f32 + 0.5) / scale).floor().min((frame.width - 1) as f32) as usize;
            let [r, g, b] = frame.rgb(sx, sy);
            // YuNet ждёт BGR 0..255 без нормализации.
            input[[0, 0, y, x]] = b as f32;
            input[[0, 1, y, x]] = g as f32;
            input[[0, 2, y, x]] = r as f32;
        }
    }
    let outputs = plan
        .run(tvec!(Tensor::from(input).into()))
        .map_err(|e| format!("YuNet: ошибка инференса: {e}"))?;
    if outputs.len() < 12 {
        return Err("YuNet: неожиданный набор выходов".to_string());
    }
    let mut faces = Vec::new();
    for (si, &stride) in STRIDES.iter().enumerate() {
        let cls = outputs[si].as_slice::<f32>().map_err(|e| e.to_string())?;
        let obj = outputs[3 + si].as_slice::<f32>().map_err(|e| e.to_string())?;
        let bbox = outputs[6 + si].as_slice::<f32>().map_err(|e| e.to_string())?;
        let cols = INPUT / stride;
        let rows = INPUT / stride;
        for r in 0..rows {
            for c in 0..cols {
                let idx = r * cols + c;
                if idx >= cls.len() || idx >= obj.len() || idx * 4 + 3 >= bbox.len() {
                    continue;
                }
                let score = (cls[idx].clamp(0.0, 1.0) * obj[idx].clamp(0.0, 1.0)).sqrt();
                if score < SCORE_THRESHOLD {
                    continue;
                }
                let s = stride as f32;
                let cx = (c as f32 + bbox[idx * 4]) * s;
                let cy = (r as f32 + bbox[idx * 4 + 1]) * s;
                let w = bbox[idx * 4 + 2].exp() * s;
                let h = bbox[idx * 4 + 3].exp() * s;
                faces.push(Face {
                    x: (cx - w / 2.0) / scale,
                    y: (cy - h / 2.0) / scale,
                    w: w / scale,
                    h: h / scale,
                    score,
                });
            }
        }
    }
    Ok(nms(faces, NMS_IOU)
        .into_iter()
        .filter(|f| f.w >= 12.0 && f.h >= 12.0)
        .collect())
}

fn iou(a: &Face, b: &Face) -> f32 {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    let inter = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    let union = a.w * a.h + b.w * b.h - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn nms(mut faces: Vec<Face>, thr: f32) -> Vec<Face> {
    faces.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep: Vec<Face> = Vec::new();
    for f in faces {
        if keep.iter().all(|k| iou(k, &f) < thr) {
            keep.push(f);
        }
        if keep.len() >= 50 {
            break;
        }
    }
    keep
}

/// Размер кадра для анализа: ширина `max_w`, высота — с сохранением пропорций (чётная).
pub fn probe_size(src_w: u32, src_h: u32, max_w: usize) -> (usize, usize) {
    let sw = src_w.max(2) as f64;
    let sh = src_h.max(2) as f64;
    let w = (max_w as f64).min(sw).max(16.0);
    let h = ((w * sh / sw / 2.0).round() * 2.0).max(16.0);
    ((w as usize) & !1, h as usize)
}

/// Кадры отрезка `[start, start+duration]` с частотой `fps`, уменьшенные до ширины `max_w`.
pub fn grab_frames(
    tc: &Toolchain,
    input: &Path,
    src_w: u32,
    src_h: u32,
    start: f64,
    duration: f64,
    fps: f64,
    max_w: usize,
    max_frames: usize,
) -> Result<Vec<Frame>, String> {
    let (w, h) = probe_size(src_w, src_h, max_w);
    let raw: Vec<String> = vec![
        "-nostdin".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-ss".into(),
        format!("{:.3}", start.max(0.0)),
        "-t".into(),
        format!("{:.3}", duration.max(0.1)),
        "-i".into(),
        input.to_string_lossy().into_owned(),
        "-an".into(),
        "-vf".into(),
        format!("fps={fps:.4},scale={w}:{h}:flags=bilinear"),
        "-frames:v".into(),
        max_frames.max(1).to_string(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgb24".into(),
        "pipe:1".into(),
    ];
    let args = tc.apply_ffmpeg_limits(&raw);
    let out = crate::resources::command(&tc.ffmpeg, tc.limits)
        .args(&args)
        .output()
        .map_err(|e| format!("ffmpeg не извлёк кадры: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ffmpeg не извлёк кадры: {}",
            String::from_utf8_lossy(&out.stderr).chars().take(200).collect::<String>()
        ));
    }
    Ok(split_frames(&out.stdout, w, h))
}

/// Одиночные кадры в заданные моменты (для поиска вебки).
pub fn grab_frames_at(
    tc: &Toolchain,
    input: &Path,
    src_w: u32,
    src_h: u32,
    times: &[f64],
    max_w: usize,
) -> Vec<Frame> {
    let (w, h) = probe_size(src_w, src_h, max_w);
    let mut frames = Vec::new();
    for &t in times {
        let mut cmd = crate::resources::command(&tc.ffmpeg, tc.limits);
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error"]);
        // Seek на одиночной картинке (баннер, превью) отдаёт 0 кадров — пропускаем его у нуля.
        if t > 0.04 {
            cmd.arg("-ss").arg(format!("{t:.3}"));
        }
        let out = cmd
            .arg("-i")
            .arg(input)
            .args(["-an", "-frames:v", "1", "-vf"])
            .arg(format!("scale={w}:{h}:flags=area"))
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .output();
        if let Ok(out) = out {
            if out.status.success() {
                frames.extend(split_frames(&out.stdout, w, h));
            }
        }
    }
    frames
}

fn split_frames(bytes: &[u8], w: usize, h: usize) -> Vec<Frame> {
    let size = w * h * 3;
    if size == 0 {
        return Vec::new();
    }
    bytes
        .chunks_exact(size)
        .map(|chunk| Frame { width: w, height: h, data: chunk.to_vec() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_loads_and_blank_frame_has_no_faces() {
        assert!(available(), "YuNet должен разбираться tract-onnx");
        let frame = Frame { width: 320, height: 180, data: vec![90; 320 * 180 * 3] };
        let faces = detect(&frame).expect("инференс");
        assert!(faces.is_empty(), "на пустом кадре лиц нет: {faces:?}");
    }

    /// Проверка на реальном фото: `VIRALCUT2_FACE_SAMPLE=/path/face.jpg cargo test`.
    #[test]
    fn finds_face_on_sample_photo() {
        let Some(path) = std::env::var_os("VIRALCUT2_FACE_SAMPLE") else {
            return;
        };
        let tc = Toolchain::discover().expect("ffmpeg");
        let info = crate::media::probe(&tc, Path::new(&path)).expect("probe");
        let frames = grab_frames_at(&tc, Path::new(&path), info.width, info.height, &[0.0], 640);
        assert_eq!(frames.len(), 1);
        let faces = detect(&frames[0]).expect("detect");
        eprintln!("faces: {faces:?}");
        assert!(!faces.is_empty(), "на фото должно найтись лицо");
    }

    #[test]
    fn nms_drops_overlaps() {
        let a = Face { x: 0.0, y: 0.0, w: 10.0, h: 10.0, score: 0.9 };
        let b = Face { x: 1.0, y: 1.0, w: 10.0, h: 10.0, score: 0.8 };
        let c = Face { x: 50.0, y: 50.0, w: 10.0, h: 10.0, score: 0.7 };
        assert_eq!(nms(vec![a, b, c], 0.3).len(), 2);
    }

    #[test]
    fn probe_size_keeps_aspect_and_even() {
        assert_eq!(probe_size(1920, 1080, 640), (640, 360));
        let (w, h) = probe_size(1080, 1920, 480);
        assert_eq!(w, 480);
        assert_eq!(h % 2, 0);
    }
}
