//! The Shopping list page: what the build still needs, with a search for each and what it costs.

use super::*;
use autobuild_core::gear::Gear;
use autobuild_core::pob::Item;
use autobuild_core::prices::{SITE, age};
pub(super) use autobuild_core::shopping::fits;
use autobuild_core::shopping::{self, Kind, Line};
use std::collections::BTreeMap;

/// What a list was made for: the build and its items, the item set, the level, what is worn, and the prices with their league.
type For = (String, Vec<Item>, usize, u8, BTreeMap<String, Gear>, (i64, String));

#[derive(Default)]
pub(super) struct Shopping {
    /// The list, which is only made again when something in it can have changed.
    made: Option<(For, Vec<Line>)>,
}

impl Shopping {
    pub(super) fn ui(&mut self, ui: &mut Ui, s: &State, todo: &mut Vec<Do>) {
        self.make(s);
        let all = self.made.as_ref().map_or(&[][..], |m| &m.1);
        let (done, open): (Vec<&Line>, Vec<&Line>) = all.iter().partition(|l| s.tracker.ticked(&l.key) == Some(true));
        title(ui, "Shopping list", "What your build still needs, the cheapest first. Search opens the trade site in your browser. The app buys nothing.");
        ui.label(dim(match s.source(None) {
            Some(from) => format!("Your gear: {from}. That does not show flasks, charms and jewels, so tick off the ones you have."),
            None => "There is no character saved in Path of Building, so this is everything the build uses. Tick off what you have.".into(),
        }));
        prices(ui, s);
        ui.spacing_mut().item_spacing.y = 6.0;
        if open.is_empty() {
            ui.label("Nothing is missing. You have everything this build uses.");
        }
        for l in open {
            row(ui, s, l, todo);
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
        let (t, p) = (&s.tracker, &s.prices.list);
        let (b, set, worn) = (t.build(), t.using()[1], s.wears());
        let same =
            |f: &For| f.0 == b.id && f.1 == b.items && (f.2, f.3) == (set, t.level()) && f.4.iter().map(|(k, g)| (k.as_str(), g)).eq(worn.iter().map(|(k, g)| (*k, *g))) && (f.5.0, &f.5.1) == (p.at, &s.settings.league);
        if self.made.as_ref().is_some_and(|m| same(&m.0)) {
            return;
        }
        let list = shopping::needs(t, &worn, Some(p).filter(|p| p.are_for(&s.settings.league)));
        let worn = worn.into_iter().map(|(k, g)| (k.to_owned(), g.clone())).collect();
        self.made = Some(((b.id.clone(), b.items.clone(), set, t.level(), worn, (p.at, s.settings.league.clone())), list));
    }
}

/// Where the prices are from and how old they are, or why there are none.
fn prices(ui: &mut Ui, s: &State) {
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
    });
}
