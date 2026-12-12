//! Minimal cyberpunk theme.
//!
//! A flat night-violet backdrop, thin clipped-corner panels and quiet controls.
//! The neon is spent in one place: the segmented gauges (and the logo's rotor ring).

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Pos2,
    Rect, Response, RichText, Rounding, Sense, Shape, Stroke, TextStyle, Ui, Vec2,
};
use std::f32::consts::TAU;

pub struct Palette;

impl Palette {
    // Night
    pub const BG: Color32 = Color32::from_rgb(13, 2, 33);
    pub const PANEL: Color32 = Color32::from_rgb(18, 6, 46);
    pub const CARD: Color32 = Color32::from_rgb(27, 11, 64);
    pub const CARD_LO: Color32 = Color32::from_rgb(17, 6, 42);
    pub const CARD_HI: Color32 = Color32::from_rgb(40, 18, 88);
    pub const TRACK: Color32 = Color32::from_rgb(9, 2, 24);

    // Neon
    pub const CYAN: Color32 = Color32::from_rgb(5, 217, 232);
    pub const CYAN_HI: Color32 = Color32::from_rgb(170, 250, 255);
    pub const CYAN_LO: Color32 = Color32::from_rgb(16, 92, 120);
    pub const MAGENTA: Color32 = Color32::from_rgb(255, 42, 109);
    pub const VIOLET: Color32 = Color32::from_rgb(123, 47, 255);
    pub const MINT: Color32 = Color32::from_rgb(0, 255, 159); // ok / cool
    pub const YELLOW: Color32 = Color32::from_rgb(249, 240, 2); // warning
    pub const RED: Color32 = Color32::from_rgb(255, 56, 100); // hot / danger

    // Text
    pub const TEXT: Color32 = Color32::from_rgb(232, 230, 255);
    pub const MUTED: Color32 = Color32::from_rgb(154, 147, 201);
    pub const DIM: Color32 = Color32::from_rgb(94, 88, 150);
    /// Text on a lit neon fill.
    pub const INK: Color32 = Color32::from_rgb(13, 2, 33);

    /// Mint → yellow → red as a component heats up.
    pub fn temp(c: f32) -> Color32 {
        if c < 65.0 {
            Self::MINT
        } else if c < 82.0 {
            Self::YELLOW
        } else {
            Self::RED
        }
    }

    pub fn load(pct: f32) -> Color32 {
        if pct < 60.0 {
            Self::CYAN
        } else if pct < 85.0 {
            Self::VIOLET
        } else {
            Self::MAGENTA
        }
    }

    pub fn tint(c: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    }

    pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
        let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
    }
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(Palette::TEXT);
    v.panel_fill = Palette::BG;
    v.window_fill = Palette::PANEL;
    v.window_stroke = Stroke::new(1.0, Palette::CYAN_LO);
    v.extreme_bg_color = Palette::TRACK;
    v.faint_bg_color = Palette::CARD;
    v.hyperlink_color = Palette::CYAN;
    v.selection.bg_fill = Palette::tint(Palette::MAGENTA, 110);
    v.selection.stroke = Stroke::new(1.0, Palette::MAGENTA);
    v.slider_trailing_fill = true;
    v.window_rounding = Rounding::ZERO;
    v.menu_rounding = Rounding::ZERO;

    for (w, fill, stroke) in [
        (&mut v.widgets.noninteractive, Palette::CARD, Palette::tint(Palette::TEXT, 22)),
        (&mut v.widgets.inactive, Palette::CARD_HI, Palette::CYAN_LO),
        (&mut v.widgets.hovered, Palette::mix(Palette::CARD_HI, Palette::CYAN_LO, 0.4), Palette::CYAN),
        (&mut v.widgets.active, Palette::mix(Palette::CARD_HI, Palette::CYAN_LO, 0.7), Palette::CYAN_HI),
        (&mut v.widgets.open, Palette::CARD_HI, Palette::CYAN_LO),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.rounding = Rounding::ZERO;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Palette::TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Palette::CYAN);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, Palette::CYAN_HI);
    v.widgets.active.fg_stroke = Stroke::new(1.5, Palette::CYAN_HI);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.slider_width = 240.0;
        s.spacing.interact_size.y = 28.0;
        s.text_styles = [
            (TextStyle::Heading, dial(24.0)),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
    });
}

