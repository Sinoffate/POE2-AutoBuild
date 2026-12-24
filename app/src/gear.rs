//! The gear page: what the build wears, a page for each item, and searches on the game's trade site.

mod answer;
mod market;
mod worn;

use answer::compared;
pub use answer::{scale, waystone};
use market::Find;
use worn::overview;

use crate::craft::Craft;
use crate::guide::Wear;
use crate::pictures::{self, Pic, item_symbol};
use crate::prices;
use crate::state::State;
use crate::theme::{STAT, card, dim, head};
use autobuild_core::gear::slot_name;
use autobuild_core::kit::{is_kit, kind, kit};
use autobuild_core::market::Search;
use autobuild_core::own_copy::Change;
use autobuild_core::own_notes::Note;
use autobuild_core::pob::Item;
use autobuild_core::search_text::{self, Place, SearchText};
use eframe::egui::{self, RichText, Sense, Ui, vec2};
use std::sync::Once;

/// What the page shows comes from: a build, its sets in use, how many items they have, and the player's own changes.
type Followed = (String, [usize; 2], usize, Vec<Change>);
fn followed(s: &State) -> Followed {
    let b = s.tracker.build();
    (b.id.clone(), s.tracker.using(), b.items.len(), s.tracker.own_copy().map(|c| c.changes.clone()).unwrap_or_default())
}

#[derive(Default)]
pub struct GearPage {
    open: Option<Open>,
    /// The search for any item.
    find: Find,
    /// A league is being typed instead of picked.
    other_league: bool,
    /// What is followed wears.
    shown: Option<(Followed, Shown)>,
    /// The text that was copied last, for what is followed and a level.
    copied: Option<(Followed, u8, SearchText)>,
}

/// An item with the symbol for its kind. Finding that reads the item data, so it is only done once.
struct Thing {
    item: Item,
    symbol: &'static str,
}
impl Thing {
    fn new(item: Item) -> Self {
        let symbol = item_symbol(&item.slot).or_else(|| kind(&item).and_then(item_symbol)).or_else(|| item_symbol(&item.base)).unwrap_or("gear");
        Self { item, symbol }
    }
    fn pic(&self) -> Pic<'static> {
        Pic::Item(self.symbol, self.item.unique)
    }
}
struct Shown {
    worn: Vec<Thing>,
    kit: Vec<Thing>,
    /// Suggestions that are not tied to a slot.
    extra: Vec<Thing>,
}
impl Shown {
    fn new(all: &[Item]) -> Self {
        let things = |keep: &dyn Fn(&&Item) -> bool| all.iter().filter(|i| keep(i)).cloned().map(Thing::new).collect();
        Self { worn: things(&|i| !i.slot.is_empty() && !is_kit(&i.slot)), kit: kit(all).into_iter().map(Thing::new).collect(), extra: things(&|i| i.slot.is_empty()) }
    }
}

/// An item's own page.
struct Open {
    /// The build it is from.
    build: Followed,
    /// None for a search that did not begin with one of the build's items.
    item: Option<Item>,
    pic: Pic<'static>,
    search: Search,
    /// The search for a stat to add.
    find: Find,
    craft: Craft,
    wear: Wear,
    /// The text that was copied for this slot.
    copied: Option<SearchText>,
}

/// From this width the item and its search fit next to each other.
const SIDE_BY_SIDE: f32 = 720.0;

impl GearPage {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Opens the page of an item that the build uses, by its name.
    pub fn show(&mut self, s: &State, name: &str) {
        let item = s.tracker.build().items.iter().find(|i| i.name == name).cloned();
        self.open =
            item.map(|i| Open { build: followed(s), search: Search::like(&i), pic: Thing::new(i.clone()).pic(), item: Some(i), find: Find::default(), craft: Craft::default(), wear: Wear::default(), copied: None });
    }

