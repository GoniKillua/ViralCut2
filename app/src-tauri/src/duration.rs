//! Границы длины клипов: пресеты, разбор `--min-len/--max-len`, проверка.
//!
//! Владелец жаловался, что фрагменты выходили около 20 с. Здесь единственный
//! источник правды о длине: анализ соблюдает `max` жёстко, `min` — по
//! возможности (в коротком исходнике момент короче минимума допустим).

use serde::Serialize;

/// По умолчанию — «30–90 с» (жалоба владельца: 20 с слишком мало).
pub const DEFAULT_MIN: f64 = 30.0;
pub const DEFAULT_MAX: f64 = 90.0;
/// «Без ограничения» = до 15 минут.
pub const UNLIMITED_MAX: f64 = 900.0;
/// Короче трёх секунд клип не имеет смысла.
pub const MIN_ALLOWED: f64 = 3.0;
/// Значение по умолчанию для «Без ограничения»: нижняя граница всё же есть.
pub const UNLIMITED_MIN: f64 = 15.0;
pub const HARD_MAX: f64 = 900.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MomentLimits {
    pub min: f64,
    pub max: f64,
}

impl Default for MomentLimits {
    fn default() -> Self {
        Self {
            min: DEFAULT_MIN,
            max: DEFAULT_MAX,
        }
    }
}

impl MomentLimits {
    pub fn new(min: f64, max: f64) -> Result<Self, String> {
        if !min.is_finite() || !max.is_finite() {
            return Err("длины клипов должны быть числами".to_string());
        }
        if min < MIN_ALLOWED {
            return Err(format!(
                "минимум не может быть меньше {MIN_ALLOWED:.0} с (получено {min:.1})"
            ));
        }
        if max < min {
            return Err(format!(
                "максимум ({max:.1} с) не может быть меньше минимума ({min:.1} с)"
            ));
        }
        if max > HARD_MAX {
            return Err(format!(
                "максимум не может быть больше {HARD_MAX:.0} с (15 минут)"
            ));
        }
        Ok(Self { min, max })
    }

    pub fn unlimited() -> Self {
        Self {
            min: UNLIMITED_MIN,
            max: UNLIMITED_MAX,
        }
    }

    /// Пресет по короткому id. Принимает и «30–90» с тире, и «30-90».
    pub fn from_preset(raw: &str) -> Result<Self, String> {
        let normalized = raw.trim().replace('–', "-").replace('—', "-").to_lowercase();
        let limits = match normalized.as_str() {
            "15-30" => Self { min: 15.0, max: 30.0 },
            "30-60" => Self { min: 30.0, max: 60.0 },
            "30-90" | "default" => Self::default(),
            "60-90" => Self { min: 60.0, max: 90.0 },
            "90-180" => Self { min: 90.0, max: 180.0 },
            "unlimited" | "none" | "no-limit" | "без ограничения" | "без-ограничения" => {
                Self::unlimited()
            }
            other => {
                return Err(format!(
                    "неизвестный пресет длины «{other}»: допустимы 15-30, 30-60, 60-90, 90-180, unlimited"
                ))
            }
        };
        Self::new(limits.min, limits.max)
    }

    /// Границы, реально применимые к конкретному исходнику.
    pub fn effective(&self, duration: f64) -> (f64, f64) {
        let duration = if duration.is_finite() { duration.max(0.5) } else { 0.5 };
        let max = self.max.min(duration).max(0.5);
        let min = self.min.min(max).max(0.5);
        (min, max)
    }

    pub fn contains(&self, duration: f64, source_duration: f64) -> bool {
        let (min, max) = self.effective(source_duration);
        duration + 0.05 >= min && duration <= max + 0.05
    }

    pub fn label(&self) -> String {
        if (self.max - UNLIMITED_MAX).abs() < f64::EPSILON {
            format!("{:.0} с – 15 мин", self.min)
        } else {
            format!("{:.0}–{:.0} с", self.min, self.max)
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LengthPreset {
    pub id: String,
    pub label: String,
    pub min: f64,
    pub max: f64,
}

/// Список для селектора в интерфейсе. Держим здесь, чтобы UI и CLI не разъехались.
/// Первым идёт пресет по умолчанию 30–90 с.
pub fn presets() -> Vec<LengthPreset> {
    let rows: [(&str, &str, f64, f64); 6] = [
        ("30-90", "30–90 с · по умолчанию", DEFAULT_MIN, DEFAULT_MAX),
        ("15-30", "15–30 с", 15.0, 30.0),
        ("30-60", "30–60 с", 30.0, 60.0),
        ("60-90", "60–90 с", 60.0, 90.0),
        ("90-180", "90–180 с", 90.0, 180.0),
        ("unlimited", "Без ограничения", UNLIMITED_MIN, UNLIMITED_MAX),
    ];
    rows.iter()
        .map(|(id, label, min, max)| LengthPreset {
            id: id.to_string(),
            label: label.to_string(),
            min: *min,
            max: *max,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_thirty_to_ninety() {
        let limits = MomentLimits::default();
        assert!((limits.min - 30.0).abs() < 0.001);
        assert!((limits.max - 90.0).abs() < 0.001);
    }

    #[test]
    fn presets_parse_and_labels_are_honest() {
        assert_eq!(MomentLimits::from_preset("15-30").unwrap().max, 30.0);
        assert_eq!(MomentLimits::from_preset("90–180").unwrap().min, 90.0);
        let unlimited = MomentLimits::from_preset("unlimited").unwrap();
        assert!((unlimited.max - UNLIMITED_MAX).abs() < 0.001);
        assert!(MomentLimits::from_preset("42").is_err());

        let presets = presets();
        assert_eq!(presets.len(), 6);
        assert_eq!(presets[0].id, "30-90");
        assert_eq!(presets[0].label, "30–90 с · по умолчанию");
        assert_eq!(presets[5].label, "Без ограничения");
        assert!((presets[5].max - UNLIMITED_MAX).abs() < 0.001);
    }

    #[test]
    fn rejects_inverted_or_tiny_limits() {
        assert!(MomentLimits::new(0.0, 30.0).is_err());
        assert!(MomentLimits::new(60.0, 30.0).is_err());
        assert!(MomentLimits::new(10.0, 3600.0).is_err());
        assert!(MomentLimits::new(4.0, 10.0).is_ok());
    }

    #[test]
    fn effective_respects_short_source() {
        let limits = MomentLimits::default();
        let (min, max) = limits.effective(6.7);
        assert!((max - 6.7).abs() < 0.001);
        assert!(min <= max + 0.001);
        assert!(limits.contains(6.7, 6.7));
        assert!(!limits.contains(20.0, 120.0));
        assert!(limits.contains(45.0, 120.0));
    }
}
