//! The player's own copy of a build, in which they leave out passives.
//!
//! A copy is a build like any other. Next to it, the app keeps the build it was made from and the changes, and works the
//! copy out again from those after each change. So every change can be undone, in any order, and the original stays as it is.

use crate::build::{Build, Set, weapon_points};
use crate::data::{GameData, NodeKind};
use crate::switch::{Tree, cost, holds, joined};
use crate::tracker::Tracker;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// The most points a character can have: 99 from levels and 24 from the campaign, which the weapon sets share.
const POINTS: usize = 123;
const WEAPON_POINTS: usize = 24;
/// More changes than anybody makes, for a file that can be from anyone.
const MOST_CHANGES: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// Leaves out a passive. What it cuts off is left out too, or stays by way of other passives.
    Skip { node: u32, around: bool },
}

/// One change, and what it did to the tree besides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub what: What,
    /// Other passives that are left out with it.
    #[serde(default)]
    pub also: Vec<u32>,
    /// Passives that are taken instead.
    #[serde(default)]
    pub instead: Vec<u32>,
}

/// What a copy was made from, and what the player changed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OwnCopy {
    /// None for the sample build, which the app always has.
    original: Option<Box<Build>>,
    pub changes: Vec<Change>,
}
/// The copies among the added builds, by the id of the build.
pub type Copies = HashMap<String, OwnCopy>;

/// What happens to the rest of the tree when a passive is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skip {
    /// The passives that nothing would join to the start any more.
    pub cut: Vec<u32>,
    /// The shortest way to keep them. None when nothing is cut off, or when no way is left that the points allow.
    pub around: Option<Around>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// The passives to take instead.
    pub instead: Vec<u32>,
    /// Small passives that only led to the skipped one, or on from it.
    pub also: Vec<u32>,
    /// How many points the tree costs more than before, or fewer when it is below zero.
    pub points: i32,
}

impl OwnCopy {
    fn of(b: &Build) -> Self {
        OwnCopy { original: (!b.is_sample()).then(|| Box::new(b.clone())), changes: vec![] }
    }
    /// The build it was made from, as it was then. None for the sample.
    pub fn original(&self) -> Option<&Build> {
        self.original.as_deref()
    }
    /// The same with everything checked by `fit`, for a file that can be from anyone. None when there is nothing to go back to.
    pub(crate) fn checked(mut self, fit: impl Fn(Build) -> Option<Build>) -> Option<Self> {
        if let Some(b) = self.original {
            self.original = Some(Box::new(fit(*b).filter(|b| !b.is_sample())?));
        }
        self.changes.truncate(MOST_CHANGES);
        Some(self)
    }
    /// Works the copy out from the original. A change that has nothing to act on any more is dropped.
    fn make(&mut self, data: &GameData) -> Build {
        let mut b = self.original().cloned().unwrap_or_else(Build::sample);
        let start = b.start(data);
        let mut tree: Tree = b.route.iter().map(|(i, r)| (*i, r.0)).collect();
        let mut skipped = HashSet::new();
        self.changes.retain_mut(|c| {
            let What::Skip { node, around } = c.what;
            let Some(s) = skip(&tree, node, &skipped, start, data) else { return false };
            skipped.insert(node);
            tree = s.apply(&tree, node, around);
            (c.also, c.instead) = match s.skip.around {
                Some(a) if around => (a.also, a.instead),
                _ => (s.skip.cut, vec![]),
            };
            true
        });
        if !self.changes.is_empty() {
            let before: Tree = b.route.iter().map(|(i, r)| (*i, r.0)).collect();
            b.route = levels(&b.route, &tree, start, data);
            b.attributes.retain(|i, _| tree.contains_key(i));
            if let Some(n) = b.check.as_mut().and_then(|c| c.trees.get_mut(c.tree)?.passives.as_mut()) {
                *n = (*n + cost(&tree)).saturating_sub(cost(&before));
            }
        }
        b
    }
}

/// A skip that was worked out for one tree, with the tree it leads to when the rest is kept.
struct Worked {
    skip: Skip,
    kept: Tree,
}
impl Worked {
    fn apply(&self, tree: &Tree, node: u32, around: bool) -> Tree {
        if around && self.skip.around.is_some() {
            return self.kept.clone();
        }
        let mut t = tree.clone();
        t.remove(&node);
        t.retain(|i, _| !self.skip.cut.contains(i));
        t
    }
}

