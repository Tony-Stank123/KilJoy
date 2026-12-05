#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use kiljoy::{app, config, omen_key, platform};
use std::time::Duration;

pub const WINDOW_TITLE: &str = "KilJoy · HP Victus Control Center";
/// How long after an OMEN key press to watch for OMEN Gaming Hub opening.
const HUB_WATCH: Duration = Duration::from_secs(15);

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let _ = std::fs::write(platform::data_dir().join("crash.log"), format!("{info}"));
    }));

    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    // Headless setup: `kiljoy --omen-key-on` / `--omen-key-off` (exit code 0 on success).
    for (flag, enable) in [("--omen-key-on", true), ("--omen-key-off", false)] {
        if has(flag) {
            let result = if enable { omen_key::enable() } else { omen_key::disable() };
            let _ = std::fs::write(platform::data_dir().join("omen-key.log"), format!("{flag}: {result:?}"));
            std::process::exit(if result.is_ok() { 0 } else { 1 });
        }
    }
    let from_omen_key = has(omen_key::LAUNCH_ARG);
    let close_hub = from_omen_key && config::AppConfig::load().omen_key_closes_hub;

    // One KilJoy at a time: a second launch (e.g. the OMEN key) just brings the open window forward.
    if !platform::claim_single_instance() && !has(platform::RESTARTED_ARG) {
        platform::focus_window(WINDOW_TITLE);
        if close_hub {
            omen_key::suppress_hub(HUB_WATCH, || { platform::focus_window(WINDOW_TITLE); });
        }
        return Ok(());
    }
    if close_hub {
        std::thread::spawn(|| omen_key::suppress_hub(HUB_WATCH, || { platform::focus_window(WINDOW_TITLE); }));
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size([1240.0, 800.0])
        .with_min_inner_size([1040.0, 680.0]);
    if let Some((rgba, width, height)) = app::decode_png(app::LOGO_PNG) {
        viewport = viewport.with_icon(egui::IconData { rgba, width, height });
    }

    let start_minimized = has("--minimized");
    eframe::run_native(
        "KilJoy",
        eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() },
        Box::new(move |cc| Ok(Box::new(app::KilJoyApp::new(cc, start_minimized)))),
    )
}
