//! What the app keeps on disk, and when it saves.

use super::loot;
use super::{GUIDE, Msg, Post, State};
use crate::way_back;
use autobuild_core::gear::Worn;
use autobuild_core::log::Log;
use autobuild_core::over_time::OverTime;
use autobuild_core::overlay::{Placement, Point};
use autobuild_core::own_copy::{Change, Copies};
use autobuild_core::roster::Roster;
use autobuild_core::rotation::Choice;
use autobuild_core::store;
use autobuild_core::tracker::{Modes, Saved};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub log: Option<PathBuf>,
    /// The key the person chose. The game's own setting is not read, because apps are only allowed to read its log.
    pub tree_key: Option<u8>,
    pub monitor: Option<String>,
    pub overlay: bool,
    /// One of the numbers in [`autobuild_core::overlay::PLACES`].
    pub card_place: u8,
    /// Leave the card where it is, even when the pointer rests on a menu's side.
    pub card_stays: bool,
    /// Say on the overlay how far ahead of the last character this one is.
    pub race: bool,
    /// Size of the guide window, in points at the normal text size.
    pub window: Option<Point>,
    /// Its top left corner on the whole desktop, in pixels, and whether it filled the screen.
    /// Both this and the size are the ones it goes back to when it no longer does.
    pub place: Option<(i32, i32)>,
    pub maximized: bool,
    pub placement: Placement,
    /// Where the game's Build Planner looks for builds, when the person had to choose it.
    pub planner: Option<PathBuf>,
    /// The build that was last put there.
    pub planned: Option<String>,
    /// The folder it went in, so that it can be taken out of there even if another one is used now.
    pub planned_in: Option<PathBuf>,
    pub loot: loot::Saved,
    /// How much larger everything is drawn, for easier reading. None is the normal size.
    pub zoom: Option<f32>,
    pub contrast: bool,
    /// Colours and shapes that colour-blind players can tell apart.
    pub clear: bool,
    /// Leave out the bars that show how much an item changes.
    pub no_bars: bool,
    /// Call characters by their class on screen, for streams.
    pub hide_names: bool,
    /// The page that was open, and the middle and zoom of the map.
    pub page: Option<String>,
    pub map: Option<(f32, f32, f32)>,
    /// The league to search the market in. Empty for the current one, so that an update of the app moves on to the next.
    pub league: String,
    /// Leave the clipboard alone when an item is copied in game.
    pub no_compare: bool,
    /// The player uses a controller, so the answer about an item shows low in the middle: the mouse pointer is not at the item then.
    pub controller: bool,
    /// The key that shows what a copied item sells for, when the person chose another one.
    pub worth_key: Option<u8>,
    /// Solo self-found and hardcore.
    pub modes: Modes,
    /// What the player set about how a build is played, by build.
    pub rotations: HashMap<String, Choice>,
    /// Leave what the others in the party need out of the loot filter.
    pub no_party_marks: bool,
    /// Newer versions of a build that the player does not want, by their id.
    pub declined: Vec<String>,
    /// The step of the first setup that is on screen. None once it is done, and for people who had the app before it.
    pub setup: Option<u8>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Disk {
    pub settings: Settings,
    pub saved: Saved,
    pub worn: Worn,
    #[serde(skip)]
    pub over_time: OverTime,
}

/// Where this app keeps its own files, and the person's home folder.
/// AUTOBUILD_HOME can point both at another folder, for testing.
pub fn folders() -> (PathBuf, PathBuf) {
    let own = std::env::var_os("AUTOBUILD_HOME").map(PathBuf::from);
    let home = own.clone().or_else(dirs::home_dir).unwrap_or_default();
    (own.or_else(dirs::config_dir).unwrap_or_else(|| home.clone()).join("poe2-autobuild"), home)
}
/// The size the guide window had last time.
pub fn saved_window() -> Option<Point> {
    store::load::<Disk>(&folders().0.join("state.json")).0?.settings.window.filter(|w| w.0 > 300.0 && w.1 > 300.0)
}

/// Reads a file of its own for what an earlier version of the app does not know, because that would drop it from the saved state.
pub(super) fn load_apart<T: DeserializeOwned + Default>(dir: &Path, name: &str) -> (PathBuf, T) {
    let file = dir.join(format!("{name}.json"));
    let (what, damaged) = store::load::<T>(&file);
    if damaged {
        let _ = fs::rename(&file, dir.join(format!("{name}-unreadable.json"))); // keep it rather than write over it
    }
    (file, what.unwrap_or_default())
}

pub(super) const VIEW_WAITS: Duration = Duration::from_secs(5);
const LOG_WAITS: Duration = Duration::from_secs(30);

/// The changes in each copy, by the id of the build.
type Changes = HashMap<String, Vec<Change>>;
fn changes(all: &Copies) -> Changes {
    all.iter().map(|(id, c)| (id.clone(), c.changes.clone())).collect()
}

