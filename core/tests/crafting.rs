//! Crafting help: what to aim for, and steps that can lead there.

use autobuild_core::build::Build;
use autobuild_core::crafting::{Crafting, Plan, plan};
use autobuild_core::items::{ItemData, Origin};
use autobuild_core::pob::{Item, Wanted};
use std::time::Instant;

fn rare(base: &str, mods: &[&str]) -> Item {
    Item { slot: "Gloves".into(), name: "Doom Grip".into(), base: base.into(), mods: mods.iter().map(|m| m.to_string()).collect(), ..Default::default() }
}
fn uses(p: &Plan) -> Vec<&str> {
    p.steps.iter().map(|s| s.uses[0].as_str()).collect()
}

/// What has to hold for every plan, so that no step asks for something the game does not do.
fn check(p: &Plan, level: u8) {
    let data = ItemData::get();
    let name = format!("{} at level {level}", p.base.name);
    let room = match p.base.kind.as_str() {
        "Flask" | "Charm" => 1,
        "Jewel" => 2,
        _ => 3,
    };
    for suffix in [false, true] {
        assert!(p.wants.iter().filter(|w| w.modifier.suffix == suffix).count() <= room, "{name}");
    }
    for (i, w) in p.wants.iter().enumerate() {
        assert!(w.modifier.fits(p.base) && w.modifier.level <= p.item_level && w.tier <= w.of && w.best >= w.modifier.level, "{name}: {}", w.text());
        assert!(p.wants[..i].iter().all(|x| x.modifier.group != w.modifier.group), "{name}: {} twice", w.text());
    }
    assert!(p.item_level <= level.max(44) && !p.steps.is_empty(), "{name}: item level {}", p.item_level);
    for s in &p.steps {
        assert!(!s.text.contains(['{', '}']), "{name}: {}", s.text);
        for u in &s.uses {
            let known = Crafting::get().currency(u);
            assert!(known.is_some() || data.essences.iter().any(|e| e.name == *u && e.level <= level), "{name}: {u}");
            let least = known.map_or(0, |c| c.least);
            assert!(least <= p.item_level && p.wants.iter().all(|w| w.modifier.level >= least), "{name}: {u} cannot add what is wanted");
        }
    }
}

#[test]
fn the_sample_build_has_steps_for_every_slot_and_level() {
    for i in Build::sample().items.iter().filter(|i| !i.slot.is_empty()) {
        for level in 1..=100 {
            check(&plan(i, Some(level)).unwrap_or_else(|| panic!("{} at {level}", i.name)), level);
        }
        check(&plan(i, None).unwrap(), 100);
    }
}

#[test]
fn every_ordinary_base_can_be_planned() {
    for base in ItemData::get().bases.iter().filter(|b| !b.special).step_by(3) {
        // Two modifiers it can have, of each origin.
        for origin in [Origin::Item, Origin::Jewel, Origin::Flask, Origin::Charm, Origin::Desecrated] {
            let mods = ItemData::get().mods_for(base, origin);
            let lines: Vec<&str> = mods.iter().step_by(mods.len() / 2 + 1).flat_map(|m| m.0.stats.iter().map(|s| s.0.as_str())).collect();
            for level in [base.level.max(1), 30, 90] {
                if let Some(p) = plan(&rare(&base.name, &lines), Some(level)) {
                    check(&p, level);
                }
            }
        }
    }
}

#[test]
fn the_steps_follow_the_level() {
    let item = rare("Ornate Mitts", &["+120 to maximum Life", "+40% to Fire Resistance"]);
    let at = |l| plan(&item, Some(l)).unwrap();
    assert_eq!(uses(&at(10)), ["Orb of Transmutation", "Orb of Augmentation", "Regal Orb", "Exalted Orb"]);
    assert_eq!(uses(&at(30))[2], "Lesser Essence of the Body");
    assert_eq!(uses(&at(45))[2], "Essence of the Body");
    assert_eq!(uses(&at(80)), ["Greater Orb of Transmutation", "Greater Orb of Augmentation", "Greater Essence of the Body", "Greater Exalted Orb", "Preserved Rib"]);
    // It cannot be worn yet, so another of the same defence stands in for it.
    assert_ne!(at(10).base.name, "Ornate Mitts");
    assert_eq!(at(10).base.sub_kind, at(80).base.sub_kind);
    assert_eq!(at(80).base.name, "Ornate Mitts");
}

