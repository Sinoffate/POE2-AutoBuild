//! The player's own copy of a build: whatever is left out, the tree stays joined and the points stay right.

use autobuild_core::backup::{Backup, MOST};
use autobuild_core::build::{Build, Set, weapon_points};
use autobuild_core::data::{GameData, NodeKind};
use autobuild_core::own_copy::What;
use autobuild_core::sources::{Found, builds};
use autobuild_core::tracker::{Choice, Saved, Tracker};
use std::collections::{BTreeMap, BTreeSet, HashSet};

type Route = BTreeMap<u32, (Set, u8)>;

fn holds(under: Set, set: Set) -> bool {
    under == Set::Shared || under == set
}
/// The passives that can be taken when the points go in at the levels that the route gives.
fn taken(r: &Route, start: u32) -> HashSet<u32> {
    let data = GameData::get();
    let mut have = HashSet::new();
    for level in 1..=100 {
        loop {
            let near = |i: u32, set: Set| data.links(i).iter().any(|j| *j == start || have.contains(j) && holds(r[j].0, set));
            let new: Vec<u32> = r.iter().filter(|(i, x)| x.1 <= level && !have.contains(*i) && near(**i, x.0)).map(|(i, _)| *i).collect();
            if new.is_empty() {
                break;
            }
            have.extend(new);
        }
        // Everything that is due has to be there by now.
        let late: Vec<_> = r.iter().filter(|(i, x)| x.1 <= level && !have.contains(*i)).collect();
        assert!(late.is_empty(), "at level {level} nothing leads to {late:?}");
    }
    have
}
fn points(r: &Route) -> usize {
    let of = |s| r.values().filter(|x| x.0 == s).count();
    of(Set::Shared) + of(Set::One).max(of(Set::Two))
}
/// What has to be true of every route, also after a change.
fn check(r: &Route, before: &Route, start: u32) {
    assert_eq!(taken(r, start).len(), r.len());
    let mut levels: Vec<u8> = r.values().filter(|x| x.0 == Set::Shared).map(|x| x.1).collect();
    levels.sort_unstable();
    assert!(levels.windows(2).all(|w| w[0] < w[1] || w[1] == 100), "one point a level: {levels:?}");
    assert!(levels.iter().zip(2..).all(|(l, n)| usize::from(*l) >= n.min(100)), "no point before it comes: {levels:?}");
    assert!(points(r) <= points(before).max(123));
    for set in [Set::One, Set::Two] {
        let count = |r: &Route, l| r.values().filter(|x| x.0 == set && x.1 <= l).count();
        for l in 1..=100 {
            assert!(count(r, l) <= count(before, l).max(weapon_points(l) as usize) || l == 100, "{set:?} at level {l}");
        }
        assert!(count(r, 100) <= count(before, 100).max(24));
    }
}
fn follow(b: &Build) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    if !b.is_sample() {
        t.add(b.clone());
    }
    t
}
/// The same numbers every time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}
/// Makes and undoes random changes. Gives back how many led around something.
fn try_out(b: &Build, seed: u64, rounds: usize) -> usize {
    let data = GameData::get();
    let mut t = follow(b);
    let (first, start) = (t.build().route.clone(), t.build().start(data));
    let (mut dice, mut detours) = (Dice(seed), 0);
    for _ in 0..rounds {
        let changes = t.own_copy().map_or(0, |c| c.changes.len());
        if changes > 0 && dice.roll(3) == 0 {
            t.undo_change(dice.roll(changes));
        } else {
            let ids: Vec<u32> = t.build().route.keys().copied().collect();
            if ids.len() < 20 {
                t.undo_changes();
                continue;
            }
            let (node, around) = (ids[dice.roll(ids.len())], dice.roll(4) > 0);
            let (before, says) = (t.build().route.clone(), t.skip(node).unwrap());
            t.change(What::Skip { node, around }, "copy");
            let now = &t.build().route;
            let gone: BTreeSet<u32> = before.keys().filter(|i| !now.contains_key(i)).copied().collect();
            let new: Vec<u32> = now.keys().filter(|i| !before.contains_key(i)).copied().collect();
            let mut said: BTreeSet<u32> = [node].into();
            match says.around.filter(|_| around) {
                Some(a) => {
                    assert_eq!(new, a.instead);
                    assert_eq!(points(now) as i32 - points(&before) as i32, a.points);
                    said.extend(a.also);
                    assert!(before.keys().filter(|i| **i != node && data.node(**i).unwrap().kind != NodeKind::Small).all(|i| now.contains_key(i)), "everything with a name stays");
                    assert!(a.instead.iter().all(|i| !t.skip(*i).unwrap().cut.is_empty()), "nothing is taken for no reason");
                    detours += 1;
                }
                None => {
                    assert!(new.is_empty());
                    said.extend(says.cut);
                }
            }
            assert_eq!(gone, said);
        }
        check(&t.build().route, &first, start);
        let c = t.own_copy().unwrap();
        for What::Skip { node, .. } in c.changes.iter().map(|c| &c.what) {
            assert!(!t.build().route.contains_key(node), "a skipped passive stays away");
        }
        assert_eq!(c.original().is_none(), b.is_sample());
        assert!(c.original().is_none_or(|o| o.route == b.route));
    }
    t.undo_changes();
    assert_eq!(t.build().route, first);
    detours
}

