//! The Gems page.

use super::*;
use autobuild_core::tips::{self, GemTip};
use eframe::egui::text::TextWrapping;
use eframe::egui::{Galley, Rect, StrokeKind, UiBuilder, pos2};
use std::sync::Arc;

pub(super) fn gems(ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
    let modes = |ui: &mut Ui, s: &mut State| {
        let was = s.tracker.boss;
        ui.selectable_value(&mut s.tracker.boss, true, "Bossing");
        ui.selectable_value(&mut s.tracker.boss, false, "Mapping");
        if was != s.tracker.boss {
            s.tracker.refresh();
        }
    };
    if !s.tracker.gem_rows().iter().any(|r| r.boss_supports.is_some()) {
        ui.label(head("Gems", 24.0));
    } else if ui.available_width() > 300.0 {
        ui.horizontal(|ui| {
            ui.label(head("Gems", 24.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| modes(ui, s));
        });
    } else {
        ui.label(head("Gems", 24.0));
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| modes(ui, s)));
    }
    ui.label(dim(format!("The best you can cut at level {}. Click a gem once you have it.", s.tracker.level())));
    if let Some(set) = s.tracker.set_in_use(0) {
        ui.label(dim(set).size(14.0));
    }
    if let Some(from) = s.source(None) {
        ui.label(dim(format!("Your gems: {from}")).size(14.0));
    }
    ui.add_space(4.0);
    let t = &s.tracker;
    let rows = t.gem_rows();
    let columns = match ui.available_width() {
        ..470.0 => 1,
        ..720.0 => 2,
        _ => 3,
    };
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    let width = (ui.available_width() - GAP * (columns - 1) as f32) / columns as f32;
    for line in rows.chunks(columns) {
        let notes: Vec<_> = line.iter().map(|r| note(ui, r.note(t.boss), width - 2.0 * EDGE)).collect();
        // The cards in a row are as high as the highest one.
        let height = line.iter().zip(&notes).map(|(r, n)| 2.0 * EDGE + TOP + r.supports(t.boss).len() as f32 * LINE + n.as_ref().map_or(0.0, |n| n.size().y + 16.0)).fold(0.0, f32::max);
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        for (i, (r, n)) in line.iter().zip(notes).enumerate() {
            let at = Rect::from_min_size(all.min + vec2(i as f32 * (width + GAP), 0.0), vec2(width, height));
            skill(&mut ui.new_child(UiBuilder::new().max_rect(at).id_salt(&r.skill)), t, r, n, todo);
        }
    }
}

/// Between the cards, inside their edge, and how high their first line and the others are.
const GAP: f32 = 10.0;
const EDGE: f32 = 9.0;
const TOP: f32 = 56.0;
const LINE: f32 = 28.0;

fn note(ui: &Ui, text: &str, width: f32) -> Option<Arc<Galley>> {
    (!text.is_empty()).then(|| ui.painter().layout(text.to_owned(), FontId::proportional(13.5), look().dim, width - 10.0))
}

/// A skill with its supports under it, on a card of its own.
fn skill(ui: &mut Ui, t: &Tracker, r: &GemRow, note: Option<Arc<Galley>>, todo: &mut Vec<Do>) {
    let at = ui.max_rect();
    let next = t.next_gem.as_ref().is_some_and(|(a, _)| *a == r.skill);
    ui.painter().rect(at.shrink(0.5), 11.0, look().panel, Stroke::new(1.0, if next { NEXT } else { look().edge }), StrokeKind::Middle);
    let mut line = Rect::from_min_size(at.min + vec2(EDGE, EDGE), vec2(at.width() - 2.0 * EDGE, TOP - 4.0));
    gem(ui, t, &r.skill, None, line, todo);
    line = Rect::from_min_size(line.left_bottom() + vec2(0.0, 4.0), vec2(line.width(), LINE));
    for z in r.supports(t.boss) {
        gem(ui, t, &r.skill, Some(z), line, todo);
        line = line.translate(vec2(0.0, LINE));
    }
    if let Some(n) = note {
        ui.painter().hline(line.x_range().shrink(5.0), line.top() + 6.0, Stroke::new(1.0, look().line));
        ui.painter().galley(line.min + vec2(5.0, 13.0), n, look().dim);
    }
}

