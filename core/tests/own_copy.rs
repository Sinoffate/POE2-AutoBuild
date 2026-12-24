//! The player's own copy of a build: whatever is left out, the tree stays joined and the points stay right.

use autobuild_core::backup::{Backup, MOST};
use autobuild_core::build::{Build, GemRow, Set, weapon_points};
use autobuild_core::data::{GameData, GemKind, NodeKind, family};
use autobuild_core::items::ItemData;
use autobuild_core::market::{Hit, kind_of};
use autobuild_core::own_copy::What;
use autobuild_core::pob::Item;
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
        for c in &c.changes {
            assert!(matches!(c.what, What::Skip { node, .. } if !t.build().route.contains_key(&node)), "a skipped passive stays away");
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
                dress(b, 7, 40);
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

fn gem(skill: &str, support: Option<&str>, new: &str) -> What {
    What::Gem { skill: skill.into(), support: support.map(Into::into), new: new.into() }
}
fn row(t: &Tracker, skill: &str) -> Vec<String> {
    t.gem_rows().iter().find(|r| r.skill == skill).unwrap_or_else(|| panic!("no {skill}")).supports.clone()
}

#[test]
fn gems_are_swapped_and_each_swap_is_undone_by_itself() {
    let mut t = follow(&Build::sample());
    let first = t.gem_rows().to_vec();
    let (skill, support) = (first[0].skill.clone(), first[0].supports[0].clone());
    t.change(gem(&skill, None, "Spark"), "copy");
    assert_eq!(row(&t, "Spark"), first[0].supports, "the supports stay");
    let steps = |t: &Tracker, name: &str| t.build().guide.as_ref().unwrap().rotation.bosses.iter().flat_map(|r| &r.steps).filter(|s| s.0 == name).count();
    assert_eq!((steps(&t, &skill), steps(&t, "Spark")), (0, steps(&follow(&Build::sample()), &skill)));
    // A support of the new skill, by the name it has now, and then another one for that.
    let new: Vec<String> = t.gems_for("Spark", Some(&support), "a", 2).iter().map(|g| g.name.clone()).collect();
    t.change(gem("Spark", Some(&support), &new[0]), "");
    t.change(gem("Spark", Some(&new[0]), &new[1]), "");
    let c = &t.own_copy().unwrap().changes;
    assert_eq!((c.len(), &c[1].what), (2, &gem(&skill, Some(&support), &new[1])));
    assert!(row(&t, "Spark").contains(&new[1]) && !row(&t, "Spark").contains(&support));
    // The swap of the skill goes, and that of its support stays.
    t.undo_change(0);
    assert!(row(&t, &skill).contains(&new[1]));
    // Back to the author's own by hand is no change at all.
    t.change(gem(&skill, Some(&new[1]), &support), "");
    assert!(t.own_copy().unwrap().changes.is_empty());
    assert_eq!(t.gem_rows(), first);
}

#[test]
fn a_gem_that_cannot_go_there_changes_nothing() {
    let mut t = follow(&Build::sample());
    let first = t.gem_rows().to_vec();
    let (skill, support, other) = (&first[0].skill, &first[0].supports[0], &first[0].supports[1]);
    for what in [gem(skill, None, &first[1].skill), gem(skill, None, support), gem(skill, Some(support), "Spark"), gem(skill, Some(support), other), gem("Nothing", None, "Spark"), gem(skill, None, "Nothing")] {
        t.change(what.clone(), "copy");
        assert_eq!((t.gem_rows(), t.own_copy().unwrap().changes.len()), (&first[..], 0), "{what:?}");
    }
}

#[test]
fn a_swap_is_in_every_set_of_the_build() {
    let mut b = Build { id: "own-1".into(), guide: None, ..Build::sample() };
    b.gem_sets = vec![b.gems[..1].to_vec(), b.gems.clone()];
    let mut t = follow(&b);
    t.change(gem(&b.gems[0].skill, None, "Spark"), "copy");
    assert!(t.build().gem_sets.iter().chain([&t.build().gems]).all(|g| g[0].skill == "Spark"));
}

#[test]
fn a_swap_does_not_mix_up_the_sets() {
    // The gem that takes the place of another one can be the author's own in another set.
    let first = Build::sample().gems[0].clone();
    let (skill, [p, q, ..]) = (first.skill.clone(), &first.supports[..]) else { panic!() };
    let set = |skill: &str, support: &String| vec![GemRow { skill: skill.into(), supports: vec![support.clone()], ..first.clone() }];
    let stage = |name: &str| autobuild_core::check::Stage { name: name.into(), ..Default::default() };
    let check = autobuild_core::check::Check { gems: vec![stage("Early"), stage("Late")], open_gems: 1, ..Default::default() };
    let b = Build { id: "own-1".into(), guide: None, gem_sets: vec![set("Spark", q), set(&skill, p)], gems: set(&skill, p), check: Some(check), ..Build::sample() };
    let sets = |t: &Tracker| t.build().gem_sets.iter().map(|g| (g[0].skill.clone(), g[0].supports[0].clone())).collect::<Vec<_>>();
    let row = |skill: &str, support: &str| (skill.to_owned(), support.to_owned());

    let mut t = follow(&b);
    t.choose_sets([Some(1), None]);
    t.change(gem(&skill, None, "Spark"), "copy");
    t.choose_sets([Some(0), None]);
    t.change(gem("Spark", None, "Arc"), "");
    assert_eq!((sets(&t), t.gem_rows()[0].skill.as_str()), (vec![row("Arc", q), row("Spark", p)], "Arc"));
    t.undo_change(0);
    assert_eq!(sets(&t), [row("Arc", q), row(&skill, p)]);

    // The same with a support.
    let b = Build { gem_sets: vec![set(&skill, q), set(&skill, p)], ..b.clone() };
    let mut t = follow(&b);
    let other = t.gems_for(&skill, Some(p), "a", 1)[0].name.clone();
    t.choose_sets([Some(1), None]);
    t.change(gem(&skill, Some(p), q), "copy");
    t.choose_sets([Some(0), None]);
    t.change(gem(&skill, Some(q), &other), "");
    assert_eq!(sets(&t), [row(&skill, &other), row(&skill, q)]);
    t.undo_changes();
    assert_eq!(sets(&t), [row(&skill, q), row(&skill, p)]);
}

#[test]
fn only_gems_that_fit_are_offered() {
    let t = follow(&Build::sample());
    let (skill, support) = (&t.gem_rows()[0].skill, &t.gem_rows()[0].supports[0]);
    assert!(t.gems_for(skill, None, " ", 9).is_empty());
    let skills = t.gems_for(skill, None, "s", usize::MAX);
    assert!(skills.iter().all(|g| g.kind != GemKind::Support && t.gem_rows().iter().all(|r| r.skill != g.name)));
    let supports = t.gems_for(skill, Some(support), "i", usize::MAX);
    assert!(supports.iter().all(|g| g.kind == GemKind::Support && t.gem_rows()[0].supports.iter().all(|s| family(s) != family(&g.name))));
    let mut families: Vec<_> = supports.iter().map(|g| family(&g.name)).collect();
    families.sort_unstable();
    assert!(families.windows(2).all(|w| w[0] != w[1]), "one version of each");
    assert_eq!(t.gems_for(skill, None, "spar", 1)[0].name, "Spark");
    // Only a passive grants this one, and a dagger that one.
    for granted in ["Herald of Chayula", "Dagger Stab"] {
        assert!(GameData::get().gem(granted).is_some() && t.gems_for(skill, None, granted, 9).is_empty(), "{granted}");
    }
}

fn item(slot: &str, name: &str, base: &str) -> What {
    What::Item { slot: slot.into(), name: name.into(), base: base.into() }
}
fn in_slot<'a>(t: &'a Tracker, slot: &str) -> Option<&'a Item> {
    t.build().items.iter().find(|i| i.slot == slot)
}
/// A build as it comes from Path of Building: a rare helmet, a unique belt, two flasks, and a bow with its quiver.
fn worn() -> Build {
    let item = |slot: &str, name: &str, base: &str, mods: &[&str]| Item { slot: slot.into(), name: name.into(), base: base.into(), mods: mods.iter().map(|m| m.to_string()).collect(), ..Default::default() };
    let belt = Item { unique: true, ..item("Belt", "Headhunter", "Heavy Belt", &["+50 to maximum Life"]) };
    let helmet = item("Helmet", "Doom Veil", "Hewn Mask", &["+90 to maximum Life", "80% increased Evasion Rating"]);
    let items = vec![
        helmet,
        belt,
        item("Weapon 1", "Storm Song", "Warmonger Bow", &[]),
        item("Weapon 2", "Fast Quiver", "Primed Quiver", &[]),
        item("Flask 1", "Ultimate Life Flask", "", &[]),
        item("Flask 2", "Ultimate Mana Flask", "", &[]),
    ];
    let mut check = autobuild_core::check::Check { shown: 1, ..Default::default() };
    check.items = vec![Default::default(), Default::default()];
    let belt = autobuild_core::check::Unique { name: "Headhunter".into(), base: "Heavy Belt".into() };
    check.worn = vec![vec![], vec![belt]];
    Build { id: "own-1".into(), guide: None, item_sets: vec![items[..1].to_vec(), items.clone()], items, check: Some(check), ..Build::sample() }
}

