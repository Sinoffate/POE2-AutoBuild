//! Changing the build: skipping a passive next to the map, another gem on the Gems page, another item on
//! its page, and the list of what was changed.

use super::*;
use autobuild_core::gear::slot_name;
use autobuild_core::items::ItemData;
use autobuild_core::market::Hit;
use autobuild_core::own_copy::{Around, Skip, What};
use autobuild_core::pob::Item;

/// What was clicked.
enum Click {
    Change(What),
    Undo(usize),
    UndoAll,
}

/// The passive that was clicked on the map, and the changes so far. Nothing when there is neither.
pub fn panel(ui: &mut Ui, s: &mut State, picked: Option<u32>, todo: &mut Vec<Do>) {
    let t = &s.tracker;
    let mut click = None;
    if let Some(n) = picked.and_then(|i| t.data.node(i)).filter(|n| t.build().route.contains_key(&n.id)) {
        // The build and all of its changes, because each one can change what the next would do.
        let about = format!("{} {} {:?}", n.id, t.build().id, t.own_copy().map(|c| &c.changes));
        if let Some(skip) = map::kept(ui, "skip", &about, 0, || t.skip(n.id)) {
            card(ui, |ui| offer(ui, t, n.id, &skip, &mut click));
        }
    }
    changes(ui, t, &mut click, todo);
    carry_out(s, click);
}
fn carry_out(s: &mut State, click: Option<Click>) {
    match click {
        Some(Click::Change(what)) => s.change_build(what),
        Some(Click::Undo(i)) => s.undo_change(Some(i)),
        Some(Click::UndoAll) => s.undo_change(None),
        None => {}
    }
}

/// Everything the player changed in the followed build, with a button to undo each.
fn changes(ui: &mut Ui, t: &Tracker, click: &mut Option<Click>, todo: &mut Vec<Do>) {
    let Some(c) = t.own_copy().filter(|c| !c.changes.is_empty()) else { return };
    card(ui, |ui| {
        ui.label(head("Your changes", 17.0));
        for (i, c) in c.changes.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Undo").clicked() {
                        *click = Some(Click::Undo(i));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| match &c.what {
                        What::Skip { node, .. } => {
                            let name = t.data.node(*node).map_or("", |n| &n.name);
                            if ui.add(egui::Button::new(format!("Skip {name}")).frame(false).truncate()).on_hover_text(format!("Show {name} on the passive tree")).clicked() {
                                todo.push(Do::Show(*node));
                            }
                        }
                        What::Gem { skill, support, new } => {
                            let text = match support {
                                Some(old) => format!("{new} for {old}, in {skill}"),
                                None => format!("{new} for {skill}"),
                            };
                            ui.add(egui::Label::new(&text).truncate()).on_hover_text(&text);
                        }
                        What::Item { slot, name, base } => {
                            let text = format!("{}: {}", slot_name(slot), if name.is_empty() { base } else { name });
                            ui.add(egui::Label::new(&text).truncate()).on_hover_text(&text);
                        }
                    });
                });
            });
            if let Some(off) = &c.without {
                ui.label(dim(format!("Without {off}, which cannot be held with it.")).size(14.0));
            }
            for (what, ids) in [("Also skipped", &c.also), ("Taken instead", &c.instead)] {
                if !ids.is_empty() {
                    ui.label(dim(format!("{what}: {}.", names(t, ids))).size(14.0));
                }
            }
        }
        if c.changes.len() > 1 && ui.button("Undo all").clicked() {
            *click = Some(Click::UndoAll);
        }
    });
}

/// Choosing another gem on the Gems page.
#[derive(Default)]
pub struct Swap {
    /// A click on a gem picks it, and does not say that the character has it.
    pub on: bool,
    /// The skill, and the support in it.
    picked: Option<(String, Option<String>)>,
    find: String,
    /// It was picked just now, maybe far down on the page.
    fresh: bool,
}
impl Swap {
    pub fn pick(&mut self, skill: String, support: Option<String>) {
        (self.picked, self.find, self.fresh) = (Some((skill, support)), String::new(), true);
    }
    /// Above the gems: the button for it, the search for another gem, and the changes so far.
    pub fn ui(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        if ui.button(if self.on { "Done changing" } else { "Change a gem" }).clicked() {
            *self = Swap { on: !self.on, ..Default::default() };
        }
        if !self.on {
            return;
        }
        let t = &s.tracker;
        let mut click = None;
        // Another build can be followed by now.
        let there = |(skill, support): &(String, Option<String>)| t.gem_rows().iter().any(|r| r.skill == *skill && support.as_ref().is_none_or(|z| r.supports(t.boss).contains(z)));
        self.picked = self.picked.take().filter(there);
        card(ui, |ui| {
            let Some((skill, support)) = &self.picked else {
                ui.label("Click the gem below that you want to replace.");
                if t.own_copy().is_none() {
                    ui.label(dim("This makes your own copy. The original stays as it is.").size(14.0));
                }
                return;
            };
            ui.label(head(format!("Replace {}", support.as_ref().unwrap_or(skill)), 17.0));
            if support.is_some() {
                ui.label(dim("The app does not know which supports work with which skill. The game does, so check there first.").size(14.0));
            }
            let field = ui.add(TextEdit::singleline(&mut self.find).hint_text("Find a gem").char_limit(60).desired_width(240.0));
            if std::mem::take(&mut self.fresh) {
                field.request_focus();
                field.scroll_to_me(Some(Align::Center));
            }
            let found = t.gems_for(skill, support.as_deref(), &self.find, 6);
            if found.is_empty() && !self.find.trim().is_empty() {
                ui.label(dim("No gem with that name can go there."));
            }
            for g in found {
                // As short as the cards below, so that a narrow window has room for what the gem needs.
                let mut about = vec![if g.tier > 0 { format!("Uncut {}", g.tier) } else { "A lineage support".into() }];
                about.extend((g.spirit > 0).then(|| format!("{} Spirit", g.spirit)));
                about.extend((!g.weapon.is_empty()).then(|| format!("needs {}", g.weapon)));
                theme::entry(ui, look().raised, Pic::Gem(g), &g.name, &about.join(", "), |ui| {
                    if ui.button("Use").clicked() {
                        click = Some(Click::Change(What::Gem { skill: skill.clone(), support: support.clone(), new: g.name.clone() }));
                    }
                });
            }
        });
        changes(ui, t, &mut click, todo);
        if matches!(click, Some(Click::Change(_))) {
            self.picked = None;
        }
        carry_out(s, click);
    }
}

