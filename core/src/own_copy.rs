//! The player's own copy of a build, in which they leave out passives and swap gems and items.
//!
//! A copy is a build like any other. Next to it, the app keeps the build it was made from and the changes, and works the
//! copy out again from those after each change. So every change can be undone, in any order, and the original stays as it is.

use crate::build::{Build, GemRow, Set, weapon_points};
use crate::check::Unique;
use crate::data::{GameData, Gem, GemKind, NodeKind, family};
use crate::gear::{in_two_hands, slots};
use crate::items::{Base, ItemData};
use crate::kit::{is_charm, is_flask, kind};
use crate::market::{Hit, Market, base_in, kind_of, matched};
use crate::pob::{Item, Wanted};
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
    /// Uses another skill, or another support in one skill. `skill` and `support` are the author's, also after a swap, so that
    /// each swap can be undone without the others.
    Gem { skill: String, support: Option<String>, new: String },
    /// Wears something else. `name` is that of a unique, and empty for any other item. No slot is in the list twice.
    Item { slot: String, name: String, base: String },
}

/// One change, and what it did besides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub what: What,
    /// Other passives that are left out with it.
    #[serde(default)]
    pub also: Vec<u32>,
    /// Passives that are taken instead.
    #[serde(default)]
    pub instead: Vec<u32>,
    /// The item that cannot stay in the other hand.
    #[serde(default)]
    pub without: Option<String>,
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