pub(super) struct Files {
    pub writer: store::Writer,
    pub state: PathBuf,
    /// What the log said, in a file of its own.
    pub log: PathBuf,
    /// The build of each character and the groups, and what that file has now. Without that it is written at the next save.
    pub roster: (PathBuf, Option<Roster>),
    /// The player's own copies of builds, and the changes that file has now. What a copy was made from stays the same.
    pub copies: (PathBuf, Option<Changes>),
    /// The numbers of each save in Path of Building.
    pub over_time: PathBuf,
    pub unsaved: bool,
    /// Since when these have changes that are not saved yet. They change often, so they wait a little.
    pub view_unsaved: Option<Instant>,
    pub log_unsaved: Option<Instant>,
}
impl Files {
    /// Also returns what was saved.
    pub fn open(dir: &Path, post: Post) -> (Self, Disk, Log) {
        let _ = fs::create_dir_all(dir);
        let (state, log) = (dir.join("state.json"), dir.join("log.json"));
        let known = state.exists();
        // An earlier version may not be able to read what a later one saved, and then uses what it had before the update.
        let before = |name: &str| way_back::data(dir, name);
        let (mut disk, damaged) = store::load::<Disk>(&state);
        if damaged {
            disk = disk.or_else(|| store::load(&before("state.json")).0);
            let _ = fs::rename(&state, dir.join("state-unreadable.json")); // keep it rather than write over it
        }
        let (mut said, damaged) = store::load::<Log>(&log);
        if damaged {
            said = said.or_else(|| store::load(&before("log.json")).0);
            let _ = fs::remove_file(&log); // the game's log still has most of it
        }
        let writer = store::Writer::new(move |f, e| post.send(Msg::Unsaved(format!("{} could not be saved: {e}", f.display()))));
        let (file, roster): (PathBuf, Roster) = load_apart(dir, "characters");
        let (copies_file, copies): (PathBuf, Copies) = load_apart(dir, "copies");
        let (over_time_file, over_time): (PathBuf, OverTime) = load_apart(dir, "over-time");
        let files = Files { writer, state, log, roster: (file, Some(roster.clone())), copies: (copies_file, Some(changes(&copies))), over_time: over_time_file, unsaved: false, view_unsaved: None, log_unsaved: None };
        let new = || Disk { settings: Settings { setup: (!known).then_some(0), ..Default::default() }, ..Default::default() };
        let mut disk = disk.unwrap_or_else(new);
        (disk.saved.roster, disk.saved.copies, disk.over_time) = (roster, copies, over_time);
        (files, disk, said.unwrap_or_default())
    }
}

impl State {
    /// Something worth keeping has changed.
    pub fn touch(&mut self) {
        self.files.unsaved = true;
    }
    /// Saves what has changed. The view and the log change often, so they are saved together after a moment.
    pub fn save(&mut self) {
        self.save_after(VIEW_WAITS, LOG_WAITS);
    }
    /// Saves everything now, because the app is about to close.
    pub fn save_all(&mut self) {
        self.touch();
        self.save_after(Duration::ZERO, Duration::ZERO);
        self.files.writer.flush();
    }
    fn save_after(&mut self, view: Duration, log: Duration) {
        if self.replaced {
            return;
        }
        if self.due(self.files.log_unsaved, log) {
            self.save_log();
        }
        if std::mem::take(&mut self.tracker.over_time_changed) {
            self.files.writer.save(&self.files.over_time, &self.tracker.over_time);
        }
        self.files.unsaved |= self.due(self.files.view_unsaved, view);
        if !std::mem::take(&mut self.files.unsaved) {
            return;
        }
        self.files.view_unsaved = None;
        let disk = Disk { settings: self.settings.clone(), saved: self.tracker.saved.clone(), worn: self.items.worn.clone(), ..Default::default() };
        self.files.writer.save(&self.files.state, &disk);
        let now = changes(&disk.saved.copies);
        if self.files.copies.1.as_ref() != Some(&now) {
            self.files.writer.save(&self.files.copies.0, &disk.saved.copies);
            self.files.copies.1 = Some(now);
        }
        if self.files.roster.1.as_ref() != Some(&disk.saved.roster) {
            self.files.writer.save(&self.files.roster.0, &disk.saved.roster);
            self.files.roster.1 = Some(disk.saved.roster);
        }
    }
    pub(super) fn save_log(&mut self) {
        self.files.log_unsaved = None;
        self.files.writer.save(&self.files.log, &self.tracker.log);
    }
    /// Whether a change has waited long enough. If not, this makes sure that someone looks again.
    pub(super) fn due(&self, since: Option<Instant>, wait: Duration) -> bool {
        let Some(left) = since.map(|t| wait.saturating_sub(t.elapsed())) else { return false };
        if !left.is_zero() {
            self.post.ctx.request_repaint_after_for(left, GUIDE);
        }
        left.is_zero()
    }
}
