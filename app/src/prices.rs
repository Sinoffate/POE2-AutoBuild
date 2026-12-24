//! What things cost: loading the project's one file of prices, and showing it on the gear page.
//! The last file is kept on this computer, so prices also show offline, with their age.

use crate::net::{self, Failed};
use crate::state::{Msg, Post, State};
use crate::theme::{self, BAD, card, dim, head, look};
use crate::time;
use crate::update::{Ask, Updates};
use autobuild_core::pob::Item;
use autobuild_core::prices::{self, BEFORE, Found, PRICES, Prices, SITE, age, day};
use eframe::egui::{self, FontId, RichText, TextEdit, Ui, text::LayoutJob};
use std::fs;
use std::path::Path;

const FILE: &str = "prices.json";
/// New prices come every six hours, so ones that are newer than this are not asked for again by themselves.
const FRESH: i64 = 3 * 60 * 60;
/// How many things a search shows.
const MOST: usize = 8;

/// What came back.
pub enum Got {
    /// The ones saved last time.
    Saved(Prices),
    Now(Result<Prices, String>),
    /// The saved ones are still new.
    Fresh,
    /// Older ones, to compare with.
    Before(Prices),
}

#[derive(Default)]
pub struct Shown {
    pub list: Prices,
    /// An answer is still to come.
    busy: bool,
    wrong: Option<String>,
    text: String,
    /// What the text finds, and the age of the prices it was looked up in.
    found: Vec<Found>,
    found_in: i64,
    /// Older prices, to compare with. They are only loaded for the shopping list.
    pub before: Option<Prices>,
    /// The prices that older ones were last asked for.
    asked_for: Option<i64>,
}
impl Shown {
    pub fn start() -> Self {
        Self { busy: true, ..Default::default() }
    }
    pub fn got(&mut self, got: Got) {
        match got {
            Got::Saved(p) => self.list = p,
            Got::Now(Ok(p)) => (self.list, self.busy, self.wrong) = (p, false, None),
            Got::Now(Err(e)) => (self.busy, self.wrong) = (false, Some(e)),
            Got::Fresh => (self.busy, self.wrong) = (false, None),
            Got::Before(p) => self.before = Some(p),
        }
    }
    #[cfg(test)]
    pub fn asked(&self) -> bool {
        self.asked_for.is_some()
    }
    /// Asks for older prices to compare with, once for each day. Without any, there is a new try once newer prices are there.
    pub fn look_back(&mut self, updates: &Updates) {
        let again = |at: i64| at != self.list.at && (self.before.is_none() || day(at) != self.list.day());
        if !self.list.is_empty() && self.asked_for.is_none_or(again) {
            self.asked_for = Some(self.list.at);
            updates.ask(Ask::Before);
        }
    }
}

/// Shows the saved prices, before anything is loaded.
pub fn saved(dir: &Path, post: &Post) {
    if let Some(p) = fs::read(dir.join(FILE)).ok().and_then(|b| prices::read(&b).ok()) {
        post.send(Msg::Prices(Got::Saved(p)));
    }
}
/// Loads the newest prices. Unless the person asked, not when the saved ones are still new.
pub fn check(dir: &Path, asked: bool, post: &Post) {
    let file = dir.join(FILE);
    let new = |p: &Prices| time::now() - p.at < FRESH;
    if !asked && fs::read(&file).ok().and_then(|b| prices::read(&b).ok()).is_some_and(|p| new(&p)) {
        return post.send(Msg::Prices(Got::Fresh));
    }
    let got = net::github(PRICES, "application/vnd.github.raw+json", 2 << 20).map_err(|e| match e {
        Failed::Status(404) => "No prices were found. None may be collected yet.".into(),
        e => e.say("GitHub"),
    });
    let read = got.and_then(|b| prices::read(&b).map(|p| (p, b)));
    post.send(Msg::Prices(Got::Now(read.map(|(p, b)| {
        // Without a saved copy they only have to be loaded again.
        let tmp = file.with_extension("tmp");
        let _ = fs::write(&tmp, b).and_then(|()| fs::rename(&tmp, &file));
        p
    }))));
}

