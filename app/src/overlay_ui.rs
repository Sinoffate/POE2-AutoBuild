//! The see-through window over the game. Clicks pass through it.

use crate::state::State;
use crate::theme;
use autobuild_core::gear::{Verdict, slot_name};
use eframe::egui::{self, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, RichText, Shadow, Shape, Stroke, StrokeKind, Vec2, epaint::Vertex, pos2, vec2};
use std::time::{Duration, Instant};

const GLOW: Color32 = Color32::from_rgb(0x6f, 0xc3, 0xff);
const GLOW_FOR: f32 = 2.6;

pub fn draw(ui: &mut egui::Ui, s: &State) {
    if s.hidden {
        return;
    }
    let screen = ui.max_rect();
    edge_glow(ui, s, screen);
    if s.panel.visible() && s.set_up.is_none() {
        boxes(ui, s, screen);
        if let Some(t) = s.box_until {
            ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
    }
    if let Some(t) = s.compared_until.filter(|_| s.set_up.is_none()) {
        ui.ctx().request_repaint_after(t.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
    }
    card(ui, s, screen);
}

/// A soft vignette when the next step changes.
fn edge_glow(ui: &egui::Ui, s: &State, r: Rect) {
    let Some(age) = s.glow_from.map(|t| t.elapsed().as_secs_f32()).filter(|a| *a < GLOW_FOR) else { return };
    ui.ctx().request_repaint_after(Duration::from_millis(33));
    let strength = (age / 0.4).min(1.0) * ((GLOW_FOR - age) / 1.2).clamp(0.0, 1.0);
    let (c, none, w) = (GLOW.gamma_multiply(0.24 * strength), Color32::TRANSPARENT, 130.0);
    let i = r.shrink(w);
    let mut m = Mesh::default();
    let outer = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let inner = [i.left_top(), i.right_top(), i.right_bottom(), i.left_bottom()];
    for (p, c) in outer.iter().map(|p| (*p, c)).chain(inner.iter().map(|p| (*p, none))) {
        m.vertices.push(Vertex { pos: p, uv: egui::epaint::WHITE_UV, color: c });
    }
    for k in 0..4u32 {
        let n = (k + 1) % 4;
        m.indices.extend([k, n, n + 4, k, n + 4, k + 4]);
    }
    ui.painter().add(Shape::mesh(m));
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

fn card(ui: &egui::Ui, s: &State, r: Rect) {
    let t = &s.tracker;
    let compared = s.compared.as_ref().filter(|_| s.compared_until.is_some() && s.set_up.is_none());
    let (small, title, text) = if let Some(r) = compared {
        (r.gear.name.clone(), r.title(), String::new())
    } else if let Some(c) = &s.set_up {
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
            (Some(me), Some(f)) => (format!("Next, level {}", me.level), f.title.clone(), if f.path.len() > 1 { f.path.join("  >  ") } else { f.detail.clone() }),
            _ => ("Waiting for your game log".into(), String::new(), String::new()),
        }
    };
    let (anchor, off) = match s.settings.card_place {
        0 => (egui::Align2::LEFT_CENTER, vec2(26.0, 0.0)),
        1 => (egui::Align2::LEFT_TOP, vec2(26.0, 90.0)),
        2 => (egui::Align2::RIGHT_CENTER, vec2(-26.0, 0.0)),
        _ => (egui::Align2::CENTER_TOP, vec2(0.0, 110.0)),
    };
    egui::Area::new(egui::Id::unique("card")).anchor(anchor, off).constrain_to(r).interactable(false).show(ui.ctx(), |ui| {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(0x0f, 0x1a, 0x22, 248))
            .corner_radius(20)
            .stroke(Stroke::new(1.0, GLOW.gamma_multiply(0.25)))
            .shadow(Shadow { offset: [0, 0], blur: 50, spread: 8, color: GLOW.gamma_multiply(0.22) })
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(320.0);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.label(RichText::new(small).size(14.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
                if !title.is_empty() {
                    ui.label(theme::head(title, 20.0));
                    if !text.is_empty() {
                        ui.label(RichText::new(text).size(15.0));
                    }
                }
                if let Some(r) = compared {
                    crate::gear::damage(ui, s.damage.as_ref(), true);
                    crate::gear::changes(ui, r, 5);
                    if !matches!(r.verdict, Verdict::Wearing | Verdict::WrongKind) {
                        ui.label(theme::dim(format!("Wearing it ({})? Press Alt+Shift+W.", slot_name(r.wear_in()))).size(14.0));
                    }
                }
                if !s.note.is_empty() {
                    ui.label(RichText::new(&s.note).size(14.0).color(Color32::from_rgb(0xc4, 0xd3, 0xdd)));
                }
            });
    });
}
