//! The gear page: what the build wears, a page for each item, and searches on the game's trade site.

use crate::craft::Craft;
use crate::damage::Damage;
use crate::guide::{Wear, copied};
use crate::map::{kept, tip};
use crate::pictures::{self, Pic, item_colour, item_symbol};
use crate::prices;
use crate::state::State;
use crate::theme::{self, BAD, STAT, card, dim, head, look};
use crate::worth;
use autobuild_core::damage::{Effect, percent};
use autobuild_core::data::GameData;
use autobuild_core::gear::{Report, Verdict, slot_name};
use autobuild_core::kit::{is_charm, is_kit, kind, kit};
use autobuild_core::market::{Filter, Hit, KINDS, LEAGUE, LEAGUES, Search, find};
use autobuild_core::own_copy::Change;
use autobuild_core::own_notes::Note;
use autobuild_core::pob::Item;
use autobuild_core::rotation::{From, MOST_USES, Part, Setting, words};
use autobuild_core::search_text::{self, Place, SearchText};
use autobuild_core::tips;
use autobuild_core::waystone::{Waystone, Waystones};
use eframe::egui::{self, Align, Align2, ComboBox, DragValue, FontId, Frame, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, text::LayoutJob, vec2};
use std::sync::{Arc, Once};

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

/// A text field that finds items or stats. It searches only when the text changes, because that is slow for every frame.
#[derive(Default)]
struct Find {
    text: String,
    hits: Vec<Hit>,
}
impl Find {
    fn field(&mut self, ui: &mut Ui, hint: &str, width: f32, stats_only: bool) {
        if ui.add(TextEdit::singleline(&mut self.text).hint_text(hint).char_limit(80).desired_width(width)).changed() {
            self.hits = find(&self.text, 6);
            self.hits.retain(|h| !stats_only || matches!(h, Hit::Stat(_)));
        }
    }
    /// What the text can mean. Gives back the one that was clicked.
    fn hits(&self, ui: &mut Ui) -> Option<Hit> {
        if self.hits.is_empty() && !self.text.trim().is_empty() {
            ui.label(dim("Nothing has that name. Try one word of it."));
        }
        let mut clicked = None;
        for h in &self.hits {
            let (kind, name, colour) = match h {
                Hit::Unique(u) => (format!("Unique {}", u.base), &u.name, theme::GOLD),
                Hit::Base(b) => (b.kind.clone(), &b.name, look().ink),
                Hit::Stat(f) => ("Stat".to_owned(), &f.text, STAT),
            };
            let mut job = LayoutJob::default();
            job.append(name, 0.0, egui::TextFormat::simple(FontId::proportional(15.0), colour));
            job.append(&kind, 10.0, egui::TextFormat::simple(FontId::proportional(13.0), look().dim));
            if ui.add(egui::Button::new(job).wrap()).clicked() {
                clicked = Some(h.clone());
            }
        }
        clicked
    }
}