/// What leaving out one passive does. None when the tree does not have it. A way around never leads over a skipped passive.
fn skip(tree: &Tree, node: u32, skipped: &HashSet<u32>, start: u32, data: &GameData) -> Option<Worked> {
    let mut rest = tree.clone();
    rest.remove(&node)?;
    let on = joined(&rest, start, data);
    // What was not joined before is not cut off now.
    let mut cut: Vec<u32> = joined(tree, start, data).into_iter().filter(|i| *i != node && !on.contains(i)).collect();
    cut.sort_unstable();
    if cut.is_empty() {
        return Some(Worked { skip: Skip::default(), kept: rest });
    }
    let kept = around(tree, rest, node, skipped, start, data);
    let around = kept.as_ref().map(|t| Around {
        instead: t.keys().filter(|i| !tree.contains_key(i)).copied().collect(),
        also: tree.keys().filter(|i| **i != node && !t.contains_key(i)).copied().collect(),
        points: cost(t) as i32 - cost(tree) as i32,
    });
    Some(Worked { skip: Skip { cut, around }, kept: kept.unwrap_or_default() })
}

/// The tree without one passive, with everything joined to the start again for as few points as this can find.
fn around(tree: &Tree, mut t: Tree, node: u32, skipped: &HashSet<u32>, start: u32, data: &GameData) -> Option<Tree> {
    let goal: HashSet<u32> = joined(tree, start, data).into_iter().filter(|i| *i != node).collect();
    // Where the author's tree ends is what they went for. Any other small passive only leads somewhere.
    let leads = |i: u32| data.node(i).is_some_and(|n| n.kind == NodeKind::Small) && neighbours(tree, i, start, data) > 1;
    let mut on = joined(&t, start, data);
    // What led to the skipped passive only helps if the way around uses it, and then it costs the same as any other.
    trim(&mut t, &on, &leads, start, data);
    loop {
        on = joined(&t, start, data);
        if goal.iter().all(|i| on.contains(i) || !t.contains_key(i)) {
            break;
        }
        let mut best: Option<(usize, usize, u32, Tree)> = None;
        let mut ways = ways(&t, &on, &goal, |i| i == node || skipped.contains(&i), start, data);
        ways.sort_by_key(|(entry, way)| (way.len(), *entry));
        // The most that can become needless once a way joins it.
        let spare = t.keys().filter(|i| !on.contains(i) && goal.contains(i) && leads(**i)).count();
        for (entry, way) in ways {
            if best.as_ref().is_some_and(|b| t.len() + way.len() > b.0 + spare) {
                break;
            }
            let mut then = t.clone();
            then.extend(way.iter().copied());
            let joined = joined(&then, start, data);
            trim(&mut then, &joined, &leads, start, data);
            let size = then.len();
            if best.as_ref().is_none_or(|b| (size, way.len(), entry) < (b.0, b.1, b.2)) {
                best = Some((size, way.len(), entry, then));
            }
        }
        t = best?.3;
    }
    // A later way can make an earlier one needless, such as one for both weapon sets after one for a single set.
    let new: Vec<u32> = t.keys().filter(|i| !tree.contains_key(i)).copied().collect();
    let spare = |i: u32| !tree.contains_key(&i) || leads(i);
    for i in new {
        let mut then = t.clone();
        if then.remove(&i).is_none() {
            continue;
        }
        let on = joined(&then, start, data);
        trim(&mut then, &on, &spare, start, data);
        let on = joined(&then, start, data);
        if then.keys().all(|i| on.contains(i) || !(goal.contains(i) || !tree.contains_key(i))) {
            t = then;
        }
    }
    let in_set = |t: &Tree, set| t.values().filter(|s| **s == set).count();
    let fits = cost(&t) <= POINTS.max(cost(tree)) && [Set::One, Set::Two].iter().all(|s| in_set(&t, *s) <= WEAPON_POINTS.max(in_set(tree, *s)));
    fits.then_some(t)
}

