use super::KilJoyApp;
use crate::fans::{preset_curve, CurvePoint, FanMode, MIN_FAN_PCT, PRESETS};
use crate::hp_bios::GpuPower;
use crate::modes::PerformanceMode;
use crate::platform;
use crate::services::State;
use crate::theme::{self, bar, card, chip, gauge, muted, page_header, section, segmented, setting_row, Kind, Palette};
use eframe::egui::{self, vec2, Color32, RichText, Sense, Stroke, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoint, PlotPoints, Points};

const FAN_OPTIONS: [(FanMode, &str); 4] =
    [(FanMode::Auto, "Auto"), (FanMode::Max, "Max"), (FanMode::Manual, "Manual"), (FanMode::Curve, "Curve")];

fn fmt_temp(c: Option<f32>) -> String {
    c.map_or("—".into(), |c| format!("{c:.0}°"))
}

fn kv(ui: &mut Ui, key: &str, value: impl Into<String>) {
    ui.label(muted(key));
    ui.label(RichText::new(value.into()).font(theme::bold(13.5)));
    ui.end_row();
}

impl KilJoyApp {
    fn control_enabled(&self) -> bool {
        self.elevated && !self.monitor_only && self.t.info.as_ref().is_some_and(|i| i.bios.is_some())
    }

