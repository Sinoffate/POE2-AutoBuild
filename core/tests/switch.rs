//! Switching from one build to another: every step must be one the game allows, and no refund may be wasted.

use autobuild_core::build::{Build, Set};
use autobuild_core::data::GameData;
use autobuild_core::switch::{Do, From, Switch, Tree, compare, plan};
use std::collections::{BTreeMap, HashSet, VecDeque};

type Want = BTreeMap<u32, (Set, u8)>;

fn cost(t: &Tree) -> usize {
    let of = |s| t.values().filter(|x| **x == s).count();
    of(Set::Shared) + of(Set::One).max(of(Set::Two))
}
/// The game's rule: with either weapon set in hand, everything for it is joined to the start, and what is for both does not lean on one set.
fn whole(t: &Tree, start: u32) -> bool {
    let data = GameData::get();
    [None, Some(Set::One), Some(Set::Two)].iter().all(|set| {
        let on = |i: &u32| t.get(i).is_some_and(|s| *s == Set::Shared || Some(*s) == *set);
        let (mut seen, mut queue) = (HashSet::from([start]), VecDeque::from([start]));
        while let Some(i) = queue.pop_front() {
            queue.extend(data.links(i).iter().copied().filter(|j| on(j) && seen.insert(*j)));
        }
        t.keys().filter(|i| on(i)).all(|i| seen.contains(i))
    })
}
/// Carries out a switch one passive at a time, and gives back the tree at the end.
fn carry_out(have: &Tree, want: &Want, start: u32, free: usize, s: &Switch) -> Tree {
    let (mut t, points, mut refunds) = (have.clone(), cost(have) + free, 0);
    for p in &s.parts {
        for (i, set) in &p.nodes {
            match p.what {
                Do::Refund => {
                    assert_eq!(t.remove(i), Some(*set));
                    refunds += 1;
                }
                Do::Take => assert_eq!(t.insert(*i, *set), None),
            }
            assert!(whole(&t, start), "{:?} {i} breaks the tree", p.what);
            assert!(cost(&t) <= points, "there are not enough points for {i}");
        }
    }
    assert_eq!(refunds, s.refunds());
    assert!(t.iter().all(|(i, s)| want.get(i).is_some_and(|w| w.0 == *s)), "something is left that the new build does not have");
    assert_eq!(t.len() + s.later, want.len());
    t
}
fn tree(want: &Want, level: u8) -> Tree {
    want.iter().filter(|(_, w)| w.1 <= level).map(|(i, w)| (*i, w.0)).collect()
}
/// A tree that walks out from a start, to the side that `turn` picks.
fn walk(start: u32, turn: usize, size: usize) -> Want {
    let data = GameData::get();
    let mut on = vec![start];
    let mut at = 0;
    while on.len() <= size {
        let next: Vec<u32> = on.iter().rev().take(4 + turn % 5).flat_map(|i| data.links(*i)).copied().filter(|j| !on.contains(j) && !data.is_start(*j)).collect();
        let near = || on.iter().flat_map(|i| data.links(*i)).copied().find(|j| !on.contains(j) && !data.is_start(*j));
        let Some(i) = next.get((turn * 7 + at * turn) % next.len().max(1)).copied().or_else(near) else { break };
        on.push(i);
        at += 1;
    }
    on[1..].iter().enumerate().map(|(k, i)| (*i, (Set::Shared, (k + 2).min(100) as u8))).collect()
}

#[test]
fn every_step_is_allowed_whatever_the_two_trees_are() {
    let data = GameData::get();
    let mut sizes = [0; 3];
    for class in data.classes.iter().take(3) {
        let trees: Vec<Want> = (1..7).map(|n| walk(class.start, n, 40 + n * 8)).collect();
        for a in &trees {
            for b in &trees {
                for (level, free) in [(100, 0), (30, 0), (30, 5)] {
                    let have = tree(a, level);
                    assert!(whole(&have, class.start));
                    let s = plan(&have, b, class.start, free, level, data);
                    carry_out(&have, b, class.start, free, &s);
                    assert_eq!(s.needed, have.keys().filter(|i| !b.contains_key(i)).count());
                    sizes[s.extra.min(2)] += 1;
                }
            }
        }
    }
    assert!(sizes[0] > sizes[1] + sizes[2], "most switches need no refund of a passive that stays: {sizes:?}");
}

#[test]
fn weapon_set_passives_keep_their_rules() {
    let data = GameData::get();
    let start = data.class("Witch").unwrap().start;
    for n in 1..9 {
        // The last passives are for one set each, and the two builds have them the other way round.
        let with = |mut t: Want, sets: [Set; 2]| {
            for (i, w) in t.clone() {
                if w.1 > 50 {
                    let other = data.links(i).iter().filter_map(|j| t.get(j)).filter(|w| w.0 != Set::Shared).map(|w| w.0).next();
                    t.insert(i, (other.unwrap_or(sets[i as usize % 2]), w.1));
                }
            }
            t
        };
        let (a, b) = (with(walk(start, n, 60), [Set::One, Set::Two]), with(walk(start, n + 1, 60), [Set::Two, Set::One]));
        let (have, goal) = (tree(&a, 100), tree(&b, 100));
        if whole(&have, start) && whole(&goal, start) {
            carry_out(&have, &b, start, 0, &plan(&have, &b, start, 0, 100, data));
        }
    }
}