/// Segoe UI for text, Bahnschrift for headings and readouts, Cascadia Mono for the
/// console. All ship with Windows; egui's bundled fonts stay as fallback.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut have = Vec::new();
    for (key, files) in [
        ("body", &["segoeui.ttf"][..]),
        ("bold", &["seguisb.ttf", "segoeuib.ttf"][..]),
        ("italic", &["segoeuii.ttf"][..]),
        ("dial", &["bahnschrift.ttf"][..]),
        ("mono", &["CascadiaMono.ttf", "consola.ttf"][..]),
    ] {
        if let Some(bytes) = files.iter().find_map(|f| std::fs::read(format!("{windir}\\Fonts\\{f}")).ok()) {
            fonts.font_data.insert(key.into(), FontData::from_owned(bytes));
            have.push(key);
        }
    }
    if have.contains(&"body") {
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "body".into());
    }
    if have.contains(&"mono") {
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    let base = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for name in ["bold", "italic", "dial"] {
        let mut chain = if have.contains(&name) { vec![name.to_string()] } else { vec![] };
        chain.extend(base.iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }
    ctx.set_fonts(fonts);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("italic".into()))
}

/// HUD face for headings, numbers and readouts.
pub fn dial(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("dial".into()))
}

// ---- Painting primitives ----------------------------------------------------

/// Outline of a rectangle with its top-left and bottom-right corners clipped.
pub fn chamfer(rect: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        pos2(rect.left() + cut, rect.top()),
        rect.right_top(),
        pos2(rect.right(), rect.bottom() - cut),
        pos2(rect.right() - cut, rect.bottom()),
        rect.left_bottom(),
        pos2(rect.left(), rect.top() + cut),
    ]
}

/// A neon line: a bright core with one soft halo.
pub fn neon(points: Vec<Pos2>, closed: bool, width: f32, color: Color32) -> Vec<Shape> {
    let make = |w: f32, c: Color32| {
        if closed {
            Shape::closed_line(points.clone(), Stroke::new(w, c))
        } else {
            Shape::line(points.clone(), Stroke::new(w, c))
        }
    };
    vec![make(width * 4.0, Palette::tint(color, 30)), make(width, color)]
}

/// A round status LED; an outline when off.
pub fn led(c: Pos2, r: f32, color: Color32, lit: bool) -> Vec<Shape> {
    if lit {
        vec![Shape::circle_filled(c, r * 2.2, Palette::tint(color, 36)), Shape::circle_filled(c, r, color)]
    } else {
        vec![Shape::circle_stroke(c, r, Stroke::new(1.0, Palette::tint(color, 110)))]
    }
}

/// A rotor ring: three neon arcs turning at `angle` around a dim track.
pub fn rotor(c: Pos2, r: f32, angle: f32, color: Color32) -> Vec<Shape> {
    let mut s = vec![Shape::circle_stroke(c, r, Stroke::new(1.0, Palette::tint(color, 50)))];
    for k in 0..3 {
        let a0 = angle + TAU * k as f32 / 3.0;
        let pts: Vec<Pos2> = (0..=10).map(|i| {
            let a = a0 + 1.0 * i as f32 / 10.0;
            c + vec2(a.cos(), a.sin()) * r
        }).collect();
        s.extend(neon(pts, false, 2.0, color));
    }
    s
}

