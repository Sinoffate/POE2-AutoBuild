//! The Characters page: the build each one follows, and groups of characters with their builds.

use super::*;
use crate::time::minutes_since;
use autobuild_core::gear::ago;
use autobuild_core::pob::Import;
use autobuild_core::roster::{Follows, Group, MOST_GROUPS, NAME};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Characters {
    /// The name of a new group.
    pub(super) name: String,
    /// The group that is being changed, and its name as it is typed, which can end in a space or be empty for a moment.
    changing: Option<(usize, String)>,
    /// The one that was deleted last, and where it was.
    deleted: Option<(usize, Group)>,
}

/// What a click asks for. Carried out once the page is drawn.
enum Act {
    Follow(String),
    Build(String, String),
    /// Whose the Path of Building save of a class is.
    Save(String, String),
    New,
    Use(usize),
    Update(usize),
    Rename(usize, String),
    Add(usize, String),
    Member(usize, String, String),
    Remove(usize, String),
    Delete(usize),
    Undo,
}

impl Characters {
    pub(super) fn ui(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        let mut act = None;
        title(ui, "Characters", "Each one keeps its build, with the gems and gear you chose for it.");
        let t = &s.tracker;
        let followed = t.me.as_ref().map(|m| m.name.as_str());
        let follows = &t.saved.roster.follows;
        let names: BTreeSet<&str> = t.characters.all.iter().map(|c| c.name.as_str()).chain(follows.keys().map(String::as_str)).collect();
        if names.is_empty() {
            ui.label("Your characters show here once they level up. A new character shows at level 2, because the game's log does not name it before.");
        }
        for (save, fit) in t.unclear() {
            act = act.or(whose(ui, t, save, fit).map(|who| Act::Save(save.class.clone(), who)));
        }
        if names.is_empty() && !t.points(None).is_empty() {
            let room = Room { lines: 2, right: 74.0 };
            pictured(ui, Pic::Symbol("history"), (look().panel, false), "Your character over time", "From your saves in Path of Building", room, |ui| {
                if ui.button("Open").clicked() {
                    todo.push(Do::OverTime(None));
                }
            });
        }
        for name in &names {
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let pictures = pictures::of(ui.ctx());
                    let (r, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
                    // Only the class of the character that is followed is unpacked.
                    if followed == Some(name) && pictures.has_class() {
                        pictures.face(ui.painter(), r);
                    } else {
                        pictures.draw(ui.painter(), Pic::Symbol("characters"), r.center(), 42.0, false);
                    }
                    ui.label(head(t.shown(name), 15.5));
                    if let Some(c) = t.characters.get(name) {
                        ui.label(dim(format!("Level {} {}", c.level, c.class)));
                    }
                    if followed == Some(name) {
                        ui.label(RichText::new("Following").color(NEXT));
                    } else if t.characters.get(name).is_some() && ui.button("Follow").clicked() {
                        act = Some(Act::Follow((*name).into()));
                    }
                    if !t.points(Some(name)).is_empty() && ui.button("Over time").clicked() {
                        todo.push(Do::OverTime(Some((*name).into())));
                    }
                });
                if let Some(id) = build(ui, t, name, follows.get(*name), "now") {
                    act = Some(Act::Build((*name).into(), id));
                }
                if let Some((save, fit)) = t.saved_as(name) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(dim(format!("Uses {}.", describe(t, save))).size(14.0));
                        for other in fit.iter().filter(|o| o != name) {
                            if ui.small_button(format!("It is {}'s", t.shown(other))).clicked() {
                                act = Some(Act::Save(save.class.clone(), other.clone()));
                            }
                        }
                    });
                }
            });
        }
        if !names.is_empty() {
            ui.label(dim("Is one missing? A new character shows at level 2, an older one at its next level-up.").size(14.0));
        }
        ui.add_space(8.0);
        ui.label(head("Groups", 17.0));
        ui.label(dim("A set of characters and their builds. Use one, and all of them switch to those builds."));
        let groups = &t.saved.roster.groups;
        self.changing = self.changing.take().filter(|(i, _)| *i < groups.len());
        if groups.len() < MOST_GROUPS {
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.name).hint_text("Name of a new group").char_limit(NAME).desired_width(220.0));
                if ui.add_enabled(!self.name.trim().is_empty() && !follows.is_empty(), egui::Button::new("Save as a group")).clicked() {
                    act = Some(Act::New);
                }
            });
            ui.label(dim("It starts with the characters and builds above.").size(14.0));
        } else {
            ui.label(format!("You have {MOST_GROUPS} groups, which is the most. Delete one to make another."));
        }
        if self.deleted.is_some() {
            ui.horizontal(|ui| {
                ui.label(dim("The group is deleted. Your builds and characters are not."));
                if ui.button("Undo").clicked() {
                    act = Some(Act::Undo);
                }
            });
        }
        for (i, g) in groups.iter().enumerate() {
            ui.push_id(i, |ui| card(ui, |ui| self.group(ui, t, i, g, &mut act)));
        }
        if let Some(a) = act {
            self.carry_out(s, a);
        }
    }

    fn group(&mut self, ui: &mut Ui, t: &Tracker, i: usize, g: &Group, act: &mut Option<Act>) {
        let changing = self.changing.as_ref().is_some_and(|c| c.0 == i);
        ui.horizontal_wrapped(|ui| {
            if let Some((_, name)) = self.changing.as_mut().filter(|_| changing) {
                if ui.add(TextEdit::singleline(name).char_limit(NAME).desired_width(220.0)).changed() {
                    *act = Some(Act::Rename(i, name.clone()));
                }
            } else {
                ui.label(head(&g.name, 15.5));
            }
            if t.group_in_use(g) {
                ui.label(RichText::new("In use").color(NEXT));
            } else if ui.add_enabled(!g.members.is_empty(), egui::Button::new("Use")).clicked() {
                *act = Some(Act::Use(i));
            }
            if ui.button(if changing { "Done" } else { "Change" }).clicked() {
                self.changing = (!changing).then(|| (i, g.name.clone()));
            }
            if ui.button("Delete").clicked() {
                *act = Some(Act::Delete(i));
            }
        });
        for (who, f) in &g.members {
            if !changing {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{}:", t.shown(who)));
                    ui.label(if t.has_build(&f.build) { RichText::new(with_sets(f)).color(look().dim) } else { RichText::new(missing(f)).color(BAD) });
                });
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(t.shown(who));
                if let Some(id) = build(ui, t, who, Some(f), "group") {
                    *act = Some(Act::Member(i, who.clone(), id));
                }
                if ui.button("Remove").clicked() {
                    *act = Some(Act::Remove(i, who.clone()));
                }
            });
        }
        if g.members.is_empty() {
            ui.label(dim("Nobody is in this group."));
        }
        if changing {
            ui.horizontal_wrapped(|ui| {
                for who in t.saved.roster.follows.keys().filter(|w| !g.members.contains_key(*w)) {
                    if ui.button(format!("Add {}", t.shown(who))).clicked() {
                        *act = Some(Act::Add(i, who.clone()));
                    }
                }
            });
            if !t.group_in_use(g) && ui.button("Take over the builds they have now").clicked() {
                *act = Some(Act::Update(i));
            }
        }
    }

    fn carry_out(&mut self, s: &mut State, a: Act) {
        let before = (s.tracker.build().id.clone(), s.tracker.me.as_ref().map(|m| m.name.clone()));
        let t = &mut s.tracker;
        match a {
            Act::Follow(who) => t.choose_character(&who),
            Act::Build(who, id) => t.set_build(&who, &id),
            Act::Save(class, who) => t.give_save(&class, &who),
            Act::New => {
                if t.add_group(&self.name) {
                    self.name.clear();
                    self.deleted = None;
                }
            }
            Act::Use(i) => t.use_group(i),
            Act::Update(i) => t.update_group(i),
            Act::Rename(i, name) => t.rename_group(i, &name),
            Act::Add(i, who) => t.add_member(i, &who),
            Act::Member(i, who, id) => t.set_member(i, &who, &id),
            Act::Remove(i, who) => t.remove_member(i, &who),
            Act::Delete(i) => {
                self.deleted = t.remove_group(i).map(|g| (i, g));
                self.changing = None;
            }
            Act::Undo => {
                if let Some((i, g)) = self.deleted.take() {
                    t.put_back_group(i, g);
                    self.changing = None;
                }
            }
        }
        s.recentre |= before != (s.tracker.build().id.clone(), s.tracker.me.as_ref().map(|m| m.name.clone()));
        s.touch();
    }
}

