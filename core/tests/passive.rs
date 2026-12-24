//! What a passive does, in words. The numbers are made up. Those of the engine are tested in the `engine` crate.

use autobuild_core::build::{Build, Set};
use autobuild_core::damage::Totals;
use autobuild_core::data::NodeKind;
use autobuild_core::passive::{Pick, Tried, lines, title};
use autobuild_core::rotation::{From, Round};

fn totals(of: &[(&str, f64)]) -> Totals {
    of.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}
fn round(before: f64, after: f64) -> Round {
    Round { before, after, parts: vec![] }
}
fn say(before: &[(&str, f64)], after: &[(&str, f64)], r: Round, kind: NodeKind) -> Vec<String> {
    let t = Tried { taken: false, points: 1, kind, skill: "Spark", before: &totals(before), after: &totals(after), from: From::Bosses, round: &r };
    lines(&t).into_iter().map(|e| e.text).collect()
}

#[test]
fn the_title_says_what_was_counted() {
    assert_eq!(title(false, 1), "If you take it");
    assert_eq!(title(false, 4), "If you take it, with the way there: 4 points");
    assert_eq!(title(true, 1), "If you take it out");
    assert_eq!(title(true, 2), "If you take it out, with the one that hangs on it");
    assert_eq!(title(true, 6), "If you take it out, with the 5 that hang on it");
}

#[test]
fn damage_comes_first_and_small_changes_count() {
    let life = [("Life", 2000.0), ("Mana", 500.0)];
    assert_eq!(say(&life, &[("Life", 2010.0), ("Mana", 500.0)], round(1000.0, 1013.0), NodeKind::Small), ["+1.3% DPS with the boss rotation", "+0.5% life"]);
    assert_eq!(say(&life, &life, round(1000.0, 1000.0), NodeKind::Small), ["The same DPS with the boss rotation", "The same life, mana, energy shield, armour and evasion"]);
    assert_eq!(say(&life, &life, round(1000.0, 850.0), NodeKind::Key)[0], "−15% DPS with the boss rotation");
}

#[test]
fn without_a_rotation_the_skill_of_the_save_counts() {
    let none = || round(0.0, 0.0);
    assert_eq!(say(&[("DPS", 100.0)], &[("DPS", 105.0)], none(), NodeKind::Small)[0], "+5.0% DPS with Spark");
    assert_eq!(say(&[("PerUse", 100.0)], &[("PerUse", 100.0)], none(), NodeKind::Small)[0], "The same damage per use with Spark");
    assert_eq!(say(&[("Life", 100.0)], &[("Life", 100.0)], none(), NodeKind::Small)[0], "No damage to compare for the skill chosen in your save");
}

#[test]
fn only_the_largest_changes_of_defences_are_named() {
    let before = [("Life", 1000.0), ("Mana", 100.0), ("Armour", 100.0), ("Evasion", 100.0)];
    let after = [("Life", 1.0), ("Mana", 101.0), ("Armour", 120.0), ("Evasion", 130.0), ("EnergyShield", 40.0)];
    assert_eq!(say(&before, &after, round(1.0, 1.0), NodeKind::Key)[1..], ["−100% life", "+40 energy shield, from nothing", "+30% evasion"]);
    // Equal ones do not make the list longer.
    let after = [("Life", 1100.0), ("Mana", 110.0), ("Armour", 110.0), ("Evasion", 110.0)];
    assert_eq!(say(&before, &after, round(1.0, 1.0), NodeKind::Key).len(), 4);
}

#[test]
fn a_socket_is_only_worth_its_jewel() {
    assert_eq!(say(&[], &[], round(1.0, 1.0), NodeKind::Jewel).last().unwrap(), "The socket is counted without a jewel");
}

#[test]
fn a_passive_is_taken_the_way_the_build_takes_it() {
    let mut b = Build::sample();
    let id = *b.route.keys().next().unwrap();
    for (set, number) in [(Set::Shared, 0), (Set::One, 1), (Set::Two, 2)] {
        b.route.insert(id, (set, 10));
        assert_eq!(Pick::new(&b, id).set, number);
    }
    b.route.remove(&id);
    assert_eq!(Pick::new(&b, id).set, 0);
    b.attributes = [(1, "Dexterity"), (2, "Strength"), (3, "Dexterity")].map(|(i, a)| (i, a.to_owned())).into();
    let p = Pick::new(&b, id);
    assert_eq!((p.other.as_str(), p.attributes.len()), ("Dexterity", 3));
    b.attributes.clear();
    assert_eq!(Pick::new(&b, id).other, "");
}