/// A panel filling `rect`: clipped corners, a hairline edge and one short accent.
pub fn panel(rect: Rect, accent: Color32) -> Vec<Shape> {
    let cut = 12.0;
    let pts = chamfer(rect, cut);
    vec![
        Shape::convex_polygon(pts.clone(), Palette::CARD_LO, Stroke::NONE),
        Shape::closed_line(pts, Stroke::new(1.0, Palette::tint(Palette::TEXT, 26))),
        Shape::line_segment([pos2(rect.left() + cut + 2.0, rect.top()), pos2(rect.left() + cut + 30.0, rect.top())], Stroke::new(2.0, accent)),
    ]
}

/// Text with a chromatic-aberration glitch: offset magenta and cyan copies behind it.
pub fn glitch_text(painter: &egui::Painter, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32) -> Rect {
    let o = (font.size * 0.05).max(1.2);
    painter.text(pos + vec2(-o, 0.0), align, text, font.clone(), Palette::tint(Palette::MAGENTA, 170));
    painter.text(pos + vec2(o, 0.0), align, text, font.clone(), Palette::tint(Palette::CYAN, 170));
    painter.text(pos, align, text, font, color)
}

// ---- Layout pieces ----------------------------------------------------------

/// Content on a HUD panel.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    panel_frame(ui, Palette::CYAN, 20.0, add)
}

pub fn panel_frame<R>(ui: &mut Ui, accent: Color32, margin: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let inner = Frame::none().inner_margin(Margin::symmetric(margin, margin - 2.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Avoid inheriting a justified layout (from `columns`), which word-justifies wrapped text.
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), add).inner
    });
    ui.painter().set(bg, Shape::Vec(panel(inner.response.rect, accent)));
    inner.inner
}

/// Page title, subtitle and a hairline with a short magenta lead.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).font(dial(30.0)).color(Palette::TEXT));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).color(Palette::MUTED).size(14.5));
    }
    ui.add_space(6.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
    let p = ui.painter();
    p.line_segment([line.left_center(), line.right_center()], Stroke::new(1.0, Palette::tint(Palette::TEXT, 22)));
    p.line_segment([line.left_center(), line.left_center() + vec2(48.0, 0.0)], Stroke::new(2.0, Palette::MAGENTA));
    ui.add_space(14.0);
}

/// A section title with a small magenta marker.
pub fn section(ui: &mut Ui, title: &str) {
    ui.horizontal(|ui| {
        let (mark, _) = ui.allocate_exact_size(vec2(3.0, 14.0), Sense::hover());
        ui.painter().rect_filled(mark, 0.0, Palette::MAGENTA);
        ui.label(RichText::new(title).font(dial(17.0)).color(Palette::TEXT));
    });
    ui.add_space(2.0);
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(Palette::MUTED)
}

/// A small outlined tag.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    Frame::none()
        .fill(Palette::tint(color, 8))
        .stroke(Stroke::new(1.0, Palette::tint(color, 120)))
        .inner_margin(Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| ui.label(RichText::new(text).size(12.5).color(color)))
        .response
}

/// A thin level bar.
pub fn bar(ui: &mut Ui, frac: f32, color: Color32, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), (height * 0.5).max(3.0)));
    p.rect_filled(track, 0.0, Palette::mix(Palette::TRACK, color, 0.12));
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let mut fill = track;
        fill.set_width(track.width() * f);
        p.rect_filled(fill, 0.0, color);
    }
}

