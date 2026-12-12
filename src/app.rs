mod pages;

use crate::config::AppConfig;
use crate::console::Console;
use crate::fans::{FanMode, MIN_FAN_PCT};
use crate::hardware::{Command, Hardware, Level, Telemetry};
use crate::hp_bios::GpuPower;
use crate::modes::PerformanceMode;
use crate::platform;
use crate::services::ServiceManager;
use crate::theme::{self, Palette};
use eframe::egui::{self, vec2, Color32, Margin, RichText, Stroke, TextureHandle};
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LOGO_PNG: &[u8] = include_bytes!("../assets/icon-128.png");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Fans,
    Monitor,
    Tuning,
    Services,
    Console,
    Settings,
}

impl Page {
    const ALL: [(Page, &'static str, &'static str); 7] = [
        (Page::Dashboard, "🏠", "Dashboard"),
        (Page::Fans, "🌀", "Fans & Cooling"),
        (Page::Monitor, "📈", "Monitor"),
        (Page::Tuning, "🎮", "GPU & Keyboard"),
        (Page::Services, "🔧", "HP Services"),
        (Page::Console, "⌨", "Console"),
        (Page::Settings, "⚙", "Settings"),
    ];

    /// Page named on the command line (`--page fans`).
    fn from_args() -> Option<Page> {
        let args: Vec<String> = std::env::args().collect();
        let name = args.iter().position(|a| a == "--page").and_then(|i| args.get(i + 1))?;
        Some(match name.to_ascii_lowercase().as_str() {
            "dashboard" => Page::Dashboard,
            "fans" => Page::Fans,
            "monitor" => Page::Monitor,
            "gpu" | "tuning" | "keyboard" => Page::Tuning,
            "services" => Page::Services,
            "console" => Page::Console,
            "settings" => Page::Settings,
            _ => return None,
        })
    }
}