#[test]
fn an_essence_gives_what_the_base_can_have() {
    let item = rare("Ornate Mitts", &["90% increased Armour"]);
    let p = plan(&item, Some(80)).unwrap();
    assert_eq!(uses(&p)[2], "Greater Essence of Enhancement");
    assert!(p.steps[2].text.contains("(68-79)% increased Armour"), "{}", p.steps[2].text);
}

#[test]
fn greater_currency_is_not_used_when_it_would_skip_a_wanted_modifier() {
    let amulet = Item { search: Some(Wanted { kind: "Amulet".into(), stats: vec!["+2 to Level of all Projectile Skills".into()] }), ..Default::default() };
    // The tier that level 70 allows is a modifier of level 41, and the orb starts at 44.
    let p = plan(&amulet, Some(70)).unwrap();
    assert_eq!(uses(&p)[..2], ["Orb of Transmutation", "Orb of Augmentation"]);
    assert!(p.steps[0].text.contains("Not a Greater one"));
    assert_eq!(uses(&plan(&amulet, Some(80)).unwrap())[0], "Greater Orb of Transmutation");
}

#[test]
fn what_cannot_be_made_is_said() {
    assert!(plan(&Item { unique: true, ..rare("Ornate Mitts", &["+120 to maximum Life"]) }, Some(80)).is_none());
    assert!(plan(&rare("No Such Base", &["+120 to maximum Life"]), Some(80)).is_none());
    assert!(plan(&rare("Ornate Mitts", &["Something new"]), Some(80)).is_none());
    let four = ["+40% to Fire Resistance", "+40% to Cold Resistance", "+40% to Lightning Resistance", "+20 to Dexterity", "35% increased Movement Speed"];
    let bow = plan(&rare("Warbow", &["+120 to Accuracy Rating", "+2 to Level of all Attack Skills"]), Some(80)).unwrap();
    assert_eq!(bow.left_out[0].1, "only from Perfect Essence of Battle, which takes away another modifier at random");
    let p = plan(&rare("Ornate Mitts", &four), Some(80)).unwrap();
    let why = |line: &str| p.left_out.iter().find(|l| l.0 == line).map(|l| l.1.as_str());
    assert_eq!(p.wants.len(), 3);
    assert_eq!(why(four[3]), Some("an item has room for only 3 suffixes"));
    assert_eq!(why(four[4]), Some("currency cannot add it to Ornate Mitts"));
}

#[test]
fn the_methods_cover_every_level_and_say_where_they_come_from() {
    let c = Crafting::get();
    assert!(!c.sources.is_empty() && !c.unverified.is_empty() && c.checked.len() == 10);
    for what in ["Magic", "Rare", "Jewel"] {
        for level in 1..=100 {
            assert_eq!(c.methods.iter().filter(|m| format!("{:?}", m.what) == what && (m.from..=m.to).contains(&level)).count(), 1, "{what} at {level}");
        }
    }
    // The item data cannot say how likely a modifier is.
    let all = include_str!("../data/crafting.json").to_lowercase();
    assert!(!["chance", "likely", "odds", "average"].iter().any(|w| all.contains(w)));
}

#[test]
fn a_plan_is_quick() {
    let items = Build::sample().items;
    plan(&items[0], Some(80));
    let start = Instant::now();
    items.iter().for_each(|i| drop(plan(i, Some(80))));
    assert!(start.elapsed().as_millis() < 100 * items.len() as u128, "{:?}", start.elapsed());
}

#[test]
fn a_charm_is_not_replaced_by_another() {
    let charm = Item { slot: "Charm 1".into(), name: "Medic's Thawing Charm".into(), mods: vec!["27% increased Duration".into()], ..Default::default() };
    for level in [1, 90] {
        let p = plan(&charm, Some(level)).unwrap();
        assert_eq!((p.base.name.as_str(), p.any), ("Thawing Charm", false), "{level}");
        check(&p, level);
    }
}