#[test]
fn items_are_changed_and_each_change_is_undone_by_itself() {
    let mut t = follow(&worn());
    let first = t.build().clone();
    let uniques = |t: &Tracker| t.build().check.as_ref().unwrap().worn.iter().map(|w| w.iter().map(|u| u.name.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    let Hit::Unique(u) = t.items_for("Helmet", "atziri's disdain", 1)[0].clone() else { panic!() };
    t.change(item("Helmet", &u.name, &u.base), "copy");
    let now = in_slot(&t, "Helmet").unwrap();
    assert!(now.unique && now.name == u.name && !now.mods.is_empty(), "{now:?}");
    assert!(t.build().item_sets.iter().all(|s| s[0] == *now), "in every set");
    assert_eq!(uniques(&t), [vec![u.name.clone()], vec!["Headhunter".into(), u.name.clone()]]);
    // A second one in the same slot takes the place of the first.
    t.change(item("Belt", "", "Rawhide Belt"), "");
    let helmet = ItemData::get().bases.iter().find(|b| b.kind == "Helmet" && !b.special && b.tags.iter().any(|t| t == "str_armour")).unwrap();
    t.change(item("Helmet", "", &helmet.name), "");
    assert_eq!(uniques(&t), [Vec::<String>::new(), vec![]]);
    let now = in_slot(&t, "Helmet").unwrap();
    let own: Vec<&str> = now.mods[now.implicits..].iter().map(String::as_str).collect();
    assert_eq!((now.base.as_str(), &own[..]), (helmet.name.as_str(), &["+90 to maximum Life"][..]), "no evasion on armour");
    assert_eq!(t.own_copy().unwrap().changes.len(), 2);
    t.undo_change(0);
    assert_eq!((in_slot(&t, "Belt").unwrap().name.as_str(), in_slot(&t, "Helmet").unwrap().base.as_str()), ("Headhunter", helmet.name.as_str()));
    t.undo_changes();
    assert_eq!((&t.build().items, &t.build().item_sets, &t.build().check), (&first.items, &first.item_sets, &first.check));
}

#[test]
fn what_cannot_be_held_together_is_left_out() {
    let mut t = follow(&worn());
    assert!(t.items_for("Weapon 2", "shield", 9).is_empty(), "only a quiver goes with a bow");
    t.change(item("Weapon 1", "", "Long Quarterstaff"), "copy");
    assert!(in_slot(&t, "Weapon 2").is_none());
    assert_eq!(t.own_copy().unwrap().changes[0].without.as_deref(), Some("Fast Quiver"));
    t.undo_change(0);
    assert_eq!(in_slot(&t, "Weapon 2").unwrap().name, "Fast Quiver");
}

#[test]
fn a_staff_with_a_focus_does_not_allow_a_bow_with_one() {
    let mut b = worn();
    let mut put = |slot: &str, base: &str| {
        for i in b.items.iter_mut().chain(b.item_sets.iter_mut().flatten()).filter(|i| i.slot == slot) {
            (i.name, i.base, i.unique) = (base.to_owned(), base.to_owned(), false);
        }
    };
    put("Weapon 1", "Chiming Staff");
    put("Weapon 2", "Tasalian Focus");
    let mut t = follow(&b);
    t.change(item("Weapon 1", "", "Reaping Staff"), "copy");
    assert!(in_slot(&t, "Weapon 2").is_some(), "another staff goes on with it");
    t.change(item("Weapon 1", "", "Warmonger Bow"), "copy");
    assert!(in_slot(&t, "Weapon 2").is_none());
    assert_eq!(t.own_copy().unwrap().changes[0].without.as_deref(), Some("Tasalian Focus"));
}

#[test]
fn an_item_that_cannot_go_there_changes_nothing() {
    let mut t = follow(&worn());
    let first = t.build().items.clone();
    let made_up = item("Belt", "Nobody's Belt", "Heavy Belt");
    for what in [
        item("Helmet", "", "Heavy Belt"),
        item("Helmet", "", "No Base"),
        made_up,
        item("Belt", "Headhunter", "Heavy Belt"),
        item("Gloves", "", "Suede Bracers"),
        item("Flask 1", "", "Ultimate Mana Flask"),
        item("Weapon 2", "", "Glass Shank"),
    ] {
        t.change(what.clone(), "copy");
        assert_eq!((&t.build().items, t.own_copy().unwrap().changes.len()), (&first, 0), "{what:?}");
    }
}

/// Wears random items that are offered. Gives back how many.
fn dress(b: &Build, seed: u64, rounds: usize) -> usize {
    let mut t = follow(b);
    let first = t.build().items.clone();
    let slots: Vec<String> = first.iter().map(|i| i.slot.clone()).filter(|s| !s.is_empty()).collect();
    let kind = |t: &Tracker, s: &str| in_slot(t, s).and_then(|i| ItemData::get().base(&i.base)).map(kind_of);
    let paired = |t: &Tracker| kind(t, "Weapon 1").zip(kind(t, "Weapon 2")).is_none_or(|(main, off)| (main == "Bow") == (off == "Quiver"));
    // Some passives allow more, and then the author's build does too.
    let strict = paired(&t);
    let (mut dice, mut done) = (Dice(seed), 0);
    for _ in 0..rounds {
        let changes = t.own_copy().map_or(0, |c| c.changes.len());
        if changes > 0 && dice.roll(4) == 0 {
            t.undo_change(dice.roll(changes));
        } else if !slots.is_empty() {
            let slot = &slots[dice.roll(slots.len())];
            let all = t.items_for(slot, ["er", "an", "st", "ma"][dice.roll(4)], 40);
            if all.is_empty() {
                continue;
            }
            let (name, base) = match &all[dice.roll(all.len())] {
                Hit::Unique(u) => (u.name.as_str(), u.base.as_str()),
                Hit::Base(b) => ("", b.name.as_str()),
                Hit::Stat(_) => panic!("only items"),
            };
            t.change(item(slot, name, base), "copy");
            let now = in_slot(&t, slot).unwrap();
            // The author's own magic item only has its base inside its name.
            assert!(if name.is_empty() { !now.unique && (now.base == base || now.name.contains(base)) } else { now.name == name }, "{slot}: {name} {base}, not {now:?}");
            assert!(t.slot_of(now).is_some());
            done += 1;
        }
        assert!(!strict || paired(&t), "{}: {:?} with {:?}", b.id, kind(&t, "Weapon 1"), kind(&t, "Weapon 2"));
    }
    t.undo_changes();
    assert_eq!(t.build().items, first);
    done
}

#[test]
fn every_item_that_is_offered_can_be_worn() {
    for b in [Build::sample(), worn()] {
        assert!(dress(&b, 7, 60) > 20);
    }
}