    /// `under` draws what comes under the slots.
    pub fn ui(&mut self, ui: &mut Ui, s: &mut State, under: impl FnOnce(&mut Ui, &State)) {
        let build = followed(s);
        // Without an item there is only the market.
        let solo = s.settings.modes.solo;
        self.open = self.open.take().filter(|o| o.build == build && !(solo && o.item.is_none()));
        if let Some(o) = &mut self.open {
            if ui.button("Back to all gear").clicked() {
                self.open = None;
                return;
            }
            o.ui(ui, s, &mut self.other_league);
            return;
        }
        if self.shown.as_ref().is_none_or(|k| k.0 != build) {
            self.shown = Some((build.clone(), Shown::new(&s.tracker.build().items)));
        }
        // A new answer comes first. Without one, this only explains how to ask.
        let asked = s.items.compared.is_some() || s.items.waystone.is_some() || s.items.copied.is_some();
        if asked {
            compared(ui, s);
            ui.add_space(8.0);
        }
        let item = self.shown.as_ref().and_then(|k| overview(ui, s, &k.1, under));
        ui.add_space(8.0);
        priorities(ui, s);
        if !asked {
            compared(ui, s);
            ui.add_space(8.0);
        }
        card(ui, |ui| self.in_game(ui, s));
        ui.add_space(8.0);
        let mut hit = None;
        if !solo {
            card(ui, |ui| {
                ui.label(head("Search the market", 17.0));
                ui.label(dim("Any item, by the name of a unique, by its base or by a stat."));
                self.find.field(ui, "Such as Sapphire Ring or movement speed", 340.0, false);
                hit = self.find.hits(ui);
            });
            ui.add_space(8.0);
            prices::section(ui, s);
            ui.add_space(8.0);
        }
        card(ui, |ui| weapon(ui, s));
        let pic = item.as_ref().map_or(Pic::None, |i| i.1);
        let item = item.map(|i| i.0);
        let search = match (&item, hit) {
            (Some(i), _) => Search::like(i),
            (_, Some(h)) => Search::from_hit(h),
            _ => return,
        };
        self.open = Some(Open { build, item, pic, search, find: Find::default(), craft: Craft::default(), wear: Wear::default(), copied: None });
    }

    /// Texts for the game's own search box.
    fn in_game(&mut self, ui: &mut Ui, s: &State) {
        static READY: Once = Once::new();
        READY.call_once(|| _ = std::thread::spawn(search_text::prepare));
        let (build, level) = (followed(s), s.tracker.level());
        self.copied = self.copied.take().filter(|c| c.0 == build && c.1 == level);
        ui.label(head("Search in the game", 17.0));
        ui.label(dim("Copy a text and paste it into the search box of a vendor or your stash. What your build wants lights up. Only with the game in English."));
        ui.horizontal_wrapped(|ui| {
            for (name, place) in [("Copy for vendors", Place::Vendor), ("Copy for the stash", Place::Stash)] {
                if ui.button(name).clicked() {
                    let text = search_text::build(&s.tracker, place);
                    copy(ui, &text);
                    self.copied = Some((build.clone(), level, text));
                }
            }
        });
        if let Some((.., text)) = &self.copied {
            copied(ui, text);
        }
    }
}

fn copy(ui: &Ui, t: &SearchText) {
    if !t.text.is_empty() {
        ui.ctx().copy_text(t.text.clone());
    }
}
/// What was copied, what it finds and what it does not.
fn copied(ui: &mut Ui, t: &SearchText) {
    if t.text.is_empty() {
        ui.label("There is nothing to search for here yet.");
    } else {
        ui.label(format!("Copied, {} of {} characters. Paste it in the game.", t.text.chars().count(), search_text::LIMIT));
        ui.label(dim(format!("Finds: {}.", t.finds.join(", "))).size(14.0)).on_hover_text(&t.text);
    }
    if !t.left_out.is_empty() {
        let list: Vec<String> = t.left_out.iter().map(|(what, why)| format!("{what} ({why})")).collect();
        ui.label(dim(format!("Left out: {}.", list.join(", "))).size(14.0));
    }
}

