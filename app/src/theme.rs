//! Calm dark slate, soft light text, and gold only as a small accent.

use crate::pictures::{self, Pic};
use autobuild_core::build::Set;
use eframe::egui::{self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Label, Layout, Margin, RichText, Stroke, TextStyle, Ui};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The colours that the stronger contrast setting changes.
pub struct Look {
    pub bg: Color32,
    pub panel: Color32,
    /// Behind the side panel.
    pub side: Color32,
    pub raised: Color32,
    pub hover: Color32,
    /// The panel of the next step.
    pub now: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub dim: Color32,
    /// For headings of groups and other text that is only there to orient.
    pub faint: Color32,
    /// Around panels and buttons.
    pub edge: Color32,
}
static CALM: Look = Look {
    bg: Color32::from_rgb(0x0f, 0x11, 0x14),
    panel: Color32::from_rgb(0x17, 0x1a, 0x1f),
    side: Color32::from_rgb(0x15, 0x18, 0x1c),
    raised: Color32::from_rgb(0x26, 0x2c, 0x34),
    hover: Color32::from_rgb(0x33, 0x3b, 0x46),
    now: Color32::from_rgb(0x17, 0x21, 0x2b),
    line: Color32::from_rgb(0x27, 0x2c, 0x34),
    ink: Color32::from_rgb(0xe6, 0xe8, 0xec),
    dim: Color32::from_rgb(0xaa, 0xb2, 0xbf),
    faint: Color32::from_rgb(0x98, 0xa1, 0xaf),
    edge: Color32::from_rgb(0x2b, 0x31, 0x3a),
};
static STRONG: Look = Look {
    bg: Color32::from_rgb(0x08, 0x09, 0x0b),
    panel: Color32::from_rgb(0x10, 0x12, 0x16),
    side: Color32::from_rgb(0x10, 0x12, 0x16),
    raised: Color32::from_rgb(0x26, 0x2b, 0x34),
    hover: Color32::from_rgb(0x3c, 0x45, 0x52),
    now: Color32::from_rgb(0x12, 0x24, 0x33),
    line: Color32::from_rgb(0x6d, 0x78, 0x88),
    ink: Color32::WHITE,
    dim: Color32::from_rgb(0xdb, 0xe0, 0xe8),
    faint: Color32::from_rgb(0xc6, 0xcd, 0xd8),
    edge: Color32::from_rgb(0x6d, 0x78, 0x88),
};
static USE_STRONG: AtomicBool = AtomicBool::new(false);
static USE_CLEAR: AtomicBool = AtomicBool::new(false);

pub fn look() -> &'static Look {
    if USE_STRONG.load(Ordering::Relaxed) { &STRONG } else { &CALM }
}
/// Whether colours are ones that colour-blind players can tell apart, with shapes to go with them.
pub fn clear() -> bool {
    USE_CLEAR.load(Ordering::Relaxed)
}

pub const LIVE: Color32 = Color32::from_rgb(0x7c, 0xc7, 0x9a);
pub const GOLD: Color32 = Color32::from_rgb(0xd8, 0xbf, 0x8c);
pub const CORAL: Color32 = Color32::from_rgb(0xe8, 0x8f, 0x74);
pub const TEAL: Color32 = Color32::from_rgb(0x74, 0xc7, 0xbb);
pub const NEXT: Color32 = Color32::from_rgb(0x6f, 0xc3, 0xff);
pub const BAD: Color32 = Color32::from_rgb(0xf0, 0xa1, 0x8d);
pub const STAT: Color32 = Color32::from_rgb(0xa9, 0xcb, 0xf5);
pub const MAP: Color32 = Color32::from_rgb(0x10, 0x13, 0x18);