/// A gem that can be clicked once the character has it: its picture and name, and the uncut gem it needs.
fn gem(ui: &mut Ui, t: &Tracker, skill: &str, support: Option<&str>, at: Rect, todo: &mut Vec<Do>) {
    let name = support.unwrap_or(skill);
    let info = t.data.gem(name);
    let has = t.has_gem(skill, support);
    let (title, need, soon) = if support.is_some() {
        match t.data.version_at(name, t.level()) {
            Some(v) if v.tier > 0 => (v.name, format!("Uncut {}", v.tier), false),
            Some(v) => (v.name, "Lineage".into(), false),
            None => {
                let v = t.data.versions(name).swap_remove(0);
                (v.name, format!("Area {}", v.area), true)
            }
        }
    } else {
        let from = t.data.skill_level(skill);
        let need = match info {
            _ if from > t.level() => format!("From level {from}"),
            Some(g) if g.tier > 0 => format!("Uncut {}", g.tier),
            _ => String::new(),
        };
        let spirit = info.filter(|g| g.spirit > 0).map_or(String::new(), |g| format!("Spirit {}", g.spirit));
        let both = if spirit.is_empty() || need.is_empty() { "" } else { " · " };
        (name.to_owned(), format!("{spirit}{both}{need}"), from > t.level())
    };
    let next = t.next_gem.as_ref().is_some_and(|(a, b)| a == skill && b.as_deref() == support);
    let r = ui.interact(at, ui.scope_id().with(support), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, has, format!("{title}, {need}")));
    if r.clicked() {
        todo.push(Do::Tick(gem_key(skill, support), !has));
    }
    let p = ui.painter();
    if next || r.hovered() || r.has_focus() {
        let edge = if next { NEXT } else { Color32::TRANSPARENT };
        p.rect(at.shrink(0.5), 7.0, if r.hovered() { look().raised } else { look().now }, Stroke::new(1.0, edge), StrokeKind::Middle);
    }
    let (size, font) = if support.is_some() { (24.0, 14.5) } else { (42.0, 16.0) };
    let mut left = at.left() + 4.0;
    if let Some(g) = info {
        pictures::of(ui.ctx()).draw(p, Pic::Gem(g), pos2(left + size / 2.0, at.center().y), size, soon);
        left += size + if support.is_some() { 5.0 } else { 10.0 };
    }
    let right = at.right() - 6.0;
    let text = |t: String, font: FontId, colour, width| {
        let mut job = LayoutJob::simple_singleline(t, font, colour);
        job.wrap = TextWrapping::truncate_at_width(width);
        p.layout_job(job)
    };
    // What it needs is on the right of a support, and under the name of a skill.
    let (small, mark) = (FontId::proportional(13.5), Color32::from_rgb(0x9a, 0xd6, 0xb1));
    let need = if has { text("✓ Have it".into(), small, mark, f32::INFINITY) } else { text(need, small, look().dim, f32::INFINITY) };
    let beside = support.is_some();
    let room = right - left - if beside { need.size().x + 8.0 } else { 0.0 };
    let name = text(title, if beside { FontId::proportional(font) } else { FontId::new(font, theme::bold()) }, if soon { look().dim } else { look().ink }, room);
    if beside {
        p.galley(pos2(left, at.center().y - name.size().y / 2.0), name, look().ink);
        p.galley(pos2(right - need.size().x, at.center().y - need.size().y / 2.0), need, look().dim);
    } else {
        p.galley(pos2(left, at.center().y - name.size().y - 0.5), name, look().ink);
        p.galley(pos2(left, at.center().y + 1.5), need, look().dim);
    }
    r.on_hover_ui(|ui| gem_tip(ui, t, support.unwrap_or(skill)));
}

/// What a gem does at a level. Finding it takes about a millisecond, so the last answer is kept while its tooltip is open.
fn numbers(ui: &Ui, name: &str, level: u8) -> Option<Arc<GemTip>> {
    type Kept = (String, u8, Option<Arc<GemTip>>);
    let id = egui::Id::unique("gem numbers");
    if let Some((n, l, tip)) = ui.data(|d| d.get_temp::<Kept>(id))
        && n == name
        && l == level
    {
        return tip;
    }
    let tip = tips::gem(name, level).filter(|t| !t.parts.is_empty()).map(Arc::new);
    ui.data_mut(|d| d.insert_temp::<Kept>(id, (name.to_owned(), level, tip.clone())));
    tip
}