impl Open {
    fn ui(&mut self, ui: &mut Ui, s: &mut State, other_league: &mut bool) {
        let q = &self.search;
        let title = match &self.item {
            Some(i) => i.name.clone(),
            None => q.name.clone().or_else(|| q.base.clone()).unwrap_or("Any item".into()),
        };
        let Some(i) = self.item.clone() else {
            ui.label(head(title, 24.0));
            return card(ui, |ui| self.market(ui, s, other_league));
        };
        let kind = [slot_name(&i.slot), i.base.clone()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            pictures::of(ui.ctx()).draw(ui.painter(), self.pic, r.center(), 56.0, false);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(4.0);
                ui.label(head(title, 22.0));
                ui.label(dim(kind));
            });
        });
        self.wear.ui(ui, s, &i);
        own_notes(ui, &s.own.notes.for_slots(&[&i.slot]));
        let (solo, wide) = (s.settings.modes.solo, ui.available_width());
        if !solo {
            prices::line(ui, s, &i);
        }
        if !solo && wide > SIDE_BY_SIDE {
            ui.horizontal_top(|ui| {
                let width = (wide - ui.spacing().item_spacing.x) * 0.4;
                ui.vertical(|ui| {
                    ui.set_width(width);
                    card(ui, |ui| example(ui, &i));
                    self.craft(ui, s, &i);
                });
                ui.vertical(|ui| card(ui, |ui| self.market(ui, s, other_league)));
            });
        } else {
            card(ui, |ui| example(ui, &i));
            self.craft(ui, s, &i);
            if !solo {
                card(ui, |ui| self.market(ui, s, other_league));
            }
        }
        card(ui, |ui| self.in_game(ui, s, &i));
    }

    /// A text for the game's own search box, for this item only.
    fn in_game(&mut self, ui: &mut Ui, s: &State, item: &Item) {
        ui.label(head("Search in the game", 17.0));
        ui.label(dim("Copy a text for this slot and paste it into the search box of a vendor or your stash. Only with the game in English."));
        if ui.button("Copy the search text").clicked() {
            let text = search_text::slot(item, s.tracker.level());
            copy(ui, &text);
            self.copied = Some(text);
        }
        if let Some(t) = &self.copied {
            copied(ui, t);
        }
    }

    fn craft(&mut self, ui: &mut Ui, s: &State, item: &Item) {
        let level = s.tracker.me.as_ref().map(|m| m.level);
        if self.craft.ui(ui, item, level, &s.tracker.data.source.patch, s.settings.modes.solo, |b| s.tracker.lacks(b)) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(self.search.link(&s.settings.league)));
        }
    }
}

/// The item as the build has it.
fn example(ui: &mut Ui, i: &Item) {
    ui.label(head(if i.search.is_some() { "What to look for" } else { "The example item" }, 17.0));
    for m in &i.mods {
        ui.label(RichText::new(m).color(STAT).size(16.0));
    }
    if !i.why.is_empty() {
        ui.label(&i.why);
    }
}

/// What the player wrote down about a slot, or about where they are.
pub fn own_notes(ui: &mut Ui, all: &[&Note]) {
    for n in all {
        ui.label(format!("Your note: {}", n.text));
    }
}

/// What the author of the build puts first.
fn priorities(ui: &mut Ui, s: &State) {
    let Some(g) = &s.tracker.build().guide else { return };
    let list = |ui: &mut Ui, name: &str, all: &[String]| {
        ui.label(head(name, 17.0));
        for (i, x) in all.iter().enumerate() {
            ui.label(format!("{}.  {x}", i + 1));
        }
    };
    card(ui, |ui| {
        if ui.available_width() > 470.0 {
            ui.columns_const(|[left, right]| {
                list(left, "For damage, in this order", &g.damage);
                list(right, "For defence, in this order", &g.defence);
            });
        } else {
            list(ui, "For damage, in this order", &g.damage);
            ui.add_space(8.0);
            list(ui, "For defence, in this order", &g.defence);
        }
    });
    ui.add_space(8.0);
}

/// A weapon copied in game.
fn weapon(ui: &mut Ui, s: &mut State) {
    ui.label(head("Check a weapon", 17.0));
    ui.label(dim("Copy a weapon in the game with Ctrl+C, then press Ctrl+V in this window to see its physical DPS."));
    let mut keep = None;
    if let Some(w) = &s.weapon {
        ui.label(format!("{} ({}): {} physical DPS.", w.name, w.class, w.physical_dps));
        ui.horizontal(|ui| {
            for (i, l) in ["Use in my main hand", "Use in my off hand"].into_iter().enumerate() {
                if ui.button(l).clicked() {
                    keep = Some(i);
                }
            }
        });
    }
    if let Some(i) = keep {
        s.tracker.saved.weapons[i] = s.weapon.take();
        s.tracker.refresh();
        s.touch();
    }
    for (w, l) in s.tracker.saved.weapons.iter().zip(["Main hand", "Off hand"]) {
        if let Some(w) = w {
            ui.label(format!("{l}: {}, {} physical DPS", w.name, w.physical_dps));
        }
    }
}
