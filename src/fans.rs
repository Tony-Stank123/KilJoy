use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FanMode {
    /// BIOS-controlled thermal curve.
    Auto,
    /// Both fans pinned to maximum.
    Max,
    /// Fixed percentage.
    Manual,
    /// KilJoy-driven curve based on the hottest component.
    Curve,
}

impl FanMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Max => "Max",
            Self::Manual => "Manual",
            Self::Curve => "Curve",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "max" | "turbo" => Some(Self::Max),
            "curve" | "custom" => Some(Self::Curve),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub temp_c: f32,
    pub speed_pct: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FanSettings {
    pub mode: FanMode,
    pub manual_pct: f32,
    pub curve: Vec<CurvePoint>,
}

impl Default for FanSettings {
    fn default() -> Self {
        Self { mode: FanMode::Auto, manual_pct: 60.0, curve: preset_curve(PRESETS[0].1) }
    }
}

pub const MIN_FAN_PCT: f32 = 20.0;

pub const PRESETS: [(&str, [(f32, f32); 5]); 4] = [
    ("Balanced", [(40.0, 25.0), (55.0, 40.0), (68.0, 58.0), (78.0, 80.0), (88.0, 100.0)]),
    ("Silent", [(45.0, 20.0), (60.0, 28.0), (72.0, 42.0), (83.0, 65.0), (92.0, 95.0)]),
    ("Aggressive", [(35.0, 35.0), (50.0, 55.0), (62.0, 75.0), (72.0, 90.0), (82.0, 100.0)]),
    ("Linear", [(30.0, 20.0), (45.0, 40.0), (60.0, 60.0), (75.0, 80.0), (90.0, 100.0)]),
];

pub fn preset_curve(points: [(f32, f32); 5]) -> Vec<CurvePoint> {
    points.iter().map(|&(temp_c, speed_pct)| CurvePoint { temp_c, speed_pct }).collect()
}

/// Piecewise-linear interpolation, clamped to the first/last node.
pub fn interpolate(curve: &[CurvePoint], temp_c: f32) -> f32 {
    let (Some(first), Some(last)) = (curve.first(), curve.last()) else { return 50.0 };
    if temp_c <= first.temp_c {
        return first.speed_pct;
    }
    if temp_c >= last.temp_c {
        return last.speed_pct;
    }
    curve
        .windows(2)
        .find(|w| temp_c >= w[0].temp_c && temp_c <= w[1].temp_c)
        .map(|w| {
            let span = (w[1].temp_c - w[0].temp_c).max(f32::EPSILON);
            w[0].speed_pct + (temp_c - w[0].temp_c) / span * (w[1].speed_pct - w[0].speed_pct)
        })
        .unwrap_or(last.speed_pct)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_clamps_and_blends() {
        let c = preset_curve(PRESETS[3].1);
        assert_eq!(interpolate(&c, 10.0), 20.0);
        assert_eq!(interpolate(&c, 99.0), 100.0);
        assert!((interpolate(&c, 52.5) - 50.0).abs() < 0.01);
    }
}
