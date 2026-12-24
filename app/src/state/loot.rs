//! The loot filter for the followed build. The player saves it the first time, and from then on it keeps up with the character.

use super::{Msg, State, party};
use autobuild_core::loot::{self, Kept, Theirs, Want};
use autobuild_core::planner;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// What was chosen and saved last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The file of the player's own filter. None until they choose, and empty for no other filter.
    pub under: Option<String>,
    /// What the saved filter highlights. Empty before the first time.
    pub wants: Vec<String>,
    pub level: u8,
    /// Stands for what it marks for the party, without saying what that is. Zero for nothing.
    pub party: u64,
    /// Which filter is under the saved one. None when an earlier version saved it.
    pub base: Option<String>,
    /// The player saves it again themselves.
    pub by_hand: bool,
}
/// What a filter was kept up to date with, and how that went.
pub struct Update {
    saved: Saved,
    went: Result<Kept, String>,
    /// Only what it marks for the party is new.
    party_only: bool,
}

/// The build, its sets, the level and the kind of enemy that a list was made for.
type For = (String, [usize; 2], u8, bool);
#[derive(Default)]
pub struct Loot {
    pub wants: Vec<Want>,
    made: Option<(For, Instant)>,
    /// The player's own filters. None until the folder was looked at.
    pub found: Option<Vec<Theirs>>,
    looked: Option<Instant>,
    /// How saving went: text, and whether it is a problem.
    pub said: (String, bool),
    /// Until when the overlay says that the game has to load the new filter.
    pub load_until: Option<Instant>,
    /// Since when there may be something new to highlight.
    news_from: Option<Instant>,
    /// When the filter was last compared with what the character needs, and whether that still goes on.
    kept: Option<Instant>,
    keeping: bool,
}
/// Gems that were ticked in the meantime show after this time.
const FRESH: Duration = Duration::from_millis(500);
/// And filters that were added to the folder after this one.
const LOOK_AGAIN: Duration = Duration::from_secs(10);
/// Several things often change at once, such as a level and then the gems. The filter waits this long for the rest.
const SETTLES: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 5 });
/// And it is written no more often than this, because the player has to load each new one.
const REST: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 60 });
/// A copied filter can get a new version while nothing else changes. This is how often that is looked for.
const COPY_AGAIN: Duration = Duration::from_secs(600);
/// How long the overlay says that there is a new filter.
const LOAD_FOR: Duration = Duration::from_secs(120);
/// The game's chat command that loads the chosen filter again (<https://poe2db.tw/us/Commands>, December 24, 2026). The game
/// does not do that by itself when the file changes, and this app never types for the player.
pub const LOAD: &str = "/reloaditemfilter";

#[cfg(test)]
impl Loot {
    pub fn keeping_now(&self) -> bool {
        self.keeping
    }
}

