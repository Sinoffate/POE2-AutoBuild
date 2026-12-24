//! Whether a copied item is one that somebody in the party still needs.

use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::friend::{Thing, needed};
use autobuild_core::gear::{self, Gear};
use autobuild_core::items::ItemData;
use autobuild_core::log::Event;
use autobuild_core::loot::{Kind, wants};
use autobuild_core::market::Market;
use autobuild_core::party::{Key, Party};
use autobuild_core::pob::Item;
use autobuild_core::stack::Stack;
use autobuild_core::tracker::{Saved, Tracker};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const NOW: u64 = 1_798_000_000_000;
const BO: Key = [1; 32];
const CY: Key = [2; 32];

fn item(slot: &str, name: &str, base: &str, unique: bool) -> Item {
    Item { slot: slot.into(), name: name.into(), base: base.into(), unique, ..Default::default() }
}
/// Plays a build that wears these.
fn playing(items: Vec<Item>, level: u8) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(vec![Event::Level { at: "2026/12/20 10:00:00".into(), name: "Secretname".into(), class: "Shadow".into(), level }]);
    t.add(Build { id: "own-1".into(), items, ..Build::sample() });
    t
}
fn state(t: &Tracker, name: &str) -> Vec<u8> {
    Party::new(name, 1).unwrap().tell(t, NOW).unwrap()
}
fn party(all: &[(Key, Vec<u8>)]) -> Party {
    let mut p = Party::new("Me", 0).unwrap();
    p.list(&all.iter().map(|a| a.0).collect::<Vec<_>>());
    all.iter().for_each(|(k, b)| p.receive(*k, b, NOW, NOW).unwrap());
    p
}
fn with_bo(items: Vec<Item>) -> Party {
    party(&[(BO, state(&playing(items, 60), "Bo"))])
}
fn copied(rarity: &str, name: &str, base: &str, more: &str) -> Gear {
    Gear::copied(&format!("Item Class: Belts\nRarity: {rarity}\n{name}\n{base}\n--------\nItem Level: 70\n--------\n{more}\n")).unwrap()
}
fn says(p: &Party, t: Thing) -> Vec<String> {
    needed(p, t).iter().map(|n| n.says("Bo")).collect()
}
/// Two uniques on one base.
fn two() -> (&'static str, &'static str, &'static str) {
    let all = &Market::get().uniques;
    let wanted = |b: &str| with_bo(vec![item("Belt", "", b, true)]).members()[0].said.as_ref().is_some_and(|s| s.needs.iter().any(|w| w.kind == Kind::Unique));
    all.iter().find_map(|a| all.iter().find(|b| b.base == a.base && b.name != a.name && wanted(&a.base)).map(|b| (a.base.as_str(), a.name.as_str(), b.name.as_str()))).unwrap()
}

#[test]
fn a_unique_is_told_by_its_name() {
    let (base, one, other) = two();
    let p = with_bo(vec![item("Belt", one, base, true)]);
    assert_eq!(p.members()[0].said.as_ref().unwrap().needs[0].text, format!("{one} (unique {base})"), "on the Party page");
    assert_eq!(says(&p, Thing::Gear(&copied("Unique", one, base, ""))), ["Bo's build needs this"]);
    assert_eq!(says(&p, Thing::Gear(&copied("Unique", other, base, ""))), Vec::<String>::new(), "another unique on the same base");
    let unidentified = Gear::copied(&format!("Item Class: Belts\nRarity: Unique\n{base}\n--------\nItem Level: 70\n--------\nUnidentified\n")).unwrap();
    assert_eq!(says(&p, Thing::Gear(&unidentified)), [format!("This can be {one}, which Bo's build needs")]);
    // A build that has both, one of them for later.
    let p = with_bo(vec![item("Belt", one, base, true), item("Belt Swap", other, base, true)]);
    for name in [one, other] {
        assert_eq!(says(&p, Thing::Gear(&copied("Unique", name, base, ""))), ["Bo's build needs this"], "{name}");
    }
    assert_eq!(says(&p, Thing::Gear(&unidentified)), [format!("This can be {one} or {other}, which Bo's build needs")]);
}

