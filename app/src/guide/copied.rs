//! What the app says about something copied in the game that is not worn, on the card in the game and on the Gear page.

use super::*;
use autobuild_core::gem_check::{Answer, CopiedGem, Than};
use autobuild_core::stack::Stack;
use autobuild_core::tablet::{Tablet, Tablets};
use autobuild_core::waystone::{Waystone, Waystones};

#[derive(Clone, Debug, PartialEq)]
pub enum Copied {
    /// Currency, a rune or something else that comes in stacks.
    Stack(Stack),
    Gem(CopiedGem),
    Tablet(Tablet),
    /// With what is dangerous about it.
    Waystone(Waystone),
}

/// The card in the game.
pub fn small(ui: &mut Ui, s: &State, c: &Copied) {
    match c {
        Copied::Stack(k) => {
            ui.label(RichText::new(name(k)).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            stack(ui, s, k);
        }
        Copied::Gem(g) => {
            ui.label(RichText::new(&g.name).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            gem(ui, &g.answer(&s.tracker, time::minutes_since));
        }
        Copied::Tablet(t) => {
            ui.label(RichText::new(&t.name).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            tablet(ui, t, 3);
        }
        Copied::Waystone(w) => {
            ui.label(RichText::new(&w.name).size(13.0).color(Color32::from_rgb(0x9f, 0xd4, 0xfa)));
            ui.label(head(w.title(), 17.0));
            waystone(ui, w, 4);
        }
    }
}
/// The same on the Gear page.
pub fn large(ui: &mut Ui, s: &State, c: &Copied) {
    card(ui, |ui| {
        whole(ui, s, c);
        friends::ui(ui, s);
    });
}
fn whole(ui: &mut Ui, s: &State, c: &Copied) {
    match c {
        Copied::Stack(k) => {
            ui.label(dim(name(k)));
            stack(ui, s, k);
        }
        Copied::Gem(g) => {
            ui.horizontal(|ui| {
                if let Some(known) = s.tracker.data.gem(&g.name) {
                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    pictures::of(ui.ctx()).draw(ui.painter(), Pic::Gem(known), r.center(), 26.0, false);
                }
                ui.label(dim(&g.name));
            });
            gem(ui, &g.answer(&s.tracker, time::minutes_since));
        }
        Copied::Tablet(t) => {
            ui.label(dim(&t.name));
            tablet(ui, t, 12);
            checked(ui, s, &Tablets::get().patch);
        }
        Copied::Waystone(w) => {
            ui.label(head(w.title(), 17.0));
            ui.label(dim(&w.name));
            waystone(ui, w, 12);
            checked(ui, s, &Waystones::get().patch);
        }
    }
}
/// Says so when the modifiers were checked for another patch than the game's.
fn checked(ui: &mut Ui, s: &State, known: &str) {
    let now = &s.tracker.data.source.patch;
    if known != now {
        ui.label(dim(format!("The modifiers were checked for patch {known}, and the game is at {now} now.")).size(14.0));
    }
}

/// Worked out for each drawing too, so that a new save or another build counts at once.
fn gem(ui: &mut Ui, a: &Answer) {
    let title = head(&a.title, 17.0);
    ui.label(match a.than {
        Than::Better if a.used == Some(true) => title.color(theme::LIVE),
        Than::Worse if a.used == Some(true) => title.color(BAD),
        _ => title,
    });
    for l in &a.lines {
        ui.label(dim(l).size(14.0));
    }
}

/// What to know about a tablet, with at most `most` lines of each kind.
fn tablet(ui: &mut Ui, t: &Tablet, most: usize) {
    ui.label(head(t.title(), 17.0));
    for l in [Some(t.line()), t.about.clone()].into_iter().flatten().filter(|l| !l.is_empty()) {
        ui.label(dim(l).size(14.0));
    }
    let more = |ui: &mut Ui, all: usize| {
        if all > most {
            ui.label(dim(format!("and {} more", all - most)).size(14.0));
        }
    };
    for (line, why) in t.less.iter().take(most) {
        ui.label(RichText::new(line).size(15.0));
        ui.label(dim(why).size(14.0));
    }
    more(ui, t.less.len());
    for (list, name) in [(&t.harder, "Makes the map harder"), (&t.unknown, "The app does not know")] {
        if list.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.label(dim(name).size(14.0));
        for line in list.iter().take(most) {
            ui.label(RichText::new(line).size(15.0));
        }
        more(ui, list.len());
    }
}

/// What is dangerous about a waystone, at most `most` lines of each kind.
fn waystone(ui: &mut Ui, w: &Waystone, most: usize) {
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

fn name(k: &Stack) -> String {
    if k.count > 1 { format!("{} × {}", k.count, k.name) } else { k.name.clone() }
}
/// Worked out for each drawing, so that new prices and another league count at once.
fn stack(ui: &mut Ui, s: &State, k: &Stack) {
    let w = k.worth(&s.prices.list, &s.settings.league, time::now());
    ui.label(head(w.title, 17.0));
    for l in w.lines {
        ui.label(dim(l).size(14.0));
    }
    if w.old {
        ui.label(RichText::new("This price is old.").size(14.0).color(BAD));
    }
}