/// How many passives of the tree one is joined to, the start included.
fn neighbours(t: &Tree, i: u32, start: u32, data: &GameData) -> usize {
    let Some(set) = t.get(&i) else { return 0 };
    data.links(i).iter().filter(|j| **j == start || t.get(j).is_some_and(|s| holds(*s, *set) || holds(*set, *s))).count()
}
/// Takes away the small passives in `on` that no longer lead anywhere.
fn trim(t: &mut Tree, on: &HashSet<u32>, leads: &impl Fn(u32) -> bool, start: u32, data: &GameData) {
    let mut look: Vec<u32> = on.iter().copied().collect();
    look.sort_unstable();
    while let Some(i) = look.pop() {
        if t.contains_key(&i) && neighbours(t, i, start, data) < 2 && leads(i) {
            t.remove(&i);
            look.extend(data.links(i).iter().filter(|j| on.contains(j)));
        }
    }
}
/// The shortest way from what is joined to each passive that is not, over passives that the tree does not have.
fn ways(t: &Tree, on: &HashSet<u32>, goal: &HashSet<u32>, closed: impl Fn(u32) -> bool, start: u32, data: &GameData) -> Vec<(u32, Vec<(u32, Set)>)> {
    let mut out = vec![];
    for set in [Set::Shared, Set::One, Set::Two] {
        let mut from: HashMap<u32, u32> = HashMap::new();
        let mut sources: Vec<u32> = on.iter().copied().filter(|i| t.get(i).is_some_and(|s| holds(*s, set))).collect();
        sources.sort_unstable();
        let mut queue: VecDeque<u32> = std::iter::once(start).chain(sources).collect();
        while let Some(i) = queue.pop_front() {
            for &j in data.links(i) {
                if from.contains_key(&j) || on.contains(&j) || closed(j) || data.is_start(j) {
                    continue;
                }
                match t.get(&j) {
                    None => {
                        from.insert(j, i);
                        queue.push_back(j);
                    }
                    Some(s) if *s == set && goal.contains(&j) => {
                        from.insert(j, i);
                        let (mut way, mut at) = (vec![], i);
                        while let Some(before) = from.get(&at) {
                            way.push((at, set));
                            at = *before;
                        }
                        out.push((j, way));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    out
}

/// The level for each passive of a changed tree. The order stays the author's, and so do the levels at which points come.
fn levels(before: &BTreeMap<u32, (Set, u8)>, tree: &Tree, start: u32, data: &GameData) -> BTreeMap<u32, (Set, u8)> {
    let on = joined(tree, start, data);
    // What does not join up stays as it was.
    let mut out: BTreeMap<u32, (Set, u8)> = tree.iter().filter(|(i, _)| !on.contains(i)).filter_map(|(i, _)| Some((*i, *before.get(i)?))).collect();
    let slots = |set: Set| {
        let mut l: Vec<u8> = before.iter().filter(|(i, r)| r.0 == set && (on.contains(i) || !tree.contains_key(i))).map(|(_, r)| r.1).collect();
        l.sort_unstable();
        l
    };
    let ordered = |set: Set, have: HashSet<u32>| walk(before, tree, &on, set, have, data);

    let (mut slot, mut last) = (slots(Set::Shared).into_iter(), 1);
    for i in ordered(Set::Shared, HashSet::from([start])) {
        last = slot.next().unwrap_or_else(|| (last + 1).min(100));
        out.insert(i, (Set::Shared, last));
    }
    let shared: HashSet<u32> = tree.iter().filter(|(i, s)| **s == Set::Shared && on.contains(i)).map(|(i, _)| *i).chain([start]).collect();
    for set in [Set::One, Set::Two] {
        let mut left = ordered(set, shared.clone());
        let (mut slot, mut last, mut taken) = (slots(set).into_iter(), 1, 0);
        while !left.is_empty() {
            taken += 1;
            // Further points come with the campaign's quests.
            let point = slot.next().unwrap_or_else(|| (1..=100).find(|l| weapon_points(*l) as usize >= taken).unwrap_or(100).max(last));
            // The first level at which something next to it is there.
            let from = |i: u32| {
                let near = |j: &u32| if *j == start { Some(1) } else { out.get(j).filter(|r| on.contains(j) && holds(r.0, set)).map(|r| r.1) };
                data.links(i).iter().filter_map(near).min()
            };
            let ready = left.iter().enumerate().filter_map(|(k, i)| Some((from(*i)?.max(point), k))).min();
            let Some((level, k)) = ready else { break };
            out.insert(left.remove(k), (set, level));
            last = last.max(level);
        }
    }
    out
}
/// The passives of one weapon set in the order to take them: the author's, with what leads to each one right before it.
fn walk(before: &BTreeMap<u32, (Set, u8)>, tree: &Tree, on: &HashSet<u32>, set: Set, mut have: HashSet<u32>, data: &GameData) -> Vec<u32> {
    let ours = |i: &u32| on.contains(i) && tree.get(i) == Some(&set);
    let mut goals: Vec<(u8, u32)> = tree.keys().filter(|i| ours(i)).map(|i| (before.get(i).map_or(u8::MAX, |r| r.1), *i)).collect();
    goals.sort_unstable();
    let mut out = vec![];
    for (_, goal) in goals {
        if have.contains(&goal) {
            continue;
        }
        // Back from the goal to the nearest one that is there.
        let (mut from, mut queue) = (HashMap::from([(goal, None)]), VecDeque::from([goal]));
        while let Some(i) = queue.pop_front() {
            if data.links(i).iter().any(|j| have.contains(j)) {
                let mut at = Some(i);
                while let Some(k) = at {
                    out.push(k);
                    have.insert(k);
                    at = from[&k];
                }
                break;
            }
            for j in data.links(i) {
                if ours(j) && !from.contains_key(j) {
                    from.insert(*j, Some(i));
                    queue.push_back(*j);
                }
            }
        }
    }
    out
}

impl Tracker {
    /// The followed build's own changes, when it is a copy.
    pub fn own_copy(&self) -> Option<&OwnCopy> {
        self.saved.copies.get(&self.build().id)
    }
    /// What leaving out this passive does to the followed build. None when the build does not have it.
    pub fn skip(&self, node: u32) -> Option<Skip> {
        let (b, data) = (self.build(), self.data);
        let skipped = self.own_copy().into_iter().flat_map(|c| &c.changes).map(|c| match c.what {
            What::Skip { node, .. } => node,
        });
        let tree = b.route.iter().map(|(i, r)| (*i, r.0)).collect();
        Some(skip(&tree, node, &skipped.collect(), b.start(data), data)?.skip)
    }
    /// Changes the followed build. One that is not a copy yet gets one first, called `id`, which is followed from then on.
    pub fn change(&mut self, what: What, id: &str) {
        if self.own_copy().is_none() {
            let from = self.build().id.clone();
            let Some(b) = self.builds().find(|b| b.id == from).cloned() else { return };
            let copy = Build { id: id.to_owned(), name: format!("{} (your copy)", b.name), ..b.clone() };
            self.saved.copies.insert(id.to_owned(), OwnCopy::of(&b));
            if let Some(sets) = self.saved.sets.get(&from).cloned() {
                self.saved.sets.insert(id.to_owned(), sets);
            }
            self.add(copy);
        }
        self.edit(|c| {
            if c.changes.len() < MOST_CHANGES {
                c.changes.push(Change { what, also: vec![], instead: vec![] });
            }
        });
    }
    /// Takes back one change of the followed copy, by its place in the list.
    pub fn undo_change(&mut self, i: usize) {
        self.edit(|c| {
            if i < c.changes.len() {
                c.changes.remove(i);
            }
        });
    }
    /// Takes back all of them.
    pub fn undo_changes(&mut self) {
        self.edit(|c| c.changes.clear());
    }
    fn edit(&mut self, change: impl FnOnce(&mut OwnCopy)) {
        let (id, data) = (self.build().id.clone(), self.data);
        let Some(c) = self.saved.copies.get_mut(&id) else { return };
        change(c);
        let new = c.make(data);
        if let Some(b) = self.saved.builds.iter_mut().find(|b| b.id == id) {
            *b = Build { id: id.clone(), name: b.name.clone(), ..new };
        }
        self.load(&id);
        self.refresh();
    }
    /// Forgets what copies were made from when the build itself is gone.
    pub(crate) fn tidy_copies(&mut self) {
        let builds = &self.saved.builds;
        self.saved.copies.retain(|id, _| builds.iter().any(|b| b.id == *id));
    }
}

/// Works out every copy in a backup again, because a file that can be from anyone may say something else.
pub(crate) fn remake(copies: &mut Copies, builds: &mut [Build], data: &GameData) {
    copies.retain(|id, _| builds.iter().any(|b| b.id == *id));
    for b in builds {
        if let Some(c) = copies.get_mut(&b.id) {
            *b = Build { id: std::mem::take(&mut b.id), name: std::mem::take(&mut b.name), ..c.make(data) };
        }
    }
}