pub struct KilJoyApp {
    hw: Hardware,
    t: Telemetry,
    cfg: AppConfig,
    services: ServiceManager,
    services_checked: Instant,
    console: Console,
    page: Page,
    elevated: bool,
    autostart: Option<bool>,
    omen_key: Option<bool>,
    /// Results from one-off background jobs (e.g. OMEN key registration).
    bg_tx: std::sync::mpsc::Sender<(Level, &'static str, String)>,
    bg_rx: std::sync::mpsc::Receiver<(Level, &'static str, String)>,
    monitor_only: bool,
    logo: TextureHandle,
    status: (Level, String, Instant),
    drag_node: Option<usize>,
    app_mem_mb: f32,
    mem_checked: Instant,
    start_minimized: bool,
    released: bool,
    /// Sidebar cog rotation; it turns at the fans' speed.
    cog_angle: f32,
}

pub fn decode_png(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

impl KilJoyApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_minimized: bool) -> Self {
        theme::apply(&cc.egui_ctx);

        let mut cfg = AppConfig::load();
        let elevated = platform::is_elevated();
        let mut fans = cfg.fans.clone();
        if !cfg.apply_on_launch {
            fans.mode = FanMode::Auto;
            cfg.fans.mode = FanMode::Auto;
        }
        let hw = Hardware::spawn(fans, (cfg.thermal_guard, cfg.thermal_guard_c));

        let logo = {
            let (rgba, w, h) = decode_png(LOGO_PNG).unwrap_or((vec![0; 4], 1, 1));
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            cc.egui_ctx.load_texture("logo", img, egui::TextureOptions::LINEAR)
        };

        let (bg_tx, bg_rx) = std::sync::mpsc::channel();
        let mut app = Self {
            hw,
            t: Telemetry::default(),
            cfg,
            services: ServiceManager::default(),
            services_checked: Instant::now(),
            console: Console::default(),
            page: Page::from_args().unwrap_or(Page::Dashboard),
            elevated,
            autostart: None,
            omen_key: None,
            bg_tx,
            bg_rx,
            monitor_only: false,
            logo,
            status: (Level::Info, String::new(), Instant::now()),
            drag_node: None,
            app_mem_mb: platform::app_memory_mb(),
            mem_checked: Instant::now(),
            start_minimized,
            released: false,
            cog_angle: 0.0,
        };

        app.notify(Level::Info, "SYS", format!("KilJoy {VERSION} started. Type 'help' for console commands."));
        if !elevated {
            app.notify(Level::Warn, "SYS", "Running without admin rights: monitoring only. Use 'Restart as admin' to unlock control.");
        }
        if app.cfg.apply_on_launch {
            app.hw.send(Command::SetMode(app.cfg.mode));
            if let Some(level) = app.cfg.gpu_power.filter(|_| elevated) {
                app.hw.send(Command::SetGpuPower(level));
            }
        }
        if elevated {
            // Keep the OMEN key hook and the sign-in task current (they point at this exe).
            let (tx, omen_key) = (app.bg_tx.clone(), app.cfg.omen_key);
            std::thread::spawn(move || {
                if omen_key {
                    let _ = tx.send(match crate::omen_key::ensure_enabled() {
                        Ok(true) => (Level::Ok, "KEY", "OMEN key hooked: it now opens KilJoy.".to_string()),
                        Ok(false) => (Level::Info, "KEY", "OMEN key opens KilJoy.".to_string()),
                        Err(e) => (Level::Error, "KEY", format!("Could not hook the OMEN key: {e}")),
                    });
                }
                if let Err(e) = platform::refresh_autostart() {
                    let _ = tx.send((Level::Warn, "SYS", format!("Could not update the sign-in task: {e}")));
                }
            });
        }
        if app.cfg.purge_on_launch && elevated {
            app.stop_services();
        }
        app
    }

    fn notify(&mut self, level: Level, tag: &str, text: impl Into<String>) {
        let text = text.into();
        self.console.log(level, tag, text.clone());
        self.status = (level, text, Instant::now());
    }

    fn save(&self) {
        self.cfg.save();
    }

    fn can_control(&mut self) -> bool {
        if self.monitor_only {
            self.notify(Level::Warn, "SYS", "Monitor-only mode is on. Turn it off in Settings to change hardware.");
        }
        !self.monitor_only
    }

    // ---- Actions ---------------------------------------------------------

    fn set_mode(&mut self, mode: PerformanceMode) {
        if !self.can_control() {
            return;
        }
        self.cfg.mode = mode;
        self.save();
        self.hw.send(Command::SetMode(mode));
        self.status = (Level::Info, format!("Applying {} mode…", mode.name()), Instant::now());
    }

    fn set_fan_mode(&mut self, mode: FanMode) {
        if !self.can_control() {
            return;
        }
        self.cfg.fans.mode = mode;
        self.push_fans();
    }

    fn set_manual_fan(&mut self, pct: f32) {
        if !self.can_control() {
            return;
        }
        self.cfg.fans.manual_pct = pct.clamp(MIN_FAN_PCT, 100.0);
        self.cfg.fans.mode = FanMode::Manual;
        self.push_fans();
    }

    fn push_fans(&mut self) {
        self.save();
        self.hw.send(Command::SetFans(self.cfg.fans.clone()));
    }

    fn toggle_max_fan(&mut self) {
        let next = if self.cfg.fans.mode == FanMode::Max { FanMode::Auto } else { FanMode::Max };
        self.set_fan_mode(next);
    }

    fn set_gpu_power(&mut self, level: GpuPower) {
        if !self.can_control() {
            return;
        }
        self.cfg.gpu_power = Some(level);
        self.save();
        self.hw.send(Command::SetGpuPower(level));
    }

    fn set_backlight(&mut self, on: bool) {
        if self.can_control() {
            self.hw.send(Command::SetBacklight(on));
        }
    }

    fn push_thermal_guard(&mut self) {
        self.save();
        self.hw.send(Command::SetThermalGuard { enabled: self.cfg.thermal_guard, limit_c: self.cfg.thermal_guard_c });
    }

    fn stop_services(&mut self) {
        let results = self.services.set_all(false);
        self.report_services(results, "No running HP services to stop.");
    }

    fn start_services(&mut self) {
        let results = self.services.set_all(true);
        self.report_services(results, "All HP services are already running.");
    }

    fn report_services(&mut self, results: Vec<Result<String, String>>, empty: &str) {
        if results.is_empty() {
            self.notify(Level::Info, "SVC", empty);
        }
        for r in results {
            match r {
                Ok(m) => self.notify(Level::Ok, "SVC", m),
                Err(e) => self.notify(Level::Error, "SVC", e),
            }
        }
    }

    fn set_omen_key(&mut self, on: bool) {
        self.cfg.omen_key = on;
        self.save();
        self.omen_key = Some(on);
        self.notify(Level::Info, "KEY", if on { "Hooking the OMEN key…" } else { "Releasing the OMEN key…" });
        // Registration takes a couple of seconds (PowerShell), so keep it off the UI thread.
        let tx = self.bg_tx.clone();
        std::thread::spawn(move || {
            let result = if on { crate::omen_key::enable() } else { crate::omen_key::disable() };
            let _ = tx.send(match result {
                Ok(()) if on => (Level::Ok, "KEY", "OMEN key now opens KilJoy.".to_string()),
                Ok(()) => (Level::Ok, "KEY", "OMEN key handed back to HP.".to_string()),
                Err(e) => (Level::Error, "KEY", format!("Could not change the OMEN key: {e}")),
            });
        });
    }

    fn set_monitor_only(&mut self, on: bool) {
        self.monitor_only = on;
        if on {
            self.hw.send(Command::SetThermalGuard { enabled: false, limit_c: self.cfg.thermal_guard_c });
            self.release(false);
            self.notify(Level::Info, "SYS", "Monitor-only mode: fans handed back to the BIOS, controls locked.");
        } else {
            self.released = false;
            self.hw.send(Command::SetFans(self.cfg.fans.clone()));
            self.push_thermal_guard();
            self.notify(Level::Ok, "SYS", "Control resumed.");
        }
    }

    /// Hands fans (and optionally power settings) back to firmware, waiting briefly for completion.
    fn release(&mut self, full: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.hw.send(Command::Release { full, done: Some(tx) });
        let _ = rx.recv_timeout(Duration::from_secs(4));
        self.released = true;
    }

    fn hand_back_and_quit(&mut self, ctx: &egui::Context) {
        self.release(true);
        if self.elevated {
            let _ = self.services.set_all(true);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn restart_elevated(&mut self, ctx: &egui::Context) {
        if platform::relaunch_elevated() {
            self.released = true; // the new instance takes over; leave hardware as-is
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.notify(Level::Warn, "SYS", "Elevation was cancelled.");
        }
    }

    // ---- Console --------------------------------------------------------

    fn run_command(&mut self, ctx: &egui::Context) {
        let Some(line) = self.console.take_input() else { return };
        self.console.log(Level::Info, ">", line.clone());
        let mut args = line.split_whitespace();
        let cmd = args.next().unwrap_or_default().to_ascii_lowercase();
        let arg = args.next().map(str::to_ascii_lowercase).unwrap_or_default();

        match cmd.as_str() {
            "help" | "?" => {
                for h in [
                    "mode <eco|quiet|balanced|perf>   switch performance mode",
                    "fan <auto|max|curve|20-100>      set fan behaviour",
                    "gpu <base|ctgp|max>              GPU power level",
                    "kbd <on|off>                     keyboard backlight",
                    "guard <on|off|75-100>            thermal guard",
                    "services <stop|start|list>       HP background services",
                    "omenkey <on|off>                 OMEN key opens KilJoy",
                    "status                           live readings",
                    "info                             device & capabilities",
                    "clear | exit",
                ] {
                    self.console.log(Level::Info, "HELP", h);
                }
            }
            "mode" => match PerformanceMode::parse(&arg) {
                Some(m) => self.set_mode(m),
                None => self.console.log(Level::Warn, "MODE", "Usage: mode <eco|quiet|balanced|perf>"),
            },
            "fan" | "fans" => match (FanMode::parse(&arg), arg.trim_end_matches('%').parse::<f32>()) {
                (Some(m), _) => self.set_fan_mode(m),
                (None, Ok(pct)) => self.set_manual_fan(pct),
                _ => self.console.log(Level::Warn, "FAN", "Usage: fan <auto|max|curve|20-100>"),
            },
            "gpu" => match arg.as_str() {
                "base" => self.set_gpu_power(GpuPower::Base),
                "ctgp" | "boost" => self.set_gpu_power(GpuPower::Boost),
                "max" => self.set_gpu_power(GpuPower::Max),
                _ => self.console.log(Level::Warn, "GPU", "Usage: gpu <base|ctgp|max>"),
            },
            "kbd" | "backlight" => match arg.as_str() {
                "on" => self.set_backlight(true),
                "off" => self.set_backlight(false),
                _ => self.console.log(Level::Warn, "KBD", "Usage: kbd <on|off>"),
            },
            "guard" => {
                match arg.as_str() {
                    "on" => self.cfg.thermal_guard = true,
                    "off" => self.cfg.thermal_guard = false,
                    n => match n.parse::<f32>() {
                        Ok(c) => {
                            self.cfg.thermal_guard = true;
                            self.cfg.thermal_guard_c = c.clamp(75.0, 100.0);
                        }
                        Err(_) => {
                            self.console.log(Level::Warn, "GUARD", "Usage: guard <on|off|75-100>");
                            return;
                        }
                    },
                }
                self.push_thermal_guard();
                let state = if self.cfg.thermal_guard { format!("on at {:.0}°C", self.cfg.thermal_guard_c) } else { "off".into() };
                self.console.log(Level::Ok, "GUARD", format!("Thermal guard {state}"));
            }
            "services" | "svc" => match arg.as_str() {
                "stop" => self.stop_services(),
                "start" => self.start_services(),
                _ => {
                    self.services.refresh();
                    let rows: Vec<String> = self
                        .services
                        .installed()
                        .map(|s| format!("{:<26} {}", s.title, s.state.label()))
                        .collect();
                    if rows.is_empty() {
                        self.console.log(Level::Info, "SVC", "No optional HP services are installed.");
                    }
                    for r in rows {
                        self.console.log(Level::Info, "SVC", r);
                    }
                }
            },
            "omenkey" | "omen" => match arg.as_str() {
                "on" => self.set_omen_key(true),
                "off" => self.set_omen_key(false),
                _ => {
                    let on = crate::omen_key::is_enabled();
                    self.omen_key = Some(on);
                    self.console.log(Level::Info, "KEY", format!("OMEN key opens KilJoy: {}", if on { "on" } else { "off" }));
                }
            },
            "status" | "vitals" => {
                let fmt = |v: Option<f32>| v.map_or("n/a".to_string(), |c| format!("{c:.0}°C"));
                let line = format!(
                    "CPU {:.0}% {} | GPU {} | RAM {:.1}/{:.1} GB | Fans {}",
                    self.t.cpu_load,
                    fmt(self.t.cpu_temp_c),
                    self.t
                        .gpu
                        .as_ref()
                        .map(|g| format!("{:.0}% {}", g.load_pct, fmt(g.temp_c)))
                        .unwrap_or_else(|| "n/a".into()),
                    self.t.ram_used_gb,
                    self.t.ram_total_gb,
                    if self.t.fan_rpm.is_empty() {
                        "n/a".into()
                    } else {
                        self.t.fan_rpm.iter().map(|r| format!("{r} RPM")).collect::<Vec<_>>().join(" / ")
                    }
                );
                self.console.log(Level::Info, "STATUS", line);
            }
            "info" => {
                if let Some(info) = self.t.info.clone() {
                    let m = &info.machine;
                    self.console.log(Level::Info, "INFO", format!("{} {} (board {}, BIOS {})", m.manufacturer, m.model, m.board_id, m.bios_version));
                    self.console.log(Level::Info, "INFO", format!("{} ({}C/{}T)", info.cpu_name, info.physical_cores, info.logical_cores));
                    self.console.log(Level::Info, "INFO", format!("GPUs: {}", m.gpus.join(", ")));
                    match &info.bios {
                        Some(c) => self.console.log(Level::Info, "INFO", format!("{c:?}")),
                        None => self.console.log(Level::Warn, "INFO", info.bios_error.clone().unwrap_or_default()),
                    }
                }
            }
            "clear" | "cls" => self.console.lines.clear(),
            "exit" | "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            other => self.console.log(Level::Warn, "?", format!("Unknown command '{other}'. Type 'help'.")),
        }
    }
}

pub fn level_color(level: Level) -> Color32 {
    match level {
        Level::Info => Palette::CYAN,
        Level::Ok => Palette::MINT,
        Level::Warn => Palette::YELLOW,
        Level::Error => Palette::RED,
    }
}

impl eframe::App for KilJoyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        if std::mem::take(&mut self.start_minimized) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        self.t = self.hw.snapshot();
        let events: Vec<_> = self.hw.drain_events().collect();
        for e in events {
            self.notify(e.level, e.tag, e.message);
        }
        while let Ok((level, tag, msg)) = self.bg_rx.try_recv() {
            if tag == "KEY" {
                self.omen_key = None; // re-read on next Settings visit
            }
            if level == Level::Info {
                self.console.log(level, tag, msg); // routine: log only, no status flash
            } else {
                self.notify(level, tag, msg);
            }
        }
        if self.page == Page::Services && self.services_checked.elapsed() > Duration::from_secs(3) {
            self.services.refresh();
            self.services_checked = Instant::now();
        }
        if self.mem_checked.elapsed() > Duration::from_secs(2) {
            self.app_mem_mb = platform::app_memory_mb();
            self.mem_checked = Instant::now();
        }

        egui::SidePanel::left("nav")
            .exact_width(232.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(Palette::PANEL).inner_margin(Margin { left: 16.0, right: 16.0, top: 16.0, bottom: 16.0 }))
            .show(ctx, |ui| {
                let r = ui.max_rect().expand2(vec2(16.0, 16.0));
                let x = r.right() + 10.0;
                ui.painter().line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], Stroke::new(1.0, Palette::tint(Palette::TEXT, 24)));
                self.sidebar(ui);
            });