#[test]
fn a_shared_passive_is_kept_by_joining_it_the_new_way_first() {
    let data = GameData::get();
    // A ring on the tree: two ways from one passive to another, with nothing else.
    let start = data.class("Witch").unwrap().start;
    let ring = (1..).map(|n| walk(start, n, 60)).find_map(|t| {
        // The far end stays, and each build reaches it over its own side.
        let far = *t.keys().find(|i| {
            data.links(**i).iter().filter(|j| t.contains_key(j)).count() >= 2 && whole(&tree(&t, 100).into_iter().filter(|(j, _)| j == *i || !data.links(**i).first().is_some_and(|f| f == j)).collect(), start)
        })?;
        let sides: Vec<Want> =
            data.links(far).iter().filter(|j| t.contains_key(j)).map(|cut| t.iter().filter(|(i, _)| *i != cut).map(|(i, w)| (*i, *w)).collect::<Want>()).filter(|s| whole(&tree(s, 100), start)).collect();
        (sides.len() == 2).then_some(sides)
    });
    let [a, b] = &ring.unwrap()[..] else { unreachable!() };
    let have = tree(a, 100);
    // With one spare point the new side is taken first, so that only the old side is refunded.
    let s = plan(&have, b, start, 1, 100, data);
    carry_out(&have, b, start, 1, &s);
    assert_eq!((s.needed, s.extra, s.later), (1, 0, 0));
}

#[test]
fn the_same_build_needs_nothing_and_another_class_cannot_switch() {
    let data = GameData::get();
    let a = Build::sample();
    let c = compare(&a, &a, &From::default(), data);
    assert_eq!((c.can, c.switch.as_str(), c.steps.len()), (true, "Switching takes no refunds, counted from the finished tree of the build you follow.", 0));
    let b = Build { class: "Witch".into(), ..a.clone() };
    let c = compare(&a, &b, &From::default(), data);
    assert_eq!((c.can, c.switch.as_str()), (false, "You cannot switch, because a Shadow cannot become a Witch. It needs a new character."));
}

#[test]
fn a_character_that_is_half_way_only_refunds_what_it_has() {
    let data = GameData::get();
    let a = Build::sample();
    let start = a.start(data);
    let b = Build { route: walk(start, 3, 90), ascendancy: "Trickster".into(), ..a.clone() };
    let have: HashSet<u32> = a.route.iter().filter(|(_, r)| r.1 <= 40).map(|(i, _)| *i).collect();
    let off = have.iter().filter(|i| b.route.get(i).is_none_or(|r| r.0 != a.route[i].0)).count();
    let c = compare(&a, &b, &From { have: Some(have), free: 0, level: Some(40), unsure: false }, data);
    assert!(c.switch.starts_with(&format!("Switching takes {off} refunds, counted from your character's tree")), "{} {off}", c.switch);
    let gold = data.refund(40).unwrap() as usize * off;
    assert_eq!(data.refund(40), Some(736));
    assert!(c.notes.iter().any(|n| n.replace(',', "").contains(&format!("about {gold} gold at level 40"))), "{:?}", c.notes);
    assert!(c.notes.iter().any(|n| n.contains("You then choose Trickster there")));
    assert!(c.steps[0].starts_with("Refund ") && c.steps.last().unwrap().contains("as you level up"), "{:?}", c.steps);
    assert_eq!((data.refund(0), data.refund(100), data.refund(101)), (None, Some(10129), None));
}

/// A patch can take passives away, and a shared build can hold anything.
#[test]
fn a_build_that_is_not_whole_any_more_still_gets_steps_that_can_be_done() {
    let data = GameData::get();
    let a = Build::sample();
    let start = a.start(data);
    let b = Build { route: walk(start, 3, 90), ..a.clone() };
    let broken = |b: &Build| {
        let mut b = b.clone();
        // The passive that holds up the most of the others, but not all of them.
        let cut = *b
            .route
            .keys()
            .max_by_key(|cut| {
                let mut t = b.route.clone();
                t.remove(cut);
                let (mut seen, mut queue) = (HashSet::from([start]), VecDeque::from([start]));
                while let Some(i) = queue.pop_front() {
                    queue.extend(data.links(i).iter().copied().filter(|j| t.contains_key(j) && seen.insert(*j)));
                }
                let lost = t.len() + 1 - seen.len();
                if lost < 60 { lost } else { 0 }
            })
            .unwrap();
        let was = b.route.remove(&cut).unwrap();
        b.route.insert(4_000_000_000, was);
        b
    };
    for (a, b) in [(broken(&a).fitted(data), b.clone()), (a.clone(), broken(&b)), (broken(&a).fitted(data), broken(&b))] {
        let c = compare(&a, &b, &From::default(), data);
        let number = |t: &str| t.split(' ').find_map(|w| w.parse::<usize>().ok()).unwrap();
        let done: usize = c.steps.iter().filter(|t| t.starts_with("Refund")).map(|t| number(t)).sum();
        assert!(c.can && done > 0 && c.steps.iter().any(|t| t.starts_with("Take")), "{c:?}");
        assert_eq!(number(&c.switch), done, "{c:?}");
    }
    let c = compare(&a, &broken(&b), &From::default(), data);
    assert!(c.notes.iter().any(|n| n.contains("cannot be taken in the present passive tree")), "{:?}", c.notes);
}
