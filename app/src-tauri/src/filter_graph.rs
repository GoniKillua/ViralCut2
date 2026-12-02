//! Построение видеографов FFmpeg (`filter_complex`) для всех форматов и режимов композиции.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Vertical,
    Portrait45,
    Square,
    Classic43,
    Wide,
    Cinematic219,
    Portrait34,
    Portrait23,
}

impl Format {
    pub fn parse(raw: &str) -> Result<Format, String> {
        match raw.trim() {
            "9:16" | "9x16" | "vertical" => Ok(Format::Vertical),
            "4:5" | "4x5" => Ok(Format::Portrait45),
            "1:1" | "1x1" | "square" => Ok(Format::Square),
            "4:3" | "4x3" => Ok(Format::Classic43),
            "16:9" | "16x9" | "wide" => Ok(Format::Wide),
            "21:9" | "21x9" => Ok(Format::Cinematic219),
            "3:4" | "3x4" => Ok(Format::Portrait34),
            "2:3" | "2x3" => Ok(Format::Portrait23),
            other => Err(format!(
                "неизвестный формат «{other}»: допустимы 9:16, 4:5, 1:1, 4:3, 16:9, 21:9, 3:4, 2:3"
            )),
        }
    }

    pub fn dims(self) -> (u32, u32) {
        match self {
            Format::Vertical => (1080, 1920),
            Format::Portrait45 => (1080, 1350),
            Format::Square => (1080, 1080),
            Format::Classic43 => (1440, 1080),
            Format::Wide => (1920, 1080),
            Format::Cinematic219 => (2560, 1080),
            Format::Portrait34 => (1080, 1440),
            Format::Portrait23 => (1080, 1620),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Vertical => "9:16",
            Format::Portrait45 => "4:5",
            Format::Square => "1:1",
            Format::Classic43 => "4:3",
            Format::Wide => "16:9",
            Format::Cinematic219 => "21:9",
            Format::Portrait34 => "3:4",
            Format::Portrait23 => "2:3",
        }
    }
}

/// Строит filter_complex строку. Отдельная функция — её удобно проверять тестом.
#[allow(dead_code)]
pub fn filter_graph(
    format: Format,
    has_second: bool,
    banner: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
) -> String {
    filter_graph_with(format, has_second, banner, banner_x, banner_y, None)
}

/// То же, но с необязательным фильтром субтитров в конце цепочки.
#[allow(dead_code)]
pub fn filter_graph_with(
    format: Format,
    has_second: bool,
    banner: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    subs_filter: Option<&str>,
) -> String {
    filter_graph_full(
        format,
        has_second,
        banner,
        banner_x,
        banner_y,
        80.0,
        50.0,
        None,
        subs_filter,
    )
}

/// Полный граф фильтров: поддерживает ширину баннера (`banner_scale`, %),
/// ручной сдвиг кропа (`crop_x`, 0..100) и динамическую траекторию лица (`crop_x_expr`).
#[allow(dead_code, clippy::too_many_arguments)]
pub fn filter_graph_full(
    format: Format,
    has_second: bool,
    banner: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
) -> String {
    filter_graph_mode(
        format,
        has_second,
        "",
        banner,
        banner_x,
        banner_y,
        banner_scale,
        crop_x,
        crop_x_expr,
        subs_filter,
    )
}