/// More stats than this rarely find anything.
const MANY: usize = 4;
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
        if !asked {
            compared(ui, s);
            ui.add_space(8.0);
        }
        card(ui, |ui| self.in_game(ui, s));
        ui.add_space(8.0);
        let mut hit = None;
        if !solo {
            ui.label(head("Search the market", 17.0));
            ui.label(dim("Find any other item by the name of a unique, by its base, or by a stat."));
            self.find.field(ui, "Such as Sapphire Ring or movement speed", 340.0, false);
            hit = self.find.hits(ui);
            ui.add_space(8.0);
            prices::section(ui, s);
        }
        advice(ui, s);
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
        ui.label(dim("Copy a text, then paste it into the search box of a vendor or your stash. Items your build wants light up. Works with the game in English."));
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
        let kind = [i.slot.as_str(), &i.base].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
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
        ui.label(dim("Copy a text for this slot, then paste it into the search box of a vendor or your stash. Works with the game in English."));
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

    fn market(&mut self, ui: &mut Ui, s: &mut State, other_league: &mut bool) {
        let q = &mut self.search;
        ui.label(head("Search the market", 17.0));
        let on = q.filters.iter().filter(|f| f.on).count();
        ui.horizontal_wrapped(|ui| {
            let link = || q.link(&s.settings.league);
            let ready = on > 0 || q.name.is_some() || q.only_base || !q.kind.is_empty();
            if ui.add_enabled(ready, egui::Button::new("Open on the trade site")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(link()));
            }
            if ui.add_enabled(ready, egui::Button::new("Copy the link")).clicked() {
                ui.ctx().copy_text(link());
            }
        });
        ui.label(dim("Opens your browser with this search filled in. The site may ask you to sign in first."));
        league(ui, s, other_league);

        let q = &mut self.search;
        if q.name.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Kind of item");
                let name = |k: &str| if k.is_empty() { "Any".to_owned() } else { k.to_owned() };
                ComboBox::from_id_salt("kind").width(170.0).selected_text(name(&q.kind)).show_ui(ui, |ui| {
                    for k in std::iter::once("").chain(KINDS.iter().map(|k| k.0)) {
                        if ui.selectable_label(q.kind == k, name(k)).clicked() {
                            // The base is of the old kind, so both together would find nothing.
                            q.only_base &= q.kind == k;
                            q.kind = k.to_owned();
                        }
                    }
                });
                if let Some(b) = &q.base {
                    ui.checkbox(&mut q.only_base, format!("Only {b}"));
                }
            });
        }
        if let Some(level) = s.tracker.me.as_ref().map(|m| m.level).filter(|l| *l < 100) {
            let mut wear = q.level.is_some();
            ui.checkbox(&mut wear, format!("Only what I can wear at level {level}"));
            q.level = wear.then_some(level);
        }
        if !q.filters.is_empty() {
            ui.label(if q.name.is_some() { "Tick a stat to look for a good roll of it." } else { "It has to have every ticked stat, with at least this much:" });
        }
        for (i, f) in q.filters.iter_mut().enumerate() {
            ui.push_id(i, |ui| filter_row(ui, f));
        }
        if on > MANY {
            ui.label(RichText::new("So many stats at once may find nothing. Untick the ones you can do without.").color(BAD));
        }
        ui.horizontal(|ui| {
            ui.label("Add a stat");
            self.find.field(ui, "Such as fire resistance", 260.0, true);
        });
        if let Some(Hit::Stat(f)) = self.find.hits(ui) {
            q.add(f);
            self.find = Find::default();
        }
        if !q.left_out.is_empty() {
            ui.add_space(4.0);
            ui.label(dim("Left out of the search:"));
            for (line, why) in &q.left_out {
                ui.label(dim(format!("{line} ({why})")).small());
            }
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

/// One stat, with its minimum in front.
fn filter_row(ui: &mut Ui, f: &mut Filter) {
    ui.horizontal(|ui| {
        minimum(ui, f);
        // Some stats of uniques are longer than the window is wide.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.checkbox(&mut f.on, &f.text);
    });
}

/// The least a stat has to be. Zero is for any amount.
fn minimum(ui: &mut Ui, f: &mut Filter) {
    if !f.text.contains('#') {
        ui.add_space(64.0 + ui.spacing().item_spacing.x);
        return;
    }
    let mut v = f.min.unwrap_or(0.0);
    let field = DragValue::new(&mut v).range(0.0..=100_000.0).speed(0.5).max_decimals(2).custom_formatter(|v, _| if v == 0.0 { "any".into() } else { ((v * 100.0).round() / 100.0).to_string() });
    if ui.add_sized([64.0, ui.spacing().interact_size.y], field).on_hover_text("Drag, or click and type. Zero is for any amount.").changed() {
        f.min = Some((v * 100.0).round() / 100.0).filter(|v| *v > 0.0);
        f.on = true;
    }
}

fn league(ui: &mut Ui, s: &mut State, other: &mut bool) {
    let league = &mut s.settings.league;
    let mut changed = false;
    *other |= !league.is_empty() && !LEAGUES.contains(&league.as_str());
    ui.horizontal_wrapped(|ui| {
        ui.label("League");
        let now = if *other {
            "Another one"
        } else if league.is_empty() {
            LEAGUE
        } else {
            league.as_str()
        }
        .to_owned();
        ComboBox::from_id_salt("league").width(230.0).selected_text(&now).show_ui(ui, |ui| {
            for l in LEAGUES {
                if ui.selectable_label(now == l, l).clicked() {
                    *league = if l == LEAGUE { String::new() } else { l.to_owned() };
                    (*other, changed) = (false, true);
                }
            }
            if ui.selectable_label(*other, "Another one").clicked() {
                if LEAGUES.contains(&league.as_str()) {
                    league.clear();
                }
                (*other, changed) = (true, true);
            }
        });
        if *other {
            changed |= ui.add(TextEdit::singleline(league).hint_text("Its name, as on the trade site").char_limit(80).desired_width(230.0)).changed();
        }
    });
    if changed {
        s.touch();
    }
}

/// What the player wrote down about a slot, or about where they are.
pub fn own_notes(ui: &mut Ui, all: &[&Note]) {
    for n in all {
        ui.label(format!("Your note: {}", n.text));
    }
}

/// What Path of Building works out for the item. `bars` shows the size of each change.
pub fn damage(ui: &mut Ui, d: Option<&Damage>, bars: bool) {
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
pub fn changes(ui: &mut Ui, r: &Report, most: usize, bars: bool) {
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
fn compared(ui: &mut Ui, s: &mut State) {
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

/// Everything the build wears. Gives back the item that was clicked.
fn overview(ui: &mut Ui, s: &State, all: &Shown, under: impl FnOnce(&mut Ui, &State)) -> Option<(Item, Pic<'static>)> {
    let mut clicked = None;
    let t = &s.tracker;
    let b = t.build();
    let (title, below) = match &b.guide {
        Some(g) => (g.gear.0.as_str(), g.gear.1.as_str()),
        None if s.settings.modes.solo => ("Gear this build uses", "Click a slot for the build's example item and how to craft it. Match its main stats, not every line."),
        None => ("Gear this build uses", "Click a slot for the build's example item and to search the market. Match its main stats, not every line."),
    };
    theme::title(ui, title, below);
    if let Some(set) = t.set_in_use(1) {
        ui.label(dim(set).size(14.0));
    }
    if let Some(from) = s.source(None) {
        ui.label(dim(format!("Your gear: {from}")).size(14.0));
    }
    if let Some(st) = t.me.as_ref().map(|m| &m.stats).filter(|m| !m.is_empty()) {
        ui.horizontal_wrapped(|ui| {
            for (name, key, goal) in [
                ("Fire", "FireResist", 75.0),
                ("Cold", "ColdResist", 75.0),
                ("Lightning", "LightningResist", 75.0),
                ("Chaos", "ChaosResist", 0.0),
                ("Life", "Life", 0.0),
                ("Energy shield", "EnergyShield", 0.0),
                ("Evasion", "Evasion", 0.0),
                ("Armour", "Armour", 0.0),
                ("Spirit", "Spirit", 0.0),
            ] {
                if let Some(v) = st.get(key).filter(|v| **v != 0.0 || goal > 0.0) {
                    Frame::new().fill(look().panel).corner_radius(6).inner_margin(10).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(head(format!("{v:.0}{}", if key.ends_with("Resist") { "%" } else { "" }), 18.0).color(if *v < goal { BAD } else { look().ink }));
                            ui.label(dim(name).small());
                        });
                    });
                }
            }
        });
    }
    let mut look_at = |x: Option<&Thing>| {
        if let Some(x) = x {
            clicked = Some((x.item.clone(), x.pic()));
        }
    };
    look_at(worn(ui, s, &all.worn));
    under(ui, s);
    if !all.kit.is_empty() {
        ui.add_space(8.0);
        let charms = all.kit.iter().any(|x| is_charm(&x.item.slot));
        ui.label(head(if charms { "Flasks and charms" } else { "Flasks" }, 17.0));
        if charms {
            ui.label(dim("Each charm needs a charm slot. Slots come from your belt and from the relic quest in act 2."));
        }
        look_at(grid(ui, s, &all.kit.iter().collect::<Vec<_>>()));
    }
    if !all.extra.is_empty() {
        ui.add_space(8.0);
        let (title, below) = b.guide.as_ref().map_or(("Other items", ""), |g| (&g.later.0, &g.later.1));
        ui.label(head(title, 17.0));
        if !below.is_empty() {
            ui.label(dim(below));
        }
        look_at(grid(ui, s, &all.extra.iter().collect::<Vec<_>>()));
    }
    clicked
}

