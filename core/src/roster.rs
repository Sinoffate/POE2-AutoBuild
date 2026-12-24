//! Which build each character follows, and named groups of characters with their builds.
//!
//! A build that was deleted stays in here by its id and name, so that it can be shown as missing. Nothing takes its
//! place until the player picks another one.

use crate::build::plain;
use crate::tracker::{Choice, IMPORTED, Tracker};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most groups, the most characters that are remembered or in one group, and the most characters in a name.
pub const MOST_GROUPS: usize = 50;
const MOST_CHARACTERS: usize = 200;
pub const NAME: usize = 40;
const TEXT: usize = 100;

/// The build a character follows, and the gem and item sets that were chosen for it by hand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Follows {
    pub build: String,
    /// What the build is called, for when it is no longer there.
    pub name: String,
    pub sets: Choice,
}

/// Characters by name, each with its build.
pub type Members = BTreeMap<String, Follows>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub name: String,
    pub members: Members,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Roster {
    pub follows: Members,
    pub groups: Vec<Group>,
}
impl Roster {
    /// Only what this app could have written, from a file that can be from anyone.
    #[must_use]
    pub fn checked(self) -> Self {
        let members = |all: Members| -> Members {
            let set = |s: Option<(usize, String)>| s.map(|(i, n)| (i, plain(&n, TEXT).unwrap_or_default()));
            let one = |(who, f): (String, Follows)| {
                let sets = Choice { gems: set(f.sets.gems), items: set(f.sets.items) };
                Some((plain(&who, TEXT)?, Follows { build: f.build, name: plain(&f.name, TEXT).unwrap_or_default(), sets }))
            };
            all.into_iter().filter(|(_, f)| !f.build.is_empty()).filter_map(one).take(MOST_CHARACTERS).collect()
        };
        let group = |g: Group| Some(Group { name: plain(&g.name, NAME)?, members: members(g.members) });
        Roster { follows: members(self.follows), groups: self.groups.into_iter().filter_map(group).take(MOST_GROUPS).collect() }
    }
}

impl Tracker {
    pub fn has_build(&self, id: &str) -> bool {
        self.builds().any(|b| b.id == id)
    }
    /// The build that the followed character had, when it was deleted since.
    pub fn missing_build(&self) -> Option<&str> {
        let f = self.saved.roster.follows.get(&self.me.as_ref()?.name)?;
        (!self.has_build(&f.build)).then_some(f.name.as_str())
    }
    /// The character that was chosen by hand, while the one being played is still the same.
    fn chosen_now(&self) -> Option<&str> {
        self.saved.chosen.as_ref().filter(|(n, played)| *played == self.characters.current && self.characters.get(n).is_some()).map(|c| c.0.as_str())
    }
    /// Whether another character than the one being played was chosen by hand.
    pub(crate) fn chose_another(&self) -> bool {
        self.chosen_now().is_some_and(|n| self.characters.current.as_deref() != Some(n))
    }
    /// What a build is remembered as.
    fn as_followed(&self, id: &str, sets: Choice) -> Option<Follows> {
        self.builds().find(|b| b.id == id).map(|b| Follows { build: b.id.clone(), name: b.name.clone(), sets })
    }
    /// The build a character is remembered with, if it is still there and made for its class.
    pub(crate) fn theirs(&self, who: &str) -> Option<Follows> {
        let (f, c) = (self.saved.roster.follows.get(who)?, self.characters.get(who)?);
        self.builds().any(|b| b.id == f.build && b.fits_class(&c.class, self.data)).then(|| f.clone())
    }
    /// Puts a remembered build and its sets in use.
    pub(crate) fn put_on(&mut self, f: Follows) {
        if f.sets == Choice::default() {
            self.saved.sets.remove(&f.build);
        } else {
            self.saved.sets.insert(f.build.clone(), f.sets);
        }
        if self.build().id != f.build {
            self.load(&f.build);
            self.saved.build = f.build;
        }
    }
    /// Who the followed build is for. Nobody when it only shows an older character because the build is of its class.
    fn wearer(&self) -> Option<String> {
        let me = self.me.as_ref().filter(|m| m.name != IMPORTED && self.build().fits_class(&m.class, self.data))?;
        [self.chosen_now(), self.characters.current.as_deref()].contains(&Some(&me.name)).then(|| me.name.clone())
    }
    /// Remembers the followed build for the character that is followed.
    pub(crate) fn remember(&mut self) {
        let id = &self.build().id;
        let now = self.as_followed(id, self.saved.sets.get(id).cloned().unwrap_or_default());
        if let (Some(who), Some(f)) = (self.wearer(), now) {
            self.saved.roster.follows.insert(who, f);
        }
    }
    /// The same after other sets were chosen, for a character that follows this build.
    pub(crate) fn remember_sets(&mut self) {
        if self.wearer().and_then(|w| self.saved.roster.follows.get(&w)).is_some_and(|f| f.build == self.build().id) {
            self.remember();
        }
    }
    /// Remembers the build of a character that is seen for the first time, or whose name went to another class.
    pub(crate) fn remember_new(&mut self) {
        let Some(who) = self.wearer().filter(|_| self.live) else { return };
        let known = self.saved.roster.follows.get(&who).is_some_and(|f| !self.has_build(&f.build)) || self.theirs(&who).is_some();
        if !known {
            self.remember();
        }
    }