        egui::TopBottomPanel::bottom("status")
            .exact_height(32.0)
            .frame(egui::Frame::none().fill(Palette::PANEL).inner_margin(Margin::symmetric(16.0, 6.0)))
            .show(ctx, |ui| {
                let r = ui.max_rect().expand2(vec2(16.0, 6.0));
                ui.painter().line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, Palette::tint(Palette::TEXT, 24)));
                self.status_bar(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Palette::BG).inner_margin(Margin::symmetric(28.0, 22.0)))
            .show(ctx, |ui| {
                if self.page == Page::Console {
                    self.page_console(ui, ctx);
                    return;
                }
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| match self.page {
                    Page::Dashboard => self.page_dashboard(ui, ctx),
                    Page::Fans => self.page_fans(ui),
                    Page::Monitor => self.page_monitor(ui),
                    Page::Tuning => self.page_tuning(ui),
                    Page::Services => self.page_services(ui),
                    Page::Settings => self.page_settings(ui, ctx),
                    Page::Console => {}
                });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.cfg.release_on_exit && !self.released && self.elevated {
            self.release(false);
        }
    }
}

impl KilJoyApp {
    /// Logo inside a neon rotor ring that turns at the fans' speed.
    fn emblem(&mut self, ui: &mut egui::Ui) {
        let rpm = if self.t.fan_rpm.is_empty() { 0.0 } else { self.t.fan_rpm.iter().sum::<u32>() as f32 / self.t.fan_rpm.len() as f32 };
        if rpm > 0.0 {
            // Scaled down: 6000 RPM turns the ring about twice a second.
            self.cog_angle = (self.cog_angle + ui.input(|i| i.stable_dt).min(0.1) * rpm / 500.0) % std::f32::consts::TAU;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), egui::Sense::hover());
        let c = egui::pos2(rect.left() + 34.0, rect.center().y);
        ui.painter().extend(theme::rotor(c, 28.0, self.cog_angle, Palette::CYAN));
        egui::Image::new(egui::load::SizedTexture::new(self.logo.id(), vec2(36.0, 36.0)))
            .paint_at(ui, egui::Rect::from_center_size(c, vec2(36.0, 36.0)));
        let p = ui.painter();
        theme::glitch_text(p, egui::pos2(rect.left() + 78.0, rect.center().y - 9.0), egui::Align2::LEFT_CENTER, "KilJoy", theme::dial(28.0), Palette::TEXT);
        p.text(egui::pos2(rect.left() + 79.0, rect.center().y + 16.0), egui::Align2::LEFT_CENTER, "Victus control center", egui::FontId::proportional(12.5), Palette::MUTED);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        self.emblem(ui);
        ui.add_space(10.0);

