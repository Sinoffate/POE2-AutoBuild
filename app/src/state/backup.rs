//! Saving a backup, and loading one in the place of what is here. What was here is kept, so that it can come back.

use super::{Msg, State};
use crate::platform::{TREE_KEYS, WORTH_KEYS};
use crate::theme;
use crate::time::{day, now, today};
use crate::update;
use autobuild_core::backup::{Backup, MOST, MOST_KEPT, Portable};
use autobuild_core::overlay::place;
use std::fs::{self, File};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub struct Backups {
    /// The app's own file with what was here before a backup was loaded.
    file: PathBuf,
    /// When that was put aside, in seconds since 1970.
    pub earlier: Option<i64>,
    /// A backup that was read and can be loaded.
    ready: Option<Box<Backup>>,
    /// What to ask before it is.
    pub ask: Option<String>,
    /// How it went: text, and whether it is a problem.
    pub said: (String, bool),
}
impl Backups {
    pub(super) fn new(dir: &Path) -> Self {
        let file = dir.join("before-backup.json");
        let earlier = written(&file);
        Backups { file, earlier, ready: None, ask: None, said: Default::default() }
    }
    pub fn keep_mine(&mut self) {
        (self.ready, self.ask) = (None, None);
    }
    /// Deletes what was kept from before, because names are in it.
    pub(super) fn forget(&mut self) {
        self.keep_mine();
        let _ = fs::remove_file(&self.file);
        (self.earlier, self.said) = (written(&self.file), Default::default());
    }
}
fn written(file: &Path) -> Option<i64> {
    let at = fs::metadata(file).ok()?.modified().ok()?;
    Some(at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64)
}

