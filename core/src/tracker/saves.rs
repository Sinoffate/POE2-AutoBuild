//! Whose a character saved in Path of Building is. The save has a class and a level, but no name.
//!
//! The game's log decides. A character that was below the save's level after it was made cannot be the one in it. Of the
//! others, the save goes to the one whose level was closest at that time. When two are about as close, it goes to nobody
//! until the player says whose it is.

use super::{IMPORTED, Tracker};
use crate::log::Event;
use crate::pob::Import;
use serde::{Deserialize, Serialize};

/// Two characters fit a save when their levels are less than this apart. The app can miss a level-up, and a save can be a little old.
const CLEAR: u8 = 3;

/// The newest save of one character.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Owned {
    pub save: Import,
    /// The player said so, for this save or for an earlier one in the same file.
    #[serde(default)]
    pub said: bool,
}

/// A save, and who it could belong to.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitting {
    /// The class that the save is kept under.
    pub class: String,
    /// From the one that fits best.
    pub names: Vec<String>,
}

pub(super) fn same(a: &Import, b: &Import) -> bool {
    a.at == b.at && a.origin == b.origin
}

impl Tracker {
    /// The save of the character that is followed. While the log has not named one of its class, that is the newest save of the class.
    pub fn save(&self) -> Option<&Import> {
        self.save_of(self.me.as_ref().map(|m| m.name.as_str()).filter(|n| *n != IMPORTED))
    }
    pub(super) fn save_of(&self, who: Option<&str>) -> Option<&Import> {
        match who {
            Some(who) => self.saved.owned.get(who).map(|o| &o.save).filter(|s| s.class == self.build.class),
            None => self.saved.imports.get(&self.build.class),
        }
    }
    /// The saves that fit more than one character, so that only the player can tell whose they are.
    pub fn unclear(&self) -> impl Iterator<Item = (&Import, &[String])> {
        self.fitting.iter().filter_map(|f| Some((self.saved.imports.get(&f.class)?, &f.names[..]))).filter(|(s, _)| !self.saved.owned.values().any(|o| same(&o.save, s)))
    }
    /// The save of a character, and everyone it could belong to, which is nobody else for one that is not the newest of its class.
    pub fn saved_as(&self, who: &str) -> Option<(&Import, &[String])> {
        let save = &self.saved.owned.get(who)?.save;
        let newest = self.saved.imports.get(&save.class).is_some_and(|s| same(s, save));
        let names = self.fitting.iter().find(|f| newest && f.class == save.class).map_or(&[][..], |f| &f.names);
        Some((save, names))
    }
    /// The player says whose the newest save of a class is.
    pub fn give_save(&mut self, class: &str, who: &str) {
        let Some(save) = self.saved.imports.get(class).cloned() else { return };
        let before = self.saved.owned.iter().find(|(n, o)| *n != who && same(&o.save, &save)).map(|(n, _)| n.clone());
        if let Some(before) = before {
            self.move_points(&save, &before, who);
        }
        self.saved.owned.retain(|_, o| !same(&o.save, &save));
        self.saved.owned.insert(who.to_owned(), Owned { save, said: true });
        self.refresh();
    }

    /// How far a character's level was from the one in a save when that was made. None when the save cannot be of that character.
    fn distance(&self, who: &str, save: &Import) -> Option<u8> {
        let mut then: Option<u8> = None;
        for e in &self.log.events {
            let Event::Level { at, name, level, .. } = e else { continue };
            if name != who {
                continue;
            }
            if *at <= save.at {
                then = Some(*level);
            } else if *level < save.level {
                return None;
            } else if then.is_none() {
                then = Some(*level); // the first that is known about it
            }
        }
        Some(then?.abs_diff(save.level))
    }
    /// Gives each save to the character it belongs to, as far as the log says.
    pub(super) fn give_saves(&mut self) {
        self.fitting.clear();
        let mut owned = std::mem::take(&mut self.saved.owned);
        owned.retain(|who, o| match self.characters.get(who) {
            Some(c) => self.data.class(&c.class).is_some_and(|c| c.name == o.save.class) && self.distance(who, &o.save).is_some(),
            None => true,
        });
        for (class, save) in &self.saved.imports {
            let of_class = self.characters.all.iter().filter(|c| self.data.class(&c.class).is_some_and(|c| c.name == *class));
            let mut fit: Vec<(u8, &str)> = of_class.filter_map(|c| Some((self.distance(&c.name, save)?, c.name.as_str()))).collect();
            fit.sort_unstable();
            let Some(best) = fit.first() else { continue };
            self.fitting.push(Fitting { class: class.clone(), names: fit.iter().map(|f| f.1.to_owned()).collect() });
            if owned.values().any(|o| o.said && same(&o.save, save)) {
                continue;
            }
            let close: Vec<&str> = fit.iter().take_while(|f| f.0 - best.0 < CLEAR).map(|f| f.1).collect();
            // The same file as before is the same character.
            let before = close.iter().find(|n| owned.get(**n).is_some_and(|o| o.save.origin.is_some() && o.save.origin == save.origin && !same(&o.save, save)));
            let (who, said) = match (&close[..], before) {
                ([one], _) => (Some(*one), false),
                (_, Some(one)) => (Some(*one), true),
                _ => (None, false),
            };
            if who.is_some_and(|w| owned.get(w).is_some_and(|o| same(&o.save, save))) {
                continue;
            }
            owned.retain(|_, o| !same(&o.save, save));
            if let Some(who) = who {
                owned.insert(who.to_owned(), Owned { save: save.clone(), said });
            }
        }
        self.fitting.sort_unstable_by(|a, b| a.class.cmp(&b.class));
        self.saved.owned = owned;
    }
}