/// Between the items.
const GAP: f32 = 8.0;

/// What is worn, where it is on the character. In a narrow window it is a list. Gives back the one that was clicked.
fn worn<'a>(ui: &mut Ui, s: &State, all: &'a [Thing]) -> Option<&'a Thing> {
    /// The slots of each column with their heights, and then those of the row below.
    const COLUMNS: [[(&str, f32); 2]; 3] = [[("Weapon 1", TALL), ("Gloves", LOW)], [("Helmet", LOW), ("Body Armour", TALL)], [("Weapon 2", TALL), ("Boots", LOW)]];
    const BELOW: [&str; 5] = ["Ring 1", "Amulet", "Belt", "Jewels", "Ring 2"];
    const TALL: f32 = 158.0;
    const LOW: f32 = 112.0;
    let placed = |slot: &str| COLUMNS.iter().flatten().any(|c| c.0 == slot) || BELOW.contains(&slot);
    // The first of a slot has the place. Another one, such as a second set of weapons, is in the list below.
    let find = |slot: &str| all.iter().find(|x| x.item.slot == slot);
    let wide = ui.available_width();
    if wide < 470.0 || !COLUMNS.iter().flatten().any(|c| find(c.0).is_some()) {
        return grid(ui, s, &all.iter().collect::<Vec<_>>());
    }
    let mut clicked = None;
    let below: Vec<_> = BELOW.into_iter().filter(|b| *b != "Jewels" || find(b).is_some()).collect();
    let (area, _) = ui.allocate_exact_size(vec2(wide, TALL + LOW + LOW + 2.0 * GAP), Sense::hover());
    let mut put = |ui: &mut Ui, slot: &str, at: Rect| match find(slot) {
        Some(x) => {
            if tile(ui, s, x, 0, at, true) {
                clicked = Some(x);
            }
        }
        None => {
            // The build says nothing about it.
            ui.painter().rect(at.shrink(0.5), 10.0, look().bg, Stroke::new(1.0, look().edge), StrokeKind::Middle);
            ui.painter().text(at.center(), Align2::CENTER_CENTER, slot, FontId::proportional(13.0), look().faint);
        }
    };
    let w = (wide - 2.0 * GAP) / 3.0;
    for (i, column) in COLUMNS.iter().enumerate() {
        let mut at = area.min + vec2(i as f32 * (w + GAP), 0.0);
        for (slot, high) in column {
            put(ui, slot, Rect::from_min_size(at, vec2(w, *high)));
            at.y += high + GAP;
        }
    }
    let w = (wide - GAP * (below.len() - 1) as f32) / below.len() as f32;
    for (i, slot) in below.iter().enumerate() {
        put(ui, slot, Rect::from_min_size(pos2(area.left() + i as f32 * (w + GAP), area.bottom() - LOW), vec2(w, LOW)));
    }
    let first = |x: &&Thing| placed(&x.item.slot) && find(&x.item.slot).is_some_and(|f| std::ptr::eq(f, *x));
    let rest: Vec<_> = all.iter().filter(|x| !first(x)).collect();
    clicked.or(grid(ui, s, &rest))
}