/// Such as "the Path of Building save Main.xml, level 61, saved 2 hours ago".
fn describe(t: &Tracker, save: &Import) -> String {
    let what = match &save.file {
        None => "the Path of Building code you pasted".into(),
        // Many are called like the character.
        Some(_) if t.hide_names => "a Path of Building save".into(),
        Some(f) => format!("the Path of Building save {f}"),
    };
    let when = minutes_since(&save.at).map_or(save.at.clone(), ago);
    format!("{what}, level {}, saved {when}", save.level)
}
/// Asks which character a save is of. Gives back the one that was clicked.
pub(super) fn whose(ui: &mut Ui, t: &Tracker, save: &Import, names: &[String]) -> Option<String> {
    let mut who = None;
    card(ui, |ui| {
        ui.label(head(format!("Which {} did you save?", save.class), 15.5));
        ui.label(dim(format!("This is about {}. It fits more than one character, so until you say, the app goes by the game's log alone.", describe(t, save))));
        ui.horizontal_wrapped(|ui| {
            for n in names {
                if ui.button(t.shown(n)).clicked() {
                    who = Some(n.clone());
                }
            }
        });
    });
    who
}

fn missing(f: &Follows) -> String {
    format!("{} is missing, because it was deleted", if f.name.is_empty() { "The build" } else { &f.name })
}
/// The build, with the sets that were chosen by hand.
fn with_sets(f: &Follows) -> String {
    let sets: Vec<&str> = [&f.sets.gems, &f.sets.items].into_iter().flatten().map(|s| s.1.as_str()).filter(|n| !n.is_empty()).collect();
    match sets[..] {
        [] => f.name.clone(),
        [a, b] if a != b => format!("{}, {a} and {b}", f.name),
        [a, ..] => format!("{}, {a}", f.name),
    }
}

/// Shows the build of a character. Gives back another one that was picked, out of those for its class.
fn build(ui: &mut Ui, t: &Tracker, who: &str, f: Option<&Follows>, place: &str) -> Option<String> {
    let gone = f.filter(|f| !t.has_build(&f.build));
    if let Some(f) = gone {
        ui.label(RichText::new(format!("{}. Pick another one.", missing(f))).color(BAD));
    }
    let now = f.filter(|_| gone.is_none());
    let class = t.characters.get(who).map(|c| c.class.as_str());
    let mut picked = None;
    let text = now.map_or("Pick a build".into(), with_sets);
    ComboBox::from_id_salt((place, who)).width(320.0_f32.min(ui.available_width() - 10.0)).truncate().selected_text(text).show_ui(ui, |ui| {
        let mut any = false;
        for b in t.builds().filter(|b| class.is_none_or(|c| b.fits_class(c, t.data))) {
            any = true;
            let on = now.is_some_and(|f| f.build == b.id);
            if ui.selectable_label(on, &b.name).clicked() && !on {
                picked = Some(b.id.clone());
            }
        }
        if !any {
            ui.label("You have no build for this class yet. Add one on the Builds page.");
        }
    });
    picked
}
