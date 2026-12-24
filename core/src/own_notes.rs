//! Notes the player writes for a zone, a level or a gear slot, which show when they get there.

use crate::build::hidden;
use crate::gear;
use crate::history::{area_name, area_names};
use crate::log::Area;
use serde::{Deserialize, Serialize};

/// The most characters in a note, and the most notes. A note has to fit on the overlay.
pub const LONGEST: usize = 300;
pub const MOST_NOTES: usize = 200;
const ZONE: usize = 80;

/// When a note shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    /// In a zone, by its name, because that is what the player knows.
    Zone(String),
    Level(u8),
    /// A gear slot, as Path of Building names it.
    Slot(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub when: When,
    pub text: String,
}
impl Note {
    /// The note as it can be kept, or nothing if it is empty or could never show.
    fn fit(self) -> Option<Note> {
        // A backup can be from anyone, so what does not show goes. Lines stay, because the player made them.
        let short = |t: &str, most| {
            let seen: String = t.chars().filter(|c| *c == '\n' || !c.is_control() && !hidden(*c)).collect();
            Some(seen.trim().chars().take(most).collect::<String>()).filter(|t| !t.is_empty())
        };
        let when = match self.when {
            When::Zone(z) => When::Zone(short(&z, ZONE)?),
            When::Level(l) => When::Level(Some(l).filter(|l| (1..=100).contains(l))?),
            When::Slot(s) => When::Slot(Some(s).filter(|s| gear::SLOTS.contains(&s.as_str()))?),
        };
        Some(Note { when, text: short(&self.text, LONGEST)? })
    }
}

/// All of them, in the order they were written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnNotes(Vec<Note>);
impl OwnNotes {
    pub fn all(&self) -> &[Note] {
        &self.0
    }
    /// Returns whether it was kept.
    pub fn add(&mut self, n: Note) -> bool {
        let n = n.fit().filter(|_| self.0.len() < MOST_NOTES);
        let ok = n.is_some();
        self.0.extend(n);
        ok
    }
    pub fn change(&mut self, i: usize, n: Note) -> bool {
        match (self.0.get_mut(i), n.fit()) {
            (Some(old), Some(n)) => {
                *old = n;
                true
            }
            _ => false,
        }
    }
    pub fn remove(&mut self, i: usize) -> Option<Note> {
        (i < self.0.len()).then(|| self.0.remove(i))
    }
    /// Puts a deleted note back in its place.
    pub fn put_back(&mut self, i: usize, n: Note) {
        self.0.insert(i.min(self.0.len()), n);
    }
    /// Only what this app could have written, from a file that can be from anyone.
    #[must_use]
    pub fn checked(self) -> Self {
        OwnNotes(self.0.into_iter().filter_map(Note::fit).take(MOST_NOTES).collect())
    }
    /// The notes for where the character is, and for its level.
    pub fn here(&self, area: Option<&Area>, level: u8) -> Vec<&Note> {
        if self.0.is_empty() {
            return vec![]; // this is asked for every frame
        }
        // The name the game shows can be in another language, and the app's own is in English.
        let names = area.map(|a| (area_name(&a.id).to_lowercase(), a.name.as_deref().map(str::to_lowercase)));
        let shows = |n: &&Note| match &n.when {
            When::Zone(z) => names.as_ref().is_some_and(|(own, shown)| {
                let z = z.to_lowercase();
                z == *own || shown.as_ref() == Some(&z)
            }),
            When::Level(l) => *l == level,
            When::Slot(_) => false,
        };
        self.0.iter().filter(shows).collect()
    }
    /// The notes for any of these gear slots.
    pub fn for_slots<S: AsRef<str>>(&self, slots: &[S]) -> Vec<&Note> {
        self.0.iter().filter(|n| matches!(&n.when, When::Slot(s) if slots.iter().any(|x| x.as_ref() == s))).collect()
    }
}

/// Zones of the campaign whose names have this in them.
pub fn zones(part: &str, most: usize) -> Vec<&'static str> {
    let part = part.trim().to_lowercase();
    if part.is_empty() {
        return vec![];
    }
    area_names().iter().copied().filter(|z| z.to_lowercase().contains(&part)).take(most).collect()
}