/// Writes next to the file first, so that a full disk does not cost the one that is there.
fn write(file: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let done = File::create(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all())).and_then(|()| fs::rename(&tmp, file));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}
/// Reads no more than a backup can have, whatever the file is.
fn read(file: &Path, most: u64) -> Result<Vec<u8>> {
    if !fs::metadata(file)?.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "it is not a file"));
    }
    let mut bytes = vec![];
    File::open(file)?.take(most + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn without(left_out: usize) -> String {
    match left_out {
        0 => String::new(),
        1 => " 1 build in it does not fit the present passive tree and is left out.".into(),
        n => format!(" {n} builds in it do not fit the present passive tree and are left out."),
    }
}

impl State {
    pub fn save_backup(&mut self) {
        self.backup.said = Default::default();
        let name = format!("poe2-autobuild-backup-{}.json", today());
        self.answer(rfd::AsyncFileDialog::new().set_title("Save a backup").set_file_name(name).add_filter("Backup", &["json"]).set_directory(&self.home).save_file(), Msg::SaveBackup);
    }
    pub fn choose_backup(&mut self) {
        self.backup.said = Default::default();
        self.ask(rfd::AsyncFileDialog::new().set_title("Load a backup").add_filter("Backup", &["json"]).set_directory(&self.home), Msg::LoadBackup);
    }
    fn make_backup(&self) -> Backup {
        let (s, t) = (&self.settings, &self.tracker);
        let settings = Portable {
            tree_key: s.tree_key,
            overlay: s.overlay,
            card_place: s.card_place,
            card_stays: s.card_stays,
            race: s.race,
            zoom: s.zoom,
            contrast: s.contrast,
            clear: s.clear,
            no_bars: s.no_bars,
            league: s.league.clone(),
            no_compare: s.no_compare,
            controller: s.controller,
            worth_key: s.worth_key,
            modes: s.modes,
        };
        let mut b = Backup::new(update::version(), now(), settings, &t.saved, t.build().id.clone(), self.items.worn.clone());
        b.notes = Some(self.own.notes.clone());
        b.rotations = Some(s.rotations.clone());
        b.over_time = Some(t.over_time.clone());
        b
    }
    pub(super) fn backup_to(&mut self, file: &Path) {
        let b = self.make_backup();
        self.backup.said = match b.write(MOST).and_then(|bytes| write(file, &bytes).map_err(|e| e.to_string())) {
            Ok(()) => (format!("Saved as {}, with {}.", file.display(), b.says()), false),
            Err(e) => (format!("The backup could not be saved: {e}"), true),
        };
    }
    /// Checks the file, and gets ready to ask. Nothing changes yet.
    pub(super) fn look_at_backup(&mut self, file: &Path) {
        self.backup.keep_mine();
        let found = read(file, MOST).map_err(|e| format!("The file could not be read: {e}")).and_then(|b| Backup::read(&b, MOST, self.tracker.data));
        match found {
            Ok((b, left_out)) => {
                let mut mine = self.make_backup();
                if b.notes.is_none() {
                    mine.notes = None; // they stay
                }
                if b.roster.is_none() {
                    mine.roster = None; // the groups stay
                }
                let from = day(b.at).map_or(String::new(), |d| format!(" from {d}"));
                self.backup.ask = Some(format!("This backup{from} has {}.{} It replaces your settings, {}. You can swap back afterwards.", b.says(), without(left_out), mine.says()));
                self.backup.ready = Some(Box::new(b));
            }
            Err(e) => self.backup.said = (e, true),
        }
    }
    /// Puts the backup that was read in the place of what is here.
    pub fn load_backup(&mut self) {
        self.backup.ask = None;
        if let Some(b) = self.backup.ready.take() {
            self.swap(*b, "The backup is loaded.");
        }
    }
    /// Puts back what was here before, and keeps what is here now in its place.
    pub fn swap_back(&mut self) {
        // Checked like any other, because an update can have changed the passive tree since.
        match read(&self.backup.file, MOST_KEPT).map_err(|e| e.to_string()).and_then(|b| Backup::read(&b, MOST_KEPT, self.tracker.data)) {
            Ok((b, left_out)) => self.swap(b, &format!("Swapped.{}", without(left_out))),
            Err(e) => self.backup.said = (format!("The earlier data could not be read: {e}"), true),
        }
    }
    fn swap(&mut self, b: Backup, done: &str) {
        // Without a copy of what is here, nothing is replaced.
        let mut mine = self.make_backup();
        if b.notes.is_none() {
            mine.notes = None; // they stay, and swapping back must not undo what is written until then
        }
        if b.rotations.is_none() {
            mine.rotations = None; // the same
        }
        if b.over_time.is_none() {
            mine.over_time = None; // the same
        }
        if let Err(e) = mine.write(MOST_KEPT).and_then(|bytes| write(&self.backup.file, &bytes).map_err(|e| e.to_string())) {
            self.backup.said = (format!("Nothing was changed, because your present data could not be kept: {e}"), true);
            return;
        }
        self.backup.earlier = written(&self.backup.file);
        let (s, p) = (&mut self.settings, b.settings);
        s.tree_key = p.tree_key.filter(|k| TREE_KEYS.iter().any(|t| t.0 == *k));
        s.worth_key = p.worth_key.filter(|k| WORTH_KEYS.contains(k));
        (s.card_place, s.card_stays, s.contrast, s.clear, s.no_bars, s.league, s.no_compare) = (place(p.card_place), p.card_stays, p.contrast, p.clear, p.no_bars, p.league, p.no_compare);
        (s.controller, s.race) = (p.controller, p.race);
        if let Some(r) = b.rotations {
            s.rotations = r;
        }
        theme::colours(&self.post.ctx, s.contrast, s.clear);
        // The window then keeps the setting and the size of the box in step with it.
        self.post.ctx.set_zoom_factor(p.zoom.filter(|z| crate::ZOOM.contains(z)).unwrap_or(1.0));
        self.set_modes(p.modes);
        self.set_overlay(p.overlay);
        match b.roster {
            Some(r) => self.tracker.saved.roster = r,
            // The groups stay. What each character follows would be one of the builds that are replaced.
            None => self.tracker.saved.roster.follows.clear(),
        }
        self.tracker.saved.copies = b.copies;
        self.files.copies.1 = None; // another one can have the same id
        self.tracker.restore(b.builds, &b.build, b.ticks, b.sets);
        self.items.forget();
        self.items.worn = b.worn;
        if let Some(n) = b.notes {
            self.own.replace(n);
            self.save_own();
        }
        if let Some(o) = b.over_time {
            self.tracker.keep_over_time(o);
            self.tracker.over_time_changed = true;
        }
        self.undo = None;
        // Another build can have the same id.
        self.builds.changed();
        self.recentre = true;
        // At once, because the file with the earlier data is replaced already.
        self.save_all();
        self.backup.said = (done.into(), false);
    }
}