#[allow(dead_code, clippy::too_many_arguments)]
pub fn filter_graph_mode(
    format: Format,
    has_second: bool,
    composition: &str,
    banner: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
) -> String {
    filter_graph_custom_source_with_crop(
        "0:v",
        format,
        has_second,
        composition,
        banner,
        banner_x,
        banner_y,
        banner_scale,
        crop_x,
        50.0,
        100.0,
        crop_x_expr,
        subs_filter,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn filter_graph_custom_source_with_crop(
    v_src: &str,
    format: Format,
    has_second: bool,
    composition: &str,
    banner: Option<(u32, u32)>,
    banner_x: f64,
    banner_y: f64,
    banner_scale: f64,
    crop_x: f64,
    crop_y: f64,
    crop_zoom: f64,
    crop_x_expr: Option<&str>,
    subs_filter: Option<&str>,
) -> String {
    let (width, height) = format.dims();
    let mut parts: Vec<String> = Vec::new();
    let comp = composition.trim().to_ascii_lowercase();
    let is_blur = comp == "blur";
    let use_second = has_second && !is_blur;
    let split = use_second
        && match comp.as_str() {
            "dual" => true,
            "pip" => false,
            _ => format == Format::Vertical,
        };
    let base_h = if split { even(height / 2) } else { height };

    if is_blur {
        parts.push(format!(
            "[{v_src}]fps=30,split=2[bg0][fg0];\
             [bg0]scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},boxblur=22:2,eq=brightness=-0.15[bg];\
             [fg0]scale={width}:{height}:force_original_aspect_ratio=decrease[fg];\
             [bg][fg]overlay=(W-w)/2:(H-h)/2,setsar=1[base0]"
        ));
    } else {
        let cx = if crop_x.is_finite() { crop_x.clamp(0.0, 100.0) } else { 50.0 };
        let cy = if crop_y.is_finite() { crop_y.clamp(0.0, 100.0) } else { 50.0 };
        let z = if crop_zoom.is_finite() {
            (crop_zoom / 100.0).clamp(1.0, 2.5)
        } else {
            1.0
        };
        let (scale_w, scale_h) = if (z - 1.0).abs() < 0.005 {
            (width, base_h)
        } else {
            (
                even((width as f64 * z).round() as u32),
                even((base_h as f64 * z).round() as u32),
            )
        };
        let y_expr = if (cy - 50.0).abs() < 0.1 {
            format!("(ih-{base_h})/2")
        } else {
            format!("(ih-{base_h})*{:.4}", cy / 100.0)
        };
        let crop_expr = if let Some(expr) = crop_x_expr.filter(|s| !s.trim().is_empty()) {
            format!("crop={width}:{base_h}:'{expr}':{y_expr}")
        } else if (cx - 50.0).abs() < 0.1 && (cy - 50.0).abs() < 0.1 {
            format!("crop={width}:{base_h}")
        } else {
            format!("crop={width}:{base_h}:(iw-{width})*{:.4}:{y_expr}", cx / 100.0)
        };
        parts.push(format!(
            "[{v_src}]scale={scale_w}:{scale_h}:force_original_aspect_ratio=increase,{crop_expr},setsar=1,fps=30[base0]"
        ));
    }

    let mut last = "base0".to_string();
    let mut input_index = 1usize;

    if use_second {
        let (pip_w, pip_h, x, y) = if split {
            let bottom_h = height - base_h;
            (width, even(bottom_h), 0, base_h)
        } else if format == Format::Vertical {
            let size = even(width / 3);
            let pip_h = even(size * 4 / 3);
            (size, pip_h, width - size - 48, height - pip_h - 320)
        } else {
            pip_rect(format)
        };
        parts.push(format!(
            "[{input_index}:v]scale={pip_w}:{pip_h}:force_original_aspect_ratio=increase,crop={pip_w}:{pip_h},setsar=1,fps=30[second]"
        ));
        if split {
            parts.push(format!("[{last}][second]vstack=inputs=2[base1]"));
        } else {
            parts.push(format!("[{last}][second]overlay={x}:{y}:eof_action=repeat[base1]"));
        }
        last = "base1".to_string();
        input_index += 1;
    }

    if let Some((banner_width, banner_height)) = banner {
        let ratio = if banner_scale.is_finite() {
            banner_scale.clamp(10.0, 95.0) / 100.0
        } else {
            0.4
        };
        let mut target_w = even((width as f64 * ratio).round() as u32);
        let mut target_h = even(
            (target_w as f64 * banner_height as f64 / banner_width.max(1) as f64).round() as u32,
        );
        if target_h > height {
            let scale = height as f64 / target_h as f64;
            target_w = even((target_w as f64 * scale).round() as u32);
            target_h = even(height);
        }

        let x = clamp_to(
            (width as f64 * banner_x / 100.0 - target_w as f64 / 2.0).round(),
            width.saturating_sub(target_w),
        );
        let y = clamp_to(
            (height as f64 * banner_y / 100.0 - target_h as f64 / 2.0).round(),
            height.saturating_sub(target_h),
        );

        parts.push(format!(
            "[{input_index}:v]scale={target_w}:{target_h},setsar=1[banner]"
        ));
        parts.push(format!(
            "[{last}][banner]overlay={x}:{y}:format=auto[based]"
        ));
        last = "based".to_string();
    }

    match subs_filter {
        Some(filter) if !filter.trim().is_empty() => {
            parts.push(format!("[{last}]{filter},format=yuv420p[v]"));
        }
        _ => parts.push(format!("[{last}]format=yuv420p[v]")),
    }

    parts.join(";")
}

fn pip_rect(format: Format) -> (u32, u32, u32, u32) {
    let (width, height) = format.dims();
    const MARGIN: u32 = 48;
    match format {
        Format::Vertical => {
            let half = even(height / 2);
            (width, half, 0, height - half)
        }
        Format::Square
        | Format::Portrait45
        | Format::Classic43
        | Format::Portrait34
        | Format::Portrait23 => {
            let size = even(width / 3);
            (size, size, width - size - MARGIN, height - size - MARGIN)
        }
        Format::Wide | Format::Cinematic219 => {
            let pip_w = even(width / 4);
            let pip_h = even(pip_w * 9 / 16);
            (
                pip_w,
                pip_h,
                width - pip_w - MARGIN,
                height - pip_h - MARGIN,
            )
        }
    }
}

pub fn even(value: u32) -> u32 {
    (value & !1).max(2)
}

fn clamp_to(value: f64, max: u32) -> u32 {
    (value.round() as i64).clamp(0, max as i64) as u32
}
