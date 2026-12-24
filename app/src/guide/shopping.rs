//! The Shopping list page: what the build still needs, with a search for each and what it costs. It opens from a row on the Gear page.

use super::*;
use autobuild_core::gear::Gear;
use autobuild_core::pob::Item;
use autobuild_core::prices::{MOVED, SITE, age};
pub(super) use autobuild_core::shopping::fits;
use autobuild_core::shopping::{self, Kind, Line};
use std::collections::BTreeMap;

/// What a list was made for: the build and its items, the item set, the level, what is worn, and when the prices and the ones before are from, with their league.
type For = (String, Vec<Item>, usize, u8, BTreeMap<String, Gear>, (i64, Option<i64>, String));

#[derive(Default)]
pub(super) struct Shopping {
    /// The list, which is only made again when something in it can have changed.
    made: Option<(For, Vec<Line>)>,
}

impl Shopping {
    /// The row on the Gear page that opens the list, unless there can be none.
    pub(super) fn row(&mut self, ui: &mut Ui, s: &State, todo: &mut Vec<Do>) {
        if !fits(&s.tracker) {
            return;
        }
        let (_, mut open) = self.list(s);
        open.retain(|l| !l.idea);
        let left = match open.len() {
            0 => "You have everything this build uses".into(),
            1 => "1 thing left".into(),
            n => format!("{n} things left"),
        };
        let below = match open.first().filter(|l| l.price.is_some()) {
            Some(l) => format!("{left}, the cheapest is {}", l.name),
            None => left,
        };
        pictured(ui, Pic::Symbol("shopping"), (look().panel, false), "Shopping list", &below, Room { lines: 2, right: 74.0 }, |ui| {
            if ui.button("Open").clicked() {
                todo.push(Do::Open(Page::Shopping));
            }
        });
    }
    /// What is ticked off, and what is still open.
    fn list(&mut self, s: &State) -> (Vec<&Line>, Vec<&Line>) {
        self.make(s);
        self.made.iter().flat_map(|m| &m.1).partition(|l| s.tracker.ticked(&l.key) == Some(true))
    }

    pub(super) fn ui(&mut self, ui: &mut Ui, s: &State, todo: &mut Vec<Do>) {
        let (done, open) = self.list(s);
        let (ideas, open): (Vec<_>, Vec<_>) = open.into_iter().partition(|l| l.idea);
        title(ui, "Shopping list", "What your build still needs, the cheapest first. Search opens the trade site in your browser.");
        const REST: &str = "Tick off flasks, charms and jewels yourself.";
        ui.label(dim(match s.source(None) {
            Some(from) => format!("Your gear: {from}. {REST}"),
            None if !s.wears().is_empty() => format!("Your gear: only what you copied while wearing it. {REST}"),
            None => "With no character saved in Path of Building, this is everything the build uses. Tick off what you have.".into(),
        }));
        let all = || open.iter().chain(&ideas);
        prices(ui, s, all().any(|l| l.price.is_some()).then(|| all().any(|l| l.moved.is_some())));
        ui.spacing_mut().item_spacing.y = 6.0;
        if open.is_empty() {
            ui.label("Nothing is missing. You have everything this build uses.");
        }
        for l in open {
            row(ui, s, l, todo);
        }
        if !ideas.is_empty() {
            ui.add_space(6.0);
            ui.label(head("Ideas for later", 17.0));
            ui.label(dim("The build works without these."));
            for l in ideas {
                row(ui, s, l, todo);
            }
        }
        if !done.is_empty() {
            ui.add_space(6.0);
            egui::CollapsingHeader::new(format!("Ticked off ({})", done.len())).id_salt("ticked off").show(ui, |ui| {
                for l in done {
                    theme::entry(ui, look().panel, picture(l), &l.name, &l.about, |ui| {
                        if ui.button("Put back").clicked() {
                            todo.push(Do::Tick(l.key.clone(), false));
                        }
                    });
                }
            });
        }
    }

    fn make(&mut self, s: &State) {
        let (t, p, before) = (&s.tracker, &s.prices.list, s.prices.before.as_ref());
        let ages = (p.at, before.map(|b| b.at));
        let (b, set, worn) = (t.build(), t.using()[1], s.wears());
        let same = |f: &For| {
            f.0 == b.id && f.1 == b.items && (f.2, f.3) == (set, t.level()) && f.4.iter().map(|(k, g)| (k.as_str(), g)).eq(worn.iter().map(|(k, g)| (*k, *g))) && (f.5.0, f.5.1) == ages && f.5.2 == s.settings.league
        };
        if self.made.as_ref().is_some_and(|m| same(&m.0)) {
            return;
        }
        let list = shopping::needs(t, &worn, Some(p).filter(|p| p.are_for(&s.settings.league)), before);
        let worn = worn.into_iter().map(|(k, g)| (k.to_owned(), g.clone())).collect();
        self.made = Some(((b.id.clone(), b.items.clone(), set, t.level(), worn, (ages.0, ages.1, s.settings.league.clone())), list));
    }
}

/// Where the prices are from, how old they are and what they are compared with, or why there are none. `moved` is whether any price
/// on the page did, and None when nothing on it has a price.
fn prices(ui: &mut Ui, s: &State, moved: Option<bool>) {
    let (p, now) = (&s.prices.list, time::now());
    if p.is_empty() {
        ui.label(dim("No prices are loaded, so the list is not in their order."));
    } else if !p.are_for(&s.settings.league) {
        ui.label(dim(format!("There are no prices for {}, the league you search in.", s.settings.league)));
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.label(dim(format!("Prices for {}, {}, from", p.league, age(p.at, now))));
            ui.hyperlink_to("poe.ninja", SITE);
        });
        if let Some((days, moved)) = s.prices.before.as_ref().and_then(|b| p.days_since(b)).zip(moved) {
            let since = if days == 1 { "since yesterday".into() } else { format!("in the last {days} days") };
            ui.label(dim(if moved { format!("Cheaper and dearer show changes of {MOVED}% or more {since}.") } else { format!("No price here changed by {MOVED}% or more {since}.") }));
        }
        if p.old(now) {
            ui.label(RichText::new("These prices are old, so things may cost more or less now.").color(BAD));
        }
    }
}

fn picture(l: &Line) -> Pic<'static> {
    Pic::Item(pictures::item_symbol(&l.item).unwrap_or("gear"), l.kind == Kind::Unique)
}

fn row(ui: &mut Ui, s: &State, l: &Line, todo: &mut Vec<Do>) {
    let below = match l.few {
        Some(n) => format!("{}, only {n} for sale", l.about),
        None => l.about.clone(),
    };
    // A narrow window has no room for it next to the price.
    let moved = l.moved.map(|p| format!("{}% {}", p.abs(), if p < 0 { "cheaper" } else { "dearer" }));
    let (moved, below) = match moved {
        Some(m) if theme::stacked(ui) => (None, format!("{m}. {below}")),
        m => (m, below),
    };
    theme::entry(ui, look().panel, picture(l), &l.name, &below, |ui| {
        if ui.button("Have it").clicked() {
            todo.push(Do::Tick(l.key.clone(), true));
        }
        if ui.button("Search").on_hover_text(format!("Searches for {}", l.search.words())).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(l.search.link(&s.settings.league)));
        }
        match l.price {
            Some(price) => ui.label(RichText::new(s.prices.list.say(price)).color(theme::GOLD)),
            None => ui.label(dim("No price").size(14.0)),
        };
        if let Some(m) = moved {
            ui.label(dim(m).size(14.0));
        }
    });
}