/// Items next to each other. Gives back the one that was clicked.
fn grid<'a>(ui: &mut Ui, s: &State, list: &[&'a Thing]) -> Option<&'a Thing> {
    const HIGH: f32 = 58.0;
    if list.is_empty() {
        return None;
    }
    let mut clicked = None;
    let across = ((ui.available_width() + GAP) / 238.0).floor().max(1.0) as usize;
    let w = (ui.available_width() - GAP * (across - 1) as f32) / across as f32;
    let rows = list.len().div_ceil(across);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (HIGH + GAP) - GAP), Sense::hover());
    for (i, x) in list.iter().enumerate() {
        let at = area.min + vec2((i % across) as f32 * (w + GAP), (i / across) as f32 * (HIGH + GAP));
        if tile(ui, s, x, i, Rect::from_min_size(at, vec2(w, HIGH)), false) {
            clicked = Some(*x);
        }
    }
    clicked
}

/// An item: its symbol, its slot and its name. They are under each other when it is `tall`. Gives back whether it was clicked.
fn tile(ui: &mut Ui, s: &State, x: &Thing, nth: usize, at: Rect, tall: bool) -> bool {
    let i = &x.item;
    let small = if i.slot.is_empty() { &i.base } else { &i.slot };
    let what = if i.slot.is_empty() || i.unique || i.base.is_empty() { &i.name } else { &i.base };
    let small = format!("{small}{}", prices::tag(s, i).map(|p| format!("  ·  {p}")).unwrap_or_default());
    // The same item can be there twice. Its place on screen is no way to tell them apart, because scrolling changes that.
    let r = ui.interact(at, ui.scope_id().with((&i.slot, &i.name, nth, tall)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{small}, {what}")));
    let on = r.hovered() || r.has_focus();
    let (p, l) = (ui.painter(), look());
    p.rect(at.shrink(0.5), 10.0, if on { l.raised } else { l.panel }, Stroke::new(1.0, if on { l.hover } else { l.edge }), StrokeKind::Middle);
    let pictures = pictures::of(ui.ctx());
    let line = |text: &str, font: FontId, colour, width, rows, halign| {
        let mut job = LayoutJob::simple(text.to_owned(), font, colour, width);
        (job.wrap.max_rows, job.halign) = (rows, halign);
        p.layout_job(job)
    };
    let ink = if i.unique { theme::GOLD } else { l.ink };
    if tall {
        let wide = at.width() - 12.0;
        let below = line(&small, FontId::proportional(13.0), l.dim, wide, 1, Align::Center);
        let name = line(what, FontId::new(14.5, theme::bold()), ink, wide, 2, Align::Center);
        let text = below.size().y + 1.0 + name.size().y;
        // The symbol gets what the text leaves.
        let size = (at.height() - text - 24.0).min(72.0);
        let top = at.top() + (at.height() - size - 6.0 - text) / 2.0;
        let x_ = at.center().x;
        pictures.symbol(p, x.symbol, pos2(x_, top + size / 2.0), size, item_colour(i.unique));
        p.galley(pos2(x_, top + size + 6.0), below.clone(), l.dim);
        p.galley(pos2(x_, top + size + 7.0 + below.size().y), name, ink);
    } else {
        pictures.symbol(p, x.symbol, pos2(at.left() + 30.0, at.center().y), 38.0, item_colour(i.unique));
        let (left, wide) = (at.left() + 60.0, at.width() - 70.0);
        let name = line(what, FontId::new(15.0, theme::bold()), ink, wide, 1, Align::LEFT);
        let below = line(&small, FontId::proportional(13.0), l.dim, wide, 1, Align::LEFT);
        p.galley(pos2(left, at.center().y - name.size().y), name, ink);
        p.galley(pos2(left, at.center().y + 1.5), below, l.dim);
    }
    let clicked = r.clicked();
    r.on_hover_ui(|ui| item_tip(ui, s, x));
    clicked
}

/// What an item does and why the build has it. A unique that a guide only names has the lines that the game gives it.
fn item_tip(ui: &mut Ui, s: &State, x: &Thing) {
    /// How many of the lines of which only some are on one.
    const SOME: usize = 4;
    let i = &x.item;
    let written = i.unique && s.tracker.build().guide.is_some();
    let about = written.then(|| kept(ui, "unique", &i.name, 0, || tips::unique(&i.name, &i.base).map(Arc::new))).flatten();
    let Some(u) = about else {
        let kind = [i.slot.as_str(), &i.base].into_iter().filter(|t| !t.is_empty() && *t != i.name).collect::<Vec<_>>().join(", ");
        return tip(ui, x.pic(), &i.name, &kind, &i.mods, &i.why);
    };
    let price = prices::tag(s, i).map(|p| format!(", {p}")).unwrap_or_default();
    let mut lines: Vec<String> = u.implicit.iter().chain(&u.lines).map(|l| l.replace('\n', " ")).collect();
    if !u.some_of.is_empty() {
        lines.push(format!("And some of {} others, such as:", u.some_of.len()));
        lines.extend(u.some_of.iter().take(SOME).map(|l| l.replace('\n', " ")));
    }
    tip(ui, x.pic(), &i.name, &format!("{}{price}", u.base), &lines, &i.why);
}

/// What matters most, and a weapon copied in game.
fn advice(ui: &mut Ui, s: &mut State) {
    if let Some(g) = &s.tracker.build().guide {
        for (name, list) in [("Damage, most important first", &g.damage), ("Defence, most important first", &g.defence)] {
            ui.add_space(8.0);
            ui.label(head(name, 17.0));
            for (i, x) in list.iter().enumerate() {
                ui.label(format!("{}.  {x}", i + 1));
            }
        }
    }
    ui.add_space(8.0);
    ui.label(head("Check a weapon", 17.0));
    ui.label(dim("Hover a weapon in game and press Ctrl+C, then press Ctrl+V anywhere in this window."));
    let mut keep = None;
    if let Some(w) = &s.weapon {
        ui.label(format!("{} ({}): {} physical DPS.", w.name, w.class, w.physical_dps));
        ui.horizontal(|ui| {
            for (i, l) in ["I use this in my main hand", "Off hand"].into_iter().enumerate() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use autobuild_core::market::Market;

    #[test]
    fn bars_share_a_scale_that_keeps_small_changes_small() {
        let of = |all: &[Option<f32>]| scale(&all.iter().map(|&change| Effect { change, ..Effect::plain("") }).collect::<Vec<_>>());
        assert_eq!(of(&[Some(3.0), Some(-4.0), None]), 20.0);
        assert_eq!(of(&[Some(15.0), Some(-45.0), Some(f32::INFINITY)]), 45.0);
        assert_eq!(of(&[Some(300.0)]), 100.0);
    }
    #[test]
    fn a_long_stat_stays_inside_the_window() {
        let text = Market::get().stats.iter().map(|s| &s.text).max_by_key(|t| t.len()).unwrap().clone();
        let mut f = Filter { text, ids: vec![1], min: None, on: true };
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 700.0))), ..Default::default() };
        let mut right = 0.0;
        egui::Context::default()
            .run_ui(input, |ui| {
                filter_row(ui, &mut f);
                right = ui.min_rect().right();
            })
            .textures_delta
            .clear();
        assert!(right > 0.0 && right <= 500.0, "{right}");
    }
}
