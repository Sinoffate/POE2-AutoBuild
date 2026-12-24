//! What the app says about an item that was copied in the game.

use super::own_notes;
use crate::damage::Damage;
use crate::guide::copied;
use crate::state::State;
use crate::theme::{self, BAD, card, dim, head, look};
use crate::worth;
use autobuild_core::damage::{Effect, percent};
use autobuild_core::data::GameData;
use autobuild_core::gear::{Report, Verdict, slot_name};
use autobuild_core::rotation::{From, MOST_USES, Part, Setting, words};
use autobuild_core::waystone::{Waystone, Waystones};
use eframe::egui::{self, DragValue, RichText, Ui};

/// What Path of Building works out for the item. `bars` shows the size of each change.
fn damage(ui: &mut Ui, d: Option<&Damage>, bars: bool) {
    match d {
        Some(Damage::Known(all, c)) => {
            let bars = bars.then(|| scale(all));
            for (i, e) in all.iter().enumerate() {
                let colour = e.good.map_or(look().ink, |good| if good { theme::TEAL } else { BAD });
                let text = RichText::new(&e.text).size(16.0).color(colour);
                let line = theme::change(ui, bars.map(|most| e.change.map(|p| p / most)), text);
                if i == 0 && !c.round.parts.is_empty() {
                    line.on_hover_ui(|ui| {
                        ui.label(dim(c.plan.from.told()).size(14.0));
                        for p in &c.round.parts {
                            ui.label(format!("{} × {}: {}", p.uses, p.name, part(p)));
                        }
                        let kits = [(c.plan.flasks, "Flasks in use".to_owned()), (c.plan.charms, "Charms in use".to_owned())].into_iter().filter(|k| k.0).map(|k| k.1);
                        let all: Vec<_> = kits.chain(c.plan.conditions.iter().map(|(k, v)| condition(k, *v))).collect();
                        if !all.is_empty() {
                            ui.label(dim(format!("Also counted: {}", all.join(", "))).size(14.0));
                        }
                    });
                }
            }
            let now = &GameData::get().source.patch;
            if now != engine::PATCH {
                ui.label(dim(format!("Worked out with the passives and skills of patch {}. The game is at {now}, so what it changed does not count yet.", engine::PATCH)).size(14.0));
            }
        }
        Some(Damage::Working) => drop(ui.label(dim("Working out damage and defences").size(14.0))),
        Some(Damage::Unknown(why)) => drop(ui.label(dim(why).size(14.0))),
        None => {}
    }
}

/// The change in percent that fills a bar: the largest one, or all of it. Small ones only are not drawn as if they were large.
pub fn scale(all: &[Effect]) -> f32 {
    const LEAST: f32 = 20.0;
    all.iter().filter_map(|e| e.change).filter(|p| p.is_finite()).fold(LEAST, |most, p| most.max(p.abs())).min(100.0)
}

/// A skill's part of the damage and what the item does to it.
fn part(p: &Part) -> String {
    match (p.out, p.change) {
        (Some(out), _) => out.told().to_owned(),
        (_, None) => "does no damage itself".into(),
        (_, Some(change)) if change.abs() < 0.5 => format!("{:.0}% of the damage, no change", p.share * 100.0),
        (_, Some(change)) => format!("{:.0}% of the damage, {}", p.share * 100.0, percent(change)),
    }
}

fn condition(name: &str, v: Setting) -> String {
    match v {
        Setting::On(_) => words(name),
        Setting::Count(n) => format!("{}: {n}", words(name)),
    }
}

