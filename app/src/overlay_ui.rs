//! The see-through window over the game. Clicks pass through it.

use crate::damage::Damage;
use crate::guide::{copied, friends, history, picture, setup};
use crate::pictures::{self, Pic};
use crate::state::State;
use crate::theme;
use autobuild_core::controller::answer_at;
use autobuild_core::overlay::{Up, beside, card_at};
use autobuild_core::own_notes::Note;
use autobuild_core::tracker::Section;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::time::{Duration, Instant};

const GLOW: Color32 = Color32::from_rgb(0x6f, 0xc3, 0xff);
const GLOW_FOR: f32 = 2.6;
/// How wide the card is, and the part of that which is text.
pub const CARD: f32 = TEXT + 36.0;
const TEXT: f32 = 290.0;

pub fn draw(ui: &mut egui::Ui, s: &State) {
    let screen = ui.max_rect();
    if let Some(t) = s.items.until.filter(|_| s.overlay.set_up.is_none()) {
        ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        item(ui, s, screen);
    }
    if s.overlay.hidden || !s.overlay_shows() {
        return;
    }
    if s.overlay.panel.visible() && s.overlay.set_up.is_none() {
        boxes(ui, s, screen);
        if let Some(t) = s.overlay.box_until {
            ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }
    if let Some(t) = s.loot.load_until {
        ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
    }
    if let Some((_, t)) = &s.overlay.died {
        ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
    }
    card(ui, s, screen);
}

/// How bright the card's edge is: bright when the step has just changed, and then out in a few frames.
/// Every frame draws the whole overlay again over the game, so most of the time it only waits.
fn light(ui: &egui::Ui, s: &State) -> f32 {
    let Some((on, wait)) = s.overlay.glow_from.and_then(|t| light_at(t.elapsed().as_secs_f32(), !s.graphics.processor)) else { return 0.0 };
    ui.ctx().request_repaint_after(Duration::from_secs_f32(wait));
    on
}
/// How bright it is this many seconds after the step changed, and how long until the next frame. `None` once it is out.
/// Without a graphics card it goes out at once, because the processor would have to fill in every frame of the fade.
fn light_at(age: f32, fades: bool) -> Option<(f32, f32)> {
    let left = GLOW_FOR - age;
    let fade = if fades { 0.4 } else { 0.0 };
    (left > 0.0).then(|| if left > fade { (1.0, (left - fade).max(0.05)) } else { (left / fade, 0.05) })
}

fn boxes(ui: &egui::Ui, s: &State, r: Rect) {
    let Some(scale) = s.settings.placement.scale else { return };
    let p = ui.painter();
    let mut used: Vec<Pos2> = vec![];
    // While the next step is about a jewel, its socket is what to find.
    let socket = s.tracker.steps.first().filter(|f| f.go == Some(Section::Jewels) && f.tick.is_some()).and_then(|f| f.node);
    let nodes = if let Some(n) = &socket { std::slice::from_ref(n) } else { &s.tracker.next_path[..] };
    for (i, id) in nodes.iter().take(4).enumerate() {
        let Some((x, y)) = s.settings.placement.position(s.tracker.data, *id) else { return };
        let real = pos2(x, y) + r.min.to_vec2();
        let out = !r.shrink2(vec2(50.0, 70.0)).contains(real);
        if i > 0 && (out || used.iter().any(|u| u.distance(real) < 30.0)) {
            continue;
        }
        used.push(real);
        let at = r.shrink2(vec2(60.0, 85.0)).clamp(real);
        let size = if i == 0 { (360.0 * scale).clamp(46.0, 110.0) } else { (190.0 * scale).clamp(20.0, 60.0) };
        let b = Rect::from_center_size(at, Vec2::splat(size));
        let round = CornerRadius::same((size * 0.3).min(40.0) as u8);
        // Only the outside glows, so the node itself stays clear.
        let reach = if i == 0 { 38 } else { 12 };
        for g in 1..reach {
            let left = 1.0 - g as f32 / reach as f32;
            p.rect_stroke(b.expand(g as f32), CornerRadius::same((size * 0.3 + g as f32).min(90.0) as u8), Stroke::new(1.0, GLOW.gamma_multiply(0.42 * left * left)), StrokeKind::Middle);
        }
        p.rect_stroke(b, round, Stroke::new(2.0, Color32::from_rgb(0xa9, 0xdc, 0xff)), StrokeKind::Middle);
        let text = match i {
            0 if out => format!("This way: {}", s.node_label(*id)),
            0 => s.node_label(*id),
            _ => (i + 1).to_string(),
        };
        let where_ = if i == 0 { b.center_bottom() + vec2(0.0, 24.0) } else { b.center() };
        shadowed(p, where_, &text, if i == 0 { 17.0 } else { 14.0 });
    }
}
fn shadowed(p: &egui::Painter, at: Pos2, text: &str, size: f32) {
    let g = p.layout_no_wrap(text.to_owned(), FontId::new(size, theme::bold()), Color32::from_rgb(0xdf, 0xf1, 0xff));
    let r = Rect::from_center_size(at, g.size());
    p.rect_filled(r.expand2(vec2(7.0, 3.0)), 6.0, Color32::from_black_alpha(170));
    p.galley(r.min, g, Color32::WHITE);
}

/// The player's own notes, cut short so that they never cover much of the game. The guide has all of them.
fn own_notes(ui: &mut egui::Ui, all: &[&Note]) {
    const SHOWN: usize = 2;
    const LONGEST: usize = 160;
    for n in all.iter().take(SHOWN) {
        // On one line, because a note of many short ones would be as tall as the screen.
        let whole = n.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut text: String = whole.chars().take(LONGEST).collect();
        if text.len() < whole.len() {
            text.push('…');
        }
        ui.label(RichText::new(format!("Your note: {text}")).size(14.0).color(theme::look().ink));
    }
    if all.len() > SHOWN {
        ui.label(theme::dim(format!("and {} more in the app", all.len() - SHOWN)).size(14.0));
    }
}

const BACK: Color32 = Color32::from_rgba_unmultiplied_const(0x12, 0x16, 0x1b, 240);

/// What was copied last, next to where the pointer was.
fn item(ui: &egui::Ui, s: &State, r: Rect) {
    /// How large it usually is, until it was drawn once.
    const USUAL: Vec2 = vec2(300.0, 110.0);
    let id = egui::Id::unique("item");
    let size = ui.ctx().memory(|m| m.area_rect(id)).map_or(USUAL, |r| r.size());
    let at = match s.items.at.filter(|_| !s.settings.controller).and_then(|p| s.on_overlay(p)).filter(|p| r.contains(pos2(p.0, p.1))) {
        Some(p) => beside(p, (r.width(), r.height()), (size.x, size.y)),
        None if s.settings.controller => answer_at((r.width(), r.height()), (size.x, size.y)),
        // The place of the pointer is not known. The other card can be up there too, so it goes below that.
        None => {
            let x = (r.width() - size.x) / 2.0;
            let over = |c: &Rect| c.top() - r.top() < 110.0 + size.y && c.x_range().intersects(egui::Rangef::new(r.left() + x, r.left() + x + size.x));
            let card = ui.ctx().memory(|m| m.area_rect(egui::Id::unique("card"))).filter(|_| s.settings.overlay).filter(over);
            (x, card.map_or(110.0, |c| c.bottom() - r.top() + 8.0))
        }
    };
    let shown = egui::Area::new(id).fixed_pos(r.min + vec2(at.0, at.1)).order(egui::Order::Foreground).constrain_to(r).interactable(false).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(BACK).corner_radius(10).stroke(Stroke::new(1.0, GLOW.gamma_multiply(0.3))).inner_margin(egui::Margin::symmetric(15, 11)).show(ui, |ui| {
            ui.set_max_width(TEXT);
            ui.spacing_mut().item_spacing.y = 3.0;
            if let Some(c) = s.items.copied.as_ref().filter(|_| s.items.no_item.is_none()) {
                copied::small(ui, s, c);
                return friends::ui(ui, s);
            }
            let Some(short) = s.items.in_short(s.settings.overlay) else { return };
            let copied = s.items.compared.as_ref().filter(|_| s.items.no_item.is_none());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some((r, symbol)) = copied.and_then(|r| Some((r, pictures::item_symbol(&r.gear.kind)?))) {
                    const PICTURE: f32 = 26.0;
                    let (at, _) = ui.allocate_exact_size(Vec2::splat(PICTURE), egui::Sense::hover());
                    pictures::of(ui.ctx()).draw(ui.painter(), Pic::Item(symbol, r.gear.unique), at.center(), PICTURE, false);
                }
                ui.label(theme::head(short.title, 17.0));
                if let Some((by, good)) = short.change {
                    ui.label(theme::head(by, 17.0).color(match good {
                        Some(true) => theme::TEAL,
                        Some(false) => theme::BAD,
                        None => theme::look().dim,
                    }));
                    if let Some(Damage::Known(all, _)) = s.items.damage.as_ref().filter(|_| !s.settings.no_bars) {
                        theme::bar(ui, all.first().and_then(|e| e.change).map(|p| p / crate::gear::scale(all)));
                    }
                }
            });
            for (i, line) in short.lines.iter().enumerate() {
                let line = RichText::new(line).size(14.0);
                ui.label(if i == 0 { line.color(theme::look().ink) } else { line.color(theme::look().dim) });
            }
            if let Some(c) = copied {
                own_notes(ui, &s.own.notes.for_slots(&c.slots));
                friends::ui(ui, s);
            }
        });
    });
    if (shown.response.rect.size() - size).length() > 1.0 {
        ui.ctx().request_repaint(); // its place goes by its size
    }
}

