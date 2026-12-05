use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Response,
    RichText, Rounding, Sense, Shape, Stroke, TextStyle, Ui, Vec2,
};

pub struct Palette;

impl Palette {
    pub const BG: Color32 = Color32::from_rgb(9, 11, 17);
    pub const PANEL: Color32 = Color32::from_rgb(13, 16, 24);
    pub const CARD: Color32 = Color32::from_rgb(18, 22, 32);
    pub const CARD_HI: Color32 = Color32::from_rgb(24, 30, 43);
    pub const BORDER: Color32 = Color32::from_rgb(33, 40, 56);
    pub const TRACK: Color32 = Color32::from_rgb(30, 36, 50);

    pub const TEXT: Color32 = Color32::from_rgb(230, 236, 245);
    pub const MUTED: Color32 = Color32::from_rgb(138, 150, 170);
    pub const DIM: Color32 = Color32::from_rgb(88, 99, 118);

    pub const CYAN: Color32 = Color32::from_rgb(0, 229, 255);
    pub const VIOLET: Color32 = Color32::from_rgb(124, 77, 255);
    pub const MAGENTA: Color32 = Color32::from_rgb(255, 46, 136);
    pub const GREEN: Color32 = Color32::from_rgb(46, 230, 140);
    pub const AMBER: Color32 = Color32::from_rgb(255, 184, 0);
    pub const RED: Color32 = Color32::from_rgb(255, 69, 90);

    /// Green → amber → red as a component heats up.
    pub fn temp(c: f32) -> Color32 {
        if c < 65.0 {
            Self::GREEN
        } else if c < 82.0 {
            Self::AMBER
        } else {
            Self::RED
        }
    }

    pub fn load(pct: f32) -> Color32 {
        if pct < 60.0 {
            Self::CYAN
        } else if pct < 85.0 {
            Self::AMBER
        } else {
            Self::MAGENTA
        }
    }

    pub fn tint(c: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    }
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(Palette::TEXT);
    v.panel_fill = Palette::BG;
    v.window_fill = Palette::PANEL;
    v.window_stroke = Stroke::new(1.0, Palette::BORDER);
    v.extreme_bg_color = Color32::from_rgb(7, 9, 14);
    v.faint_bg_color = Palette::CARD;
    v.hyperlink_color = Palette::CYAN;
    v.selection.bg_fill = Palette::tint(Palette::CYAN, 60);
    v.selection.stroke = Stroke::new(1.0, Palette::CYAN);
    v.slider_trailing_fill = true;

    let r = Rounding::same(8.0);
    for (w, fill, stroke) in [
        (&mut v.widgets.noninteractive, Palette::CARD, Palette::BORDER),
        (&mut v.widgets.inactive, Palette::CARD_HI, Palette::BORDER),
        (&mut v.widgets.hovered, Color32::from_rgb(32, 40, 58), Palette::tint(Palette::CYAN, 140)),
        (&mut v.widgets.active, Color32::from_rgb(36, 46, 66), Palette::CYAN),
        (&mut v.widgets.open, Palette::CARD_HI, Palette::BORDER),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.rounding = r;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Palette::TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Palette::TEXT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.slider_width = 220.0;
        s.spacing.interact_size.y = 28.0;
        s.text_styles = [
            (TextStyle::Heading, FontId::proportional(22.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
    });
}

/// Uses Segoe UI when available, keeping egui's bundled fonts as fallback (emoji, symbols).
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    for (key, file, family) in [
        ("segoe", "segoeui.ttf", FontFamily::Proportional),
        ("cascadia", "CascadiaMono.ttf", FontFamily::Monospace),
    ] {
        if let Ok(bytes) = std::fs::read(format!("{windir}\\Fonts\\{file}")) {
            fonts.font_data.insert(key.into(), FontData::from_owned(bytes));
            fonts.families.entry(family).or_default().insert(0, key.into());
        }
    }
    if let Ok(bytes) = std::fs::read(format!("{windir}\\Fonts\\seguisb.ttf")) {
        fonts.font_data.insert("segoe-semibold".into(), FontData::from_owned(bytes));
        let mut chain = vec!["segoe-semibold".to_string()];
        chain.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
        fonts.families.insert(FontFamily::Name("bold".into()), chain);
    } else {
        let chain = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        fonts.families.insert(FontFamily::Name("bold".into()), chain);
    }
    ctx.set_fonts(fonts);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::none()
        .fill(Palette::CARD)
        .stroke(Stroke::new(1.0, Palette::BORDER))
        .rounding(12.0)
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Avoid inheriting a justified layout (from `columns`), which word-justifies wrapped text.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), add).inner
        })
        .inner
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).font(bold(24.0)).color(Palette::TEXT));
    ui.label(RichText::new(subtitle).color(Palette::MUTED));
    ui.add_space(10.0);
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title.to_uppercase()).font(bold(11.5)).color(Palette::MUTED));
    ui.add_space(2.0);
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(Palette::MUTED)
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    Frame::none()
        .fill(Palette::tint(color, 28))
        .stroke(Stroke::new(1.0, Palette::tint(color, 110)))
        .rounding(20.0)
        .inner_margin(Margin::symmetric(10.0, 3.0))
        .show(ui, |ui| ui.label(RichText::new(text).size(12.0).color(color)))
        .response
}

