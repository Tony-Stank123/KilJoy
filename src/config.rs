use crate::fans::FanSettings;
use crate::hp_bios::GpuPower;
use crate::modes::PerformanceMode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub mode: PerformanceMode,
    pub fans: FanSettings,
    pub curve_preset: String,
    pub gpu_power: Option<GpuPower>,
    pub thermal_guard: bool,
    pub thermal_guard_c: f32,
    pub apply_on_launch: bool,
    pub release_on_exit: bool,
    pub purge_on_launch: bool,
    /// The keyboard's OMEN key opens KilJoy.
    pub omen_key: bool,
    /// Close OMEN Gaming Hub if HP's handler opens it when the OMEN key launches KilJoy.
    pub omen_key_closes_hub: bool,
    pub kbd_zone_colors: Vec<[u8; 3]>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mode: PerformanceMode::Balanced,
            fans: FanSettings::default(),
            curve_preset: "Balanced".into(),
            gpu_power: None,
            thermal_guard: true,
            thermal_guard_c: 93.0,
            apply_on_launch: true,
            release_on_exit: true,
            purge_on_launch: false,
            omen_key: true,
            omen_key_closes_hub: true,
            kbd_zone_colors: Vec::new(),
        }
    }
}

impl AppConfig {
    fn path() -> PathBuf {
        crate::platform::data_dir().join("config.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), json);
        }
    }
}
