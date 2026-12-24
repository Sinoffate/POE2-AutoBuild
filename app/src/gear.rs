//! The gear page: what the build wears, a page for each item, and searches on the game's trade site.

use crate::craft::Craft;
use crate::damage::Damage;
use crate::map::tip;
use crate::prices;
use crate::state::State;
use crate::theme::{self, BAD, STAT, card, dim, head, look};
use crate::worth;
use autobuild_core::damage::percent;
use autobuild_core::data::GameData;
use autobuild_core::gear::{Report, Verdict, slot_name};
use autobuild_core::kit::{is_charm, is_kit, kit};
use autobuild_core::market::{Filter, Hit, KINDS, LEAGUE, LEAGUES, Search, find};
use autobuild_core::own_notes::Note;
use autobuild_core::pob::Item;
use autobuild_core::rotation::{From, MOST_USES, Part, Setting, words};
use autobuild_core::search_text::{self, Place, SearchText};
use autobuild_core::waystone::{Waystone, Waystones};
use eframe::egui::{self, Align, ComboBox, DragValue, FontId, Frame, Layout, RichText, TextEdit, Ui, text::LayoutJob, vec2};
use std::sync::Once;

/// What the page shows comes from: a build, its sets in use, and how many items they have.
type Followed = (String, [usize; 2], usize);
fn followed(s: &State) -> Followed {
    let b = s.tracker.build();
    (b.id.clone(), s.tracker.using(), b.items.len())
}

#[derive(Default)]
pub struct GearPage {
    open: Option<Open>,
    /// The search for any item.
    find: Find,
    /// A league is being typed instead of picked.
    other_league: bool,
    /// The flasks and charms of what is followed.
    kit: Option<(Followed, Vec<Item>)>,
    /// The text that was copied last, for what is followed and a level.
    copied: Option<(Followed, u8, SearchText)>,
}

/// An item's own page.
struct Open {
    /// The build it is from.
    build: Followed,
    /// None for a search that did not begin with one of the build's items.
    item: Option<Item>,
    search: Search,
    /// The search for a stat to add.
    find: Find,
    craft: Craft,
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

    pub fn ui(&mut self, ui: &mut Ui, s: &mut State) {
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
        if self.kit.as_ref().is_none_or(|k| k.0 != build) {
            self.kit = Some((build.clone(), kit(&s.tracker.build().items)));
        }
        // A new answer comes first. Without one, this only explains how to ask.
        let asked = s.items.compared.is_some() || s.items.waystone.is_some();
        if asked {
            compared(ui, s);
            ui.add_space(8.0);
        }
        let item = overview(ui, s, self.kit.as_ref().map_or(&[], |k| &k.1));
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
        let search = match (&item, hit) {
            (Some(i), _) => Search::like(i),
            (_, Some(h)) => Search::from_hit(h),
            _ => return,
        };
        self.open = Some(Open { build, item, search, find: Find::default(), craft: Craft::default(), copied: None });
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
        ui.label(head(title, 24.0));
        let Some(i) = self.item.clone() else { return card(ui, |ui| self.market(ui, s, other_league)) };
        let kind = [i.slot.as_str(), &i.base].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        ui.label(dim(kind));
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

/// What Path of Building works out for the item.
pub fn damage(ui: &mut Ui, d: Option<&Damage>) {
    match d {
        Some(Damage::Known(all, c)) => {
            for (i, e) in all.iter().enumerate() {
                let colour = e.good.map_or(look().ink, |good| if good { theme::TEAL } else { BAD });
                let line = ui.label(RichText::new(&e.text).size(16.0).color(colour));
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

/// What an item gives and takes, at most `most` lines of each.
pub fn changes(ui: &mut Ui, r: &Report, most: usize) {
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
            ui.label(RichText::new(&c.text).size(15.0).color(if c.wanted { colour } else { look().dim }));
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
                "Point at an item in the game and press Ctrl+C. The answer shows next to it, with the overlay on or off, and here with every detail. For a waystone it names the modifiers that are dangerous for you."
            }));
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
        damage(ui, s.items.damage.as_ref());
        counted(ui, s);
        changes(ui, &r, 12);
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
fn overview(ui: &mut Ui, s: &State, kit: &[Item]) -> Option<Item> {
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
    let mut grid = |ui: &mut Ui, list: Vec<&Item>| {
        let across = (ui.available_width() / 230.0).floor().max(1.0) as usize;
        let w = (ui.available_width() - 8.0 * (across - 1) as f32) / across as f32;
        for row in list.chunks(across) {
            ui.horizontal(|ui| {
                for x in row {
                    let mut job = LayoutJob::default();
                    let small = if x.slot.is_empty() { &x.base } else { &x.slot };
                    let what = if x.slot.is_empty() || x.unique || x.base.is_empty() { &x.name } else { &x.base };
                    let tag = prices::tag(s, x).map(|p| format!("  ·  {p}")).unwrap_or_default();
                    job.append(&format!("{small}{tag}\n"), 0.0, egui::TextFormat::simple(FontId::proportional(13.0), look().dim));
                    job.append(what, 0.0, egui::TextFormat::simple(FontId::new(15.0, theme::bold()), if x.unique { theme::GOLD } else { look().ink }));
                    let kind = [x.slot.as_str(), if x.base == *what { "" } else { &x.base }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
                    // A justified layout is what puts the text on the left.
                    let layout = Layout::top_down_justified(Align::LEFT);
                    let button = ui.allocate_ui_with_layout(vec2(w, 56.0), layout, |ui| ui.add(egui::Button::new(job).wrap().min_size(vec2(w, 56.0)))).inner;
                    let button = button.on_hover_ui(|ui| tip(ui, &x.name, &kind, &x.mods, &x.why));
                    if button.clicked() {
                        clicked = Some((*x).clone());
                    }
                }
            });
        }
    };
    grid(ui, b.items.iter().filter(|x| !x.slot.is_empty() && !is_kit(&x.slot)).collect());
    if !kit.is_empty() {
        ui.add_space(8.0);
        let charms = kit.iter().any(|x| is_charm(&x.slot));
        ui.label(head(if charms { "Flasks and charms" } else { "Flasks" }, 17.0));
        if charms {
            ui.label(dim("Each charm needs a charm slot. Slots come from your belt and from the relic quest in act 2."));
        }
        grid(ui, kit.iter().collect());
    }
    let extra: Vec<_> = b.items.iter().filter(|x| x.slot.is_empty()).collect();
    if !extra.is_empty() {
        ui.add_space(8.0);
        let (title, below) = b.guide.as_ref().map_or(("Other items", ""), |g| (&g.later.0, &g.later.1));
        ui.label(head(title, 17.0));
        ui.label(dim(below));
        grid(ui, extra);
    }
    clicked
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