fn card(ui: &egui::Ui, s: &State, r: Rect) {
    let t = &s.tracker;
    let (small, title, text) = if let Some(c) = &s.overlay.set_up {
        match c.first {
            None => (
                "Set up the box, 1 of 2".into(),
                format!("Point at {}", s.node_label(c.nodes[0])),
                format!(
                    "Open the passive tree and zoom all the way out, so both nodes are on screen. Point at this one and press Alt+Shift+K, without moving the tree afterwards. The second will be {}.",
                    s.node_label(c.nodes[1])
                ),
            ),
            Some(_) => ("Set up the box, 2 of 2".into(), format!("Point at {}", s.node_label(c.nodes[1])), "Then press Alt+Shift+K again.".into()),
        }
    } else {
        match (&t.me, t.steps.first()) {
            (Some(_), Some(f)) => {
                let then = match f.path.len() {
                    0 | 1 => f.detail.clone(),
                    n if n < 5 => format!("Then {}", f.path[1..].join(", ")),
                    n => format!("Then {} and {} more, up to {}", f.path[1..3].join(", "), n - 3, f.path[n - 1]),
                };
                (if f.when.is_empty() { "Next" } else { f.when }.into(), f.title.clone(), then)
            }
            _ if s.settings.setup == Some(setup::OVERLAY) => ("The overlay".into(), "Your next step shows here".into(), "Choose its place in the guide window.".into()),
            _ => ("Waiting for your game log".to_owned(), String::new(), String::new()),
        }
    };
    let pic = match t.steps.first() {
        Some(f) if t.me.is_some() && s.overlay.set_up.is_none() => picture(t, f),
        _ => Pic::None,
    };
    let (anchor, off) = match card_at(s.settings.card_place, (r.width(), r.height()), CARD, s.overlay.used) {
        (x, Up::Middle) => (egui::Align2::LEFT_CENTER, vec2(x, 0.0)),
        (x, Up::Top(y)) => (egui::Align2::LEFT_TOP, vec2(x, y)),
    };
    egui::Area::new(egui::Id::unique("card")).anchor(anchor, off).constrain_to(r).interactable(false).show(ui.ctx(), |ui| {
        let on = light(ui, s);
        let shown =
            egui::Frame::new().fill(BACK).corner_radius(12).stroke(Stroke::new(1.0 + on, GLOW.gamma_multiply(0.18 + 0.82 * on))).inner_margin(egui::Margin { left: 18, right: 16, top: 12, bottom: 13 }).show(ui, |ui| {
                ui.set_width(TEXT);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal(|ui| {
                    const PICTURE: f32 = 46.0;
                    if !matches!(pic, Pic::None) {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(PICTURE), egui::Sense::hover());
                        pictures::of(ui.ctx()).draw(ui.painter(), pic, r.center(), PICTURE, false);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(small).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
                        if !title.is_empty() {
                            ui.label(theme::head(title, 17.0));
                        }
                    });
                });
                if !text.is_empty() {
                    ui.label(RichText::new(text).size(14.0).color(theme::look().dim));
                }
                if let Some(r) = s.settings.race.then(|| t.race()).flatten().filter(|_| s.overlay.set_up.is_none()) {
                    ui.label(RichText::new(history::race(&r, &t.shown(&r.name))).size(14.0).color(theme::look().ink));
                }
                if let Some((line, _)) = s.overlay.died.as_ref().filter(|_| s.overlay.set_up.is_none()) {
                    ui.label(RichText::new(line).size(14.0).color(Color32::from_rgb(0xc4, 0xd3, 0xdd)));
                }
                if s.loot.load_until.is_some() && s.overlay.set_up.is_none() {
                    ui.label(RichText::new("Your loot filter was updated. Alt+Shift+F copies the chat command that loads it.").size(14.0).color(Color32::from_rgb(0xc4, 0xd3, 0xdd)));
                }
                if s.overlay.set_up.is_none() {
                    own_notes(ui, &s.notes_here());
                }
                if !s.overlay.note.is_empty() {
                    ui.label(RichText::new(&s.overlay.note).size(14.0).color(Color32::from_rgb(0xc4, 0xd3, 0xdd)));
                }
            });
        let r = shown.response.rect;
        let bar = Rect::from_x_y_ranges(r.left()..=r.left() + 3.0, r.top() + 12.0..=r.bottom() - 12.0);
        ui.painter().rect_filled(bar, 2.0, GLOW);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frames drawn after a step changes, as (seconds, brightness), when each comes a little late.
    fn frames(fades: bool) -> Vec<(f32, f32)> {
        let (mut age, mut all) = (0.0, vec![]);
        while let Some((on, wait)) = light_at(age, fades) {
            all.push((age, on));
            age += wait + 0.002;
            assert!(all.len() < 100, "it never goes out");
        }
        all
    }

    #[test]
    fn the_light_fades_out_with_a_graphics_card() {
        let all = frames(true);
        assert_eq!(all[0], (0.0, 1.0));
        assert!((6..=10).contains(&all.len()), "{all:?}");
        assert!(all.windows(2).all(|w| w[0].1 >= w[1].1) && all.last().unwrap().1 < 0.2, "{all:?}");
    }

    #[test]
    fn the_light_takes_one_frame_without_a_graphics_card() {
        assert_eq!(frames(false), [(0.0, 1.0)]);
        // Something else may draw the overlay in between. It is still on then, and goes out on time.
        let (on, wait) = light_at(2.0, false).unwrap();
        assert!(on == 1.0 && (2.0 + wait - GLOW_FOR).abs() < 0.001);
        assert_eq!(light_at(GLOW_FOR, false), None);
    }
}