impl State {
    /// Brings the list of what the filter highlights up to date, and looks for the player's filters on another thread.
    pub fn check_loot(&mut self) {
        let t = &self.tracker;
        let now = (t.build().id.clone(), t.using(), t.level(), t.boss);
        if self.loot.made.as_ref().is_none_or(|(made, at)| *made != now || at.elapsed() > FRESH) {
            self.loot.wants = loot::wants(t);
            self.loot.made = Some((now, Instant::now()));
        }
        if self.loot.looked.is_none_or(|l| l.elapsed() > LOOK_AGAIN) {
            self.loot.looked = Some(Instant::now());
            let (chosen, documents, log, post) = (self.settings.planner.clone(), self.builds.documents.clone(), self.log.path.clone(), self.post.clone());
            thread::spawn(move || post.send(Msg::Filters(folder(chosen, &documents, log.as_deref()).map_or(vec![], |d| loot::found(&d)))));
        }
    }
    /// Which of their own filters the player chose. The only one there is needs no choice.
    pub fn own_filter(&self) -> Option<&str> {
        let found = self.loot.found.as_deref().unwrap_or_default();
        match (&self.settings.loot.under, found) {
            (Some(u), _) if u.is_empty() || found.iter().any(|t| t.file == *u) => Some(u),
            (_, [only]) => Some(&only.file),
            (_, []) => Some(""),
            _ => None,
        }
    }
    /// Whether the build needs other things than the saved filter highlights.
    pub fn loot_changed(&self) -> bool {
        !self.settings.loot.wants.is_empty() && !self.loot.wants.iter().map(|w| &w.text).eq(&self.settings.loot.wants)
    }
    /// Whether the saved filter marks something else for the party than what the others need now.
    pub fn party_marks_changed(&self) -> bool {
        self.settings.loot.party != party::sum(&self.marked())
    }
    /// Something changed that the filter may have to follow.
    pub(super) fn filter_news(&mut self) {
        self.loot.news_from.get_or_insert_with(Instant::now);
    }
    /// Brings the saved filter up to date with the character and the party, away from the thread that draws. `news` is whether anything
    /// happened that can change what the character needs.
    pub(super) fn keep_filter(&mut self, news: bool) {
        self.loot.load_until.take_if(|t| *t <= Instant::now());
        if self.settings.loot.wants.is_empty() || self.settings.loot.by_hand {
            self.loot.news_from = None;
            return;
        }
        if news {
            self.filter_news();
        }
        let Some(from) = self.loot.news_from.filter(|_| !self.loot.keeping) else { return };
        let rest = self.loot.kept.map_or(Duration::ZERO, |k| (k + REST).saturating_duration_since(from));
        if !self.due(Some(from), SETTLES.max(rest)) {
            return;
        }
        // After a start it takes a moment until the party is there. Its marks stay in the filter until then.
        if self.party.is_opening() {
            return;
        }
        self.loot.news_from = None;
        let marked = self.marked();
        let party = party::sum(&marked);
        let t = &self.tracker;
        // A level that is only looked at, or a character of another class, is not what the player plays now.
        let plays = t.live && t.browse.is_none() && t.me.as_ref().is_some_and(|m| t.build().fits_class(&m.class, t.data));
        let (Some(under), true) = (self.settings.loot.under.clone(), plays) else { return };
        let (wants, last) = (loot::wants(t), &self.settings.loot);
        let same = wants.iter().map(|w| &w.text).eq(&last.wants) && last.base.as_ref() == Some(&under);
        let copy = loot::is_copy(&under) && self.loot.kept.is_none_or(|k| k.elapsed() > COPY_AGAIN);
        // While the party's file cannot be read, nobody knows what to mark, and that alone is no reason to take the marks out.
        let party_only = same && party != last.party && !self.party.unread;
        if wants.is_empty() || (same && !copy && !party_only) {
            return;
        }
        self.loot.kept = Some(Instant::now());
        self.loot.keeping = true;
        let saved = Saved { under: Some(under.clone()), wants: wants.iter().map(|w| w.text.clone()).collect(), level: t.level(), party, base: Some(under.clone()), by_hand: false };
        let about = about(&t.build().name, t.level());
        let (chosen, documents, log, post) = (self.settings.planner.clone(), self.builds.documents.clone(), self.log.path.clone(), self.post.clone());
        thread::spawn(move || {
            let keep = || {
                let d = folder(chosen, &documents, log.as_deref()).ok_or("the game's folder was not found")?;
                let found = loot::found(&d);
                let theirs = found.iter().find(|t| t.file == under);
                if theirs.is_none() && !under.is_empty() {
                    return Err("your own filter is no longer there".to_owned());
                }
                loot::keep(&d, &wants, &marked, &about, theirs).map_err(|e| e.to_string())
            };
            post.send(Msg::FilterKept(Update { went: keep(), saved, party_only }));
        });
    }
    pub(super) fn filter_kept(&mut self, u: Update) {
        self.loot.keeping = false;
        match u.went {
            Ok(Kept::Gone) => {
                self.settings.loot.wants.clear();
                self.touch();
                self.loot.load_until = None;
                self.loot.said = ("The filter was deleted, so it is no longer kept up to date. Save it to have it again.".into(), false);
            }
            Ok(k) => {
                // What the player chose in the meantime stays, and the next look sees that the file is different.
                let now = &self.settings.loot;
                self.settings.loot = Saved { under: now.under.clone(), by_hand: now.by_hand, ..u.saved };
                self.touch();
                if k == Kept::Changed && u.party_only {
                    // Nothing over the game about this, because it changes with every member who finds something.
                    self.loot.said = (format!("Updated for your party. Type {LOAD} in the game's chat to load it."), false);
                } else if k == Kept::Changed {
                    self.loot.load_until = Some(Instant::now() + LOAD_FOR);
                    self.loot.said = (format!("Updated for level {}. Type {LOAD} in the game's chat to load it.", self.settings.loot.level), false);
                }
            }
            Err(e) => self.loot.said = (format!("The filter could not be brought up to date: {e}."), true),
        }
    }
    /// Saves the filter in the game's folder, or asks for that folder.
    pub fn save_filter(&mut self) {
        match folder(self.settings.planner.clone(), &self.builds.documents, self.log.path.as_deref()) {
            Some(d) => self.write_filter(&d),
            None => {
                self.loot.said = ("The game's folder was not found. Choose Path of Exile 2 in My Games, inside your Documents.".into(), true);
                self.answer(rfd::AsyncFileDialog::new().set_title("Choose Documents, My Games, Path of Exile 2").set_directory(&self.home).pick_folder(), Msg::FilterFolder);
            }
        }
    }
    /// Uses the folder the person chose, if it is the game's. They may have filters there, so nothing is saved yet.
    pub(super) fn filter_folder_chosen(&mut self, d: &Path) {
        if let Some(d) = planner::chosen(d) {
            self.settings.planner = Some(d);
            self.loot.looked = None;
            self.loot.said = ("The folder was found. Check which filter you use, then save.".into(), false);
            self.touch();
        } else {
            self.loot.said = ("That is not the game's folder. Choose Path of Exile 2 in My Games, inside your Documents.".into(), true);
        }
    }
    fn write_filter(&mut self, folder: &Path) {
        // The list on screen can be old by now, and with it the choice.
        self.loot.found = Some(loot::found(folder));
        let Some(under) = self.own_filter().map(str::to_owned) else {
            self.loot.said = ("Choose the filter you use first.".into(), true);
            return;
        };
        self.loot.wants = loot::wants(&self.tracker);
        let theirs = self.loot.found.iter().flatten().find(|t| t.file == under);
        let (name, level) = (&self.tracker.build().name, self.tracker.level());
        let marked = self.marked();
        self.loot.said = match loot::save(folder, &self.loot.wants, &marked, &about(name, level), theirs) {
            Ok(()) => {
                let wants = self.loot.wants.iter().map(|w| w.text.clone()).collect();
                self.settings.loot = Saved { base: Some(under.clone()), under: Some(under), wants, level, party: party::sum(&marked), by_hand: self.settings.loot.by_hand };
                self.touch();
                (format!("Saved. In the game, open Options, then Game, and choose \"{}\" as your item filter. If it is chosen already, type {LOAD} in chat.", loot::FILE.trim_end_matches(".filter")), false)
            }
            Err(e) => (format!("The filter could not be saved: {e}."), true),
        };
    }
}
fn about(build: &str, level: u8) -> String {
    format!("For {build} at level {level}")
}
/// The game's folder for filters, which is the one that its folder for builds is in.
fn folder(chosen: Option<PathBuf>, documents: &[PathBuf], log: Option<&Path>) -> Option<PathBuf> {
    let builds = chosen.filter(|d| d.parent().is_some_and(Path::is_dir)).or_else(|| planner::folder(documents, log))?;
    builds.parent().map(Path::to_owned)
}
