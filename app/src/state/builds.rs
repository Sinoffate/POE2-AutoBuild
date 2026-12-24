//! Builds and characters: adding one, popular ones from the build sites, and the game's own Build Planner.

use super::{Msg, State};
use crate::net;
use crate::time::stamp;
use autobuild_core::build::{Build, Credit};
use autobuild_core::check::{self, Report};
use autobuild_core::newer;
use autobuild_core::own_copy::What;
use autobuild_core::planner;
use autobuild_core::pob::{self, Origin};
use autobuild_core::sources::{self, Found, Sources};
use autobuild_core::switch::{self, Compared, From};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::SystemTime;

/// Builds from the build sites.
#[derive(Default)]
pub struct Popular {
    pub builds: Vec<Build>,
    /// Left out because they are for another patch.
    pub skipped: usize,
    /// When the sites were last reached, in seconds since 1970. 0 for never.
    pub at: u64,
    pub busy: bool,
    pub wrong: Vec<String>,
    /// What to know about each of the builds, in the same order.
    pub reports: Vec<Report>,
}
/// An id for a build that no site gives one to: the time, or the next number when that one was given out already. Two builds
/// with one id would be one build.
fn new_id(kind: &str) -> String {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    let next = |last: u64| now.max(last + 1);
    let last = LAST.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |last| Some(next(last))).unwrap_or_default();
    format!("{kind}-{}", next(last))
}
#[cfg(test)]
#[test]
fn no_two_builds_get_the_same_id() {
    let mut all: Vec<_> = (0..1000).map(|_| new_id("copy")).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 1000);
}
pub(super) fn seconds() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}
/// Opening the app again within this many seconds shows the saved list without asking the sites again, which are small.
const RECENT: u64 = 6 * 60 * 60;
/// The same while the list is empty, because the builds could not be loaded.
const RECENT_EMPTY: u64 = 10 * 60;
/// How many declined versions are remembered.
const MOST_DECLINED: usize = 200;

/// Whether a list is old enough at `now` to look for builds again. A clock that was set back does not keep it from that.
fn is_old(found: &Found, now: u64) -> bool {
    now.abs_diff(found.at) > if found.items.is_empty() { RECENT_EMPTY } else { RECENT }
}

/// What a comparison was made of: the followed build, the other one, and the character's passives, unspent points and level.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pair {
    builds: [String; 2],
    have: Vec<u32>,
    free: usize,
    level: Option<u8>,
}

pub struct Builds {
    /// `Documents` folders the game may use.
    pub(super) documents: Vec<PathBuf>,
    pub popular: Popular,
    /// What to know about the followed build.
    pub report: Report,
    /// And about each of the person's own builds, in their order.
    pub saved: Vec<Report>,
    /// The followed build, the age of the prices, the league and whether it is solo self-found, which the reports are for.
    reported: Option<(String, i64, String, bool)>,
    /// The build that was compared last with the followed one, and how they differ once that is worked out.
    compared: (Pair, Option<Compared>),
    /// How adding a build is going: text, and whether it is a problem.
    pub adding: (String, bool),
    /// A build was just added, so the form can be emptied.
    pub added: bool,
    /// How putting the build in the game went: text, and whether it is a problem.
    pub planning: (String, bool),
}
impl Builds {
    pub(super) fn new(documents: Vec<PathBuf>) -> Self {
        Builds { documents, popular: Popular::default(), report: Report::default(), saved: vec![], reported: None, compared: Default::default(), adding: Default::default(), added: false, planning: Default::default() }
    }
    /// Has what is said about the builds worked out again, for when one was replaced by another with the same id.
    pub(super) fn changed(&mut self) {
        self.reported = None;
        self.compared = Default::default();
    }
}