/// What the damage of the copied item counts, and the switches for that.
fn counted(ui: &mut Ui, s: &mut State) {
    let Some(c) = s.items.counted.as_ref().filter(|_| matches!(s.items.damage, Some(Damage::Known(..) | Damage::Working))) else { return };
    let plan = s.plan();
    let b = s.tracker.build();
    let old = s.settings.rotations.get(&b.id).cloned().unwrap_or_default();
    let mut new = old.clone();
    egui::CollapsingHeader::new("What counts for damage").id_salt("counts").show(ui, |ui| {
        ui.label(dim(plan.from.told()).size(14.0));
        if b.guide.is_some() {
            ui.horizontal(|ui| {
                ui.radio_value(&mut new.maps, false, "Bosses");
                ui.radio_value(&mut new.maps, true, "Maps");
            });
        }
        ui.label("Uses in one round");
        let mut uses: Vec<(String, u8)> = if plan.from == From::Full { plan.skills.iter().cloned().map(|s| (s.0, 1)).collect() } else { plan.skills.clone() };
        for g in &b.gems {
            if !uses.iter().any(|u| u.0 == g.skill) {
                uses.push((g.skill.clone(), 0));
            }
        }
        let mut changed = false;
        egui::Grid::new("uses").num_columns(3).show(ui, |ui| {
            for (name, n) in &mut uses {
                let r = ui.add(DragValue::new(n).range(0..=MOST_USES).speed(0.05).update_while_editing(false));
                changed |= r.labelled_by(ui.label(name.as_str()).id).changed();
                // The numbers of another choice say nothing about this one.
                let known = c.round.parts.iter().find(|p| c.plan == plan && p.name == *name);
                ui.label(dim(known.map(part).unwrap_or_default()).size(14.0));
                ui.end_row();
            }
        });
        if changed {
            *new.own() = Some(uses);
        }
        if new.own().is_some() && ui.button("Go by the build again").clicked() {
            *new.own() = None;
        }
        let mut on = !new.no_flasks;
        if ui.checkbox(&mut on, "Flasks in use").changed() {
            new.no_flasks = !on;
        }
        let Some(f) = &b.fight else { return };
        if f.charms {
            let mut on = !new.no_charms;
            if ui.checkbox(&mut on, "Charms in use").changed() {
                new.no_charms = !on;
            }
        }
        if !f.conditions.is_empty() {
            ui.add_space(6.0);
            ui.label("True in the fight, as the build has it");
        }
        for (k, v) in &f.conditions {
            let mut on = !new.off.contains(k);
            if ui.checkbox(&mut on, condition(k, *v)).changed() {
                if on {
                    new.off.remove(k)
                } else {
                    new.off.insert(k.clone())
                };
            }
        }
    });
    if new != old {
        s.set_rotation(new);
    }
}

/// What an item gives and takes, at most `most` lines of each, with bars for how much of the better item's value that is.
fn changes(ui: &mut Ui, r: &Report, most: usize, bars: bool) {
    for n in &r.needs {
        ui.label(RichText::new(format!("Needs {n}")).color(BAD).size(15.0));
    }
    let alone = r.worn.is_none();
    for (list, name, colour) in [(&r.gains, if alone { "It has" } else { "You gain" }, theme::TEAL), (&r.losses, "You lose", BAD)] {
        if list.is_empty() {
            continue;
        }
        ui.label(dim(name).size(14.0));
        for c in list.iter().take(most) {
            let text = RichText::new(&c.text).size(15.0).color(if c.wanted { colour } else { look().dim });
            theme::change(ui, (bars && !alone).then_some(c.part), text);
        }
        if list.len() > most {
            ui.label(dim(format!("and {} more", list.len() - most)).size(14.0));
        }
    }
    for n in &r.notes {
        ui.label(dim(n).size(14.0));
    }
}

/// What is dangerous about a waystone, at most `most` lines of each kind.
pub fn waystone(ui: &mut Ui, w: &Waystone, most: usize) {
    if w.unidentified || w.mods == 0 {
        return;
    }
    for (line, why) in w.dangers.iter().take(most) {
        ui.label(RichText::new(line).size(15.0).color(BAD));
        ui.label(dim(format!("{}.", why.join(". "))).size(14.0));
    }
    if w.dangers.len() > most {
        ui.label(dim(format!("and {} more", w.dangers.len() - most)).size(14.0));
    }
    for (list, name) in [(&w.unknown, "The app does not know"), (&w.unsure, "Your build does not show how bad these are")] {
        if list.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.label(dim(name).size(14.0));
        for line in list.iter().take(most) {
            ui.label(RichText::new(line).size(15.0));
        }
        if list.len() > most {
            ui.label(dim(format!("and {} more", list.len() - most)).size(14.0));
        }
    }
    ui.add_space(6.0);
    ui.label(dim(w.basis()).size(14.0));
}