/// Loads the older prices. That there are none yet, or that they do not arrive, only means that nothing is compared.
pub fn before(post: &Post) {
    if let Some(p) = net::github(BEFORE, "application/vnd.github.raw+json", 2 << 20).ok().and_then(|b| prices::read(&b).ok()) {
        post.send(Msg::Prices(Got::Before(p)));
    }
}

/// What a unique of the build costs, to show next to it. Old prices are marked.
pub fn tag(s: &State, i: &Item) -> Option<String> {
    let p = &s.prices.list;
    let u = p.unique(&i.name, &i.base).filter(|_| i.unique && !s.settings.modes.solo && p.are_for(&s.settings.league))?;
    Some(format!("{}{}", p.say(u.price), if p.old(time::now()) { ", old price" } else { "" }))
}

/// The price on an item's own page.
pub fn line(ui: &mut Ui, s: &State, i: &Item) {
    if !i.unique {
        ui.label(dim("Only unique items have a list price. Search the market to see what similar ones cost.").size(14.0));
        return;
    }
    let p = &s.prices.list;
    if !p.are_for(&s.settings.league) {
        return;
    }
    let Some(u) = p.unique(&i.name, &i.base) else {
        ui.label(dim("poe.ninja has no price for this item.").size(14.0));
        return;
    };
    let now = time::now();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("About {}", p.say(u.price))).size(16.0));
        let few = if u.few() { format!(", only {} for sale", u.listed) } else { String::new() };
        ui.label(dim(format!("{}{few}, from poe.ninja", age(p.at, now))).size(14.0));
        if p.old(now) {
            ui.label(RichText::new("This price is old.").size(14.0).color(BAD));
        }
    });
}

/// Prices of anything, with their age and a button to load them again.
pub fn section(ui: &mut Ui, s: &mut State) {
    card(ui, |ui| {
        ui.label(head("Prices", 17.0));
        let p = &mut s.prices;
        let now = time::now();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!p.busy, egui::Button::new("Check now")).clicked() {
                p.busy = true;
                s.updates.ask(Ask::Prices);
            }
            if p.busy {
                ui.label(dim("Checking…"));
            } else if !p.list.is_empty() {
                ui.label(dim(format!("{}, {}.", p.list.league, age(p.list.at, now))));
            }
            if !p.list.is_empty() {
                ui.label(dim("Collected from"));
                ui.hyperlink_to("poe.ninja", SITE);
            }
        });
        if let Some(w) = &p.wrong {
            ui.label(dim(w).size(14.0));
        }
        if p.list.is_empty() {
            return;
        }
        if p.list.old(now) {
            ui.label(RichText::new("These prices are old, so things may cost more or less now.").size(14.0).color(BAD));
        }
        if !p.list.are_for(&s.settings.league) {
            ui.label(dim(format!("There are no prices for {}, the league you search in.", s.settings.league)).size(14.0));
        }
        let field = TextEdit::singleline(&mut p.text).hint_text("A unique, rune, essence or currency").char_limit(80).desired_width(340.0);
        if ui.add(field).changed() || p.found_in != p.list.at {
            (p.found, p.found_in) = (p.list.find(&p.text, MOST), p.list.at);
        }
        if p.found.is_empty() {
            ui.label(dim("Nothing with a price has that name. Try one word of it."));
        }
        for f in &p.found {
            let mut job = LayoutJob::default();
            for (text, space, size, colour) in [(&f.name, 0.0, 15.0, look().ink), (&f.kind, 10.0, 13.0, look().dim), (&f.price, 10.0, 15.0, theme::GOLD)] {
                job.append(text, space, egui::TextFormat::simple(FontId::proportional(size), colour));
            }
            ui.label(job);
        }
    });
}
