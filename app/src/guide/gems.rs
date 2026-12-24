//! The Gems page.

use super::*;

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
    ui.spacing_mut().item_spacing.y = 6.0;
    // Next to its supports, or above them when the window is narrow.
    let side = ui.available_width() > 560.0;
    for r in t.gem_rows() {
        theme::panel(look().panel).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if side {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(210.0);
                        skill(ui, t, r, todo);
                    });
                    ui.vertical(|ui| supports(ui, t, r, todo));
                });
            } else {
                skill(ui, t, r, todo);
                supports(ui, t, r, todo);
            }
        });
    }
}

fn skill(ui: &mut Ui, t: &Tracker, r: &GemRow, todo: &mut Vec<Do>) {
    gem(ui, t, &r.skill, None, 16.0, todo);
    let need = t.data.skill_level(&r.skill);
    if need > t.level() {
        ui.label(dim(format!("From level {need}")).small());
    }
}

fn supports(ui: &mut Ui, t: &Tracker, r: &GemRow, todo: &mut Vec<Do>) {
    ui.horizontal_wrapped(|ui| {
        for z in r.supports(t.boss) {
            gem(ui, t, &r.skill, Some(z), 14.5, todo);
        }
    });
    let note = r.note(t.boss);
    if !note.is_empty() {
        ui.label(dim(note).small());
    }
}

fn gem(ui: &mut Ui, t: &Tracker, skill: &str, support: Option<&str>, size: f32, todo: &mut Vec<Do>) {
    let name = support.unwrap_or(skill);
    let info = t.data.gem(name);
    let has = t.has_gem(skill, support);
    let (title, below, soon) = if support.is_some() {
        match t.data.version_at(name, t.level()) {
            Some(v) if v.tier > 0 => (v.name, format!("Uncut level {}", v.tier), false),
            Some(v) => (v.name, "Lineage".into(), false),
            None => {
                let v = t.data.versions(name).swap_remove(0);
                (v.name, format!("Uncut level {}, area {}+", v.tier, v.area), true)
            }
        }
    } else {
        let tier = info.map_or(0, |g| g.tier);
        (name.to_owned(), if tier > 0 { format!("Uncut level {tier}") } else { String::new() }, t.data.skill_level(skill) > t.level())
    };
    let next = t.next_gem.as_ref().is_some_and(|(a, b)| a == skill && b.as_deref() == support);
    let ink = if soon { look().dim } else { look().ink };
    let mut job = LayoutJob::default();
    let font = |s| FontId::proportional(s);
    job.append(if has { "✓ " } else { "● " }, 0.0, egui::TextFormat::simple(font(size), theme::gem_colour(info.map_or("", |g| &g.colour))));
    job.append(&title, 0.0, egui::TextFormat::simple(FontId::new(size, theme::bold()), ink));
    if !below.is_empty() {
        job.append(&format!("\n{below}"), 0.0, egui::TextFormat::simple(font(13.0), look().dim));
    }
    let b = egui::Button::new(job)
        .fill(if next {
            look().now
        } else if soon {
            Color32::TRANSPARENT
        } else {
            look().raised
        })
        .stroke(if next { Stroke::new(1.5, NEXT) } else { Stroke::NONE })
        .wrap_mode(egui::TextWrapMode::Extend);
    let r = ui.add(b);
    if r.clicked() {
        todo.push(Do::Tick(gem_key(skill, support), !has));
    }
    r.on_hover_ui(|ui| gem_tip(ui, t, name));
}

pub(super) fn gem_tip(ui: &mut Ui, t: &Tracker, name: &str) {
    let note = t.build().gem_note(name);
    let why = note.map_or("", |n| &n.why);
    let Some(g) = t.data.gem(name) else { return tip(ui, name, "Not in the gem list", note.map_or(&[], |n| &n.lines), why) };
    let mut kind = if g.kind == GemKind::Support {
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
    let mut lines = vec![];
    if let Some(c) = t.data.cut_from(name) {
        lines.push(format!("Cut from an {c}. Needs character level {}", t.data.skill_level(name)));
    } else if g.kind == GemKind::Support {
        let now = t.data.version_at(name, t.level());
        for v in t.data.versions(name) {
            lines.push(if v.tier == 0 {
                format!("{}: a lineage support, found as a drop{}", v.name, if t.modes.solo { "" } else { " or by trading" })
            } else {
                format!("{}: Uncut Support Gem (Level {}), drops from area level {}{}", v.name, v.tier, v.area, if now.as_ref() == Some(&v) { ". Use this now" } else { "" })
            });
        }
    }
    match note {
        Some(n) if !n.lines.is_empty() => lines.extend(n.lines.iter().cloned()),
        _ if !g.text.is_empty() => lines.push(g.text.clone()),
        _ => {}
    }
    tip(ui, name, &kind, &lines, why);
}