    fn admin_banner(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.elevated {
            return;
        }
        theme::panel_frame(ui, Palette::YELLOW, 20.0, |ui| {
                ui.horizontal(|ui| {
                    let (lamp, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui.painter().extend(theme::led(lamp.center(), 6.0, Palette::YELLOW, true));
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Monitoring only").font(theme::bold(16.0)).color(Palette::YELLOW));
                        ui.label(muted("Windows only allows fan, firmware profile, GPU and keyboard control with administrator rights."));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::button(ui, "Restart as admin", Kind::Primary).clicked() {
                            self.restart_elevated(ctx);
                        }
                    });
                });
            });
        ui.add_space(14.0);
    }

    // ---- Dashboard ------------------------------------------------------

    pub(super) fn page_dashboard(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let info = self.t.info.clone();
        let title = info.as_ref().map(|i| i.machine.model.clone()).filter(|m| !m.is_empty()).unwrap_or_else(|| "Detecting hardware…".into());
        let subtitle = info
            .as_ref()
            .map(|i| {
                let gpu = self.t.gpu.as_ref().map(|g| g.name.clone()).or_else(|| i.machine.gpus.first().cloned()).unwrap_or_default();
                format!("{} with {} and {:.0} GB of memory", i.cpu_name, gpu, self.t.ram_total_gb.round())
            })
            .unwrap_or_default();
        page_header(ui, &title, &subtitle);
        self.admin_banner(ui, ctx);

        // Gauges
        let t = &self.t;
        let gpu_temp = t.gpu.as_ref().and_then(|g| g.temp_c);
        let gpu_load = t.gpu.as_ref().map(|g| g.load_pct);
        let avg_mhz = if t.cores.is_empty() { 0 } else { t.cores.iter().map(|c| c.mhz).sum::<u64>() / t.cores.len() as u64 };
        let gpu_w = t.gpu.as_ref().and_then(|g| g.power_w);
        let cpu_temp_note = if t.cpu_temp_c.is_none() && !self.elevated { "needs admin".to_string() } else { "package".to_string() };
        let tiles: [(Option<f32>, String, &str, Color32, String); 4] = [
            (t.cpu_temp_c.map(|c| c / 100.0), fmt_temp(t.cpu_temp_c), "CPU temp", Palette::temp(t.cpu_temp_c.unwrap_or(0.0)), cpu_temp_note),
            (gpu_temp.map(|c| c / 100.0), fmt_temp(gpu_temp), "GPU temp", Palette::temp(gpu_temp.unwrap_or(0.0)), gpu_w.map_or("—".into(), |w| format!("{w:.0} W draw"))),
            (Some(t.cpu_load / 100.0), format!("{:.0}%", t.cpu_load), "CPU load", Palette::load(t.cpu_load), format!("{avg_mhz} MHz avg")),
            (gpu_load.map(|l| l / 100.0), gpu_load.map_or("—".into(), |l| format!("{l:.0}%")), "GPU load", Palette::load(gpu_load.unwrap_or(0.0)), t.gpu.as_ref().map_or("no NVIDIA telemetry".into(), |g| format!("{} of {} MB VRAM", g.vram_used_mb, g.vram_total_mb))),
        ];
        ui.columns(4, |cols| {
            for (col, (frac, value, label, color, note)) in cols.iter_mut().zip(tiles) {
                card(col, |ui| {
                    ui.vertical_centered(|ui| {
                        gauge(ui, frac, &value, label, color, 168.0);
                        ui.label(RichText::new(note).font(theme::italic(13.5)).color(Palette::MUTED));
                    });
                });
            }
        });
        ui.add_space(18.0);

        // Performance modes
        section(ui, "Performance mode");
        ui.label(muted("Pick how hard the machine runs. Each mode changes the firmware profile, Windows power mode and CPU turbo together.").size(13.5));
        ui.add_space(4.0);
        let enabled = self.elevated && !self.monitor_only;
        let mut picked = None;
        ui.columns(4, |cols| {
            for (col, mode) in cols.iter_mut().zip(PerformanceMode::ALL) {
                if mode_card(col, mode, self.cfg.mode == mode, enabled) {
                    picked = Some(mode);
                }
            }
        });
        if let Some(m) = picked {
            self.set_mode(m);
        }
        ui.add_space(18.0);

        // Cooling + system
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section(ui, "Cooling");
                if let Some(m) = segmented(ui, self.cfg.fans.mode, &FAN_OPTIONS, self.control_enabled()) {
                    self.set_fan_mode(m);
                }
                ui.add_space(6.0);
                self.fan_readouts(ui);
                if self.t.guard_active {
                    chip(ui, "Thermal guard is forcing max fans", Palette::RED);
                }
            });
            card(&mut cols[1], |ui| {
                section(ui, "System");
                self.memory_and_power(ui);
            });
        });
    }

    fn fan_readouts(&self, ui: &mut Ui) {
        let names = ["CPU fan", "GPU fan", "Fan 3", "Fan 4"];
        if self.t.fan_rpm.is_empty() {
            ui.label(muted(if self.elevated { "Fan speed sensors not reported by this model." } else { "Fan speeds need admin rights." }));
        }
        let max = self.t.max_rpm.max(1) as f32;
        for (i, rpm) in self.t.fan_rpm.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized(vec2(64.0, 20.0), egui::Label::new(muted(names[i.min(3)])));
                bar(ui, *rpm as f32 / max, Palette::CYAN, (ui.available_width() - 90.0).max(60.0), 10.0);
                ui.label(RichText::new(format!("{rpm} RPM")).font(theme::dial(14.0)).color(Palette::CYAN_HI));
            });
        }
        if let Some(target) = self.t.fan_target_pct {
            ui.label(muted(format!("Target {target:.0}% of max")).size(12.0));
        }
    }

    fn memory_and_power(&self, ui: &mut Ui) {
        let t = &self.t;
        let ram_frac = if t.ram_total_gb > 0.0 { t.ram_used_gb / t.ram_total_gb } else { 0.0 };
        ui.horizontal(|ui| {
            ui.add_sized(vec2(64.0, 20.0), egui::Label::new(muted("Memory")));
            bar(ui, ram_frac, Palette::MAGENTA, (ui.available_width() - 110.0).max(60.0), 10.0);
            ui.label(RichText::new(format!("{:.1} of {:.0} GB", t.ram_used_gb, t.ram_total_gb.round())).font(theme::dial(14.0)).color(Palette::CYAN_HI));
        });
        ui.horizontal(|ui| {
            ui.add_sized(vec2(64.0, 20.0), egui::Label::new(muted("Battery")));
            match t.battery_pct {
                Some(p) => {
                    let color = if p < 20 { Palette::RED } else { Palette::MINT };
                    bar(ui, p as f32 / 100.0, color, (ui.available_width() - 110.0).max(60.0), 10.0);
                    ui.label(RichText::new(format!("{p}%")).font(theme::dial(14.0)).color(Palette::CYAN_HI));
                }
                None => {
                    ui.label(muted("not detected"));
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized(vec2(64.0, 20.0), egui::Label::new(muted("Power")));
            let text = if t.on_ac {
                "Plugged in".to_string()
            } else if let Some(s) = t.battery_secs_left {
                format!("On battery, {}h {:02}m left", s / 3600, (s % 3600) / 60)
            } else {
                "On battery".to_string()
            };
            ui.label(RichText::new(text).color(if t.on_ac { Palette::MINT } else { Palette::YELLOW }));
        });
    }

    // ---- Fans -------------------------------------------------------------

    pub(super) fn page_fans(&mut self, ui: &mut Ui) {
        page_header(ui, "Fans & Cooling", "Choose who controls the fans, shape your own curve, and set a safety limit.");
        let enabled = self.control_enabled();

        card(ui, |ui| {
            section(ui, "Fan mode");
            ui.horizontal(|ui| {
                if let Some(m) = segmented(ui, self.cfg.fans.mode, &FAN_OPTIONS, enabled) {
                    self.set_fan_mode(m);
                }
                ui.add_space(12.0);
                ui.label(muted(match self.cfg.fans.mode {
                    FanMode::Auto => "The BIOS manages fan speed using HP's built-in curve.",
                    FanMode::Max => "Both fans run at full speed. Loud, but the coolest option.",
                    FanMode::Manual => "Fans hold a fixed speed regardless of temperature.",
                    FanMode::Curve => "KilJoy adjusts fans from the hottest of CPU/GPU using your curve.",
                }));
            });
            if self.cfg.fans.mode == FanMode::Manual {
                ui.add_space(6.0);
                let mut pct = self.cfg.fans.manual_pct;
                let r = ui.add_enabled(enabled, egui::Slider::new(&mut pct, MIN_FAN_PCT..=100.0).suffix("%").integer());
                if r.changed() {
                    self.cfg.fans.manual_pct = pct;
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    self.set_manual_fan(pct);
                }
            }
            ui.add_space(8.0);
            self.fan_readouts(ui);
            if self.elevated && self.t.info.as_ref().is_some_and(|i| i.bios.is_none()) {
                ui.label(RichText::new("This device does not expose the HP fan interface.").color(Palette::YELLOW));
            }
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            section(ui, "Fan curve");
            ui.horizontal(|ui| {
                ui.label(muted("Presets"));
                for (name, pts) in PRESETS.iter() {
                    let active = self.cfg.curve_preset == *name;
                    let btn = egui::Button::new(RichText::new(*name).font(theme::bold(14.0)).color(if active { Palette::INK } else { Palette::TEXT }))
                        .fill(if active { Palette::CYAN } else { Color32::TRANSPARENT })
                        .stroke(Stroke::new(1.0, if active { Palette::CYAN } else { Palette::tint(Palette::TEXT, 50) }))
                        .rounding(0.0);
                    if ui.add(btn).clicked() {
                        self.cfg.curve_preset = name.to_string();
                        self.cfg.fans.curve = preset_curve(*pts);
                        self.push_fans();
                    }
                }
            });
            self.curve_editor(ui);
            ui.horizontal(|ui| {
                ui.label(muted("Drag the points to shape the curve. Changes save automatically."));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let in_curve = self.cfg.fans.mode == FanMode::Curve;
                    if !in_curve && ui.add_enabled_ui(enabled, |ui| theme::button(ui, "Use this curve", Kind::Primary)).inner.clicked() {
                        self.set_fan_mode(FanMode::Curve);
                    }
                    if in_curve {
                        chip(ui, "Active", Palette::MINT);
                    }
                });
            });
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            section(ui, "Thermal guard");
            let mut on = self.cfg.thermal_guard;
            if setting_row(
                ui,
                "Force max fans when overheating",
                "Overrides your fan mode until temperatures drop 8°C below the limit.",
                &mut on,
                self.elevated,
            ) {
                self.cfg.thermal_guard = on;
                self.push_thermal_guard();
            }
            ui.horizontal(|ui| {
                ui.label(muted("Limit"));
                let mut c = self.cfg.thermal_guard_c;
                let r = ui.add_enabled(self.cfg.thermal_guard, egui::Slider::new(&mut c, 75.0..=100.0).suffix("°C").integer());
                if r.changed() {
                    self.cfg.thermal_guard_c = c;
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    self.push_thermal_guard();
                }
            });
        });
    }

    fn curve_editor(&mut self, ui: &mut Ui) {
        let curve = self.cfg.fans.curve.clone();
        let line: Vec<[f64; 2]> = (25..=100)
            .map(|t| [t as f64, crate::fans::interpolate(&curve, t as f32) as f64])
            .collect();
        let nodes: Vec<[f64; 2]> = curve.iter().map(|p| [p.temp_c as f64, p.speed_pct as f64]).collect();
        let live = self.t.hottest_c().map(|t| [t as f64, crate::fans::interpolate(&curve, t) as f64]);

        let resp = Plot::new("fan_curve")
            .height(240.0)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .allow_double_click_reset(false)
            .include_x(25.0)
            .include_x(100.0)
            .include_y(0.0)
            .include_y(105.0)
            .x_axis_label("Temperature (°C)")
            .y_axis_label("Fan speed (%)")
            .show_background(false)
            .legend(Legend::default())
            .show(ui, |p| {
                p.line(Line::new(PlotPoints::new(line)).color(Palette::CYAN).width(2.5).fill(0.0).name("Curve"));
                p.points(Points::new(PlotPoints::new(nodes)).color(Palette::MAGENTA).radius(7.0).filled(true).name("Points"));
                if let Some(l) = live {
                    p.points(Points::new(PlotPoints::new(vec![l])).color(Palette::MINT).radius(5.0).name("Now"));
                }
            });

        let r = &resp.response;
        let tr = &resp.transform;
        let near = |pos: egui::Pos2| {
            self.cfg
                .fans
                .curve
                .iter()
                .enumerate()
                .map(|(i, p)| (i, tr.position_from_point(&PlotPoint::new(p.temp_c, p.speed_pct)).distance(pos)))
                .filter(|(_, d)| *d < 16.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        if let Some(pos) = r.hover_pos() {
            if near(pos).is_some() || self.drag_node.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        if r.drag_started() {
            self.drag_node = r.interact_pointer_pos().and_then(near);
        }
        if let (Some(i), Some(pos), true) = (self.drag_node, r.interact_pointer_pos(), r.dragged()) {
            let v = tr.value_from_position(pos);
            let pts = &mut self.cfg.fans.curve;
            let lo = if i == 0 { 20.0 } else { pts[i - 1].temp_c + 2.0 };
            let hi = if i + 1 == pts.len() { 100.0 } else { pts[i + 1].temp_c - 2.0 };
            pts[i] = CurvePoint { temp_c: (v.x as f32).clamp(lo, hi).round(), speed_pct: (v.y as f32).clamp(0.0, 100.0).round() };
            self.cfg.curve_preset = "Custom".into();
        }
        if r.drag_stopped() && self.drag_node.take().is_some() {
            self.push_fans();
        }
    }

    // ---- Monitor ---------------------------------------------------------

    pub(super) fn page_monitor(&mut self, ui: &mut Ui) {
        page_header(ui, "Monitor", "Live sensor readings and the last two minutes of history.");
        let t = self.t.clone();
        let info = t.info.clone();

        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section(ui, "Processor");
                let name = info.as_ref().map(|i| i.cpu_name.clone()).unwrap_or_default();
                ui.label(RichText::new(name).font(theme::bold(15.0)));
                ui.label(muted(format!(
                    "{} cores, {} threads, {:.0}% load, {}",
                    info.as_ref().map_or(0, |i| i.physical_cores),
                    t.cores.len(),
                    t.cpu_load,
                    t.cpu_temp_c.map_or("temperature n/a".into(), |c| format!("{c:.0}°C")),
                )));
                ui.add_space(6.0);
                let w = ((ui.available_width() - 18.0) / 2.0 - 110.0).clamp(50.0, 220.0);
                egui::Grid::new("cores").num_columns(2).spacing(vec2(18.0, 5.0)).show(ui, |ui| {
                    for (i, c) in t.cores.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_sized(vec2(30.0, 16.0), egui::Label::new(muted(format!("{i:02}")).size(11.5)));
                            bar(ui, c.usage / 100.0, Palette::load(c.usage), w, 6.0);
                            ui.add_sized(vec2(58.0, 16.0), egui::Label::new(RichText::new(format!("{} MHz", c.mhz)).font(theme::dial(12.0)).color(Palette::CYAN_HI)));
                        });
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            });

            card(&mut cols[1], |ui| {
                section(ui, "Graphics");
                match &t.gpu {
                    Some(g) => {
                        ui.label(RichText::new(&g.name).font(theme::bold(15.0)));
                        egui::Grid::new("gpu").num_columns(2).spacing(vec2(24.0, 6.0)).show(ui, |ui| {
                            kv(ui, "Temperature", fmt_temp(g.temp_c).replace('°', "°C"));
                            kv(ui, "Core load", format!("{:.0}%", g.load_pct));
                            kv(ui, "Memory controller", format!("{:.0}%", g.mem_load_pct));
                            kv(ui, "VRAM", format!("{} of {} MB", g.vram_used_mb, g.vram_total_mb));
                            kv(ui, "Power", match (g.power_w, g.power_limit_w) {
                                (Some(p), Some(l)) => format!("{p:.1} W of {l:.0} W"),
                                (Some(p), None) => format!("{p:.1} W"),
                                _ => "n/a".into(),
                            });
                            kv(ui, "Core clock", g.core_mhz.map_or("n/a".into(), |m| format!("{m} MHz")));
                        });
                    }
                    None => {
                        for name in info.as_ref().map(|i| i.machine.gpus.clone()).unwrap_or_default() {
                            ui.label(RichText::new(name).font(theme::bold(14.0)));
                        }
                        ui.label(muted("Detailed GPU telemetry is available for NVIDIA GPUs with the NVIDIA driver installed."));
                    }
                }
                ui.add_space(10.0);
                section(ui, "Memory & power");
                self.memory_and_power(ui);
            });
        });
        ui.add_space(14.0);

        let series = |d: &std::collections::VecDeque<[f64; 2]>| PlotPoints::new(d.iter().copied().collect());
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section(ui, "Temperatures (°C)");
                Plot::new("temps")
                    .height(190.0)
                    .include_y(30.0)
                    .include_y(100.0)
                    .allow_scroll(false)
                    .show_background(false)
                    .legend(Legend::default())
                    .show(ui, |p| {
                        p.line(Line::new(series(&t.cpu_temp_hist)).color(Palette::CYAN).width(2.0).name("CPU"));
                        p.line(Line::new(series(&t.gpu_temp_hist)).color(Palette::MAGENTA).width(2.0).name("GPU"));
                    });
            });
            card(&mut cols[1], |ui| {
                section(ui, "Load (%)");
                Plot::new("loads")
                    .height(190.0)
                    .include_y(0.0)
                    .include_y(100.0)
                    .allow_scroll(false)
                    .show_background(false)
                    .legend(Legend::default())
                    .show(ui, |p| {
                        p.line(Line::new(series(&t.cpu_load_hist)).color(Palette::CYAN).width(2.0).name("CPU"));
                        p.line(Line::new(series(&t.gpu_load_hist)).color(Palette::MAGENTA).width(2.0).name("GPU"));
                    });
            });
        });
    }

    // ---- GPU & keyboard --------------------------------------------------

    pub(super) fn page_tuning(&mut self, ui: &mut Ui) {
        page_header(ui, "GPU & Keyboard", "Firmware-level graphics power and keyboard lighting.");
        let caps = self.t.info.as_ref().and_then(|i| i.bios.clone());
        let unavailable = |ui: &mut Ui, elevated: bool| {
            ui.label(muted(if elevated { "Not supported by this model's firmware." } else { "Requires administrator rights." }));
        };

        card(ui, |ui| {
            section(ui, "GPU power");
            ui.label(muted("Controls the NVIDIA configurable TGP and Dynamic Boost. Higher levels raise FPS and heat."));
            ui.add_space(6.0);
            if caps.as_ref().is_some_and(|c| c.gpu_power) {
                let current = self.t.gpu_power.unwrap_or(GpuPower::Base);
                let options: Vec<(GpuPower, &str)> = GpuPower::ALL.iter().map(|g| (*g, g.label())).collect();
                if let Some(level) = segmented(ui, current, &options, self.control_enabled()) {
                    self.set_gpu_power(level);
                }
                if let Some(limit) = self.t.gpu.as_ref().and_then(|g| g.power_limit_w) {
                    ui.label(muted(format!("Current driver power limit: {limit:.0} W")).size(12.5));
                }
            } else {
                unavailable(ui, self.elevated);
            }
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            section(ui, "Keyboard");
            if caps.as_ref().is_some_and(|c| c.kbd_backlight) {
                let mut on = self.t.backlight.unwrap_or(false);
                if setting_row(ui, "Backlight", "Turn the keyboard lighting on or off.", &mut on, self.control_enabled()) {
                    self.set_backlight(on);
                }
            } else {
                unavailable(ui, self.elevated);
            }

            let zones = caps.as_ref().map_or(0, |c| c.kbd_rgb_zones) as usize;
            if zones > 0 {
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("RGB zones").font(theme::bold(14.0)));
                if self.cfg.kbd_zone_colors.len() != zones {
                    self.cfg.kbd_zone_colors = self.t.zone_colors.clone();
                    self.cfg.kbd_zone_colors.resize(zones, [0, 229, 255]);
                }
                ui.horizontal(|ui| {
                    for (i, c) in self.cfg.kbd_zone_colors.iter_mut().enumerate() {
                        ui.vertical(|ui| {
                            ui.label(muted(format!("Zone {}", i + 1)).size(12.0));
                            egui::color_picker::color_edit_button_srgb(ui, c);
                        });
                    }
                    ui.add_space(12.0);
                    if ui.add_enabled_ui(self.control_enabled(), |ui| theme::button(ui, "Apply colours", Kind::Primary)).inner.clicked() {
                        self.save();
                        self.hw.send(crate::hardware::Command::SetZoneColors(self.cfg.kbd_zone_colors.clone()));
                    }
                });
            } else if caps.is_some() {
                ui.label(muted("This keyboard has single-colour lighting (no RGB zones).").size(12.5));
            }
        });
    }

    // ---- Services --------------------------------------------------------

    pub(super) fn page_services(&mut self, ui: &mut Ui) {
        page_header(
            ui,
            "HP Services",
            "Stop optional HP background services to free memory and CPU time. Windows restarts them at the next boot.",
        );
        let running = self.services.services.iter().filter(|s| s.state == State::Running).count();
        let installed = self.services.installed().count();

        ui.horizontal(|ui| {
            chip(ui, &format!("{running} of {installed} running"), if running > 0 { Palette::YELLOW } else { Palette::MINT });
            let mem = self.services.running_memory_mb();
            if mem > 0.0 {
                chip(ui, &format!("{mem:.0} MB in use"), Palette::MAGENTA);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::button(ui, "Refresh", Kind::Secondary).clicked() {
                    self.services.refresh();
                }
                if ui.add_enabled_ui(self.elevated, |ui| theme::button(ui, "Start all", Kind::Secondary)).inner.clicked() {
                    self.start_services();
                }
                if ui.add_enabled_ui(self.elevated, |ui| theme::button(ui, "Stop all", Kind::Danger)).inner.clicked() {
                    self.stop_services();
                }
            });
        });
        ui.add_space(10.0);

        if installed == 0 {
            card(ui, |ui| {
                ui.label(muted("None of the optional HP services are installed on this PC. Nothing to clean up."));
            });
            return;
        }

        let mut action: Option<(&'static str, bool)> = None;
        card(ui, |ui| {
            for (i, svc) in self.services.installed().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    let color = match svc.state {
                        State::Running => Palette::YELLOW,
                        State::Stopped => Palette::MINT,
                        _ => Palette::MUTED,
                    };
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(svc.title).font(theme::bold(14.5)));
                            chip(ui, svc.state.label(), color);
                        });
                        ui.label(muted(format!("{} ({})", svc.about, svc.name)).size(13.0));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let run = svc.state != State::Running;
                        let (label, kind) = if run { ("Start", Kind::Secondary) } else { ("Stop", Kind::Danger) };
                        if ui.add_enabled_ui(self.elevated && svc.state != State::Pending, |ui| theme::button(ui, label, kind)).inner.clicked() {
                            action = Some((svc.name, run));
                        }
                        if let Some(mb) = svc.memory_mb {
                            ui.label(RichText::new(format!("{mb:.0} MB")).font(theme::bold(13.0)).color(Palette::MAGENTA));
                        }
                    });
                });
            }
        });
        if let Some((name, run)) = action {
            let r = self.services.set_running(name, run);
            self.report_services(vec![r], "");
        }
        if !self.elevated {
            ui.add_space(6.0);
            ui.label(muted("Starting and stopping services requires administrator rights."));
        }
    }

    // ---- Console ---------------------------------------------------------

    pub(super) fn page_console(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        page_header(ui, "Console", "Activity log and quick commands. Type 'help' to see everything you can do.");
        let height = ui.available_height() - 52.0;
        egui::Frame::none()
            .fill(Palette::TRACK)
            .stroke(Stroke::new(1.0, Palette::CYAN_LO))
            .rounding(0.0)
            .inner_margin(egui::Margin::symmetric(18.0, 14.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false; 2])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for l in &self.console.lines {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&l.time).monospace().color(Palette::DIM));
                                ui.label(RichText::new(format!("{:<6}", l.tag)).monospace().strong().color(ink_for(l.level)));
                                ui.label(RichText::new(&l.text).monospace().color(Palette::TEXT));
                            });
                        }
                    });
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("›").color(Palette::CYAN_HI).font(theme::bold(24.0)));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.console.input)
                    .font(egui::TextStyle::Monospace)
                    .hint_text("Try: mode perf, fan curve, gpu max, status")
                    .desired_width(ui.available_width() - 90.0),
            );
            if edit.has_focus() {
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    self.console.history_step(true);
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    self.console.history_step(false);
                }
            }
            let submit = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if submit || theme::button(ui, "Run", Kind::Primary).clicked() {
                self.run_command(ctx);
                edit.request_focus();
            }
        });
    }

    // ---- Settings --------------------------------------------------------

    pub(super) fn page_settings(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        page_header(ui, "Settings", "Device details, detected capabilities and app behaviour.");
        let info = self.t.info.clone();

        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                section(ui, "This device");
                if let Some(i) = &info {
                    let m = &i.machine;
                    egui::Grid::new("device").num_columns(2).spacing(vec2(24.0, 7.0)).show(ui, |ui| {
                        kv(ui, "Model", if m.model.is_empty() { "Unknown".into() } else { m.model.clone() });
                        kv(ui, "Board ID", m.board_id.clone());
                        kv(ui, "BIOS", m.bios_version.clone());
                        kv(ui, "Processor", i.cpu_name.clone());
                        kv(ui, "Cores", format!("{} cores / {} threads", i.physical_cores, i.logical_cores));
                        kv(ui, "Graphics", m.gpus.join("\n"));
                        kv(ui, "Memory", format!("{:.0} GB", self.t.ram_total_gb.round()));
                        kv(ui, "Privileges", if self.elevated { "Administrator" } else { "Standard user" });
                    });
                    if !m.is_victus() {
                        ui.add_space(6.0);
                        let note = if m.is_hp_gaming() {
                            "OMEN laptops share the same firmware interface and generally work."
                        } else {
                            "KilJoy is built for HP Victus laptops. Monitoring works here; hardware control may not."
                        };
                        ui.label(RichText::new(note).color(Palette::YELLOW).size(12.5));
                    }
                } else {
                    ui.label(muted("Detecting…"));
                }
            });

            card(&mut cols[1], |ui| {
                section(ui, "Detected capabilities");
                let caps = info.as_ref().and_then(|i| i.bios.clone());
                let has = |f: &dyn Fn(&crate::hp_bios::Capabilities) -> bool| caps.as_ref().is_some_and(f);
                let rows: [(&str, bool, String); 8] = [
                    ("HP BIOS interface", caps.is_some(), if caps.is_some() { "connected".into() } else { String::new() }),
                    ("Fan control", caps.is_some(), caps.as_ref().map_or(String::new(), |c| format!("{} fan(s)", c.fan_count))),
                    ("Fan speed sensors", has(&|c| c.fan_rpm), String::new()),
                    ("Firmware performance modes", caps.is_some(), caps.as_ref().map_or(String::new(), |c| format!("thermal policy v{}", c.thermal_policy_v1 as u8))),
                    ("GPU power control", has(&|c| c.gpu_power), String::new()),
                    ("Keyboard backlight", has(&|c| c.kbd_backlight), String::new()),
                    ("RGB keyboard zones", has(&|c| c.kbd_rgb_zones > 0), caps.as_ref().filter(|c| c.kbd_rgb_zones > 0).map_or(String::new(), |c| format!("{} zones", c.kbd_rgb_zones))),
                    ("NVIDIA telemetry", info.as_ref().is_some_and(|i| i.nvml), String::new()),
                ];
                egui::Grid::new("caps").num_columns(3).spacing(vec2(12.0, 7.0)).show(ui, |ui| {
                    for (name, ok, detail) in rows {
                        let (lamp, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        ui.painter().extend(theme::led(lamp.center(), 4.5, Palette::MINT, ok));
                        ui.label(name);
                        ui.label(muted(detail).size(12.0));
                        ui.end_row();
                    }
                });
                if !self.elevated {
                    ui.add_space(4.0);
                    ui.label(muted("Most capabilities can only be detected with administrator rights.").size(12.5));
                } else if let Some(err) = info.as_ref().and_then(|i| i.bios_error.clone()) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(Palette::YELLOW).size(12.5));
                }
            });
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            section(ui, "Behaviour");
            let mut changed = false;
            changed |= setting_row(ui, "Apply my profile on launch", "Re-apply your performance mode, fans and GPU power when KilJoy starts.", &mut self.cfg.apply_on_launch, true);
            ui.separator();
            changed |= setting_row(ui, "Return fans to BIOS on exit", "Hand fan control back to the firmware when you close KilJoy.", &mut self.cfg.release_on_exit, true);
            ui.separator();
            changed |= setting_row(ui, "Stop HP services on launch", "Automatically stop the optional HP services every time KilJoy starts.", &mut self.cfg.purge_on_launch, true);
            ui.separator();
            let mut autostart = *self.autostart.get_or_insert_with(platform::autostart_enabled);
            if setting_row(ui, "Start with Windows", "Launch minimized at sign-in with admin rights (no UAC prompt). Requires admin to change.", &mut autostart, self.elevated) {
                match platform::set_autostart(autostart) {
                    Ok(()) => {
                        self.autostart = Some(autostart);
                        self.notify(crate::hardware::Level::Ok, "SYS", if autostart { "KilJoy will start at sign-in." } else { "Start at sign-in disabled." });
                    }
                    Err(e) => self.notify(crate::hardware::Level::Error, "SYS", format!("Could not change startup task: {e}")),
                }
            }
            ui.separator();
            let mut omen = *self.omen_key.get_or_insert_with(crate::omen_key::is_enabled);
            if setting_row(ui, "OMEN key opens KilJoy", "Press the OMEN key on your keyboard to open KilJoy instead of OMEN Gaming Hub.", &mut omen, self.elevated) {
                self.set_omen_key(omen);
            }
            if self.omen_key == Some(true) {
                ui.indent("omen_hub", |ui| {
                    changed |= setting_row(ui, "Close OMEN Gaming Hub on key press", "If HP's handler also opens OMEN Gaming Hub, close it straight away.", &mut self.cfg.omen_key_closes_hub, true);
                });
            }
            ui.separator();
            let mut mon = self.monitor_only;
            if setting_row(ui, "Monitor-only mode", "Hand fans back to the BIOS and lock all controls, e.g. while OMEN Gaming Hub is running.", &mut mon, true) {
                self.set_monitor_only(mon);
            }
            if changed {
                self.save();
            }
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(egui::load::SizedTexture::new(self.logo.id(), vec2(56.0, 56.0))));
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("KilJoy {}", super::VERSION)).font(theme::bold(20.0)).color(Palette::CYAN_HI));
                    ui.label(muted("A lightweight, open-source control center for HP Victus laptops."));
                    ui.hyperlink_to("github.com/Tony-Stank123/KilJoy", "https://github.com/Tony-Stank123/KilJoy");
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, "Open data folder", Kind::Secondary).clicked() {
                        let _ = std::process::Command::new("explorer").arg(platform::data_dir()).spawn();
                    }
                    if theme::button(ui, "Hand back to HP & quit", Kind::Danger).clicked() {
                        self.hand_back_and_quit(ctx);
                    }
                });
            });
        });
    }
}