/// The item that was copied last.
pub(super) fn compared(ui: &mut Ui, s: &mut State) {
    if let Some(c) = &s.items.copied {
        return copied::large(ui, s, c);
    }
    if let Some(w) = &s.items.waystone {
        card(ui, |ui| {
            ui.label(head(w.title(), 17.0));
            ui.label(dim(&w.name));
            waystone(ui, w, 12);
            let known = Waystones::get();
            if known.patch != s.tracker.data.source.patch {
                ui.label(dim(format!("The modifiers were checked for patch {}, and the game is at {} now.", known.patch, s.tracker.data.source.patch)).size(14.0));
            }
        });
        return;
    }
    let Some(r) = s.items.compared.clone() else {
        card(ui, |ui| {
            ui.label(head("Compare an item", 17.0));
            ui.label(dim(if s.settings.no_compare {
                "Comparing items you copy in the game is switched off in Settings. Copy one, then press Ctrl+V here."
            } else if s.overlay.no_keys {
                "This desktop does not let the app see Ctrl+C in the game. Copy an item there, then press Ctrl+V here."
            } else {
                "Point at an item in the game and press Ctrl+C. The answer shows next to it, with the overlay on or off, and here with every detail. For a waystone it names the modifiers that are dangerous for you, and for a tablet those that make the map harder or do less than they seem to. For a gem it says whether your build uses it and if it is better than yours."
            }));
            if !s.settings.modes.solo && !s.settings.no_compare {
                ui.label(dim("On currency, a rune or anything else in a stack, the same key says what it is worth, in every language of the game."));
            }
        });
        return;
    };
    let mut wear = None;
    card(ui, |ui| {
        ui.label(head(r.title(), 17.0));
        let with = r.worn.as_ref().map(|w| format!(", compared with {w}")).unwrap_or_default();
        ui.label(dim(format!("{}, {}{with}", r.gear.name, r.gear.base)));
        if let Some(from) = r.worn.as_ref().and_then(|_| s.source(Some(&r.slot))) {
            ui.label(dim(format!("{}: {from}", slot_name(&r.slot))).size(14.0));
        }
        own_notes(ui, &s.own.notes.for_slots(&r.slots));
        let bars = !s.settings.no_bars;
        damage(ui, s.items.damage.as_ref(), bars);
        counted(ui, s);
        changes(ui, &r, 12, bars);
        if r.verdict != Verdict::Wearing && !r.slots.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("I wear this:");
                for slot in &r.slots {
                    if ui.button(slot_name(slot)).clicked() {
                        wear = Some(slot.clone());
                    }
                }
            });
        }
        if !s.settings.modes.solo && worth::button(ui, &r, s.worth_key()) {
            s.see_similar();
        }
        if r.verdict == Verdict::NotCompared {
            return;
        }
        ui.label(
            dim(match s.items.damage {
                Some(Damage::Known(..)) => "Damage and defences are worked out by Path of Building, going by your save. The advice weighs damage together with the modifiers your build asks for.",
                _ => "This goes by the modifiers your build asks for. It is not a damage calculation.",
            })
            .size(14.0),
        );
    });
    if let Some(slot) = wear {
        s.wear(&slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_share_a_scale_that_keeps_small_changes_small() {
        let of = |all: &[Option<f32>]| scale(&all.iter().map(|&change| Effect { change, ..Effect::plain("") }).collect::<Vec<_>>());
        assert_eq!(of(&[Some(3.0), Some(-4.0), None]), 20.0);
        assert_eq!(of(&[Some(15.0), Some(-45.0), Some(f32::INFINITY)]), 45.0);
        assert_eq!(of(&[Some(300.0)]), 100.0);
    }
}
