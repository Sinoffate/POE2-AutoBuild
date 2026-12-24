//! The loot filter for the followed build, which is only saved when the player asks for it.

use super::{Msg, State, party};
use autobuild_core::loot::{self, Theirs, Want};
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
}
/// Gems that were ticked in the meantime show after this time.
const FRESH: Duration = Duration::from_millis(500);
/// And filters that were added to the folder after this one.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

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
        self.loot.said = match loot::save(folder, &self.loot.wants, &marked, &format!("For {name} at level {level}"), theirs) {
            Ok(()) => {
                self.settings.loot = Saved { under: Some(under), wants: self.loot.wants.iter().map(|w| w.text.clone()).collect(), level, party: party::sum(&marked) };
                self.touch();
                (format!("Saved. In the game, open Options, then Game, and choose \"{}\" as your item filter. If it is chosen already, reload it there.", loot::FILE.trim_end_matches(".filter")), false)
            }
            Err(e) => (format!("The filter could not be saved: {e}."), true),
        };
    }
}
/// The game's folder for filters, which is the one that its folder for builds is in.
fn folder(chosen: Option<PathBuf>, documents: &[PathBuf], log: Option<&Path>) -> Option<PathBuf> {
    let builds = chosen.filter(|d| d.parent().is_some_and(Path::is_dir)).or_else(|| planner::folder(documents, log))?;
    builds.parent().map(Path::to_owned)
}