/// Grand Spectrum is on three.
#[test]
fn a_unique_can_be_on_more_than_one_base() {
    let all = &Market::get().uniques;
    let both: Vec<_> = all.iter().filter(|a| all.iter().any(|b| a.name == b.name && a.base != b.base)).collect();
    assert!(both.len() > 1);
    for u in &both {
        let p = with_bo(vec![item("Jewel", &u.name, &u.base, true)]);
        for other in &both {
            let said = says(&p, Thing::Gear(&copied("Unique", &other.name, &other.base, "")));
            assert_eq!(said, if u.base == other.base { vec!["Bo's build needs this"] } else { vec![] }, "{} for {}", other.base, u.base);
        }
    }
}

#[test]
fn it_is_not_claimed_when_the_unique_is_not_known() {
    let (base, one, other) = two();
    let doubt = [format!("Bo's build needs a unique {base}, perhaps another one")];
    // An older app does not say which one, and a newer one can know some that this one does not.
    let sent: Value = serde_json::from_slice(&state(&playing(vec![item("Belt", one, base, true)], 60), "Bo")).unwrap();
    for uniques in [None, Some(json!([])), Some(json!(["Not a unique"])), Some(json!([one, "Not a unique"]))] {
        let mut sent = sent.clone();
        let need = sent["member"]["needs"][0].as_object_mut().unwrap();
        assert_eq!(need.remove("uniques"), Some(json!([one])));
        need.extend(uniques.clone().map(|u| ("uniques".to_owned(), u)));
        let p = party(&[(BO, sent.to_string().into_bytes())]);
        for name in [one, other] {
            assert_eq!(says(&p, Thing::Gear(&copied("Unique", name, base, ""))), doubt, "{uniques:?}");
        }
    }
    // One that is sent twice is said once.
    let mut twice = sent.clone();
    twice["member"]["needs"][0]["uniques"] = json!([one, other, one, one]);
    let p = party(&[(BO, twice.to_string().into_bytes())]);
    assert_eq!(p.members()[0].said.as_ref().unwrap().needs[0].text, format!("{one} or {other} (unique {base})"));
    // Nor when the build has one that is not in our list, next to one that is.
    let p = with_bo(vec![item("Belt", one, base, true), item("Belt Swap", "Brand New", base, true)]);
    assert_eq!(says(&p, Thing::Gear(&copied("Unique", other, base, ""))), doubt);
}

#[test]
fn a_base_is_only_a_base() {
    let p = with_bo(vec![item("Belt", "Doom Loop", "Heavy Belt", false)]);
    let base = ["Bo's build uses this base. The app cannot say if the modifiers suit it"];
    assert_eq!(says(&p, Thing::Gear(&copied("Rare", "Storm Whorl", "Heavy Belt", "+50 to maximum Life"))), base);
    let magic = Gear::copied("Item Class: Belts\nRarity: Magic\nStout Heavy Belt of the Fox\n--------\nItem Level: 70\n--------\n+50 to maximum Life\n").unwrap();
    assert_eq!(says(&p, Thing::Gear(&magic)), base);
    assert!(says(&p, Thing::Gear(&copied("Rare", "Storm Whorl", "Leather Belt", ""))).is_empty());
    assert!(says(&p, Thing::Gear(&copied("Unique", "Headhunter", "Heavy Belt", ""))).is_empty(), "a unique is not a base to craft on");
    let normal = Gear::copied("Item Class: Belts\nRarity: Normal\nSuperior Heavy Belt\n--------\nItem Level: 70\n--------\n25% increased Stun Threshold (implicit)\n").unwrap();
    assert_eq!(says(&p, Thing::Gear(&normal)), ["Bo's build uses this base"], "there are no modifiers to judge");
}

