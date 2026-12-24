//! The notes the player writes. They have a file of their own: an earlier version of the app drops what it does not
//! know from the saved state, and this way it never touches them.

use super::State;
use super::files::load_apart;
use autobuild_core::own_notes::{Note, OwnNotes};
use std::path::{Path, PathBuf};

pub struct Own {
    file: PathBuf,
    pub notes: OwnNotes,
    /// The one that was deleted last, and where it was.
    pub deleted: Option<(usize, Note)>,
}
impl Own {
    pub(super) fn open(dir: &Path) -> Self {
        let (file, notes) = load_apart(dir, "my-notes");
        Own { file, notes, deleted: None }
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