/// A segmented neon gauge: 270° of thin segments lighting up to the reading.
pub fn gauge(ui: &mut Ui, frac: Option<f32>, value: &str, label: &str, color: Color32, size: f32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let target = frac.unwrap_or(0.0).clamp(0.0, 1.0);
    let f = ui.ctx().animate_value_with_time(resp.id.with(label), target, 0.6);
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.43;
    let start = 135f32.to_radians();
    let sweep = 270f32.to_radians();
    let at = |t: f32, radius: f32| {
        let a = start + sweep * t;
        c + vec2(a.cos(), a.sin()) * radius
    };

    let segments = 48;
    let lit = if frac.is_some() { (f * segments as f32).round() as usize } else { 0 };
    for i in 0..segments {
        let t0 = (i as f32 + 0.2) / segments as f32;
        let t1 = (i as f32 + 0.8) / segments as f32;
        let quad = vec![at(t0, r - 6.0), at(t0, r + 4.0), at(t1, r + 4.0), at(t1, r - 6.0)];
        let hot = i as f32 / segments as f32 >= 0.8;
        if i < lit {
            let seg = if hot { Palette::RED } else { color };
            p.add(Shape::convex_polygon(vec![at(t0, r - 9.0), at(t0, r + 7.0), at(t1, r + 7.0), at(t1, r - 9.0)], Palette::tint(seg, 34), Stroke::NONE));
            p.add(Shape::convex_polygon(quad, seg, Stroke::NONE));
        } else {
            let base = if hot { Palette::RED } else { Palette::TEXT };
            p.add(Shape::convex_polygon(quad, Palette::tint(base, if hot { 40 } else { 16 }), Stroke::NONE));
        }
    }

    let readout = if frac.is_some() { Palette::TEXT } else { Palette::DIM };
    p.text(c - vec2(0.0, size * 0.03), Align2::CENTER_CENTER, value, dial(size * 0.2), readout);
    p.text(c + vec2(0.0, size * 0.16), Align2::CENTER_CENTER, label, FontId::proportional(size * 0.08), Palette::MUTED);
}

/// A row of selector tabs. Returns the newly picked option, if any.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, current: T, options: &[(T, &str)], enabled: bool) -> Option<T> {
    let mut picked = None;
    Frame::none()
        .stroke(Stroke::new(1.0, Palette::tint(Palette::TEXT, 30)))
        .inner_margin(Margin::same(2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for &(value, text) in options {
                    let on = value == current;
                    let btn = egui::Button::new(RichText::new(text).color(if on { Palette::INK } else { Palette::MUTED }).font(bold(13.5)))
                        .fill(if on { Palette::CYAN } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .rounding(0.0)
                        .min_size(vec2(66.0, 28.0));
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

/// Buttons: solid cyan (primary), outlined (secondary) or red outline (danger).
pub fn button(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    let (fill, fg, stroke) = match kind {
        Kind::Primary => (Palette::CYAN, Palette::INK, Palette::CYAN),
        Kind::Secondary => (Color32::TRANSPARENT, Palette::TEXT, Palette::tint(Palette::TEXT, 50)),
        Kind::Danger => (Color32::TRANSPARENT, Palette::RED, Palette::tint(Palette::RED, 160)),
    };
    ui.add(
        egui::Button::new(RichText::new(text).font(bold(13.5)).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke))
            .rounding(0.0)
            .min_size(vec2(0.0, 32.0)),
    )
}

/// A switch: the track lights mint when on.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(40.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = ui.painter();
    let track = Palette::mix(Palette::TRACK, Palette::MINT, 0.85 * t);
    p.rect_filled(rect, 10.0, track);
    if t < 1.0 {
        let edge = if resp.hovered() { Palette::CYAN } else { Palette::DIM };
        p.rect_stroke(rect, 10.0, Stroke::new(1.0, Palette::tint(edge, (255.0 * (1.0 - t)) as u8)));
    }
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    p.circle_filled(pos2(x, rect.center().y), 6.5, if *on { Palette::INK } else { Palette::MUTED });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A labelled settings row with a switch on the right.
pub fn setting_row(ui: &mut Ui, title: &str, detail: &str, on: &mut bool, enabled: bool) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_enabled_ui(enabled, |ui| changed = toggle(ui, on).changed());
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.label(RichText::new(title).font(bold(15.0)));
            ui.label(muted(detail).size(13.0));
        });
    });
    changed
}