#[test]
fn runes_and_uncut_gems_are_found_by_name_and_level() {
    let lines: Vec<String> = ItemData::get().runes.iter().flat_map(|r| &r.effects).filter(|e| e.items.iter().any(|i| i == "armour")).flat_map(|e| &e.stats).map(|s| s.0.clone()).take(4).collect();
    let t = playing(vec![Item { mods: lines, implicits: 4, ..item("Body Armour", "Some Name", "Vaal Cuirass", false) }], 60);
    let p = party(&[(BO, state(&t, "Bo"))]);
    let all = wants(&t);
    let stack = |name: &str| says(&p, Thing::Stack(&Stack::copied(&format!("Item Class: X\nRarity: Currency\n{name}\n--------\nWords\n")).unwrap().name));
    let runes = all.iter().filter(|w| w.kind == Kind::Rune).flat_map(|w| w.names());
    assert!(runes.clone().count() > 0);
    runes.for_each(|r| assert_eq!(stack(r), ["Bo's build needs this"], "{r}"));
    let other = ItemData::get().runes.iter().find(|r| !all.iter().any(|w| w.names().contains(&r.name.as_str()))).unwrap();
    assert!(stack(&other.name).is_empty() && stack("Regal Orb").is_empty());

    let level = all.iter().find(|w| w.names() == ["Uncut Skill Gem"]).unwrap().gem_level().unwrap();
    assert_eq!(stack(&format!("Uncut Skill Gem (Level {level})")), ["Bo's build needs this"]);
    assert_eq!(stack("Uncut Skill Gem (Level 20)"), ["Bo's build needs this"]);
    assert!(level > 1 && stack(&format!("Uncut Skill Gem (Level {})", level - 1)).is_empty());
    for odd in ["Uncut Skill Gem", "Uncut Skill Gem (Level x)", "Uncut Skill Gem (Level 999)"] {
        assert!(stack(odd).is_empty(), "{odd}");
    }
}

#[test]
fn the_level_of_an_uncut_support_gem_is_not_known() {
    let mut p = party(&[(BO, state(&playing(vec![], 60), "Bo"))]);
    let mut sent: Value = serde_json::from_slice(&p.members()[0].said.as_ref().map(|_| state(&playing(vec![], 60), "Bo")).unwrap()).unwrap();
    sent["member"]["needs"] = json!([{ "kind": "gem", "names": ["Uncut Support Gem"], "gem_level": null }]);
    p.receive(BO, sent.to_string().as_bytes(), NOW, NOW).unwrap();
    assert_eq!(says(&p, Thing::Stack("Uncut Support Gem (Level 1)")), ["Bo's build needs an uncut support gem, perhaps of a higher level"]);
}

#[test]
fn a_cut_gem_is_found_when_it_is_their_next_step() {
    let mut sent: Value = serde_json::from_slice(&state(&playing(vec![], 60), "Bo")).unwrap();
    let gem = GameData::get().gems().next().unwrap().name.clone();
    sent["member"]["next"] = json!({ "kind": "gem", "id": gem });
    let p = party(&[(BO, sent.to_string().into_bytes())]);
    assert_eq!(says(&p, Thing::Gem(&gem)), ["Bo's next step is to get this gem"]);
    assert!(says(&p, Thing::Gem("Something Else")).is_empty());
}

#[test]
fn each_member_is_told_apart_and_muted_ones_are_left_out() {
    let belt = |name: &str| state(&playing(vec![item("Belt", "Doom Loop", "Heavy Belt", false)], 60), name);
    let mut p = party(&[(BO, belt("Bo")), ([9; 32], state(&playing(vec![], 60), "Di")), (CY, belt("Cy"))]);
    let g = copied("Rare", "Storm Whorl", "Heavy Belt", "");
    let who = |p: &Party| needed(p, Thing::Gear(&g)).iter().map(|n| (n.place, n.colour)).collect::<Vec<_>>();
    let colour = |i: usize| p.members()[i].said.as_ref().unwrap().colour;
    let all = [(0, colour(0)), (2, colour(2))];
    assert_eq!(who(&p), all);
    p.mute(BO, true);
    assert_eq!(who(&p), all[1..]);
    // Somebody who has said nothing yet needs nothing.
    let mut new = Party::new("Me", 0).unwrap();
    new.list(&[BO]);
    assert!(who(&new).is_empty());
}

/// Whatever a build can need is something that the app has an answer for, so that the line has a card to be on.
#[test]
fn everything_that_can_be_needed_gets_a_card() {
    let mut kinds: BTreeMap<&str, &str> = BTreeMap::new();
    ItemData::get().bases.iter().filter(|b| !b.special && b.name != b.kind).for_each(|b| _ = kinds.entry(&b.kind).or_insert(&b.name));
    let none: Vec<_> = kinds
        .iter()
        // The app has no slot for this one, and says that it does not compare it.
        .filter(|(kind, _)| **kind != "Transcendent Limb")
        .filter(|(_, base)| {
            let g = Gear::copied(&format!("Item Class: X\nRarity: Rare\nDoom Loop\n{base}\n--------\nItem Level: 70\n")).unwrap();
            gear::compare(g, &[], &BTreeMap::new(), Some(60)).is_none()
        })
        .collect();
    assert!(none.is_empty(), "{none:?}");
}
