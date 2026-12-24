//! How to make an item yourself, on its page: what to start from, what to aim for, and the steps.

use crate::theme::{BAD, STAT, card, dim, head};
use autobuild_core::crafting::{Crafting, Plan, plan};
use autobuild_core::items::Base;
use autobuild_core::pob::Item;
use eframe::egui::{self, RichText, Ui};

/// The steps for one item. They are worked out again only when the character's level changes.
#[derive(Default)]
pub struct Craft {
    made: Option<(Option<u8>, Option<Plan>)>,
}

impl Craft {
    /// `patch` is the one the game data is for. In solo self-found nothing offers to buy one.
    /// `lacks` says what the character does not have for a base.
    /// Says whether the player wants to look for one to buy instead.
    pub fn ui(&mut self, ui: &mut Ui, item: &Item, level: Option<u8>, patch: &str, solo: bool, lacks: impl Fn(&Base) -> Option<String>) -> bool {
        if self.made.as_ref().is_none_or(|m| m.0 != level) {
            self.made = Some((level, plan(item, level)));
        }
        let plan = self.made.as_ref().and_then(|m| m.1.as_ref());
        card(ui, |ui| {
            ui.label(head("Craft it yourself", 17.0));
            match plan {
                Some(p) => steps(ui, p, level, patch, solo, lacks),
                None => {
                    ui.label(dim(match (item.unique, solo) {
                        (true, true) => "A unique cannot be crafted. It has to drop.",
                        (true, false) => "A unique cannot be crafted. Search the market for it.",
                        (false, true) => "The app knows no way to craft this one.",
                        (false, false) => "The app knows no way to craft this one. Search the market for it.",
                    }));
                    false
                }
            }
        })
    }
}

fn steps(ui: &mut Ui, p: &Plan, level: Option<u8>, patch: &str, solo: bool, lacks: impl Fn(&Base) -> Option<String>) -> bool {
    let c = Crafting::get();
    ui.label(dim(match level {
        Some(l) => format!("What you can make at level {l}. Not tried in the game yet."),
        None => "For the endgame, because the app does not know your level yet.".to_owned(),
    }));
    if c.patch != patch {
        ui.label(dim(format!("Checked for patch {}. The game is at {patch} now, so some of it can be out of date.", c.patch)));
    }
    ui.label(head("Aim for", 15.0));
    for w in &p.wants {
        ui.label(RichText::new(w.text()).color(STAT));
    }
    if let Some(s) = &p.special {
        ui.label(RichText::new(&s.gives).color(STAT));
        ui.label(dim(format!("The last one comes only from {}.", s.from)).size(14.0));
    }
    ui.label(dim("These are the best your level allows. Lower numbers count too.").size(14.0));
    ui.add_space(4.0);
    ui.label(head("Steps", 15.0));
    let base = if p.any { format!("any {} you can wear", p.base.kind.to_lowercase()) } else { p.base.name.clone() };
    let can_wear = level.is_none_or(|l| p.base.level <= l);
    let level = if p.item_level > 1 { format!(" For the best of these, its item level has to be {} or more.", p.item_level) } else { String::new() };
    let later = if can_wear { String::new() } else { format!(" You can wear it from level {}.", p.base.level) };
    step(ui, 1, "Find the base", &format!("Take a normal one, without modifiers: {base}.{later}{level}"));
    if !p.any {
        let needs: Vec<String> = p.base.needs.iter().zip(["Strength", "Dexterity", "Intelligence"]).filter(|n| *n.0 > 0).map(|(n, name)| format!("{n} {name}")).collect();
        if !needs.is_empty() {
            ui.indent("needs", |ui| {
                ui.label(format!("It needs {}.", needs.join(" and ")));
                if let Some(t) = lacks(p.base) {
                    ui.label(RichText::new(t).color(BAD));
                }
            });
        }
    }
    for (i, s) in p.steps.iter().enumerate() {
        step(ui, i + 2, &s.uses[0], &s.text);
    }
    ui.add_space(4.0);
    ui.label(head(if solo { "Stop when" } else { "Stop and buy one when" }, 15.0));
    ui.label(&p.method.stop);
    let buy = !solo && ui.button("Look for one to buy").clicked();
    if !p.further.is_empty() {
        egui::CollapsingHeader::new("Going further").id_salt("further").show(ui, |ui| further(ui, p));
    }
    egui::CollapsingHeader::new("Details").id_salt("craft").show(ui, |ui| details(ui, p));
    buy
}

fn step(ui: &mut Ui, number: usize, name: &str, text: &str) {
    ui.label(head(format!("{number}.  {name}"), 15.0));
    ui.indent(number, |ui| ui.label(text));
}

/// What can be done with an item that is nearly done.
fn further(ui: &mut Ui, p: &Plan) {
    ui.label(dim("None of this is needed. Each can also spoil a good item, except for filling the sockets.").size(14.0));
    for f in &p.further {
        ui.label(head(format!("{}: {}", f.name, f.uses[0]), 15.0));
        ui.indent(&f.name, |ui| {
            ui.label(&f.text);
            if f.sockets && !p.runes.is_empty() {
                ui.label("These have something your build asks for:");
                for (name, gives) in &p.runes {
                    ui.label(RichText::new(format!("{name}: {gives}")).color(STAT));
                }
            }
        });
    }
}

fn details(ui: &mut Ui, p: &Plan) {
    let c = Crafting::get();
    let small = |ui: &mut Ui, t: String| drop(ui.label(dim(t).size(14.0)));
    ui.label(head("The modifiers", 15.0));
    for w in &p.wants {
        let place = if w.modifier.suffix { "suffix" } else { "prefix" };
        let best = if w.tier > 1 { format!(" The best tier needs item level {}.", w.best) } else { String::new() };
        let bone = if w.desecrated() { " Only by desecrating." } else { "" };
        small(ui, format!("{}: {place}, tier {} of {}, from item level {}.{best}{bone}", w.text(), w.tier, w.of, w.modifier.level));
    }
    if let Some(s) = &p.special {
        small(ui, format!("{}: {}, only from {}, from item level {}.", s.gives, if s.suffix { "suffix" } else { "prefix" }, s.from, s.level));
    }
    if !p.left_out.is_empty() {
        ui.label(head("Not in the list", 15.0));
        for (line, why) in &p.left_out {
            small(ui, format!("{line}: {why}."));
        }
    }
    ui.label(head("What each one does", 15.0));
    for u in p.steps.iter().flat_map(|s| &s.uses).chain(p.further.iter().flat_map(|f| &f.uses)) {
        if let Some(x) = c.currency(u) {
            small(ui, format!("{u}: {}", x.does));
        }
    }
    ui.label(head("Not certain", 15.0));
    for u in &c.unverified {
        small(ui, u.clone());
    }
    small(ui, format!("Checked for patch {} on {}, with:", c.patch, c.checked));
    for s in &c.sources {
        ui.hyperlink_to(RichText::new(s.trim_start_matches("https://")).size(14.0), s);
    }
}