    /// Has a character follow another build from now on.
    pub fn set_build(&mut self, who: &str, id: &str) {
        let Some(f) = self.as_followed(id, Choice::default()) else { return };
        self.saved.roster.follows.insert(who.to_owned(), f);
        self.come_along(|w| w == who);
    }
    /// Shows the remembered build of the character that was chosen by hand, or else is being played, if it was `changed`.
    /// A build that somebody only looks at stays open when others change.
    fn come_along(&mut self, changed: impl Fn(&str) -> bool) {
        let who = self.chosen_now().or(self.characters.current.as_deref()).filter(|w| changed(w)).map(str::to_owned);
        if let Some(f) = who.as_deref().and_then(|w| self.theirs(w)) {
            self.put_on(f);
            if !self.chose_another() {
                self.saved.picked_for = None;
            }
        }
        self.refresh();
    }

    // ---- groups ----
    /// Makes a group from every character and the build it follows now. False when there is nothing to put in it.
    pub fn add_group(&mut self, name: &str) -> bool {
        let r = &mut self.saved.roster;
        let Some(name) = plain(name, NAME).filter(|_| r.groups.len() < MOST_GROUPS && !r.follows.is_empty()) else { return false };
        r.groups.push(Group { name, members: r.follows.clone() });
        true
    }
    pub fn rename_group(&mut self, i: usize, name: &str) {
        if let (Some(g), Some(name)) = (self.saved.roster.groups.get_mut(i), plain(name, NAME)) {
            g.name = name;
        }
    }
    /// Gives every character of the group the build it has there. Others keep theirs.
    pub fn use_group(&mut self, i: usize) {
        let r = &mut self.saved.roster;
        let Some(members) = r.groups.get(i).map(|g| g.members.clone()) else { return };
        r.follows.extend(members.clone());
        self.come_along(|w| members.contains_key(w));
    }
    /// Whether every character of the group follows the build it has there.
    pub fn group_in_use(&self, g: &Group) -> bool {
        !g.members.is_empty() && g.members.iter().all(|(who, f)| self.saved.roster.follows.get(who).is_some_and(|now| now.build == f.build && now.sets == f.sets))
    }
    /// Puts the builds that the characters of the group follow now in the group.
    pub fn update_group(&mut self, i: usize) {
        let r = &mut self.saved.roster;
        let Some(g) = r.groups.get_mut(i) else { return };
        for (who, f) in &mut g.members {
            if let Some(now) = r.follows.get(who) {
                f.clone_from(now);
            }
        }
    }
    /// Puts a character in the group with the build it follows now.
    pub fn add_member(&mut self, i: usize, who: &str) {
        let r = &mut self.saved.roster;
        if let (Some(g), Some(f)) = (r.groups.get_mut(i), r.follows.get(who)) {
            g.members.insert(who.to_owned(), f.clone());
        }
    }
    /// Changes the build a character has in the group. What it follows now stays.
    pub fn set_member(&mut self, i: usize, who: &str, id: &str) {
        let f = self.as_followed(id, Choice::default());
        if let (Some(m), Some(f)) = (self.saved.roster.groups.get_mut(i).and_then(|g| g.members.get_mut(who)), f) {
            *m = f;
        }
    }
    pub fn remove_member(&mut self, i: usize, who: &str) {
        if let Some(g) = self.saved.roster.groups.get_mut(i) {
            g.members.remove(who);
        }
    }
    /// Deletes a group and nothing else, and gives it back so that it can return.
    pub fn remove_group(&mut self, i: usize) -> Option<Group> {
        let all = &mut self.saved.roster.groups;
        (i < all.len()).then(|| all.remove(i))
    }
    pub fn put_back_group(&mut self, i: usize, g: Group) {
        let all = &mut self.saved.roster.groups;
        all.insert(i.min(all.len()), g);
    }
}