pub fn set_colour(s: Set) -> Color32 {
    match (s, clear()) {
        (Set::Shared, false) => GOLD,
        (Set::One, false) => CORAL,
        (Set::Two, false) => TEAL,
        (Set::Shared, true) => Color32::from_rgb(0xf0, 0xe8, 0xd0),
        (Set::One, true) => Color32::from_rgb(0xdf, 0x82, 0x3a),
        (Set::Two, true) => Color32::from_rgb(0x9a, 0x7c, 0xe0),
    }
}
pub fn set_name(s: Set) -> &'static str {
    match s {
        Set::Shared => "Shared",
        Set::One => "Weapon set 1",
        Set::Two => "Weapon set 2",
    }
}
pub fn gem_colour(c: &str) -> Color32 {
    match (c, clear()) {
        ("str", false) => Color32::from_rgb(0xd9, 0x79, 0x6b),
        ("dex", false) => Color32::from_rgb(0x8d, 0xbb, 0x74),
        ("str", true) => Color32::from_rgb(0xdf, 0x82, 0x3a),
        ("dex", true) => Color32::from_rgb(0xf0, 0xe8, 0xd0),
        _ => Color32::from_rgb(0x82, 0xaa, 0xe6),
    }
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn head(t: impl Into<String>, size: f32) -> RichText {
    RichText::new(t).font(FontId::new(size, bold())).color(look().ink)
}
pub fn dim(t: impl Into<String>) -> RichText {
    RichText::new(t).color(look().dim)
}

/// A line about a change, after a bar for how large it is: from the middle to the right for better, to the left for worse, so it
/// can be read without colour. `part` goes from -1 to 1. Without one, the line stays in line with the others.
pub fn change(ui: &mut Ui, part: Option<Option<f32>>, text: RichText) -> egui::Response {
    let Some(part) = part else { return ui.label(text) };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        bar(ui, part);
        // Otherwise a long one would make the page wider.
        ui.add(Label::new(text).wrap())
    })
    .inner
}

/// The bar of a [`change`].
pub fn bar(ui: &mut Ui, part: Option<f32>) {
    const SIZE: egui::Vec2 = egui::vec2(64.0, 8.0);
    let better = Color32::from_rgb(0x14, 0xa3, 0x94);
    let worse = Color32::from_rgb(0xcf, 0x63, 0x47);
    let (space, _) = ui.allocate_exact_size(egui::vec2(SIZE.x, 18.0), egui::Sense::hover());
    if let Some(part) = part {
        let track = egui::Rect::from_center_size(space.center(), SIZE);
        let p = ui.painter();
        p.rect_filled(track, 2.0, look().raised);
        let (middle, long) = (track.center().x, part.clamp(-1.0, 1.0) * SIZE.x / 2.0);
        if long != 0.0 {
            // Even the smallest one can be seen.
            let end = middle + long.signum() * long.abs().max(3.0);
            p.rect_filled(egui::Rect::from_x_y_ranges(middle.min(end)..=middle.max(end), track.y_range()), 2.0, if long > 0.0 { better } else { worse });
        }
        p.vline(middle, track.y_range().expand(2.0), Stroke::new(1.5, look().faint));
    }
}

