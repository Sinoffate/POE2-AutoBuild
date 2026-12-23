//! Calm dark slate, soft light text, and gold only as a small accent.

use autobuild_core::build::Set;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x15, 0x18, 0x1d);
pub const PANEL: Color32 = Color32::from_rgb(0x1c, 0x20, 0x27);
pub const RAISED: Color32 = Color32::from_rgb(0x27, 0x2d, 0x36);
pub const LINE: Color32 = Color32::from_rgb(0x3b, 0x43, 0x50);
pub const INK: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xec);
pub const DIM: Color32 = Color32::from_rgb(0xaa, 0xb2, 0xbf);
pub const NOW: Color32 = Color32::from_rgb(0x22, 0x34, 0x3d);
pub const GOLD: Color32 = Color32::from_rgb(0xd8, 0xbf, 0x8c);
pub const CORAL: Color32 = Color32::from_rgb(0xe8, 0x8f, 0x74);
pub const TEAL: Color32 = Color32::from_rgb(0x74, 0xc7, 0xbb);
pub const NEXT: Color32 = Color32::from_rgb(0x6f, 0xc3, 0xff);
pub const BAD: Color32 = Color32::from_rgb(0xf0, 0xa1, 0x8d);
pub const STAT: Color32 = Color32::from_rgb(0xa9, 0xcb, 0xf5);
pub const MAP: Color32 = Color32::from_rgb(0x10, 0x13, 0x18);

pub fn set_colour(s: Set) -> Color32 {
    match s {
        Set::Shared => GOLD,
        Set::One => CORAL,
        Set::Two => TEAL,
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
    match c {
        "str" => Color32::from_rgb(0xd9, 0x79, 0x6b),
        "dex" => Color32::from_rgb(0x8d, 0xbb, 0x74),
        _ => Color32::from_rgb(0x82, 0xaa, 0xe6),
    }
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn head(t: impl Into<String>, size: f32) -> RichText {
    RichText::new(t).font(FontId::new(size, bold())).color(INK)
}
pub fn dim(t: impl Into<String>) -> RichText {
    RichText::new(t).color(DIM)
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
    ctx.all_styles_mut(|s| {
        for (k, size) in [(TextStyle::Body, 16.0), (TextStyle::Button, 16.0), (TextStyle::Small, 13.5), (TextStyle::Monospace, 14.0)] {
            s.text_styles.insert(k, FontId::proportional(size));
        }
        s.text_styles.insert(TextStyle::Heading, FontId::new(24.0, bold()));
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 7.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.tooltip_width = 460.0;
        let v = &mut s.visuals;
        (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (BG, Color32::from_rgb(0x2b, 0x31, 0x3b), MAP, PANEL);
        v.window_stroke = Stroke::new(1.0, Color32::from_rgb(0x56, 0x60, 0x6f));
        v.override_text_color = Some(INK);
        v.hyperlink_color = GOLD;
        v.selection.bg_fill = Color32::from_rgb(0x3f, 0x5a, 0x66);
        v.selection.stroke = Stroke::new(1.0, INK);
        for (w, fill, line) in [(&mut v.widgets.inactive, RAISED, LINE), (&mut v.widgets.hovered, LINE, DIM), (&mut v.widgets.active, NOW, NEXT), (&mut v.widgets.open, NOW, LINE)] {
            // Checkboxes and sliders use the first one, and need to stand out from the panel behind them.
            (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.corner_radius) = (Color32::from_rgb(0x4a, 0x54, 0x63), fill, Stroke::new(1.0, line), CornerRadius::same(5));
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}