impl State {
    /// Makes the reports on all builds again, if a build, the prices, the league or the mode changed since the last time.
    pub fn check_builds(&mut self) {
        let (b, at, league, solo) = (self.tracker.build(), self.prices.list.at, &self.settings.league, self.settings.modes.solo);
        let prices = (!solo).then_some(&self.prices.list);
        let same = |(id, a, l, s): &(String, i64, String, bool)| (id, *a, l, *s) == (&b.id, at, league, solo);
        let p = &mut self.builds.popular;
        if self.builds.reported.as_ref().is_some_and(same) && p.reports.len() == p.builds.len() && self.builds.saved.len() == self.tracker.saved.builds.len() {
            return;
        }
        p.reports = p.builds.iter().map(|b| check::report(b, prices, league)).collect();
        self.builds.saved = self.tracker.saved.builds.iter().map(|b| check::report(b, prices, league)).collect();
        self.builds.report = check::report(b, prices, league);
        self.builds.reported = Some((b.id.clone(), at, league.clone(), solo));
    }
    /// How a build differs from the followed one, and how to switch to it. None while that is being worked out on another thread.
    pub fn compare_builds(&mut self, b: &Build) -> Option<&Compared> {
        let t = &self.tracker;
        let a = t.build();
        let me = t.me.as_ref().filter(|m| m.known > 0 && a.fits_class(&m.class, t.data));
        let mut have: Vec<u32> = me.iter().flat_map(|m| &m.have).copied().collect();
        have.sort_unstable();
        // Without a character, the price is for the level that the followed build was made at. Level 1 means that its author never set it.
        let level = me.map(|m| m.level).or(a.check.as_ref().and_then(|c| c.level).filter(|l| *l > 1));
        let free = me.and_then(|m| m.free).map_or(0, |f| f.max(0) as usize);
        let pair = Pair { builds: [a.id.clone(), b.id.clone()], have, free, level };
        if self.builds.compared.0 != pair {
            let from = From { have: me.map(|m| m.have.clone()), free, level, unsure: me.is_some_and(|m| m.missed || !t.guessed.is_empty()) };
            let (a, b, data, post) = (a.clone(), b.clone(), t.data, self.post.clone());
            self.builds.compared = (pair.clone(), None);
            thread::spawn(move || post.send(Msg::BuildsCompared(pair, switch::compare(&a, &b, &from, data))));
        }
        self.builds.compared.1.as_ref()
    }
    /// Shows a comparison, unless it is for another pair by now.
    pub(super) fn builds_compared(&mut self, pair: Pair, c: Compared) {
        if self.builds.compared.0 == pair {
            self.builds.compared.1 = Some(c);
        }
    }
    /// Adds a build from a link, an export code or the text of a saved build file.
    /// `named` is what the person typed for its name and its author, both of which may be empty.
    pub fn add_build(&mut self, text: &str, named: [String; 2]) {
        let text = text.trim().to_owned();
        if !text.starts_with("http") {
            return self.add_text(Ok(text), &named, None);
        }
        self.builds.adding = ("Getting the build…".into(), false);
        let post = self.post.clone();
        thread::spawn(move || post.send(Msg::Fetched(sources::code(&text, &net::get), named, text)));
    }
    pub(super) fn add_text(&mut self, text: pob::Result<String>, [name, author]: &[String; 2], url: Option<String>) {
        let made = text.and_then(|t| pob::to_xml(&t)).and_then(|x| Ok((Build::from_export(pob::read_export(&x)?, self.tracker.data)?, x)));
        match made {
            Ok((mut b, xml)) => {
                if !name.trim().is_empty() {
                    b.name = name.trim().chars().take(60).collect();
                }
                b.url = url;
                b.credit = Credit::typed(author);
                b.id = new_id("own");
                self.builds.adding = (format!("Added {}. You are following it now.", b.name), false);
                self.builds.added = true;
                self.keep_export(&b.id, &xml);
                self.follow_build(b);
            }
            Err(e) => self.builds.adding = (e, true),
        }
    }
    /// Keeps a build and follows it.
    pub fn follow_build(&mut self, b: Build) {
        self.say = (format!("Now following {}.", b.name), false);
        self.tracker.add(b);
        // It can replace an older copy with the same id.
        self.builds.changed();
        self.recentre = true;
        self.touch();
    }
    /// Changes the followed build, in a copy of the player's own.
    pub fn change_build(&mut self, what: What) {
        let from = self.tracker.build().id.clone();
        self.tracker.change(what, &new_id("copy"));
        let id = self.tracker.build().id.clone();
        if id != from
            && let Some(r) = self.settings.rotations.get(&from).cloned()
        {
            self.settings.rotations.insert(id, r);
        }
        self.build_changed();
    }
    /// Takes back one change of the followed copy, or all of them.
    pub fn undo_change(&mut self, one: Option<usize>) {
        match one {
            Some(i) => self.tracker.undo_change(i),
            None => self.tracker.undo_changes(),
        }
        self.build_changed();
    }
    fn build_changed(&mut self) {
        self.builds.changed();
        self.count_again();
        // The game still has the build as it was.
        if self.settings.planned.as_ref() == Some(&self.tracker.build().id) {
            self.settings.planned = None;
            self.builds.planning = Default::default();
        }
        self.touch();
    }
    pub fn choose_build_file(&mut self) {
        self.ask(rfd::AsyncFileDialog::new().set_title("Open a saved build").add_filter("Path of Building", &["xml", "txt"]), Msg::BuildFile);
    }
    /// Puts the followed build in the folder of the game's own Build Planner, or asks for that folder.
    pub fn show_in_game(&mut self) {
        match self.planner_folder() {
            Some(d) => self.write_plan(&d),
            None => {
                self.builds.planning = ("The game's folder was not found. Choose Path of Exile 2 in My Games, inside your Documents.".into(), true);
                self.answer(rfd::AsyncFileDialog::new().set_title("Choose Documents, My Games, Path of Exile 2").set_directory(&self.home).pick_folder(), Msg::PlannerFolder);
            }
        }
    }
    pub(super) fn planner_folder(&self) -> Option<PathBuf> {
        self.settings.planner.clone().filter(|d| d.parent().is_some_and(Path::is_dir)).or_else(|| planner::folder(&self.builds.documents, self.log.path.as_deref()))
    }
    fn write_plan(&mut self, folder: &Path) {
        let b = self.tracker.build();
        self.builds.planning = match planner::write(folder, &planner::plan(b, self.tracker.data)) {
            Ok(()) => {
                let text = format!("Done. In the game, open your passive tree, click the Build Planner icon in the top left corner and choose \"{}\".", b.name);
                self.settings.planned = Some(b.id.clone());
                // Leave no older build behind in another copy of the game.
                if let Some(old) = self.settings.planned_in.replace(folder.to_owned()).filter(|old| old != folder) {
                    let _ = planner::remove(&old);
                }
                self.touch();
                (text, false)
            }
            Err(e) => (format!("The build could not be put in the game: {e}."), true),
        };
    }
    pub fn take_out_of_game(&mut self) {
        self.builds.planning = match self.settings.planned_in.as_deref().map_or(Ok(()), planner::remove) {
            Ok(()) => {
                (self.settings.planned, self.settings.planned_in) = (None, None);
                self.touch();
                ("Taken out of the game.".into(), false)
            }
            Err(e) => (format!("The build could not be taken out: {e}."), true),
        };
    }
    /// Shows the saved list from the build sites, then checks the sites for new builds.
    /// `now` checks even when that was done a moment ago.
    pub fn find_builds(&mut self, now: bool) {
        if self.builds.popular.busy {
            return;
        }
        self.builds.popular.busy = true;
        let (file, post, data) = (self.files.state.with_file_name("popular.json"), self.post.clone(), self.tracker.data);
        // More builds are listed than the app loads, so a newer version of the followed one comes first.
        let author = self.tracker.build().credit.as_ref().and_then(|c| c.page.clone());
        thread::spawn(move || {
            let mut found: Found = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let from = Sources { first: author, ..Sources::default() };
            // Before the first look at it, because the sites may not be reached.
            from.leave_out(&mut found);
            let show = |found: &Found, busy, wrong| {
                let (builds, skipped) = sources::builds(found, data);
                post.send(Msg::Popular(Popular { builds, skipped, at: found.at, busy, wrong, reports: vec![] }));
            };
            let check = now || is_old(&found, seconds());
            show(&found, check, vec![]);
            if check {
                let (new, wrong) = sources::refresh(&from, &found, seconds(), &net::get);
                if let Some(new) = new {
                    found = new;
                    // Without a saved copy the next start only has to load them again.
                    let _ = serde_json::to_vec(&found).map(|b| fs::write(&file, b));
                }
                show(&found, false, wrong);
            }
        });
    }
    /// The newest version of the followed build that its author lists, unless the player declined it or already has it. For the
    /// player's own copy it is one of the build that was copied.
    pub fn newer_version(&self) -> Option<&Build> {
        let known = |id: &str| self.settings.declined.iter().any(|d| d == id) || self.tracker.has_build(id);
        let followed = self.tracker.own_copy().and_then(|c| c.original()).unwrap_or(self.tracker.build());
        newer::newer(followed, &self.builds.popular.builds, known)
    }
    /// Does not suggest this version again.
    pub fn decline_version(&mut self, id: String) {
        // The oldest answers are for builds that left the lists long ago.
        let extra = (self.settings.declined.len() + 1).saturating_sub(MOST_DECLINED);
        self.settings.declined.drain(..extra);
        self.settings.declined.push(id);
        self.touch();
    }
    /// Uses a pasted code as the person's own character.
    pub fn import_character(&mut self, text: &str) {
        self.say = match pob::to_xml(text).and_then(|x| pob::read_import(&x, stamp(SystemTime::now()), None)) {
            Ok(mut i) => {
                i.origin = Some(Origin::Code(text.trim().to_owned()));
                let t = format!("Imported your level {} {} with {} passives.", i.level, i.class, i.have.len());
                self.tracker.import(i);
                self.recentre = true;
                self.touch();
                (t, false)
            }
            Err(e) => (e, true),
        };
    }
    /// Puts the build in the folder the person chose, if that is the game's.
    pub(super) fn planner_chosen(&mut self, d: &Path) {
        if let Some(d) = planner::chosen(d) {
            self.settings.planner = Some(d.clone());
            self.write_plan(&d);
        } else {
            self.builds.planning = ("That is not the game's folder. Choose Path of Exile 2 in My Games, inside your Documents.".into(), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_sites_are_looked_at_every_six_hours_at_most() {
        const HOUR: u64 = 60 * 60;
        let now = 1_800_000_000;
        let some = |at| Found { at, items: vec![Default::default()] };
        assert!(is_old(&Found::default(), now), "the first start");
        for (ago, old) in [(0, false), (HOUR, false), (6 * HOUR, false), (6 * HOUR + 1, true), (48 * HOUR, true)] {
            assert_eq!(is_old(&some(now - ago), now), old, "{ago} seconds");
        }
        // The clock was a day ahead at the last look.
        assert!(is_old(&some(now + 24 * HOUR), now));
        // The sites were reached, but none of their builds.
        let none = |ago| Found { at: now - ago, items: vec![] };
        assert!(!is_old(&none(60), now) && is_old(&none(HOUR), now));
    }
}