/// A setting to tick, with its name on the left, which can be clicked too. A long name goes on in a second line in a narrow window.
pub fn tick_row(ui: &mut Ui, name: &str, on: &mut bool) -> egui::Response {
    ui.horizontal(|ui| {
        let text = ui.scope(|ui| {
            ui.set_max_width(ui.available_width() - 40.0);
            ui.add(Label::new(name).wrap().selectable(false).sense(egui::Sense::CLICK))
        });
        let clicked = text.inner.clicked();
        if clicked {
            *on = !*on;
        }
        let mut r = ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.checkbox(on, "")).inner;
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
        if clicked {
            r.mark_changed();
        }
        r
    })
    .inner
}
/// What a setting does, close under it, so that it is clear which one it belongs to.
pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.add_space(-6.0);
    ui.label(dim(text).size(14.0));
}
/// A panel on the page. All of them share its shape.
pub fn panel(fill: Color32) -> Frame {
    Frame::new().fill(fill).stroke(Stroke::new(1.0, look().edge)).corner_radius(10).inner_margin(Margin::symmetric(16, 12))
}
/// A panel as wide as the page.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    panel(look().panel)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}
/// A page's title, with one line under it.
pub fn title(ui: &mut Ui, text: impl Into<String>, below: &str) {
    ui.label(head(text, 24.0));
    if !below.is_empty() {
        ui.label(dim(below));
    }
    ui.add_space(4.0);
}
/// A setting: its name on the left and its controls, last one first, on the right. In a narrow window they go under the name.
pub fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 340.0 {
        ui.label(name);
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), add));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(name);
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}
/// How high the text of an [`entry`] is, and a line of buttons under it.
const TEXT: f32 = 38.0;
const BUTTONS: f32 = 40.0;
/// Whether the buttons of an [`entry`] go under its text, because the window is narrow.
pub fn stacked(ui: &Ui) -> bool {
    ui.available_width() < 380.0
}
/// How high an [`entry`] is, so that a long list only has to draw the ones in view.
pub fn entry_height(ui: &Ui) -> f32 {
    20.0 + TEXT + if stacked(ui) { BUTTONS } else { 0.0 }
}
/// A picture, a name and a line under it, both cut off at the end, with buttons on the right.
pub fn entry(ui: &mut Ui, fill: Color32, pic: Pic, name: &str, below: &str, buttons: impl FnOnce(&mut Ui)) {
    let stacked = stacked(ui);
    let text = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        // The picture is in a space of its own on the left, so the text only has to begin after it.
        let picture = if matches!(pic, Pic::None) { 0.0 } else { TEXT };
        let at = ui.max_rect().left_top() + egui::vec2(picture / 2.0, TEXT / 2.0);
        pictures::of(ui.ctx()).draw(ui.painter(), pic, at, picture, false);
        let text = ui.max_rect().with_min_x(ui.max_rect().left() + if picture > 0.0 { picture + 12.0 } else { 0.0 });
        ui.scope_builder(egui::UiBuilder::new().max_rect(text).layout(Layout::top_down(Align::LEFT)), |ui| {
            ui.add(Label::new(head(name, 15.5)).truncate());
            ui.add(Label::new(dim(below).size(14.0)).truncate());
        });
    };
    panel(fill).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if stacked {
            ui.set_width(ui.available_width());
            ui.allocate_ui(egui::vec2(ui.available_width(), TEXT), |ui| {
                ui.set_height(TEXT);
                text(ui);
            });
            ui.horizontal(|ui| {
                ui.set_height(BUTTONS);
                ui.with_layout(Layout::right_to_left(Align::Max), buttons);
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.set_height(TEXT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                buttons(ui);
                ui.with_layout(Layout::top_down(Align::LEFT), text);
            });
        });
    });
}

pub fn apply(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    f.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/Inter-Regular.otf"))));
    f.font_data.insert("inter-bold".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/Inter-SemiBold.otf"))));
    let mut fallback = f.families[&FontFamily::Proportional].clone();
    fallback.insert(0, "inter".into());
    f.families.insert(FontFamily::Proportional, fallback.clone());
    fallback[0] = "inter-bold".into();
    f.families.insert(bold(), fallback);
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    colours(ctx, false, false);
}

/// Puts the colours in place: `strong` for more contrast, and `clear` for ones that colour-blind players can tell apart.
pub fn colours(ctx: &egui::Context, strong: bool, clear: bool) {
    USE_STRONG.store(strong, Ordering::Relaxed);
    USE_CLEAR.store(clear, Ordering::Relaxed);
    ctx.all_styles_mut(|s| {
        for (k, size) in [(TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Small, 13.5), (TextStyle::Monospace, 14.0)] {
            s.text_styles.insert(k, FontId::proportional(size));
        }
        s.text_styles.insert(TextStyle::Heading, FontId::new(24.0, bold()));
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 7.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.tooltip_width = 460.0;
        let v = &mut s.visuals;
        (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (look().bg, Color32::from_rgb(0x12, 0x15, 0x1a), MAP, look().panel);
        v.text_edit_bg_color = Some(Color32::from_rgb(0x24, 0x28, 0x30));
        v.window_stroke = Stroke::new(1.0, Color32::from_rgb(0x4a, 0x53, 0x60));
        v.override_text_color = Some(look().ink);
        v.hyperlink_color = GOLD;
        v.selection.bg_fill = Color32::from_rgb(0x3f, 0x5a, 0x66);
        v.selection.stroke = Stroke::new(1.0, look().ink);
        for (w, fill, line) in
            [(&mut v.widgets.inactive, look().raised, look().edge), (&mut v.widgets.hovered, look().hover, look().edge), (&mut v.widgets.active, look().now, NEXT), (&mut v.widgets.open, look().hover, look().edge)]
        {
            // Checkboxes and sliders use the first one, and need to stand out from the panel behind them.
            (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.corner_radius) = (Color32::from_rgb(0x4a, 0x54, 0x63), fill, Stroke::new(1.0, line), CornerRadius::same(8));
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, look().line);
        // Each blink would draw the whole window again, twice a second for as long as a text box is open.
        v.text_cursor.blink = false;
    });
}
