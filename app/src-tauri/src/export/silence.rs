//! Автовырезка длинных голосовых пауз (> 0.6 с) внутри клипа с сохранением вдохов и согласных.

use crate::ffmpeg::Toolchain;
use std::fs;
use std::path::Path;

/// Находит речевые интервалы внутри отрезка клипа (0..duration), вырезая глухие паузы >= 0.6 с.
pub fn detect_voiced_segments(
    tc: &Toolchain,
    input: &Path,
    start: f64,
    duration: f64,
) -> Vec<(f64, f64)> {
    if duration < 2.2 {
        return vec![(0.0, duration)];
    }
    let tmp_wav = std::env::temp_dir().join(format!(
        "vc2-sil-{}-{}.wav",
        std::process::id(),
        (start * 100.0) as u64
    ));
    let mut noop = |_p: f64| {};
    if tc
        .extract_wav_slice(input, start, duration, &tmp_wav, &mut noop)
        .is_err()
    {
        let _ = fs::remove_file(&tmp_wav);
        return vec![(0.0, duration)];
    }
    let Ok(bytes) = fs::read(&tmp_wav) else {
        let _ = fs::remove_file(&tmp_wav);
        return vec![(0.0, duration)];
    };
    let _ = fs::remove_file(&tmp_wav);
    if bytes.len() <= 44 + 640 {
        return vec![(0.0, duration)];
    }
    voiced_segments_from_pcm16(&bytes[44..], duration)
}

/// Чистый алгоритм поиска речевых сегментов по PCM16LE mono 16 кГц (удобен для модульных тестов).
pub fn voiced_segments_from_pcm16(pcm: &[u8], duration: f64) -> Vec<(f64, f64)> {
    // Окно 20 мс при 16 кГц mono PCM16 = 320 сэмплов = 640 байт.
    const WIN_BYTES: usize = 640;
    let n_wins = pcm.len() / WIN_BYTES;
    if n_wins < 30 {
        return vec![(0.0, duration)];
    }
    let mut rms: Vec<f64> = Vec::with_capacity(n_wins);
    for w in 0..n_wins {
        let chunk = &pcm[w * WIN_BYTES..(w + 1) * WIN_BYTES];
        let mut sq = 0.0_f64;
        for pair in chunk.chunks_exact(2) {
            let s = i16::from_le_bytes([pair[0], pair[1]]) as f64 / 32768.0;
            sq += s * s;
        }
        rms.push((sq / 320.0).sqrt());
    }
    let mut sorted = rms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let floor = sorted[sorted.len() * 15 / 100];
    let peak = sorted.last().copied().unwrap_or(0.0);
    if peak <= 0.005 {
        return vec![(0.0, duration)];
    }
    let thr = (floor * 2.4).max(peak * 0.055).max(0.0035);

    // Мягкий запас 140 мс (7 окон) вокруг речи, чтобы не рубить вдохи и согласные.
    let mut active = vec![false; n_wins];
    for (i, &val) in rms.iter().enumerate() {
        if val >= thr {
            let lo = i.saturating_sub(7);
            let hi = (i + 7).min(n_wins - 1);
            for slot in &mut active[lo..=hi] {
                *slot = true;
            }
        }
    }

    let mut raw_segs: Vec<(f64, f64)> = Vec::new();
    let mut cur_start: Option<usize> = None;
    for (i, &on) in active.iter().enumerate() {
        if on && cur_start.is_none() {
            cur_start = Some(i);
        } else if !on {
            if let Some(s_idx) = cur_start.take() {
                raw_segs.push((s_idx as f64 * 0.02, i as f64 * 0.02));
            }
        }
    }
    if let Some(s_idx) = cur_start {
        raw_segs.push((s_idx as f64 * 0.02, (n_wins as f64 * 0.02).min(duration)));
    }

    // Склеиваем паузы короче 0.56 с (с учётом 0.28 с запаса это реальные паузы >= 0.84 с).
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (s, e) in raw_segs {
        if let Some(last) = merged.last_mut() {
            if s - last.1 < 0.56 {
                last.1 = e.min(duration);
                continue;
            }
        }
        if e - s >= 0.16 {
            merged.push((s.max(0.0), e.min(duration)));
        }
    }

    let kept: f64 = merged.iter().map(|(a, b)| b - a).sum();
    if merged.len() < 2 || kept < 1.0 || kept > duration - 0.35 || merged.len() > 45 {
        return vec![(0.0, duration)];
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_long_silence_between_two_speech_bursts() {
        // 4.0 с при 16 кГц mono PCM16 = 64 000 сэмплов:
        // [0.0..1.2 с] речь -> [1.2..2.6 с] тишина 1.4 с -> [2.6..4.0 с] речь
        let total_samples = 16000 * 4;
        let mut pcm = Vec::with_capacity(total_samples * 2);
        for idx in 0..total_samples {
            let t = idx as f64 / 16000.0;
            let amp: i16 = if !(1.2..2.6).contains(&t) {
                if idx % 20 < 10 { 9000 } else { -9000 }
            } else {
                0
            };
            pcm.extend_from_slice(&amp.to_le_bytes());
        }
        let segs = voiced_segments_from_pcm16(&pcm, 4.0);
        assert_eq!(segs.len(), 2, "должно остаться 2 речевых фрагмента: {segs:?}");
        assert!(segs[0].1 < 1.5 && segs[1].0 > 2.3, "пауза должна быть вырезана: {segs:?}");
    }
}
