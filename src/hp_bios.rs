//! Native access to the HP BIOS WMI interface (`root\wmi:hpqBIntM`) shared by
//! HP Victus and OMEN laptops. Every call goes straight through COM; no
//! PowerShell or helper processes are involved. Admin rights are required.

use wmi::{Variant, WMIConnection};

const SIGN: [u8; 4] = *b"SECU";

/// Command groups.
const CMD_GAMING: u32 = 0x20008;
const CMD_KEYBOARD: u32 = 0x20009;

// Gaming-group command types.
const GET_FAN_COUNT: u32 = 0x10;
const GET_FAN_SPEED: u32 = 0x11;
const SET_PERF_MODE: u32 = 0x1A;
const GET_GPU_POWER: u32 = 0x21;
const SET_GPU_POWER: u32 = 0x22;
const GET_TEMPERATURE: u32 = 0x23;
const GET_MAX_FAN: u32 = 0x26;
const SET_MAX_FAN: u32 = 0x27;
const GET_SYSTEM_DESIGN: u32 = 0x28;
const GET_FAN_LEVEL: u32 = 0x2D;
const SET_FAN_LEVEL: u32 = 0x2E;

// Keyboard-group command types.
const GET_COLOR_TABLE: u32 = 0x02;
const SET_COLOR_TABLE: u32 = 0x03;
const GET_BACKLIGHT: u32 = 0x04;
const SET_BACKLIGHT: u32 = 0x05;

const BACKLIGHT_ON: u8 = 0xE4;
const BACKLIGHT_OFF: u8 = 0x64;
const COLOR_TABLE_ZONE_OFFSET: usize = 25;