pub(super) fn gem_tip(ui: &mut Ui, t: &Tracker, name: &str) {
    let note = t.build().gem_note(name);
    let why = note.map_or("", |n| &n.why);
    let Some(g) = t.data.gem(name) else { return tip(ui, Pic::None, name, "Not in the gem list", note.map_or(&[], |n| &n.lines), why) };
    let support = g.kind == GemKind::Support;
    let mut kind = if support {
        "Support".to_owned()
    } else if g.family.is_empty() {
        "Skill".into()
    } else {
        g.family.clone()
    };
    if !g.weapon.is_empty() {
        kind += &format!(", needs {}", g.weapon);
    }
    if g.spirit > 0 {
        kind += &format!(", {} Spirit", g.spirit);
    }
    // A support has the numbers of the version to use now, and a skill those of the highest level it can have now.
    let now = support.then(|| t.data.version_at(name, t.level())).flatten();
    let title = now.as_ref().map_or(name, |v| &v.name);
    let level = t.data.gem_level(t.level()).max(g.tier);
    let numbers = numbers(ui, title, level);
    if numbers.is_some() && !support {
        kind += &format!(", level {level}");
    }
    tip(ui, Pic::Gem(g), title, &kind, &[], "");
    if let Some(n) = &numbers {
        // The first lines say what it costs and how long it takes, like "Cost: 22 Mana".
        let fact = |l: &&String| l.split_once(": ").is_some_and(|(label, _)| label.len() < 20 && !label.contains(char::is_numeric));
        // A few gems have more to say than fits beside the page.
        const MOST: usize = 18;
        let all: usize = n.parts.iter().map(|p| p.lines.len()).sum();
        let mut left = MOST;
        for (i, part) in n.parts.iter().enumerate() {
            if left == 0 {
                break;
            }
            if i == 0 {
                ui.separator();
            }
            if !part.title.is_empty() && n.parts.len() > 1 {
                ui.label(RichText::new(&part.title).font(FontId::new(15.0, theme::bold())));
            }
            let facts: Vec<_> = part.lines.iter().take_while(fact).collect();
            let wanted: Vec<_> = facts.iter().filter(|l| !l.starts_with("Requires: ")).map(|l| l.as_str()).collect();
            if !wanted.is_empty() {
                ui.label(dim(wanted.join("   ")).size(14.0));
            }
            left = left.saturating_sub(facts.len());
            for l in part.lines[facts.len()..].iter().take(left) {
                ui.label(RichText::new(l.replace('\n', " ")).color(theme::STAT));
            }
            left = left.saturating_sub(part.lines.len() - facts.len());
        }
        if all > MOST {
            ui.label(dim(format!("and {} more lines in the game", all - MOST)).size(14.0));
        }
        if !n.quality.is_empty() {
            ui.label(dim(format!("20% quality: {}", n.quality.join(", ").replace('\n', " "))).size(14.0));
        }
    } else {
        let own = note.map_or(&[][..], |n| &n.lines);
        if !own.is_empty() || !g.text.is_empty() {
            ui.separator();
        }
        for l in if own.is_empty() && !g.text.is_empty() { std::slice::from_ref(&g.text) } else { own } {
            ui.label(RichText::new(l).color(theme::STAT));
        }
    }
    if !why.is_empty() {
        ui.separator();
        ui.label(why);
    }
    ui.separator();
    if let Some(c) = t.data.cut_from(name) {
        ui.label(dim(format!("Cut from an {c}. Needs character level {}", t.data.skill_level(name))).size(14.0));
    } else if support {
        for v in t.data.versions(name) {
            ui.label(
                dim(if v.tier == 0 {
                    format!("{}: a lineage support, found as a drop{}", v.name, if t.modes.solo { "" } else { " or by trading" })
                } else {
                    format!("{}: Uncut Support Gem (Level {}), drops from area level {}{}", v.name, v.tier, v.area, if now.as_ref() == Some(&v) { ". Use this now" } else { "" })
                })
                .size(14.0),
            );
        }
    }
}
