//! Crafting help: what to aim for, and steps that can lead there.

use autobuild_core::build::Build;
use autobuild_core::crafting::{Crafting, Plan, What, plan};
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
        let special = p.special.iter().filter(|s| s.suffix == suffix).count();
        assert!(p.wants.iter().filter(|w| w.modifier.suffix == suffix).count() + special <= room, "{name}");
    }
    for (i, w) in p.wants.iter().enumerate() {
        assert!(w.modifier.fits(p.base) && w.modifier.level <= p.item_level && w.tier <= w.of && w.best >= w.modifier.level, "{name}: {}", w.text());
        assert!(p.wants[..i].iter().all(|x| x.modifier.group != w.modifier.group), "{name}: {} twice", w.text());
    }
    if let Some(s) = &p.special {
        assert!(s.level <= p.item_level && p.steps.iter().filter(|x| x.uses[0] == s.from).count() == 1, "{name}: {}", s.from);
        // Each of these is a crafted modifier, and an item can have only one.
        assert_eq!(p.steps.iter().filter(|x| x.uses[0].contains("Essence") || x.uses[0].contains("Alloy")).count(), 1, "{name}");
    }
    assert!(p.further.iter().all(|f| f.from <= level && f.uses.iter().all(|u| Crafting::get().currency(u).is_some())), "{name}");
    assert!(p.runes.is_empty() || p.further.iter().any(|f| f.sockets), "{name}");
    assert!(p.item_level <= level.max(44) && !p.steps.is_empty(), "{name}: item level {}", p.item_level);
    for s in &p.steps {
        assert!(!s.text.contains(['{', '}']), "{name}: {}", s.text);
        for u in &s.uses {
            let known = Crafting::get().currency(u);
            let alloy = Crafting::get().alloys.iter().any(|a| a.name == *u && a.level <= level);
            assert!(known.is_some() || alloy || data.essences.iter().any(|e| e.name == *u && e.level <= level), "{name}: {u}");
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
    let methods = c.methods.iter().flat_map(|m| m.steps.iter().map(|s| &s.text).chain([&m.stop]));
    let all = methods.chain(c.further.iter().map(|f| &f.text)).chain(c.currency.iter().map(|x| &x.does)).chain(&c.unverified).map(|t| t.to_lowercase()).collect::<Vec<_>>().join(" ");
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

#[test]
fn what_only_a_perfect_essence_gives_gets_a_step_of_its_own() {
    let item = rare("Warbow", &["+120 to Accuracy Rating", "+2 to Level of all Attack Skills"]);
    let p = plan(&item, Some(80)).unwrap();
    check(&p, 80);
    let s = p.special.as_ref().unwrap();
    assert_eq!((s.from, s.gives.as_str(), s.suffix), ("Perfect Essence of Battle", "+2 to Level of all Attack Skills", true));
    // There is an essence for accuracy, but an item can have only one crafted modifier.
    assert_eq!(uses(&p), ["Greater Orb of Transmutation", "Greater Orb of Augmentation", "Greater Regal Orb", "Perfect Essence of Battle", "Greater Exalted Orb", "Preserved Jawbone"]);
    assert_eq!(p.steps[3].uses[1], "Omen of Dextral Crystallisation");
    assert!(p.steps[3].text.starts_with("Takes away a suffix and adds +2 to Level of all Attack Skills"), "{}", p.steps[3].text);
    // Characters do not find it before level 72.
    let p = plan(&item, Some(71)).unwrap();
    assert!(p.special.is_none());
    assert_eq!(p.left_out[0].1, "only from Perfect Essence of Battle, which takes away another modifier at random");
}

#[test]
fn an_alloy_is_used_from_the_level_it_drops() {
    let item = rare("Ornate Mitts", &["+120 to maximum Life", "10% increased Cast Speed", "12% increased Area of Effect for Attacks"]);
    let at = |l| plan(&item, Some(l)).unwrap();
    assert!(at(44).special.is_none());
    let p = at(50);
    check(&p, 50);
    assert_eq!(p.special.as_ref().map(|s| (s.from, s.suffix)), Some(("Swift Alloy", true)));
    assert_eq!(uses(&p), ["Orb of Transmutation", "Orb of Augmentation", "Regal Orb", "Swift Alloy", "Exalted Orb"]);
}

#[test]
fn only_one_special_modifier_and_it_needs_room() {
    let two = plan(&rare("Ornate Mitts", &["+120 to maximum Life", "10% increased Cast Speed", "12% increased Area of Effect for Attacks"]), Some(80)).unwrap();
    assert_eq!(two.special.as_ref().unwrap().from, "Swift Alloy");
    assert_eq!(two.left_out[0].1, "only from Mystic Alloy, and an item cannot have that together with (9-12)% increased Cast Speed");
    let resists = ["+40% to Fire Resistance", "+40% to Cold Resistance", "+40% to Lightning Resistance", "10% increased Cast Speed"];
    let mut full = rare("Ornate Mitts", &resists);
    // In the order that a build gives them, the most important one first.
    full.search = Some(Wanted { kind: "Gloves".into(), stats: resists.map(String::from).to_vec() });
    let p = plan(&full, Some(80)).unwrap();
    assert!(p.special.is_none());
    assert_eq!(p.left_out[0].1, "an item has room for only 3 suffixes");
    full.search.as_mut().unwrap().stats.rotate_right(1);
    let p = plan(&full, Some(80)).unwrap();
    check(&p, 80);
    assert_eq!((p.special.is_some(), p.wants.len()), (true, 2));
}

#[test]
fn every_alloy_names_known_items_and_stats() {
    let kinds: Vec<&String> = ItemData::get().essences.iter().flat_map(|e| e.mods.values().flatten()).collect();
    assert_eq!(Crafting::get().alloys.len(), 13);
    for a in &Crafting::get().alloys {
        for g in &a.gives {
            assert!(!g.stats.is_empty() && !g.kinds.is_empty() && g.kinds.iter().all(|k| kinds.contains(&k)), "{}: {:?}", a.name, g.kinds);
            // So that a build's line can be matched to it.
            assert!(g.stats.iter().all(|s| autobuild_core::market::matched(s, &[]).is_some()), "{}: {:?}", a.name, g.stats);
        }
    }
}

#[test]
fn going_further_fits_the_item_and_the_level() {
    let names = |item: &Item, level| plan(item, Some(level)).unwrap().further.iter().map(|f| f.uses[0].as_str()).collect::<Vec<_>>();
    let gloves = rare("Ornate Mitts", &["+120 to maximum Life"]);
    assert_eq!(names(&gloves, 30), ["Artificer's Orb"]);
    assert_eq!(names(&gloves, 80), ["Fracturing Orb", "Chaos Orb", "Orb of Annulment", "Artificer's Orb", "Vaal Orb"]);
    let ring = rare("Ruby Ring", &["+120 to maximum Life"]);
    assert!(!names(&ring, 80).contains(&"Artificer's Orb"), "a ring has no sockets");
    let jewel = ItemData::get().bases.iter().find(|b| b.kind == "Jewel" && !b.special).unwrap();
    let line = &ItemData::get().mods_for(jewel, Origin::Jewel)[0].0.stats[0].0;
    assert_eq!(names(&rare(&jewel.name, &[line]), 80), ["Vaal Orb"]);
    assert!(Crafting::get().further.iter().all(|f| f.what != What::Magic));
}

#[test]
fn runes_give_what_the_build_asks_for() {
    let item = rare("Ornate Mitts", &["+120 to maximum Life", "+40% to Fire Resistance"]);
    let at = |l| plan(&item, Some(l)).unwrap().runes;
    assert_eq!(at(20), [("Body Rune", "+60 to maximum Life".to_owned()), ("Desert Rune", "+14% to Fire Resistance".to_owned())]);
    assert_eq!(at(60)[0].0, "Perfect Body Rune");
    // What the author put in the sockets comes first.
    let mut socketed = rare("Ornate Mitts", &["+18% to Cold Resistance", "+120 to maximum Life"]);
    socketed.implicits = 1;
    assert_eq!(plan(&socketed, Some(60)).unwrap().runes[0].0, "Perfect Glacial Rune");
    // On a weapon the same rune does something else.
    let bow = rare("Warbow", &["Adds 10 to 20 Fire Damage"]);
    assert_eq!(plan(&bow, Some(60)).unwrap().runes, [("Perfect Desert Rune", "Adds 17 to 20 Fire Damage".to_owned())]);
}

/// Going further says that something else can go in later.
#[test]
fn a_rune_that_can_never_be_replaced_is_not_offered() {
    let data = ItemData::get();
    let bound = &Crafting::get().socket_bound;
    assert!(bound.iter().all(|b| data.runes.iter().any(|r| r.name == *b)), "each is a rune the app knows");
    let mut offered = 0;
    for r in data.runes.iter().filter(|r| r.name.starts_with("Legacy of ") || bound.contains(&r.name)) {
        for line in r.effects.iter().flat_map(|e| &e.stats).map(|s| s.0.as_str()) {
            for base in ["Ornate Mitts", "Grinning Mask", "Corsair Coat", "Daggerfoot Shoes", "Warbow", "Crescent Dagger"] {
                let Some(p) = plan(&rare(base, &["+120 to maximum Life", "Adds 10 to 20 Physical Damage", line]), Some(90)) else { continue };
                offered += p.runes.len();
                assert!(p.runes.iter().all(|x| !x.0.starts_with("Legacy of ") && !bound.iter().any(|b| b == x.0)), "{base}: {:?}", p.runes);
            }
        }
    }
    assert!(offered > 0);
}

#[test]
fn an_item_with_a_locked_modifier_is_not_locked_again() {
    let further = |line: &str| plan(&rare("Ruby Ring", &["+120 to maximum Life", line]), Some(80)).unwrap();
    let p = further("+20% to Maximum Quality");
    assert_eq!(p.special.as_ref().map(|s| s.from), Some("Essence of the Breach"));
    assert!(p.further.iter().all(|f| f.uses[0] != "Fracturing Orb"));
    assert_eq!(further("+40% to Fire Resistance").further[0].uses[0], "Fracturing Orb");
}
