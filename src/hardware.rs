//! Background hardware worker. Owns every sensor and the HP BIOS connection,
//! runs the fan-control loop, and publishes a telemetry snapshot for the UI.

use crate::fans::{interpolate, FanMode, FanSettings, MIN_FAN_PCT};
use crate::hp_bios::{acpi_thermal_zone_c, Capabilities, GpuPower, HpBios, ThermalProfile};
use crate::modes::PerformanceMode;
use crate::platform::{self, MachineInfo, PowerOverlay};
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

pub const HISTORY_LEN: usize = 120;
const TICK: Duration = Duration::from_millis(1000);
/// HP firmware drops manual fan levels after ~2 minutes; re-assert well before that.
const FAN_KEEPALIVE: Duration = Duration::from_secs(45);
const DEFAULT_MAX_RPM: u32 = 5500;
const GUARD_HYSTERESIS_C: f32 = 8.0;

pub enum Command {
    SetMode(PerformanceMode),
    SetFans(FanSettings),
    SetGpuPower(GpuPower),
    SetBacklight(bool),
    SetZoneColors(Vec<[u8; 3]>),
    SetThermalGuard { enabled: bool, limit_c: f32 },
    /// Hand fans (and with `full`, power settings) back to firmware defaults.
    Release { full: bool, done: Option<Sender<()>> },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
}

