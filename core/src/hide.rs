//! What a character is called on screen while names are hidden, for streams and screenshots.
//!
//! Every page asks [`Tracker::shown`] before it writes a name. The files keep the real ones.

use crate::tracker::{IMPORTED, Tracker};
use std::borrow::Cow;
use std::collections::BTreeSet;

impl Tracker {
    /// The name, or while names are hidden the class, with a number when several characters have the same one.
    pub fn shown<'a>(&self, name: &'a str) -> Cow<'a, str> {
        if !self.hide_names || name == IMPORTED {
            return name.into();
        }
        // In the order in which the log has them, so that a new character does not change what the others are called.
        let r = &self.saved.roster;
        let own = || self.characters.all.iter().map(|c| c.name.as_str());
        let known: BTreeSet<&str> = own().collect();
        let others: BTreeSet<&str> = r.groups.iter().map(|g| &g.members).chain([&r.follows]).flat_map(|m| m.keys()).map(String::as_str).filter(|n| !known.contains(n)).collect();
        let class = |n: &str| self.characters.get(n).map_or("Character", |c| c.class.as_str());
        let mine = class(name);
        let same: Vec<&str> = own().chain(others).filter(|n| class(n) == mine).collect();
        match same.iter().position(|n| *n == name) {
            Some(i) if same.len() > 1 => format!("{mine} {}", i + 1).into(),
            _ => mine.to_owned().into(),
        }
    }
}
