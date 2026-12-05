use crate::hp_bios::ThermalProfile;
use crate::platform::PowerOverlay;
use crate::theme::Palette;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

/// A performance mode combines the HP firmware thermal profile, the Windows
/// power-mode overlay and the CPU turbo policy into one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceMode {
    Eco,
    Quiet,
    Balanced,
    Performance,
}

impl PerformanceMode {
    pub const ALL: [PerformanceMode; 4] = [Self::Eco, Self::Quiet, Self::Balanced, Self::Performance];

    pub fn name(self) -> &'static str {
        match self {
            Self::Eco => "Eco",
            Self::Quiet => "Quiet",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Eco => "🍃",
            Self::Quiet => "🌙",
            Self::Balanced => "⚖",
            Self::Performance => "⚡",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Eco => "Turbo off, cool firmware profile. Longest battery life and coolest chassis.",
            Self::Quiet => "Efficient turbo with the cool profile. Low fan noise for everyday work.",
            Self::Balanced => "HP default profile with standard turbo. Good for mixed gaming and work.",
            Self::Performance => "HP performance profile, aggressive turbo and max power limits for gaming.",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::Eco => Palette::GREEN,
            Self::Quiet => Palette::CYAN,
            Self::Balanced => Palette::AMBER,
            Self::Performance => Palette::MAGENTA,
        }
    }

    pub fn thermal_profile(self) -> ThermalProfile {
        match self {
            Self::Eco | Self::Quiet => ThermalProfile::Cool,
            Self::Balanced => ThermalProfile::Default,
            Self::Performance => ThermalProfile::Performance,
        }
    }

    pub fn power_overlay(self) -> PowerOverlay {
        match self {
            Self::Eco | Self::Quiet => PowerOverlay::Efficiency,
            Self::Balanced => PowerOverlay::Balanced,
            Self::Performance => PowerOverlay::Performance,
        }
    }

    /// Windows PERFBOOSTMODE value.
    pub fn cpu_boost(self) -> u8 {
        match self {
            Self::Eco => 0,
            Self::Quiet => 3,
            Self::Balanced => 1,
            Self::Performance => 2,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "eco" | "saver" => Some(Self::Eco),
            "quiet" | "silent" => Some(Self::Quiet),
            "balanced" | "default" => Some(Self::Balanced),
            "perf" | "performance" | "turbo" => Some(Self::Performance),
            _ => None,
        }
    }
}