pub struct Event {
    pub level: Level,
    pub tag: &'static str,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct StaticInfo {
    pub machine: MachineInfo,
    pub cpu_name: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub bios: Option<Capabilities>,
    pub bios_error: Option<String>,
    pub nvml: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Core {
    pub usage: f32,
    pub mhz: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    pub temp_c: Option<f32>,
    pub load_pct: f32,
    pub mem_load_pct: f32,
    pub vram_used_mb: u64,
    pub vram_total_mb: u64,
    pub power_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub core_mhz: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Telemetry {
    pub info: Option<Arc<StaticInfo>>,
    pub cpu_load: f32,
    pub cpu_temp_c: Option<f32>,
    pub cores: Vec<Core>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub gpu: Option<Gpu>,
    pub on_ac: bool,
    pub battery_pct: Option<u8>,
    pub battery_secs_left: Option<u32>,
    pub fan_rpm: Vec<u32>,
    pub max_rpm: u32,
    pub fan_target_pct: Option<f32>,
    pub guard_active: bool,
    pub gpu_power: Option<GpuPower>,
    pub backlight: Option<bool>,
    pub zone_colors: Vec<[u8; 3]>,
    pub elapsed_s: f64,
    pub cpu_temp_hist: VecDeque<[f64; 2]>,
    pub gpu_temp_hist: VecDeque<[f64; 2]>,
    pub cpu_load_hist: VecDeque<[f64; 2]>,
    pub gpu_load_hist: VecDeque<[f64; 2]>,
}

impl Telemetry {
    pub fn hottest_c(&self) -> Option<f32> {
        let gpu = self.gpu.as_ref().and_then(|g| g.temp_c);
        match (self.cpu_temp_c, gpu) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }
}

pub struct Hardware {
    pub telemetry: Arc<Mutex<Telemetry>>,
    tx: Sender<Command>,
    events: Receiver<Event>,
}

impl Hardware {
    pub fn spawn(fans: FanSettings, guard: (bool, f32)) -> Self {
        let telemetry = Arc::new(Mutex::new(Telemetry { on_ac: true, max_rpm: DEFAULT_MAX_RPM, ..Default::default() }));
        let (tx, rx) = mpsc::channel();
        let (etx, events) = mpsc::channel();
        let shared = Arc::clone(&telemetry);
        std::thread::Builder::new()
            .name("kiljoy-hw".into())
            .spawn(move || Worker::new(shared, etx, fans, guard).run(rx))
            .expect("failed to start hardware thread");
        Self { telemetry, tx, events }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    pub fn drain_events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }

    pub fn snapshot(&self) -> Telemetry {
        self.telemetry.lock().map(|t| t.clone()).unwrap_or_default()
    }
}

struct Worker {
    shared: Arc<Mutex<Telemetry>>,
    events: Sender<Event>,
    sys: System,
    nvml: Option<nvml_wrapper::Nvml>,
    bios: Option<HpBios>,
    wmi_root: Option<wmi::WMIConnection>,
    fans: FanSettings,
    guard_enabled: bool,
    guard_limit: f32,
    guard_active: bool,
    applied_mode: Option<FanMode>,
    applied_level: Option<u8>,
    last_fan_write: Instant,
    max_rpm: u32,
    started: Instant,
}

impl Worker {
    fn new(shared: Arc<Mutex<Telemetry>>, events: Sender<Event>, fans: FanSettings, guard: (bool, f32)) -> Self {
        Self {
            shared,
            events,
            sys: System::new_with_specifics(
                RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::nothing().with_cpu_usage().with_frequency())
                    .with_memory(MemoryRefreshKind::nothing().with_ram()),
            ),
            nvml: None,
            bios: None,
            wmi_root: None,
            fans,
            guard_enabled: guard.0,
            guard_limit: guard.1,
            guard_active: false,
            applied_mode: None,
            applied_level: None,
            last_fan_write: Instant::now(),
            max_rpm: DEFAULT_MAX_RPM,
            started: Instant::now(),
        }
    }

    fn log(&self, level: Level, tag: &'static str, message: impl Into<String>) {
        let _ = self.events.send(Event { level, tag, message: message.into() });
    }

    fn init(&mut self) {
        let machine = wmi::WMIConnection::new().map(|c| MachineInfo::query(&c)).unwrap_or_default();
        self.wmi_root = wmi::WMIConnection::with_namespace_path("ROOT\\WMI").ok();
        self.nvml = nvml_wrapper::Nvml::init().ok();

        let (bios, bios_error) = match HpBios::connect(&machine.board_id) {
            Ok(b) => (Some(b), None),
            Err(e) => (None, Some(e)),
        };
        self.bios = bios;

        let cpu_name = self.sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
        let info = StaticInfo {
            cpu_name,
            physical_cores: self.sys.physical_core_count().unwrap_or(0),
            logical_cores: self.sys.cpus().len(),
            bios: self.bios.as_ref().map(|b| b.caps.clone()),
            bios_error: bios_error.clone(),
            nvml: self.nvml.is_some(),
            machine,
        };

        let name = if info.machine.model.is_empty() { "Unknown device".to_string() } else { info.machine.model.clone() };
        self.log(Level::Info, "SYS", format!("Detected {name} (board {})", info.machine.board_id));
        match (&self.bios, bios_error) {
            (Some(b), _) => self.log(
                Level::Ok,
                "BIOS",
                format!(
                    "HP BIOS interface online: {} fan(s), thermal policy v{}",
                    b.caps.fan_count,
                    b.caps.thermal_policy_v1 as u8
                ),
            ),
            (None, Some(e)) => self.log(Level::Warn, "BIOS", format!("Hardware control unavailable: {e}")),
            _ => {}
        }
        if !info.machine.is_hp_gaming() {
            self.log(Level::Warn, "SYS", "This is not a Victus/OMEN model. Monitoring works; control may not.");
        }

        // Fans start under BIOS control; avoid a needless write unless max fan was left on.
        if self.fans.mode == FanMode::Auto && self.bios.as_ref().and_then(|b| b.max_fan()) != Some(true) {
            self.applied_mode = Some(FanMode::Auto);
        }

        let mut t = self.shared.lock().unwrap();
        if let Some(b) = &self.bios {
            t.gpu_power = b.caps.gpu_power.then(|| b.gpu_power()).flatten();
            t.backlight = b.caps.kbd_backlight.then(|| b.backlight()).flatten();
            t.zone_colors = b.zone_colors().unwrap_or_default();
        }
        t.info = Some(Arc::new(info));
    }

    fn run(mut self, rx: Receiver<Command>) {
        self.init();
        let mut next_tick = Instant::now();
        loop {
            match rx.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
                Ok(cmd) => self.handle(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.sample();
                    self.drive_fans();
                    next_tick = Instant::now() + TICK;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn handle(&mut self, cmd: Command) {
        match cmd {
            Command::SetMode(mode) => self.apply_mode(mode),
            Command::SetFans(fans) => {
                self.fans = fans;
                self.applied_level = None;
                self.drive_fans();
            }
            Command::SetGpuPower(level) => {
                let r = self.bios_op(|b| b.set_gpu_power(level));
                if r.is_ok() {
                    self.log(Level::Ok, "GPU", format!("GPU power set to {}", level.label()));
                    let read = self.bios.as_ref().and_then(|b| b.gpu_power());
                    self.shared.lock().unwrap().gpu_power = read.or(Some(level));
                }
            }
            Command::SetBacklight(on) => {
                if self.bios_op(|b| b.set_backlight(on)).is_ok() {
                    self.shared.lock().unwrap().backlight = Some(on);
                    self.log(Level::Ok, "KBD", format!("Keyboard backlight {}", if on { "on" } else { "off" }));
                }
            }
            Command::SetZoneColors(colors) => {
                if self.bios_op(|b| b.set_zone_colors(&colors)).is_ok() {
                    self.shared.lock().unwrap().zone_colors = colors;
                }
            }
            Command::SetThermalGuard { enabled, limit_c } => {
                self.guard_enabled = enabled;
                self.guard_limit = limit_c;
                if !enabled && self.guard_active {
                    self.guard_active = false;
                    self.applied_mode = None;
                }
            }
            Command::Release { full, done } => {
                self.fans.mode = FanMode::Auto;
                self.guard_active = false;
                self.applied_mode = None;
                self.drive_fans();
                if full {
                    self.guard_enabled = false;
                    if let Some(b) = &self.bios {
                        let _ = b.set_thermal_profile(ThermalProfile::Default);
                    }
                    let _ = platform::set_power_overlay(PowerOverlay::Balanced);
                    let _ = platform::set_cpu_boost(1);
                    self.log(Level::Ok, "SYS", "Fans and power settings returned to firmware defaults.");
                }
                if let Some(done) = done {
                    let _ = done.send(());
                }
            }
        }
    }

    /// Runs a BIOS operation, logging failures. Errors are returned for callers that care.
    fn bios_op(&self, f: impl FnOnce(&HpBios) -> Result<(), String>) -> Result<(), String> {
        let r = match &self.bios {
            Some(b) => f(b),
            None => Err("HP BIOS interface unavailable (run as administrator)".into()),
        };
        if let Err(e) = &r {
            self.log(Level::Error, "BIOS", e.clone());
        }
        r
    }

    fn apply_mode(&mut self, mode: PerformanceMode) {
        let mut parts = Vec::new();
        if self.bios.is_some() && self.bios_op(|b| b.set_thermal_profile(mode.thermal_profile())).is_ok() {
            parts.push("firmware profile");
        }
        match platform::set_power_overlay(mode.power_overlay()) {
            Ok(()) => parts.push("Windows power mode"),
            Err(e) => self.log(Level::Warn, "PWR", e),
        }
        match platform::set_cpu_boost(mode.cpu_boost()) {
            Ok(()) => parts.push("CPU turbo policy"),
            Err(e) => self.log(Level::Warn, "PWR", format!("CPU turbo policy: {e}")),
        }
        if parts.is_empty() {
            self.log(Level::Error, "MODE", format!("{} mode could not be applied", mode.name()));
        } else {
            self.log(Level::Ok, "MODE", format!("{} mode applied ({})", mode.name(), parts.join(", ")));
        }
    }

    fn sample(&mut self) {
        self.sys.refresh_cpu_specifics(CpuRefreshKind::nothing().with_cpu_usage().with_frequency());
        self.sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());

        let cores: Vec<Core> = self.sys.cpus().iter().map(|c| Core { usage: c.cpu_usage(), mhz: c.frequency() }).collect();
        let gpu = self.read_gpu();

        let cpu_temp = self
            .bios
            .as_ref()
            .filter(|b| b.caps.bios_temperature)
            .and_then(|b| b.temperature())
            .or_else(|| self.wmi_root.as_ref().and_then(acpi_thermal_zone_c));

        let fan_rpm: Vec<u32> = match &self.bios {
            Some(b) if b.caps.fan_rpm => (0..b.caps.fan_count).filter_map(|i| b.fan_rpm(i)).collect(),
            Some(b) => b.fan_levels().map(|(c, g)| vec![c as u32 * 100, g as u32 * 100]).unwrap_or_default(),
            None => Vec::new(),
        };
        if self.applied_mode == Some(FanMode::Max) {
            if let Some(&peak) = fan_rpm.iter().max() {
                self.max_rpm = self.max_rpm.max(peak);
            }
        }

        let power = platform::power_status();
        let elapsed = self.started.elapsed().as_secs_f64();
        let mut t = self.shared.lock().unwrap();
        t.cpu_load = self.sys.global_cpu_usage();
        t.cpu_temp_c = cpu_temp;
        t.cores = cores;
        t.ram_total_gb = self.sys.total_memory() as f32 / 1_073_741_824.0;
        t.ram_used_gb = self.sys.used_memory() as f32 / 1_073_741_824.0;
        t.on_ac = power.on_ac;
        t.battery_pct = power.battery_pct;
        t.battery_secs_left = power.battery_secs_left;
        t.fan_rpm = fan_rpm;
        t.max_rpm = self.max_rpm;
        t.guard_active = self.guard_active;
        t.elapsed_s = elapsed;

        let gpu_temp = gpu.as_ref().and_then(|g| g.temp_c);
        let gpu_load = gpu.as_ref().map(|g| g.load_pct).unwrap_or(0.0);
        let cpu_load = t.cpu_load;
        t.gpu = gpu;
        push(&mut t.cpu_load_hist, elapsed, cpu_load);
        push(&mut t.gpu_load_hist, elapsed, gpu_load);
        if let Some(c) = cpu_temp {
            push(&mut t.cpu_temp_hist, elapsed, c);
        }
        if let Some(g) = gpu_temp {
            push(&mut t.gpu_temp_hist, elapsed, g);
        }
    }

    fn read_gpu(&self) -> Option<Gpu> {
        use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
        let dev = self.nvml.as_ref()?.device_by_index(0).ok()?;
        let util = dev.utilization_rates().ok();
        let mem = dev.memory_info().ok();
        Some(Gpu {
            name: dev.name().unwrap_or_else(|_| "NVIDIA GPU".into()),
            temp_c: dev.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32),
            load_pct: util.as_ref().map(|u| u.gpu as f32).unwrap_or(0.0),
            mem_load_pct: util.as_ref().map(|u| u.memory as f32).unwrap_or(0.0),
            vram_used_mb: mem.as_ref().map(|m| m.used / 1_048_576).unwrap_or(0),
            vram_total_mb: mem.as_ref().map(|m| m.total / 1_048_576).unwrap_or(0),
            power_w: dev.power_usage().ok().map(|mw| mw as f32 / 1000.0),
            power_limit_w: dev.enforced_power_limit().ok().map(|mw| mw as f32 / 1000.0),
            core_mhz: dev.clock_info(Clock::Graphics).ok(),
        })
    }

    /// Applies the requested fan behaviour. Called every tick and on changes.
    fn drive_fans(&mut self) {
        let hottest = self.shared.lock().ok().and_then(|t| t.hottest_c());

        if self.guard_enabled {
            if let Some(t) = hottest {
                if !self.guard_active && t >= self.guard_limit {
                    self.guard_active = true;
                    self.log(Level::Warn, "GUARD", format!("{t:.0}°C reached: thermal guard forcing max fans"));
                } else if self.guard_active && t < self.guard_limit - GUARD_HYSTERESIS_C {
                    self.guard_active = false;
                    self.log(Level::Ok, "GUARD", format!("Cooled to {t:.0}°C: restoring your fan mode"));
                }
            }
        }

        let mode = if self.guard_active { FanMode::Max } else { self.fans.mode };
        let target_pct = match mode {
            FanMode::Auto => None,
            FanMode::Max => Some(100.0),
            FanMode::Manual => Some(self.fans.manual_pct),
            FanMode::Curve => Some(interpolate(&self.fans.curve, hottest.unwrap_or(60.0))),
        };
        if let Ok(mut t) = self.shared.lock() {
            t.fan_target_pct = target_pct;
        }

        let Some(bios) = &self.bios else { return };
        let mode_changed = self.applied_mode != Some(mode);

        let stale = self.last_fan_write.elapsed() > FAN_KEEPALIVE;
        // `None` means nothing was written this tick.
        let outcome: Option<Result<Option<String>, String>> = match mode {
            FanMode::Auto if mode_changed => {
                self.applied_level = None;
                Some(
                    bios.set_max_fan(false)
                        .and_then(|_| bios.set_fan_levels(0, 0))
                        .map(|_| Some("Fans returned to BIOS auto control".into())),
                )
            }
            FanMode::Max if mode_changed => Some(bios.set_max_fan(true).map(|_| Some("Max fan engaged".into()))),
            FanMode::Max if stale => Some(match bios.max_fan() {
                Some(false) => bios.set_max_fan(true).map(|_| None),
                _ => Ok(None),
            }),
            FanMode::Manual | FanMode::Curve => {
                let pct = target_pct.unwrap_or(50.0).clamp(MIN_FAN_PCT, 100.0);
                let level = ((pct / 100.0) * self.max_rpm as f32 / 100.0).round() as u8;
                let moved = self.applied_level.is_none_or(|l| l.abs_diff(level) >= 2);
                (mode_changed || moved || stale).then(|| {
                    let leaving_max = self.applied_mode == Some(FanMode::Max);
                    self.applied_level = Some(level);
                    (if leaving_max { bios.set_max_fan(false) } else { Ok(()) })
                        .and_then(|_| bios.set_fan_levels(level, level))
                        .map(|_| mode_changed.then(|| format!("{} fan control active ({pct:.0}%)", mode.label())))
                })
            }
            _ => None,
        };

        self.applied_mode = Some(mode);
        if let Some(result) = outcome {
            self.last_fan_write = Instant::now();
            match result {
                Ok(Some(msg)) => self.log(Level::Ok, "FAN", msg),
                Ok(None) => {}
                Err(e) => self.log(Level::Error, "FAN", e),
            }
        }
    }
}

fn push(buf: &mut VecDeque<[f64; 2]>, x: f64, y: f32) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back([x, y as f64]);
}
