//! The see-through window over the game. Clicks pass through it.

use crate::guide::{picture, setup};
use crate::pictures::{self, Pic};
use crate::state::State;
use crate::theme;
use autobuild_core::gear::{Verdict, slot_name};
use autobuild_core::overlay::{Up, card_at};
use autobuild_core::own_notes::Note;
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::time::{Duration, Instant};

const GLOW: Color32 = Color32::from_rgb(0x6f, 0xc3, 0xff);
const GLOW_FOR: f32 = 2.6;
/// How wide the card is, and the part of that which is text.
pub const CARD: f32 = TEXT + 36.0;
const TEXT: f32 = 290.0;

pub fn draw(ui: &mut egui::Ui, s: &State) {
    if s.overlay.hidden {
        return;
    }
    let screen = ui.max_rect();
    if s.overlay.panel.visible() && s.overlay.set_up.is_none() {
        boxes(ui, s, screen);
        if let Some(t) = s.overlay.box_until {
            ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }
    if let Some((_, t)) = &s.overlay.died {
        ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
    }
    if let Some(t) = s.items.until.filter(|_| s.overlay.set_up.is_none()) {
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
    for (i, id) in s.tracker.next_path.iter().take(4).enumerate() {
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

fn card(ui: &egui::Ui, s: &State, r: Rect) {
    let t = &s.tracker;
    let compared = s.items.compared.as_ref().filter(|_| s.items.until.is_some() && s.overlay.set_up.is_none());
    let waystone = s.items.waystone.as_ref().filter(|_| s.items.until.is_some() && s.overlay.set_up.is_none());
    let (small, title, text) = if let Some(r) = compared {
        (r.gear.name.clone(), r.title(), String::new())
    } else if let Some(w) = waystone {
        (w.name.clone(), w.title(), String::new())
    } else if let Some(c) = &s.overlay.set_up {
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
    let pic = match (compared, waystone, t.steps.first()) {
        (Some(r), ..) => pictures::item_symbol(&r.gear.kind).map_or(Pic::None, |i| Pic::Item(i, r.gear.unique)),
        (_, Some(_), _) => Pic::Symbol("path"),
        (.., Some(f)) if t.me.is_some() && s.overlay.set_up.is_none() => picture(t, f),
        _ => Pic::None,
    };
    let (anchor, off) = match card_at(s.settings.card_place, (r.width(), r.height()), CARD, s.overlay.used) {
        (x, Up::Middle) => (egui::Align2::LEFT_CENTER, vec2(x, 0.0)),
        (x, Up::Top(y)) => (egui::Align2::LEFT_TOP, vec2(x, y)),
    };
    egui::Area::new(egui::Id::unique("card")).anchor(anchor, off).constrain_to(r).interactable(false).show(ui.ctx(), |ui| {
        let on = light(ui, s);
        let shown = egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x12, 0x16, 0x1b, 240))
            .corner_radius(12)
            .stroke(Stroke::new(1.0 + on, GLOW.gamma_multiply(0.18 + 0.82 * on)))
            .inner_margin(egui::Margin { left: 18, right: 16, top: 12, bottom: 13 })
            .show(ui, |ui| {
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
                if let Some(r) = compared {
                    crate::gear::damage(ui, s.items.damage.as_ref(), true, !s.settings.no_bars);
                    crate::gear::changes(ui, r, 5, !s.settings.no_bars);
                    if !matches!(r.verdict, Verdict::Wearing | Verdict::WrongKind)
                        && let Some(slot) = r.wear_in()
                    {
                        ui.label(theme::dim(format!("Wearing it ({})? Press Alt+Shift+W.", slot_name(slot))).size(14.0));
                    }
                    if !s.settings.modes.solo {
                        crate::worth::hint(ui, r, s.worth_key());
                    }
                }
                if let Some(w) = waystone {
                    crate::gear::waystone(ui, w, 4);
                }
                if let Some((line, _)) = s.overlay.died.as_ref().filter(|_| compared.is_none() && waystone.is_none() && s.overlay.set_up.is_none()) {
                    ui.label(RichText::new(line).size(14.0).color(Color32::from_rgb(0xc4, 0xd3, 0xdd)));
                }
                if waystone.is_none() && s.overlay.set_up.is_none() {
                    let all = match compared {
                        Some(r) => s.own.notes.for_slots(&r.slots),
                        None => s.notes_here(),
                    };
                    own_notes(ui, &all);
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
