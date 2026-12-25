//! The build being followed: which one, with which gem and item sets, and what the player added.

use super::{Choice, Tracker};
use crate::build::Build;
use crate::check::Stage;
use crate::kit::is_flask;
use crate::pob::Item;
use crate::sources;
use std::collections::{BTreeMap, HashMap};

/// The same build in the list of popular ones, if it came from a site.
fn listing<'a>(b: &Build, listed: &'a [Build]) -> Option<&'a Build> {
    // A link that was pasted in can be written in another way than the listed one.
    let url = sources::resolve(b.url.as_deref()?)?.url;
    listed.iter().find(|l| l.url.as_ref() == Some(&url))
}

impl Tracker {
    /// The build being followed, without what the present tree no longer has.
    pub fn build(&self) -> &Build {
        &self.build
    }
    pub fn builds(&self) -> impl Iterator<Item = &Build> {
        std::iter::once(&self.sample).chain(&self.saved.builds)
    }
    fn find_build(&self, id: &str) -> Build {
        self.saved.builds.iter().find(|b| b.id == id).unwrap_or(&self.sample).fitted(self.data)
    }
    pub(crate) fn load(&mut self, id: &str) {
        self.build = self.find_build(id);
        self.using = self.build.open_sets();
    }
    /// The gem set and the item set that are in use.
    pub fn using(&self) -> [usize; 2] {
        self.using
    }
    /// The sets of the followed build that were chosen by hand and are still there.
    pub fn chosen_sets(&self) -> [Option<usize>; 2] {
        let (Some(c), Some(check)) = (self.saved.sets.get(&self.build.id), &self.build.check) else { return [None; 2] };
        let there = |chosen: &Option<(usize, String)>, names: &[Stage]| chosen.as_ref().filter(|(i, name)| names.get(*i).is_some_and(|s| s.name == *name)).map(|c| c.0);
        [there(&c.gems, &check.gems), there(&c.items, &check.items)]
    }
    /// The names of the build's gem sets and item sets. Empty where there is nothing to choose.
    pub fn set_names(&self) -> [Vec<String>; 2] {
        let b = &self.build;
        let Some(c) = &b.check else { return Default::default() };
        let names = |stages: &[Stage], sets: usize| {
            let name = |(i, s): (usize, &Stage)| if s.name.is_empty() { format!("Set {} (no name)", i + 1) } else { s.name.clone() };
            stages.iter().take(sets).enumerate().map(name).collect()
        };
        [names(&c.gems, b.gem_sets.len()), names(&c.items, b.item_sets.len())]
    }
    /// Which gem set or item set is in use and why, in one line. None when the build has only one.
    pub fn set_in_use(&self, kind: usize) -> Option<String> {
        let name = self.set_names()[kind].get(self.using[kind])?.clone();
        let why = if self.chosen_sets()[kind].is_some() {
            "chosen by you"
        } else if self.build.sets_for(self.level())[kind].is_some() {
            "for your level"
        } else {
            "the one its author left open"
        };
        Some(format!("Set in use: {name}, {why}. You can choose another on the Builds page."))
    }
    /// Chooses the sets by hand. None goes by the level again.
    pub fn choose_sets(&mut self, [gems, items]: [Option<usize>; 2]) {
        let Some(check) = &self.build.check else { return };
        let named = |i: Option<usize>, names: &[Stage]| i.and_then(|i| Some((i, names.get(i)?.name.clone())));
        let c = Choice { gems: named(gems, &check.gems), items: named(items, &check.items) };
        if c == Choice::default() {
            self.saved.sets.remove(&self.build.id);
        } else {
            self.saved.sets.insert(self.build.id.clone(), c);
        }
        self.remember_sets();
        self.refresh();
    }
    /// Puts the sets for the level in use, or the ones that were chosen by hand. What was ticked goes by name, so it stays.
    pub(super) fn use_sets(&mut self) {
        let (chosen, level, open) = (self.chosen_sets(), self.build.sets_for(self.level()), self.build.open_sets());
        let now = [0, 1].map(|k| chosen[k].or(level[k]).unwrap_or(open[k]));
        if now != self.using {
            self.build.use_sets(now);
            self.using = now;
        }
    }
    /// Follows a build because the person picked it.
    pub fn pick(&mut self, id: &str) {
        self.switch(id);
        self.remember();
    }
    /// Follows a build until another character is played, without remembering it for one.
    fn switch(&mut self, id: &str) {
        self.saved.picked_for = Some(self.characters.current.clone());
        self.load(id);
        self.saved.build = self.build.id.clone();
        // The chosen character stays when the build is for it.
        self.saved.chosen = self.saved.chosen.take().filter(|(n, _)| self.characters.get(n).is_some_and(|c| self.build.fits_class(&c.class, self.data)));
        self.browse = None;
        self.refresh();
    }
    /// Puts builds, ticked steps and chosen sets from a backup in the place of the ones here.
    pub fn restore(&mut self, builds: Vec<Build>, build: &str, ticks: HashMap<String, HashMap<String, bool>>, sets: HashMap<String, Choice>) {
        (self.saved.builds, self.saved.ticks, self.saved.sets) = (builds, ticks, sets);
        self.tidy_copies();
        self.switch(build);
    }
    /// Saves a build and follows it.
    pub fn add(&mut self, build: Build) {
        let id = build.id.clone();
        self.saved.builds.retain(|b| b.id != id);
        self.saved.builds.push(build);
        self.pick(&id);
    }
    /// Names the authors of saved builds that were followed before their author was known, and gives them their age. True when that changed one.
    pub fn credit(&mut self, listed: &[Build]) -> bool {
        let mut changed = false;
        // What a copy was made from too, because the copy is worked out from it again.
        let originals = self.saved.copies.values_mut().filter_map(|c| c.original_mut());
        for b in self.saved.builds.iter_mut().chain([&mut self.build]).chain(originals) {
            // What the person typed stays.
            if b.found_on.is_empty() && b.credit.is_some() {
                continue;
            }
            let Some(l) = listing(b, listed) else { continue };
            if b.found_on != l.found_on || (l.credit.is_some() && b.credit != l.credit) {
                b.found_on = l.found_on.clone();
                b.credit = l.credit.clone().or(b.credit.take());
                changed = true;
            }
            if b.posted.is_none() && l.posted.is_some() {
                b.posted = l.posted;
                changed = true;
            }
        }
        changed
    }
    /// Gives saved builds their flasks, which were left out when a build was read before version 0.12.0. True when that changed one.
    pub fn add_flasks(&mut self, listed: &[Build]) -> bool {
        let copies = &self.saved.copies;
        let mut changed = false;
        for b in self.saved.builds.iter_mut().chain([&mut self.build]) {
            // A build with sets was read later than that, and the set in use can be without flasks.
            if copies.contains_key(&b.id) || !b.item_sets.is_empty() || b.items.iter().any(|i| is_flask(&i.slot)) {
                continue;
            }
            let Some(l) = listing(b, listed) else { continue };
            let before = b.items.len();
            b.items.extend(l.items.iter().filter(|i| is_flask(&i.slot)).cloned());
            changed |= b.items.len() > before;
        }
        changed
    }
    /// Gives saved builds what the app did not read yet when they were followed: their stages, the gems and items of each, how well
    /// they are protected, their jewels, and how they are played in a fight. True when that changed one.
    pub fn add_sets(&mut self, listed: &[Build]) -> bool {
        let mut changed = false;
        // The sockets are the same in a copy, so it gets the jewels too, and so does what it was made from.
        let originals = self.saved.copies.values_mut().filter_map(|c| c.original_mut());
        for b in self.saved.builds.iter_mut().chain(originals).filter(|b| b.jewels.is_none()) {
            if let Some(l) = listing(b, listed).filter(|l| l.jewels.is_some()) {
                b.jewels.clone_from(&l.jewels);
                changed = true;
            }
        }
        // A copy keeps what it was made from.
        let copies = &self.saved.copies;
        for b in self.saved.builds.iter_mut().filter(|b| !copies.contains_key(&b.id)) {
            let Some(l) = listing(b, listed) else { continue };
            if b.check.is_none() || (b.gem_sets.is_empty() && !l.gem_sets.is_empty()) || (b.item_sets.is_empty() && !l.item_sets.is_empty()) {
                (b.check, b.gem_sets, b.item_sets) = (l.check.clone(), l.gem_sets.clone(), l.item_sets.clone());
                changed = true;
            }
            if b.defences.is_none() && l.defences.is_some() {
                b.defences.clone_from(&l.defences);
                changed = true;
            }
            if b.fight.is_none() && l.fight.is_some() {
                b.fight.clone_from(&l.fight);
                changed = true;
            }
        }
        if changed {
            self.load(&self.build.id.clone());
            self.refresh();
        }
        changed
    }
    /// The added builds whose jewels the app did not read yet, by their ids.
    pub fn without_jewels(&self) -> Vec<String> {
        let originals = self.saved.copies.values().filter_map(|c| c.original());
        self.saved.builds.iter().chain(originals).filter(|b| b.jewels.is_none()).map(|b| b.id.clone()).collect()
    }
    /// Gives a build its jewels, read from the export that the app kept of it.
    pub fn add_jewels(&mut self, id: &str, jewels: BTreeMap<u32, Item>) {
        let mut ids = vec![id.to_owned()];
        for (copy, original) in self.saved.copies.iter_mut().filter_map(|(k, c)| Some((k, c.original_mut()?))).filter(|c| c.1.id == id) {
            original.jewels = Some(jewels.clone());
            ids.push(copy.clone());
        }
        for b in self.saved.builds.iter_mut().filter(|b| ids.contains(&b.id)) {
            b.jewels = Some(jewels.clone());
        }
        if ids.contains(&self.build.id) {
            self.load(&self.build.id.clone());
            self.refresh();
        }
    }
    pub fn remove(&mut self, id: &str) {
        self.saved.sets.remove(id);
        self.saved.copies.remove(id);
        self.saved.builds.retain(|b| b.id != id);
        if self.build.id == id {
            self.switch("sample"); // whoever followed it is still remembered with it, and shows it as missing
        }
    }
}