/// The changes so far, above the gear.
pub fn list(ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
    let mut click = None;
    changes(ui, &s.tracker, &mut click, todo);
    carry_out(s, click);
}

/// Choosing another item on the page of one.
#[derive(Default)]
pub struct Wear {
    on: bool,
    find: String,
    /// What was found, which is only looked for when the text changes.
    found: Vec<Hit>,
}
impl Wear {
    /// `shown` is the build's item that the page is about.
    pub fn ui(&mut self, ui: &mut Ui, s: &mut State, shown: &Item) {
        let Some(slot) = s.tracker.slot_of(shown).map(str::to_owned) else { return };
        let fresh = ui.button(if self.on { "Done changing" } else { "Change this item" }).clicked();
        if fresh {
            *self = Wear { on: !self.on, ..Default::default() };
        }
        if !self.on {
            return;
        }
        let mut click = None;
        card(ui, |ui| {
            ui.label(head(format!("Replace {}", shown.name), 17.0));
            ui.label(dim("Another base keeps the modifiers the author wants, as far as it can have them.").size(14.0));
            let field = ui.add(TextEdit::singleline(&mut self.find).hint_text("Find a unique or a base").char_limit(60).desired_width(240.0));
            if fresh {
                field.request_focus();
            }
            if field.changed() {
                self.found = s.tracker.items_for(&slot, &self.find, 6);
            }
            if self.found.is_empty() && self.find.trim().len() > 1 {
                ui.label(dim("No item with that name can go there."));
            }
            for h in &self.found {
                let (name, base) = match h {
                    Hit::Unique(u) => (u.name.as_str(), u.base.as_str()),
                    Hit::Base(b) => ("", b.name.as_str()),
                    Hit::Stat(_) => continue,
                };
                let Some(b) = ItemData::get().base(base) else { continue };
                let kind = autobuild_core::market::kind_of(b);
                let mut about = if name.is_empty() { kind.to_owned() } else { format!("Unique {base}") };
                if b.level > 1 {
                    about += &format!(", level {}", b.level);
                }
                let pic = Pic::Item(crate::pictures::item_symbol(kind).unwrap_or("gear"), !name.is_empty());
                theme::entry(ui, look().raised, pic, if name.is_empty() { base } else { name }, &about, |ui| {
                    if ui.button("Use").clicked() {
                        click = Some(Click::Change(What::Item { slot: slot.clone(), name: name.to_owned(), base: base.to_owned() }));
                    }
                });
            }
            if s.tracker.own_copy().is_none() {
                ui.label(dim("This makes your own copy. The original stays as it is.").size(14.0));
            }
        });
        carry_out(s, click);
    }
}

fn offer(ui: &mut Ui, t: &Tracker, node: u32, skip: &Skip, click: &mut Option<Click>) {
    ui.label(head(names(t, &[node]), 17.0));
    let mut choice = |ui: &mut Ui, text: &str, around| {
        if ui.button(text).clicked() {
            *click = Some(Click::Change(What::Skip { node, around }));
        }
    };
    if skip.cut.is_empty() {
        choice(ui, "Skip this passive", true);
    } else {
        ui.label(format!("Skipping it cuts off {}.", names(t, &skip.cut)));
        match &skip.around {
            Some(a) => {
                ui.label(format!("To keep the rest, take {} instead. {}", names(t, &a.instead), costs(a)));
                if !a.also.is_empty() {
                    ui.label(dim(format!("No longer needed: {}.", names(t, &a.also))).size(14.0));
                }
                choice(ui, "Skip and go around", true);
            }
            None => _ = ui.label("There is no other way to them that your points allow."),
        }
        choice(ui, "Skip all of these", false);
    }
    if t.own_copy().is_none() {
        ui.label(dim("This makes your own copy. The original stays as it is.").size(14.0));
    }
}
fn costs(a: &Around) -> String {
    let n = a.points.unsigned_abs();
    let points = if n == 1 { "point" } else { "points" };
    match a.points {
        0 => "It costs the same.".into(),
        1.. => format!("It costs {n} more {points}."),
        _ => format!("It saves {n} {points}."),
    }
}

/// Passives by name, with the small ones counted. A single small one has its name too.
fn names(t: &Tracker, ids: &[u32]) -> String {
    const MOST: usize = 4;
    let nodes: Vec<_> = ids.iter().filter_map(|i| t.data.node(*i)).collect();
    if let [n] = nodes[..] {
        return t.node_name(n);
    }
    let mut all: Vec<String> = nodes.iter().filter(|n| n.kind != NodeKind::Small).map(|n| n.name.clone()).collect();
    let small = nodes.len() - all.len();
    if all.len() > MOST {
        let more = all.len() - MOST;
        all.truncate(MOST);
        all.push(format!("{more} more"));
    }
    match small {
        0 => {}
        1 => all.push("1 small passive".into()),
        n => all.push(format!("{n} small passives")),
    }
    autobuild_core::text::listed(&all)
}
