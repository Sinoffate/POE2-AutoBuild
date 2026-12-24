//! Following the game's log.

use super::{Msg, State};
use autobuild_core::follow::{Follower, LogUpdate, find_log, follow_log};
use autobuild_core::overlay::Signal;
use autobuild_core::store;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct GameLog {
    pub path: Option<PathBuf>,
    follow: Option<Follower>,
    /// Counts the readers, so that an older one is no longer listened to.
    pub(super) run: u64,
}

impl State {
    pub fn start_log(&mut self) {
        self.log.follow = None;
        self.log.run += 1;
        self.tracker.live = false;
        self.log.path = self.settings.log.clone().filter(|p| p.is_file()).or_else(|| find_log(&self.home));
        let Some(path) = self.log.path.clone() else {
            let known = if self.tracker.me.is_some() { " This is your character as the app last saw it." } else { "" };
            self.say = (format!("The game's log was not found.{known} Choose Client.txt in the logs folder of Path of Exile 2."), true);
            return;
        };
        self.say = ("Reading your game log…".into(), false);
        let (p, run) = (self.post.clone(), self.log.run);
        self.log.follow = Some(follow_log(path, self.tracker.log.mark.clone(), Duration::from_millis(150), move |u| p.send(Msg::Log(run, u))));
    }
    pub fn choose_log(&mut self) {
        let start = self.log.path.as_deref().and_then(Path::parent).unwrap_or(&self.home).to_owned();
        self.ask(rfd::AsyncFileDialog::new().set_title("Choose Client.txt").add_filter("Game log", &["txt"]).set_directory(start), Msg::LogFile);
    }
    pub(super) fn log_update(&mut self, u: LogUpdate) {
        match u {
            LogUpdate::Read(r) => {
                let news = self.tracker.read(r);
                self.files.log_unsaved.get_or_insert_with(Instant::now);
                if news.zone {
                    self.overlay.panel.signal(Signal::Zone);
                }
                if let Some(id) = news.took {
                    self.took(id);
                    self.recentre = true;
                }
                if let Some(l) = news.died {
                    self.died(&l);
                }
                self.touch();
                self.say_where();
            }
            LogUpdate::Live => {
                let (build, known) = (self.tracker.build().id.clone(), self.tracker.saved.roster.follows.len());
                self.tracker.live = true;
                self.tracker.refresh();
                let switched = self.tracker.build().id != build;
                self.files.unsaved |= switched || self.tracker.saved.roster.follows.len() != known;
                self.recentre |= std::mem::take(&mut self.frame_map) || switched;
                self.say_where();
                // What was caught up on is saved at once.
                if self.files.log_unsaved.is_some() {
                    self.save_log();
                }
            }
            LogUpdate::Lost(e) => self.say = (format!("The game's log could not be read: {e}"), true),
        }
    }
    fn say_where(&mut self) {
        if self.tracker.live {
            self.say = (
                match &self.tracker.log.area {
                    Some(a) => format!("Live in {}", a.name.as_ref().unwrap_or(&a.id)),
                    None => "Live, waiting for the game".into(),
                },
                false,
            );
        }
    }
    /// Clears what was remembered from the log, the items worn, and which page and map were open, then reads the current log again.
    pub fn forget(&mut self) {
        self.log.follow = None;
        self.tracker.forget();
        self.items.forget();
        self.overlay.died = None;
        self.report.forget();
        self.backup.forget();
        (self.settings.page, self.settings.map, self.files.log_unsaved) = (None, None, None);
        (self.recentre, self.frame_map) = (true, true);
        // Twice, so that the last good copy does not have it either.
        for _ in 0..2 {
            self.tracker.forget_points();
            self.files.roster.1 = None;
            self.touch();
            self.save();
        }
        self.files.writer.flush(); // or a save that is still waiting would bring the file back
        let gone = store::remove(&self.files.log);
        self.updates.way_back.forget_data();
        self.start_log();
        if let Err(e) = gone {
            self.say = (format!("What the log said could not be deleted: {e}"), true);
        }
    }
    /// Follows the log the person chose.
    pub(super) fn log_chosen(&mut self, p: PathBuf) {
        // Another log can be from another computer or account, so nothing is carried over to it.
        if self.tracker.log.mark.as_ref().is_some_and(|m| !m.is_for(&p)) {
            self.tracker.forget();
            self.overlay.died = None;
            self.frame_map = true;
        }
        self.settings.log = Some(p);
        self.touch();
        self.start_log();
    }
}