#[test]
fn random_changes_keep_the_sample_whole() {
    let detours: usize = std::thread::scope(|s| (1..=4).map(|seed| s.spawn(move || try_out(&Build::sample(), seed, 15))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).sum());
    assert!(detours > 10, "{detours}");
}

/// Run it with AUTOBUILD_POPULAR set to the app's popular.json. Other people's builds do not belong in this repository.
#[test]
#[ignore = "needs a list of popular builds"]
fn random_changes_keep_popular_builds_whole() {
    let file = std::env::var("AUTOBUILD_POPULAR").expect("AUTOBUILD_POPULAR");
    let found: Found = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let (all, skipped) = builds(&found, GameData::get());
    assert!(!all.is_empty());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let detours: usize = std::thread::scope(|s| {
        let work = || {
            let mut n = 0;
            while let Some(b) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                println!("{} {}", b.id, b.name);
                n += try_out(b, 7, 25);
            }
            n
        };
        let threads: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        threads.into_iter().map(|t| t.join().unwrap()).sum()
    });
    println!("{} builds, {skipped} left out, {detours} ways around", all.len());
}

#[test]
fn a_skip_far_from_the_rest_changes_nothing_else() {
    let mut t = follow(&Build::sample());
    let before = t.build().route.clone();
    let last = *before.iter().filter(|(_, r)| r.0 == Set::Shared).max_by_key(|(_, r)| r.1).unwrap().0;
    assert_eq!(t.skip(last).unwrap(), Default::default());
    t.change(What::Skip { node: last, around: true }, "copy");
    let mut want = before;
    want.remove(&last);
    assert_eq!(t.build().route, want);
}

#[test]
fn the_copy_is_a_build_of_its_own_and_the_original_stays() {
    let mut t = follow(&Build::sample());
    let node = *t.build().route.keys().next().unwrap();
    assert!(t.own_copy().is_none() && t.skip(1).is_none());
    t.change(What::Skip { node, around: true }, "copy-1");
    let b = t.build();
    assert_eq!((b.id.as_str(), b.name.as_str(), b.is_sample()), ("copy-1", "Whirling Blades Infiltrator (your copy)", false));
    assert!(b.guide.is_some(), "the sample's advice comes along");
    assert_eq!(t.own_copy().unwrap().changes.len(), 1);
    // A second change goes into the same copy.
    let other = *t.build().route.keys().last().unwrap();
    t.change(What::Skip { node: other, around: true }, "copy-2");
    assert_eq!((t.builds().count(), t.build().id.as_str(), t.own_copy().unwrap().changes.len()), (2, "copy-1", 2));
    t.pick("sample");
    assert!(t.own_copy().is_none() && t.build().route == Build::sample().route);
    t.remove("copy-1");
    assert!(t.saved.copies.is_empty());
}

#[test]
fn the_author_and_the_chosen_sets_come_along() {
    let mut b = Build { id: "own-1".into(), name: "Theirs".into(), url: Some("https://pobb.in/abc".into()), guide: None, ..Build::sample() };
    b.credit = autobuild_core::build::Credit::typed("Somebody");
    let mut t = follow(&b);
    let sets = Choice { gems: Some((1, "Boss".into())), items: None };
    t.saved.sets.insert("own-1".into(), sets.clone());
    let node = *b.route.keys().next().unwrap();
    t.change(What::Skip { node, around: false }, "copy");
    assert_eq!((t.build().author(), &t.build().url, t.saved.sets.get("copy")), (Some("Somebody"), &b.url, Some(&sets)));
    // The original can go, and the copy still knows it.
    t.remove("own-1");
    t.undo_changes();
    assert_eq!((t.build().id.as_str(), &t.build().route), ("copy", &b.route));
}

#[test]
fn a_backup_has_the_copies_and_nothing_made_up() {
    let data = GameData::get();
    let mut t = follow(&Build::sample());
    let node = *t.build().route.iter().find(|(_, r)| r.1 == 20).unwrap().0;
    t.change(What::Skip { node, around: true }, "copy");
    let mine = t.build().route.clone();
    let b = Backup::new("1", 0, Default::default(), &t.saved, "copy".into(), Default::default());
    let mut file: serde_json::Value = serde_json::from_slice(&b.write(MOST).unwrap()).unwrap();
    let back = |v: &serde_json::Value| Backup::read(&serde_json::to_vec(v).unwrap(), MOST, data).unwrap().0;
    let got = back(&file);
    assert_eq!((&got.builds[0].route, got.builds[0].guide.is_some()), (&mine, true));
    // A route that does not follow from the changes, and a copy of nothing.
    let first = Build::sample().route.keys().next().unwrap().to_string();
    file["builds"][0]["route"].as_object_mut().unwrap().remove(&first);
    file["copies"]["nobody"] = file["copies"]["copy"].clone();
    let got = back(&file);
    assert_eq!((&got.builds[0].route, got.copies.len()), (&mine, 1));
    let mut other = Tracker::new(Saved::default());
    other.saved.copies = got.copies;
    other.restore(got.builds, &got.build, got.ticks, got.sets);
    other.undo_changes();
    assert_eq!((other.build().id.as_str(), &other.build().route), ("copy", &Build::sample().route));
}