/// Rounded progress bar.
pub fn bar(ui: &mut Ui, frac: f32, color: Color32, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    let r = height / 2.0;
    p.rect_filled(rect, r, Palette::TRACK);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let mut fill = rect;
        fill.set_width((rect.width() * f).max(height));
        p.rect_filled(fill, r, color);
    }
}

/// 270° arc gauge with a big value in the middle.
pub fn gauge(ui: &mut Ui, frac: Option<f32>, value: &str, label: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center() + vec2(0.0, size * 0.04);
    let radius = size * 0.42;
    let width = size * 0.07;
    let start = 135f32.to_radians();
    let sweep = 270f32.to_radians();
    let arc = |from: f32, to: f32| -> Vec<egui::Pos2> {
        let steps = ((to - from).abs() / 0.05).ceil().max(2.0) as usize;
        (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                pos2(c.x + radius * a.cos(), c.y + radius * a.sin())
            })
            .collect()
    };
    p.add(Shape::line(arc(start, start + sweep), Stroke::new(width, Palette::TRACK)));
    if let Some(f) = frac {
        let f = f.clamp(0.0, 1.0);
        if f > 0.005 {
            p.add(Shape::line(arc(start, start + sweep * f), Stroke::new(width, color)));
            let end = arc(start + sweep * f, start + sweep * f)[0];
            p.circle_filled(end, width * 0.5, color);
        }
    }
    p.text(c - vec2(0.0, size * 0.04), Align2::CENTER_CENTER, value, bold(size * 0.2), Palette::TEXT);
    p.text(c + vec2(0.0, size * 0.17), Align2::CENTER_CENTER, label, FontId::proportional(size * 0.085), Palette::MUTED);
}

/// Segmented button group. Returns the newly picked option, if any.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, current: T, options: &[(T, &str)], enabled: bool) -> Option<T> {
    let mut picked = None;
    Frame::none()
        .fill(Color32::from_rgb(11, 14, 21))
        .stroke(Stroke::new(1.0, Palette::BORDER))
        .rounding(10.0)
        .inner_margin(Margin::same(3.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.horizontal(|ui| {
                for &(value, text) in options {
                    let on = value == current;
                    let btn = egui::Button::new(RichText::new(text).color(if on { Color32::BLACK } else { Palette::TEXT }).font(bold(13.0)))
                        .fill(if on { Palette::CYAN } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .rounding(8.0)
                        .min_size(vec2(64.0, 28.0));
                    if ui.add_enabled(enabled, btn).clicked() && !on {
                        picked = Some(value);
                    }
                }
            });
        });
    picked
}

#[derive(Clone, Copy)]
pub enum Kind {
    Primary,
    Secondary,
    Danger,
}

pub fn button(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    let (fill, fg, stroke) = match kind {
        Kind::Primary => (Palette::CYAN, Color32::BLACK, Palette::CYAN),
        Kind::Secondary => (Palette::CARD_HI, Palette::TEXT, Palette::BORDER),
        Kind::Danger => (Palette::tint(Palette::RED, 30), Palette::RED, Palette::tint(Palette::RED, 140)),
    };
    ui.add(
        egui::Button::new(RichText::new(text).font(bold(13.5)).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke))
            .rounding(8.0)
            .min_size(vec2(0.0, 32.0)),
    )
}

/// iOS-style switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = ui.painter();
    let track = if *on { Palette::CYAN } else { Palette::TRACK };
    p.rect_filled(rect, 11.0, track);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    p.circle_filled(pos2(x, rect.center().y), 8.0, if *on { Color32::BLACK } else { Palette::MUTED });
    resp
}

/// A labelled settings row with a switch on the right.
pub fn setting_row(ui: &mut Ui, title: &str, detail: &str, on: &mut bool, enabled: bool) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_enabled_ui(enabled, |ui| changed = toggle(ui, on).changed());
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.label(RichText::new(title).font(bold(14.0)));
            ui.label(muted(detail).size(12.5));
        });
    });
    changed
}