        for (page, icon, label) in Page::ALL {
            if nav_item(ui, icon, label, self.page == page).clicked() {
                self.page = page;
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let full = |ui: &mut egui::Ui, text: &str, kind: theme::Kind| {
                ui.allocate_ui(vec2(ui.available_width(), 34.0), |ui| {
                    ui.spacing_mut().button_padding.x = 10.0;
                    ui.set_min_width(ui.available_width());
                    ui.centered_and_justified(|ui| theme::button(ui, text, kind)).inner
                })
                .inner
            };
            if full(ui, "Hand back to HP & quit", theme::Kind::Danger)
                .on_hover_text("Returns fans and power settings to firmware defaults, restarts HP services and exits.")
                .clicked()
            {
                self.hand_back_and_quit(ui.ctx());
            }
            let max_on = self.cfg.fans.mode == FanMode::Max || self.t.guard_active;
            let label = if max_on { "Max fans: on" } else { "Max fans" };
            let kind = if max_on { theme::Kind::Primary } else { theme::Kind::Secondary };
            if ui.add_enabled_ui(self.elevated, |ui| full(ui, label, kind)).inner.clicked() {
                self.toggle_max_fan();
            }
            ui.add_space(6.0);
            if self.elevated {
                theme::chip(ui, "Administrator: full control", Palette::MINT);
            } else if full(ui, "Restart as admin", theme::Kind::Primary)
                .on_hover_text("Hardware control (fans, firmware profiles, GPU power, keyboard) needs admin rights.")
                .clicked()
            {
                self.restart_elevated(ui.ctx());
            }
            if self.monitor_only {
                theme::chip(ui, "Monitor-only mode", Palette::YELLOW);
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            let (level, text, at) = &self.status;
            let fresh = at.elapsed() < Duration::from_secs(10) && !text.is_empty();
            let (color, text) = if fresh { (level_color(*level), text.as_str()) } else { (Palette::MINT, "Ready") };
            let (lamp, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
            ui.painter().extend(theme::led(lamp.center(), 3.5, color, true));
            ui.label(RichText::new(text).size(13.5).color(Palette::TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("v{VERSION}   {:.0} MB RAM", self.app_mem_mb)).monospace().size(12.0).color(Palette::CYAN));
                if self.t.guard_active {
                    theme::chip(ui, "Thermal guard active", Palette::RED);
                }
            });
        });
    }
}

/// A brass nameplate in the sidebar; the active page's plate is lit.
fn nav_item(ui: &mut egui::Ui, icon: &str, label: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), egui::Sense::click());
    let p = ui.painter();
    let plate = rect.shrink2(vec2(0.0, 2.0));
    if active {
        p.rect_filled(plate, 0.0, Palette::tint(Palette::CYAN, 16));
        p.line_segment([plate.left_top(), plate.left_bottom()], Stroke::new(2.0, Palette::CYAN));
    } else if resp.hovered() {
        p.rect_filled(plate, 0.0, Palette::tint(Palette::TEXT, 8));
    }
    let (icon_color, text_color) = if active {
        (Palette::CYAN, Palette::CYAN_HI)
    } else if resp.hovered() {
        (Palette::TEXT, Palette::TEXT)
    } else {
        (Palette::DIM, Palette::MUTED)
    };
    p.text(rect.left_center() + vec2(22.0, 0.0), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(16.0), icon_color);
    p.text(rect.left_center() + vec2(40.0, 0.0), egui::Align2::LEFT_CENTER, label, theme::bold(15.0), text_color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