/// Boards whose firmware reports v1 but only accepts v0 thermal codes.
const FORCE_POLICY_V0: [&str; 6] = ["8607", "8746", "8747", "8748", "8749", "874A"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermalProfile {
    Default,
    Performance,
    Cool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GpuPower {
    /// Base TGP only.
    Base,
    /// Configurable TGP enabled.
    Boost,
    /// Configurable TGP + Dynamic Boost (PPAB).
    Max,
}

impl GpuPower {
    pub const ALL: [GpuPower; 3] = [GpuPower::Base, GpuPower::Boost, GpuPower::Max];

    pub fn label(self) -> &'static str {
        match self {
            GpuPower::Base => "Base",
            GpuPower::Boost => "cTGP",
            GpuPower::Max => "cTGP + Dynamic Boost",
        }
    }
}

/// What the firmware of this particular laptop supports.
#[derive(Clone, Debug, Default)]
pub struct Capabilities {
    pub thermal_policy_v1: bool,
    pub fan_count: u8,
    pub fan_rpm: bool,
    pub bios_temperature: bool,
    pub gpu_power: bool,
    pub kbd_backlight: bool,
    pub kbd_rgb_zones: u8,
}

pub struct HpBios {
    con: WMIConnection,
    path: String,
    pub caps: Capabilities,
}

impl HpBios {
    /// Connects to the BIOS interface and probes what this model supports.
    pub fn connect(board_id: &str) -> Result<Self, String> {
        let con = WMIConnection::with_namespace_path("ROOT\\WMI").map_err(describe)?;
        let path = con
            .exec_query("SELECT * FROM hpqBIntM")
            .map_err(describe)?
            .next()
            .ok_or("HP BIOS WMI interface not found (not an HP Victus/OMEN?)")?
            .map_err(describe)?
            .path()
            .map_err(describe)?;

        let mut bios = Self { con, path, caps: Capabilities::default() };
        bios.probe(board_id);
        Ok(bios)
    }

    fn probe(&mut self, board_id: &str) {
        let design = self.call(CMD_GAMING, GET_SYSTEM_DESIGN, &[], 128).unwrap_or_default();
        let forced_v0 = FORCE_POLICY_V0.iter().any(|b| b.eq_ignore_ascii_case(board_id));
        self.caps.thermal_policy_v1 = !forced_v0 && design.get(3).copied().unwrap_or(0) >= 1;

        self.caps.fan_count = self
            .call(CMD_GAMING, GET_FAN_COUNT, &[], 4)
            .ok()
            .and_then(|d| d.first().copied())
            .filter(|&n| n > 0 && n <= 4)
            .unwrap_or(2);
        self.caps.fan_rpm = self.fan_rpm(0).is_some();
        self.caps.bios_temperature = self.temperature().is_some();
        self.caps.gpu_power = self.call(CMD_GAMING, GET_GPU_POWER, &[], 4).is_ok();
        self.caps.kbd_backlight = self.backlight().is_some();
        self.caps.kbd_rgb_zones = self
            .call(CMD_KEYBOARD, GET_COLOR_TABLE, &[], 128)
            .ok()
            .and_then(|d| d.first().copied())
            .filter(|&z| z > 0 && z <= 4)
            .unwrap_or(0);
    }

    /// Low-level BIOS call. `out_size` picks the WMI method variant.
    pub fn call(&self, command: u32, kind: u32, input: &[u8], out_size: usize) -> Result<Vec<u8>, String> {
        let method = match out_size {
            0 => "hpqBIOSInt0",
            1..=4 => "hpqBIOSInt4",
            5..=128 => "hpqBIOSInt128",
            129..=1024 => "hpqBIOSInt1024",
            _ => "hpqBIOSInt4096",
        };
        let mut data = input.to_vec();
        if data.len() < 4 {
            data.resize(4, 0);
        }

        let din = self.con.get_object("hpqBDataIn").map_err(describe)?.spawn_instance().map_err(describe)?;
        din.put_property("Sign", SIGN.to_vec()).map_err(describe)?;
        din.put_property("Command", command).map_err(describe)?;
        din.put_property("CommandType", kind).map_err(describe)?;
        din.put_property("Size", data.len() as u32).map_err(describe)?;
        din.put_property("hpqBData", data).map_err(describe)?;

        let (sig, _) = self
            .con
            .get_object("hpqBIntM")
            .map_err(describe)?
            .get_method_in_out(method)
            .map_err(describe)?;
        let params = sig.ok_or("BIOS method signature missing")?.spawn_instance().map_err(describe)?;
        params.put_property("InData", Variant::Object(din)).map_err(describe)?;

        let out = self
            .con
            .exec_method(&self.path, method, Some(&params))
            .map_err(describe)?
            .ok_or("BIOS returned no data")?;
        let Variant::Object(out) = out.get_property("OutData").map_err(describe)? else {
            return Err("BIOS returned malformed data".into());
        };

        let code = as_u32(&out.get_property("rwReturnCode").map_err(describe)?);
        if code != 0 {
            return Err(match code {
                3 => "command not supported by this model".into(),
                4 | 5 => "unexpected payload size".into(),
                c => format!("BIOS error code {c}"),
            });
        }
        Ok(match out.get_property("Data") {
            Ok(Variant::Array(items)) => items.iter().map(|v| as_u32(v) as u8).collect(),
            _ => Vec::new(),
        })
    }

    // ---- Fans ----------------------------------------------------------

    pub fn fan_rpm(&self, fan: u8) -> Option<u32> {
        let d = self.call(CMD_GAMING, GET_FAN_SPEED, &[fan], 128).ok()?;
        let rpm = ((*d.get(2)? as u32) << 8) | *d.get(3)? as u32;
        (rpm < 10_000).then_some(rpm)
    }

    /// Current fan levels in units of 100 RPM (fallback when exact RPM is unavailable).
    pub fn fan_levels(&self) -> Option<(u8, u8)> {
        let d = self.call(CMD_GAMING, GET_FAN_LEVEL, &[], 128).ok()?;
        Some((*d.first()?, *d.get(1)?))
    }

    pub fn set_max_fan(&self, on: bool) -> Result<(), String> {
        self.call(CMD_GAMING, SET_MAX_FAN, &[on as u8], 0).map(drop)
    }

    pub fn max_fan(&self) -> Option<bool> {
        self.call(CMD_GAMING, GET_MAX_FAN, &[], 4).ok().map(|d| d.first() == Some(&1))
    }

    /// Fan target levels in units of 100 RPM. `(0, 0)` hands control back to the BIOS.
    pub fn set_fan_levels(&self, cpu: u8, gpu: u8) -> Result<(), String> {
        self.call(CMD_GAMING, SET_FAN_LEVEL, &[cpu, gpu], 0).map(drop)
    }

    // ---- Thermals & power ---------------------------------------------

    pub fn temperature(&self) -> Option<f32> {
        let d = self.call(CMD_GAMING, GET_TEMPERATURE, &[1], 4).ok()?;
        let t = *d.first()? as f32;
        (t > 0.0 && t < 120.0).then_some(t)
    }

    pub fn set_thermal_profile(&self, profile: ThermalProfile) -> Result<(), String> {
        let code = match (self.caps.thermal_policy_v1, profile) {
            (false, ThermalProfile::Default) => 0x00,
            (false, ThermalProfile::Performance) => 0x01,
            (false, ThermalProfile::Cool) => 0x02,
            (true, ThermalProfile::Default) => 0x30,
            (true, ThermalProfile::Performance) => 0x31,
            (true, ThermalProfile::Cool) => 0x50,
        };
        self.call(CMD_GAMING, SET_PERF_MODE, &[0xFF, code], 0).map(drop)
    }

    pub fn gpu_power(&self) -> Option<GpuPower> {
        let d = self.call(CMD_GAMING, GET_GPU_POWER, &[], 4).ok()?;
        Some(match (d.first()? != &0, d.get(1)? != &0) {
            (true, true) => GpuPower::Max,
            (true, false) => GpuPower::Boost,
            _ => GpuPower::Base,
        })
    }

    pub fn set_gpu_power(&self, level: GpuPower) -> Result<(), String> {
        // Preserve the firmware's D-state and peak-temperature bytes.
        let current = self.call(CMD_GAMING, GET_GPU_POWER, &[], 4).unwrap_or_else(|_| vec![0, 0, 1, 0]);
        let (ctgp, ppab) = match level {
            GpuPower::Base => (0, 0),
            GpuPower::Boost => (1, 0),
            GpuPower::Max => (1, 1),
        };
        let dstate = current.get(2).copied().filter(|&d| d != 0).unwrap_or(1);
        let peak = current.get(3).copied().unwrap_or(0);
        self.call(CMD_GAMING, SET_GPU_POWER, &[ctgp, ppab, dstate, peak], 4).map(drop)
    }

    // ---- Keyboard -------------------------------------------------------

    pub fn backlight(&self) -> Option<bool> {
        let d = self.call(CMD_KEYBOARD, GET_BACKLIGHT, &[], 128).ok()?;
        match *d.first()? {
            BACKLIGHT_ON => Some(true),
            BACKLIGHT_OFF => Some(false),
            v => Some(v & 0x80 != 0),
        }
    }

    pub fn set_backlight(&self, on: bool) -> Result<(), String> {
        let v = if on { BACKLIGHT_ON } else { BACKLIGHT_OFF };
        self.call(CMD_KEYBOARD, SET_BACKLIGHT, &[v], 0).map(drop)
    }

    pub fn zone_colors(&self) -> Option<Vec<[u8; 3]>> {
        let d = self.call(CMD_KEYBOARD, GET_COLOR_TABLE, &[], 128).ok()?;
        let zones = self.caps.kbd_rgb_zones as usize;
        (0..zones)
            .map(|z| {
                let i = COLOR_TABLE_ZONE_OFFSET + z * 3;
                Some([*d.get(i)?, *d.get(i + 1)?, *d.get(i + 2)?])
            })
            .collect()
    }

    pub fn set_zone_colors(&self, colors: &[[u8; 3]]) -> Result<(), String> {
        let mut table = self.call(CMD_KEYBOARD, GET_COLOR_TABLE, &[], 128)?;
        table.resize(128, 0);
        for (z, rgb) in colors.iter().take(self.caps.kbd_rgb_zones as usize).enumerate() {
            let i = COLOR_TABLE_ZONE_OFFSET + z * 3;
            table[i..i + 3].copy_from_slice(rgb);
        }
        self.call(CMD_KEYBOARD, SET_COLOR_TABLE, &table, 0).map(drop)
    }
}

/// Reads the ACPI thermal zone (tenths of Kelvin). Works on most laptops with admin rights.
pub fn acpi_thermal_zone_c(con: &WMIConnection) -> Option<f32> {
    use std::collections::HashMap;
    let rows: Vec<HashMap<String, Variant>> = con
        .raw_query("SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature")
        .ok()?;
    rows.iter()
        .filter_map(|r| r.get("CurrentTemperature").map(as_u32))
        .map(|dk| dk as f32 / 10.0 - 273.15)
        .filter(|c| *c > 5.0 && *c < 120.0)
        .reduce(f32::max)
}

fn as_u32(v: &Variant) -> u32 {
    match *v {
        Variant::UI1(x) => x as u32,
        Variant::UI2(x) => x as u32,
        Variant::UI4(x) => x,
        Variant::UI8(x) => x as u32,
        Variant::I1(x) => x as u32,
        Variant::I2(x) => x as u32,
        Variant::I4(x) => x as u32,
        Variant::I8(x) => x as u32,
        _ => 0,
    }
}

fn describe(e: wmi::WMIError) -> String {
    let s = format!("{e:?}");
    if s.contains("-2147217405") || s.contains("ACCESS_DENIED") {
        "access denied (run KilJoy as administrator)".into()
    } else {
        s
    }
}
