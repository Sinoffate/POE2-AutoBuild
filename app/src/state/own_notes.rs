//! The notes the player writes. They have a file of their own: an earlier version of the app drops what it does not
//! know from the saved state, and this way it never touches them.

use super::State;
use autobuild_core::own_notes::{Note, OwnNotes};
use autobuild_core::store;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Own {
    file: PathBuf,
    pub notes: OwnNotes,
    /// The one that was deleted last, and where it was.
    pub deleted: Option<(usize, Note)>,
}
impl Own {
    pub(super) fn open(dir: &Path) -> Self {
        let file = dir.join("my-notes.json");
        let (notes, damaged) = store::load::<OwnNotes>(&file);
        if damaged {
            let _ = fs::rename(&file, dir.join("my-notes-unreadable.json")); // keep it rather than write over it
        }
        Own { file, notes: notes.unwrap_or_default(), deleted: None }
    }
    pub(super) fn replace(&mut self, notes: OwnNotes) {
        (self.notes, self.deleted) = (notes, None);
    }
}

impl State {
    /// Saves the notes after a change.
    pub fn save_own(&self) {
        if !self.replaced {
            self.files.writer.save(&self.own.file, &self.own.notes);
        }
    }
    pub fn delete_note(&mut self, i: usize) {
        self.own.deleted = self.own.notes.remove(i).map(|n| (i, n));
        self.save_own();
    }
    pub fn undo_delete(&mut self) {
        if let Some((i, n)) = self.own.deleted.take() {
            self.own.notes.put_back(i, n);
            self.save_own();
        }
    }
    /// The notes for the zone the character is in and for its level.
    pub fn notes_here(&self) -> Vec<&Note> {
        let Some(me) = &self.tracker.me else { return vec![] };
        self.own.notes.here(self.tracker.here(), me.level)
    }
}
