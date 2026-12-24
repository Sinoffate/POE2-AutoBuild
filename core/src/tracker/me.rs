//! Which character is followed, and what it has: its tree, level, rewards and gems.

use super::{IMPORTED, Me, Tracker};
use crate::build::{Build, Set};
use crate::character::{self, Character};
use crate::data::GameData;
use crate::log::Event;
use std::collections::HashSet;

impl Tracker {
    /// Switches to the build of the character being played. For one that has none yet, that is one for its class, if the followed one is not.
    pub(super) fn follow(&mut self) {
        if self.saved.picked_for.as_ref().is_some_and(|p| *p != self.characters.current) {
            self.saved.picked_for = None;
        }
        // Looking at somebody ends with the next character that is played, or it would come back with the one from before.
        // While the log is still being read, whoever is last in it so far says nothing.
        if self.live && self.saved.chosen.as_ref().is_some_and(|c| c.1 != self.characters.current) {
            self.saved.chosen = None;
        }
        let Some(c) = self.characters.current.as_ref().and_then(|n| self.characters.get(n)) else { return };
        if !self.live || self.saved.picked_for.is_some() {
            return;
        }
        if let Some(f) = self.saved.roster.follows.get(&c.name) {
            if let Some(f) = self.theirs(&c.name).filter(|_| !self.chose_another()) {
                return self.put_on(f);
            }
            if self.chose_another() || !self.has_build(&f.build) {
                return; // a deleted build is not replaced by a guess
            }
        }
        if self.build.fits_class(&c.class, self.data) {
            return;
        }
        let class = c.class.clone();
        let hit = self.builds().find(|b| b.ascendancy == class).or_else(|| self.builds().find(|b| b.fits_class(&class, self.data)));
        if let Some(id) = hit.map(|b| b.id.clone()) {
            self.load(&id);
            self.saved.build = id;
            self.saved.chosen = None;
        }
    }

    pub(super) fn find_me(&mut self) {
        let (data, build) = (self.data, &self.build);
        let fits = |c: &&Character| build.fits_class(&c.class, data);
        let mut list: Vec<&Character> = self.characters.all.iter().collect();
        list.sort_by(|a, b| b.at.cmp(&a.at));
        let current = self.characters.current.as_ref();
        let c = self
            .saved
            .chosen
            .as_ref()
            .filter(|(_, cur)| cur.as_ref() == current)
            .and_then(|(n, _)| self.characters.get(n))
            .or(current.and_then(|n| self.characters.get(n)).filter(fits))
            .or(list.iter().copied().find(fits))
            .or(list.first().copied().filter(|_| self.save_of(None).is_none()));
        let import = self.save_of(c.map(|c| c.name.as_str()));
        let mut guessed = HashSet::new();
        if c.is_none() && import.is_none() {
            (self.me, self.guessed) = (None, guessed);
            return;
        }
        let name = c.map_or(IMPORTED, |c| &c.name).to_owned();
        let id = |k: &str| data.by_key(k).or_else(|| data.ascendancy_nodes().find(|a| a.key == k).map(|a| a.id));
        // An import is the baseline. Later log lines are applied on top of it.
        let mut have: HashSet<u32> = match import {
            Some(p) => {
                let mut have: HashSet<u32> = p.have.iter().copied().collect();
                for (at, key, on) in c.iter().flat_map(|c| &c.points).filter(|x| x.0 > p.at) {
                    let _ = at;
                    if let Some(i) = id(key) {
                        if *on {
                            have.insert(i)
                        } else {
                            have.remove(&i)
                        };
                    }
                }
                have
            }
            None => c.unwrap().have.iter().filter_map(|k| id(k)).collect(),
        };
        have.extend(self.saved.ticks.get(&name).into_iter().flatten().filter(|(_, on)| **on).filter_map(|(k, _)| k.strip_prefix("t:")?.parse::<u32>().ok()));
        have.retain(|i| data.node(*i).is_some() || data.ascendancy_node(*i).is_some()); // saved with an older tree
        let start = build.start(data);
        if !have.is_empty() && c.is_none_or(|c| fits(&c)) {
            guessed = character::fill(&have, start, data, |i| build.route.contains_key(&i));
            have.extend(&guessed);
        }
        let newer = |c: &Character| import.is_none_or(|p| c.at > p.at);
        let level = match (import, c) {
            (Some(p), c) => p.level.max(c.filter(|c| newer(c)).map_or(0, |c| c.level)),
            (None, c) => c.unwrap().level,
        };
        let known = have.iter().filter(|i| data.node(**i).is_some() && **i != start).count();
        let class = match (c, import) {
            (Some(c), _) if c.class != build.class => c.class.clone(),
            (_, Some(p)) if !p.ascendancy.is_empty() => p.ascendancy.clone(),
            (Some(c), _) => c.class.clone(),
            (None, p) => p.map(|p| p.class.clone()).unwrap_or_default(),
        };
        let missed = c.is_some_and(|c| self.log.missed(&c.name, import.map(|p| p.at.as_str())));
        let from_start = !missed && c.is_some_and(|c| self.log.events.iter().any(|e| matches!(e, Event::Level { name, level: 2, .. } if *name == c.name)));
        let free = c.filter(|c| !missed && (known > 0 || from_start) && guessed.is_empty() && newer(c)).and_then(|c| unspent(build, data, &have, known, level, c));
        let me = Me {
            name,
            class,
            level,
            known,
            from_start,
            missed,
            free,
            rewards: c.map(|c| c.rewards.clone()).unwrap_or_default(),
            gems: import.map(|p| p.gems.clone()),
            stats: import.map(|p| p.stats.clone()).unwrap_or_default(),
            have,
        };
        (self.me, self.guessed) = (Some(me), guessed);
    }
}

/// Points left to spend, or `None` when the log does not say enough.
/// One point pays for a node in each weapon set, so only the set with more nodes counts.
fn unspent(build: &Build, data: &GameData, have: &HashSet<u32>, known: usize, level: u8, c: &Character) -> Option<i32> {
    let of = |set| have.iter().filter(|i| build.route.get(i).is_some_and(|r| r.0 == set)).count() as i32;
    let (one, two) = (of(Set::One), of(Set::Two));
    // The log does not name the set a point went in, so off the route it could be either kind.
    let off = have.iter().any(|i| data.node(*i).is_some() && *i != build.start(data) && !build.route.contains_key(i));
    if one.max(two) > c.set_points || (off && c.set_points > 0) {
        return None;
    }
    let spent = known as i32 - one - two + one.max(two);
    Some(level as i32 - 1 + c.quest_points + c.set_points - spent).filter(|f| *f >= 0)
}