/// Neon colours for log tags in the console.
fn ink_for(level: crate::hardware::Level) -> Color32 {
    super::level_color(level)
}

/// A performance mode on a HUD panel with a status LED. Returns true when clicked.
fn mode_card(ui: &mut Ui, mode: PerformanceMode, active: bool, enabled: bool) -> bool {
    let accent = mode.accent();
    let border = if active { accent } else { Palette::tint(Palette::TEXT, 60) };
    let bg = ui.painter().add(egui::Shape::Noop);
    let frame = egui::Frame::none().inner_margin(egui::Margin::symmetric(20.0, 18.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(112.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(mode.icon()).size(19.0).color(accent));
                ui.label(RichText::new(mode.name()).font(theme::bold(18.0)).color(if active { accent } else { Palette::TEXT }));
            });
            ui.add_space(2.0);
            ui.label(muted(mode.description()).size(13.5));
        });
    });
    let rect = frame.response.rect;
    let mut shapes = theme::panel(rect, border);
    if active {
        shapes.push(egui::Shape::closed_line(theme::chamfer(rect, 12.0), Stroke::new(1.5, accent)));
    }
    shapes.extend(theme::led(egui::pos2(rect.right() - 24.0, rect.top() + 26.0), 5.5, accent, active));
    ui.painter().set(bg, egui::Shape::Vec(shapes));
    let resp = ui.interact(rect, ui.id().with(mode.name()), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.hovered() && !active {
        ui.painter().add(egui::Shape::closed_line(theme::chamfer(rect, 12.0), Stroke::new(1.0, Palette::tint(accent, 160))));
    }
    resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::NotAllowed }).clicked()
}