/// The gems on screen: the set in use, its number, and whether they are the ones for bosses.
struct Shown {
    rows: Vec<GemRow>,
    set: usize,
    boss: bool,
}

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
    pub(crate) fn original_mut(&mut self) -> Option<&mut Build> {
        self.original.as_deref_mut()
    }
    /// What the author has where the copy has this gem, in the gem set in use. It goes by the place in the set, because the
    /// author can have the same gem somewhere else.
    fn authors(&self, skill: &str, support: Option<&str>, t: &Shown) -> (String, Option<String>) {
        let sample = self.original.is_none().then(Build::sample);
        let from = self.original().or(sample.as_ref()).map(|b| b.gem_sets.get(t.set).unwrap_or(&b.gems));
        let (now, old) = t.rows.iter().zip(from.into_iter().flatten()).find(|(r, _)| r.skill == skill).unzip();
        let support = support.map(|s| {
            let at = |boss| now?.supports(boss).iter().zip(old?.supports(boss)).find(|(n, _)| *n == s).map(|(_, o)| o.clone());
            at(t.boss).or_else(|| at(!t.boss)).unwrap_or_else(|| s.to_owned())
        });
        (old.map_or(skill, |r| &r.skill).to_owned(), support)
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
        let from = self.original().cloned().unwrap_or_else(Build::sample);
        let mut b = from.clone();
        let start = b.start(data);
        let mut tree: Tree = b.route.iter().map(|(i, r)| (*i, r.0)).collect();
        let mut skipped = HashSet::new();
        self.changes.retain_mut(|c| {
            (c.also, c.instead, c.without) = Default::default();
            let (node, around) = match &c.what {
                What::Skip { node, around } => (*node, *around),
                What::Gem { skill, support, new } => return swap(&mut b, &from, skill, support.as_deref(), new, data),
                What::Item { slot, name, base } => {
                    let Some(new) = wear(slot, name, base) else { return false };
                    return put_on(&mut b, slot, &new, &mut c.without);
                }
            };
            let Some(s) = skip(&tree, node, &skipped, start, data) else { return false };
            skipped.insert(node);
            tree = s.apply(&tree, node, around);
            (c.also, c.instead) = match s.skip.around {
                Some(a) if around => (a.also, a.instead),
                _ => (s.skip.cut, vec![]),
            };
            true
        });
        if !skipped.is_empty() {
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

/// Puts another gem in the place of the author's, in every set of `from` that has it. False when there is nothing to swap, or
/// when the other gem is there already. Places are the same in both, which tells the author's own gems from swapped ones.
fn swap(b: &mut Build, from: &Build, skill: &str, support: Option<&str>, new: &str, data: &GameData) -> bool {
    // Skills and the ones that take Spirit share their sockets, and supports have their own.
    if data.gem(new).is_none_or(|g| (g.kind == GemKind::Support) != support.is_some()) {
        return false;
    }
    let mut done = false;
    for (rows, old_rows) in b.gem_sets.iter_mut().chain([&mut b.gems]).zip(from.gem_sets.iter().chain([&from.gems])) {
        let taken = rows.iter().any(|r| r.skill == new);
        let Some(i) = old_rows.iter().position(|r| r.skill == skill) else { continue };
        match support {
            Some(old) => done |= swap_support(&mut rows[i], &old_rows[i], old, new),
            None if taken => {}
            None => {
                done = true;
                // What was written about the old one does not fit the new one.
                let supports = std::mem::take(&mut rows[i].supports);
                let boss_supports = rows[i].boss_supports.take();
                rows[i] = GemRow { skill: new.to_owned(), supports, note: String::new(), boss_supports, boss_note: None };
                let (before, after) = (format!("Socketed with {skill}."), format!("Socketed with {new}."));
                rows.iter_mut().filter(|r| r.note == before).for_each(|r| r.note.clone_from(&after));
            }
        }
    }
    if done && support.is_none() {
        // The rotation goes by the names of the skills.
        for (n, _) in names(b).into_iter().zip(names(&mut from.clone())).filter(|(_, old)| *old == skill) {
            *n = new.to_owned();
        }
    }
    done
}
/// The names of the skills in the rotation.
fn names(b: &mut Build) -> Vec<&mut String> {
    let steps = b.guide.iter_mut().flat_map(|g| g.rotation.maps.iter_mut().chain(&mut g.rotation.bosses)).flat_map(|r| &mut r.steps).map(|s| &mut s.0);
    steps.chain(b.fight.iter_mut().flat_map(|f| &mut f.full).map(|s| &mut s.0)).collect()
}
fn swap_support(row: &mut GemRow, from: &GemRow, old: &str, new: &str) -> bool {
    let mut done = false;
    let lists = [(Some(&mut row.supports), Some(&from.supports)), (row.boss_supports.as_mut(), from.boss_supports.as_ref())];
    for (all, from) in lists.into_iter().filter_map(|(a, f)| Some((a?, f?))) {
        // Two versions of one support do not work together.
        if all.iter().zip(from).any(|(s, f)| f != old && family(s) == family(new)) {
            continue;
        }
        for (s, _) in all.iter_mut().zip(from).filter(|(_, f)| *f == old) {
            *s = new.to_owned();
            done = true;
        }
    }
    done
}

/// The item for a change, when there is one and it goes in the slot.
fn wear(slot: &str, name: &str, base: &str) -> Option<(&'static Base, Item)> {
    let b = ItemData::get().base(base)?;
    if !goes_in(slot, kind_of(b)) {
        return None;
    }
    let item = Item { slot: slot.to_owned(), base: b.name.clone(), ..Default::default() };
    if name.is_empty() {
        return (!b.special).then(|| (b, Item { name: b.name.clone(), ..item }));
    }
    let u = Market::get().uniques.iter().find(|u| u.name == name && u.base == base)?;
    let (mut mods, own) = crate::tips::unique(name, base).map_or_else(Default::default, |t| (t.implicit, t.lines));
    let implicits = mods.len();
    mods.extend(own);
    Some((b, Item { name: u.name.clone(), unique: true, mods, implicits, ..item }))
}
fn goes_in(slot: &str, kind: &str) -> bool {
    match kind {
        "Life Flask" | "Mana Flask" => is_flask(slot),
        "Charm" => is_charm(slot),
        "Jewel" => slot.starts_with("Jewel"),
        k => slots(k).contains(&slot),
    }
}
/// Whether two items cannot be held together. Only a bow leaves room for something else, and only that is a quiver.
fn clash(main: &str, off: &str) -> bool {
    if in_two_hands(main) { main != "Bow" || off != "Quiver" } else { off == "Quiver" }
}
/// Whether two items can be held together where the author holds these two. Some passives allow what `clash` rules out, such as
/// a focus with a staff, so a build that does that already may go on. None of them puts anything but a quiver with a bow.
fn held(main: &str, off: &str, author: Option<(&str, &str)>) -> bool {
    let bow = |main: &str, off: &str| (main == "Bow") == (off == "Quiver");
    !clash(main, off) || author.is_some_and(|(m, o)| clash(m, o) && (bow(main, off) || !bow(m, o)))
}
fn kind_in(items: &[Item], slot: &str) -> Option<String> {
    items.iter().find(|i| i.slot == slot).and_then(kind_worn)
}
fn kind_worn(i: &Item) -> Option<String> {
    base_worn(i).map(kind_of).or_else(|| kind(i)).map(str::to_owned)
}
/// The base that an item has, which a magic one only has inside its name. The sample's items have none.
pub(crate) fn base_worn(i: &Item) -> Option<&'static Base> {
    ItemData::get().base(&i.base).or_else(|| if i.search.is_none() { base_in(&i.name) } else { None })
}
/// Whether this is what is worn already.
fn is_worn(i: &Item, name: &str, base: &str) -> bool {
    if i.unique { i.name == name } else { name.is_empty() && base_worn(i).is_some_and(|b| b.name == base) }
}
/// Whether an item of this kind can take the place of what is in the slot now.
fn can_wear(items: &[Item], slot: &str, new: &str) -> bool {
    let old = kind_in(items, slot);
    if is_flask(slot) {
        return old.as_deref() == Some(new);
    }
    let main = slot.starts_with("Weapon 2").then(|| kind_in(items, &slot.replacen('2', "1", 1))).flatten();
    main.is_none_or(|m| held(&m, new, old.as_deref().map(|o| (m.as_str(), o))))
}

/// Puts an item in the place of the author's, in every set that has something there. False when nothing changes.
fn put_on(b: &mut Build, slot: &str, (base, new): &(&'static Base, Item), without: &mut Option<String>) -> bool {
    let mut done = false;
    let (sets, shown) = (b.item_sets.len(), b.check.as_ref().map_or(0, |c| c.shown));
    for (i, items) in b.item_sets.iter_mut().chain([&mut b.items]).enumerate() {
        let Some(at) = items.iter().position(|x| x.slot == slot) else { continue };
        if is_worn(&items[at], if new.unique { &new.name } else { "" }, &new.base) || !can_wear(items, slot, kind_of(base)) {
            continue;
        }
        done = true;
        let old_kind = kind_in(items, slot);
        let mut gone = vec![std::mem::replace(&mut items[at], new.clone())];
        if !new.unique {
            items[at] = like(&gone[0], old_kind.as_deref() == Some(kind_of(base)), base, new);
        }
        if slot.starts_with("Weapon 1") {
            let other = slot.replacen('1', "2", 1);
            let off = kind_in(items, &other);
            if off.is_some_and(|o| !held(kind_of(base), &o, old_kind.as_deref().map(|k| (k, o.as_str())))) {
                let k = items.iter().position(|x| x.slot == other);
                gone.extend(k.map(|k| items.remove(k)));
                *without = gone.last().map(|x| x.name.clone());
            }
        }
        // What the uniques cost is counted by set. The items in use are one of the sets, when there are any.
        let set = if i < sets { i } else { shown };
        if i == sets && sets > 0 {
            continue;
        }
        if let Some(c) = b.check.as_mut() {
            if new.unique && c.worn.len() <= set {
                c.worn.resize(set + 1, vec![]);
            }
            let Some(worn) = c.worn.get_mut(set) else { continue };
            for x in gone.iter().filter(|x| x.unique) {
                if let Some(k) = worn.iter().position(|u| u.name == x.name) {
                    worn.remove(k);
                }
            }
            worn.extend(new.unique.then(|| Unique { name: new.name.clone(), base: new.base.clone() }));
        }
    }
    done
}
/// Another base with what the author wants on it, as far as it can have that.
fn like(old: &Item, same_kind: bool, base: &Base, new: &Item) -> Item {
    let mut mods = base.implicit.clone();
    let implicits = mods.len();
    if old.unique || !same_kind {
        return Item { mods, implicits, why: "The author wears something else here, so there are no modifiers to go by.".into(), ..new.clone() };
    }
    let all = &ItemData::get().mods;
    let fits = |line: &&String| {
        let Some(m) = matched(line, &[base]) else { return true };
        let mut can = all.iter().filter(|x| x.stats.iter().any(|s| m.ids.contains(&s.1))).peekable();
        can.peek().is_none() || can.any(|x| x.fits(base))
    };
    mods.extend(old.mods.iter().skip(old.implicits).filter(fits).cloned());
    let search = old.search.as_ref().map(|w| Wanted { kind: w.kind.clone(), stats: w.stats.iter().filter(fits).cloned().collect() });
    Item { mods, implicits, why: old.why.clone(), search, ..new.clone() }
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
        let skipped = self.own_copy().into_iter().flat_map(|c| &c.changes).filter_map(|c| if let What::Skip { node, .. } = c.what { Some(node) } else { None });
        let tree = b.route.iter().map(|(i, r)| (*i, r.0)).collect();
        Some(skip(&tree, node, &skipped.collect(), b.start(data), data)?.skip)
    }
    /// The gems with all of these words in their name that can take the place of one, the closest names first. Of a support it
    /// is the highest version, because the app names the one to cut at each level itself.
    pub fn gems_for(&self, skill: &str, support: Option<&str>, find: &str, most: usize) -> Vec<&'static Gem> {
        let (data, rows) = (self.data, self.gem_rows());
        let Some(row) = rows.iter().find(|r| r.skill == skill) else { return vec![] };
        let find = find.to_lowercase();
        let words: Vec<&str> = find.split_whitespace().collect();
        let free = |g: &&Gem| match support {
            Some(old) => {
                let others = row.supports.iter().chain(row.boss_supports.iter().flatten()).filter(|s| *s != old);
                g.kind == GemKind::Support && family(&g.name) != family(old) && others.clone().all(|s| family(s) != family(&g.name)) && data.highest(&g.name) == g.name
            }
            // A skill without an uncut gem comes from an item, a passive or a monster.
            None => g.kind != GemKind::Support && g.tier > 0 && rows.iter().all(|r| r.skill != g.name),
        };
        let mut all: Vec<(bool, &str, &Gem)> = data
            .gems()
            .filter(free)
            .filter_map(|g| {
                let name = g.name.to_lowercase();
                (!words.is_empty() && words.iter().all(|w| name.contains(w))).then(|| (!name.starts_with(words[0]), g.name.as_str(), g))
            })
            .collect();
        all.sort_unstable_by_key(|g| (g.0, g.1));
        all.into_iter().map(|g| g.2).take(most).collect()
    }
    /// The slot of an item that the app shows. Flasks are shown under what they are for.
    pub fn slot_of(&self, shown: &Item) -> Option<&str> {
        let same = |i: &&Item| i.slot == shown.slot || (is_flask(&i.slot) && is_flask(&shown.slot) && i.name == shown.name && i.mods == shown.mods);
        self.build().items.iter().filter(|i| !i.slot.is_empty()).find(same).map(|i| i.slot.as_str())
    }
    /// The uniques and bases with all of these words in their name that can be worn in a slot instead, the closest names first.
    pub fn items_for(&self, slot: &str, find: &str, most: usize) -> Vec<Hit> {
        let items = &self.build().items;
        let find = find.trim().to_lowercase();
        let words: Vec<&str> = find.split_whitespace().collect();
        let Some(now) = items.iter().find(|i| i.slot == slot).filter(|_| find.len() > 1) else { return vec![] };
        let named = |name: &str| {
            let name = name.to_lowercase();
            words.iter().all(|w| name.contains(w)).then(|| (!name.starts_with(&find), name.len()))
        };
        let fits = |b: &Base| goes_in(slot, kind_of(b)) && can_wear(items, slot, kind_of(b));
        let data = ItemData::get();
        let uniques = Market::get().uniques.iter().filter(|u| !is_worn(now, &u.name, &u.base));
        let mut all: Vec<_> = uniques.filter_map(|u| Some((named(&u.name)?, Hit::Unique(u)))).filter(|(_, h)| matches!(h, Hit::Unique(u) if data.base(&u.base).is_some_and(fits))).collect();
        let bases = data.bases.iter().filter(|b| !b.special && !is_worn(now, "", &b.name));
        all.extend(bases.filter_map(|b| Some((named(&b.name)?, Hit::Base(b)))).filter(|(_, h)| matches!(h, Hit::Base(b) if fits(b))));
        all.sort_by_key(|h| h.0);
        all.into_iter().map(|h| h.1).take(most).collect()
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
        let shown = Shown { rows: self.gem_rows().to_vec(), set: self.using()[0], boss: self.boss };
        self.edit(|c| {
            let what = match what {
                What::Gem { skill, support, new } => {
                    let (skill, support) = c.authors(&skill, support.as_deref(), &shown);
                    // One gem is only swapped once, and not at all for itself.
                    c.changes.retain(|c| !matches!(&c.what, What::Gem { skill: a, support: b, .. } if (a, b) == (&skill, &support)));
                    if *support.as_ref().unwrap_or(&skill) == new {
                        return;
                    }
                    What::Gem { skill, support, new }
                }
                What::Item { slot, name, base } => {
                    c.changes.retain(|c| !matches!(&c.what, What::Item { slot: s, .. } if *s == slot));
                    What::Item { slot, name, base }
                }
                skip => skip,
            };
            if c.changes.len() < MOST_CHANGES {
                c.changes.push(Change { what, also: vec![], instead: vec![], without: None });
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
