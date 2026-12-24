//! The What to improve page: what would help the character most, tried out one change at a time.

use super::*;
use crate::state::Going;
use autobuild_core::improve::{Area, Found};

pub(super) fn improve(ui: &mut Ui, s: &mut State) {
    s.check_improve();
    title(ui, "What to improve next", "Tries one change at a time on your character, and puts the ones that help most on top.");
    if let Some(why) = s.cannot_improve() {
        ui.label(why);
        return;
    }
    if let Some((age, old)) = s.save_age() {
        ui.label(RichText::new(age).color(if old { BAD } else { look().dim }));
    }
    let i = &s.improve;
    let mut press = None;
    ui.horizontal_wrapped(|ui| {
        if i.going == Going::Yes {
            if ui.button("Stop").clicked() {
                press = Some(false);
            }
            ui.spinner();
            ui.label(if i.tried == 0 { "Loading your character. This takes a few seconds.".into() } else { format!("Tried {} of {}", i.tried, i.all) });
        } else {
            if ui.button(if i.going == Going::No { "Find what to improve" } else { "Try again" }).clicked() {
                press = Some(true);
            }
            if i.going == Going::Stopped {
                ui.label(dim(format!("Stopped after {} of {}.", i.tried, i.all)));
            }
        }
    });
    if i.going == Going::No {
        ui.label(dim("It looks at the gear, gem levels, supports and next passives of your build. This takes a minute or two and runs beside the game. You can stop it at any time."));
    }
    if let Some(why) = &i.wrong {
        ui.label(RichText::new(why).color(BAD));
    }
    if !i.gaps.is_empty() {
        ui.add_space(6.0);
        ui.label(head("Fix these first", 17.0));
        for g in &i.gaps {
            card(ui, |ui| {
                ui.label(head(&g.title, 15.5));
                ui.label(dim(&g.detail));
            });
        }
    }
    let (helps, rest): (Vec<_>, Vec<_>) = i.found.iter().partition(|f| f.helps());
    if !helps.is_empty() {
        ui.add_space(6.0);
        ui.label(head("What helps most", 17.0));
        ui.label(dim("In the order of damage and the hits you survive, added up.").size(14.0));
        for (n, f) in helps.iter().enumerate() {
            card(ui, |ui| found(ui, n + 1, f));
        }
    } else if i.going == Going::Done && i.wrong.is_none() {
        ui.label("None of the changes helps by 2% or more.");
    }
    if !rest.is_empty() {
        ui.add_space(6.0);
        ui.label(head("Little or no gain", 17.0));
        ui.horizontal_wrapped(|ui| {
            for f in rest {
                ui.label(dim(format!("{}: {}", area(f.area), f.title))).on_hover_ui(|ui| details(ui, f));
                ui.add_space(8.0);
            }
        });
    }
    if !i.unknown.is_empty() {
        ui.add_space(6.0);
        ui.label(head("Not worked out", 17.0));
        i.unknown.iter().for_each(|l| _ = ui.label(dim(l)));
    }
    if i.going != Going::No {
        ui.add_space(6.0);
        ui.label(dim("Flasks, charms, jewels, runes and the ascendancy are not tried. Check yourself whether you have the attributes for an item or gem.").size(14.0));
    }
    match press {
        Some(true) => s.improve(),
        Some(false) => s.improve.stop(),
        None => {}
    }
}

fn area(a: Area) -> &'static str {
    match a {
        Area::Gear => "Gear",
        Area::Gems => "Gem",
        Area::Passives => "Passive",
    }
}
fn found(ui: &mut Ui, n: usize, f: &Found) {
    ui.horizontal_wrapped(|ui| {
        ui.label(head(n.to_string(), 15.5).color(NEXT));
        ui.label(head(&f.title, 15.5));
        ui.label(dim(area(f.area)).size(14.0));
    });
    details(ui, f);
}
/// What it changes, what to do for it, and what that is compared with.
fn details(ui: &mut Ui, f: &Found) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for e in &f.effects {
            ui.label(RichText::new(&e.text).color(e.good.map_or(look().dim, |good| if good { theme::TEAL } else { BAD })));
        }
    });
    ui.label(&f.act);
    ui.label(dim(&f.against).size(14.0));
}
