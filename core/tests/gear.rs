//! The item texts are written the way the game copies them, going by the test items of Exiled Exchange 2.

use autobuild_core::build::Build;
use autobuild_core::gear::{Gear, Report, Verdict, Worn, ago, compare};
use autobuild_core::market::NOT_KNOWN;
use autobuild_core::pob;
use std::collections::BTreeMap;

const BOOTS: &str = "Item Class: Boots
Rarity: Rare
Storm Trail
Frayed Shoes
--------
Quality: +20% (augmented)
Evasion Rating: 80 (augmented)
Energy Shield: 30 (augmented)
--------
Requires: Level 33, 24 Dex, 24 (unmet) Int
--------
Sockets: S
--------
Item Level: 40
--------
+12% to Fire Resistance (rune)
--------
30% increased Movement Speed
+60 to maximum Life
+25% to Cold Resistance (desecrated)
--------
Corrupted
";
fn gear(text: &str) -> Gear {
    Gear::copied(text).unwrap()
}
fn boots(speed: u32, life: u32) -> Gear {
    let mut g = gear(&BOOTS.replace("30% increased", &format!("{speed}% increased")).replace("+60", &format!("+{life}")));
    g.name = format!("Boots {speed} {life}");
    g
}
fn check(g: Gear, worn: &[(&str, &Gear)]) -> Report {
    compare(g, &Build::sample().items, &worn.iter().copied().collect(), Some(40)).unwrap()
}
fn texts(c: &[autobuild_core::gear::Change]) -> Vec<&str> {
    c.iter().map(|c| c.text.as_str()).collect()
}

/// Without the text it was read from, which is kept as it was.
fn untold(g: Gear) -> Gear {
    assert!(g.text.starts_with("Item Class: "));
    Gear { text: String::new(), ..g }
}

#[test]
fn a_copied_item_is_read() {
    let g = gear(BOOTS);
    assert_eq!((g.name.as_str(), g.base.as_str(), g.kind.as_str(), g.unique), ("Storm Trail", "Frayed Shoes", "Boots", false));
    assert_eq!((g.level, g.needs, g.unmet), (33, [0, 24, 24], vec!["Intelligence".to_owned()]));
    assert_eq!(g.values, BTreeMap::from([("Evasion Rating".into(), 80.0), ("Energy Shield".into(), 30.0)]));
    assert_eq!(g.mods, ["+12% to Fire Resistance", "30% increased Movement Speed", "+60 to maximum Life", "+25% to Cold Resistance"]);
    // Windows ends its lines with two characters.
    assert_eq!(untold(gear(&BOOTS.replace('\n', "\r\n"))), untold(gear(BOOTS)));
}

#[test]
fn the_longer_text_gives_the_same_item() {
    let long = BOOTS.replace("30% increased", "{ Prefix Modifier \"Hellion's\" (Tier: 1) — Speed }\n30(25-30)% increased").replace("+60 to", "{ Prefix Modifier \"Robust\" (Tier: 5) — Life }\n+60(60-79) to").replace(
        "+25% to Cold Resistance (desecrated)",
        "\n{ Suffix Modifier \"of the Yeti\" (Tier: 4) — Elemental, Cold, Resistance }\n+25(21-25)% to Cold Resistance (desecrated)\n(Resistance reduces the damage you take)",
    );
    assert_eq!(untold(gear(&long)), untold(gear(BOOTS)));
}

#[test]
fn weapons_magic_items_and_uniques_are_read() {
    let maul = gear(
        "Item Class: Two Hand Maces\nRarity: Magic\nCrackling Temple Maul of the Brute\n--------\nPhysical Damage: 35-72\nLightning Damage: 1-50 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nRequires: Level 28, 57 (augmented) Str\n--------\nItem Level: 32\n--------\nAdds 1 to 50 Lightning Damage\n+8 to Strength\n",
    );
    assert_eq!((maul.base.as_str(), maul.kind.as_str()), ("Temple Maul", "Two Hand Mace"));
    assert_eq!((maul.values["Physical Damage"], maul.values["Elemental Damage"], maul.values["Attacks per Second"]), (53.5, 25.5, 1.2));
    let bow = gear(
        "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 1,036-1,061\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nAttacks per Second: 1.20\n--------\nItem Level: 80\n",
    );
    assert_eq!((bow.values["Physical Damage"], bow.values["Elemental Damage"]), (1048.5, 86.0));
    let focus = gear(
        "Item Class: Foci\nRarity: Unique\nThe Eternal Spark\nCrystal Focus\n--------\nEnergy Shield: 44 (augmented)\n--------\nRequires: Level 26, 43 (augmented) Int\n--------\nItem Level: 81\n--------\n56% increased Energy Shield\n40% increased Mana Regeneration Rate\n--------\nA flash of blue, a stormcloud's kiss,\nher motionless dance the pulse of bliss\n",
    );
    assert_eq!((focus.kind.as_str(), focus.unique, focus.needs), ("Focus", true, [0, 0, 43]));
    assert_eq!(focus.mods, ["56% increased Energy Shield", "40% increased Mana Regeneration Rate"]);
}

#[test]
fn other_text_is_not_an_item() {
    for t in [
        "",
        "hello",
        "Item Class: ",
        "Item Class: Boots",
        "Item Class: Boots\nRarity: Rare",
        "Item Class: Stackable Currency\nRarity: Currency\nExalted Orb\n--------\nStack Size: 1/20",
        "my password: Item Class: Boots\nRarity: Rare\nx\ny",
    ] {
        assert!(Gear::copied(t).is_none(), "{t}");
    }
    assert!(Gear::copied(&format!("{BOOTS}{}", "x\n".repeat(5000))).is_none());
    // Maps are items, but nobody wears them.
    let map = gear("Item Class: Waystones\nRarity: Normal\nWaystone (Tier 1)\n--------\nItem Level: 65\n");
    assert!(compare(map, &Build::sample().items, &BTreeMap::new(), None).is_none());
}

#[test]
fn the_better_item_for_the_build_is_named() {
    let (slow, fast) = (boots(10, 80), boots(30, 60));
    let r = check(fast.clone(), &[("Boots", &slow)]);
    assert_eq!((r.verdict, r.slot.as_str(), r.worn.as_deref()), (Verdict::Swap, "Boots", Some("Boots 10 80")));
    assert_eq!((texts(&r.gains), texts(&r.losses)), (vec!["+20% increased Movement Speed"], vec!["−20 to maximum Life"]));
    assert!(r.gains[0].wanted);
    // 20 of the better item's 30, and of its 80.
    assert_eq!((r.gains[0].part, r.losses[0].part), (Some(20.0 / 30.0), Some(-0.25)));
    assert_eq!(r.needs, ["24 Intelligence. You have less."]);
    assert_eq!(check(slow, &[("Boots", &fast)]).verdict, Verdict::Keep);
    assert_eq!(check(fast.clone(), &[("Boots", &fast)]).verdict, Verdict::Wearing);
    assert_eq!(check(boots(30, 61), &[("Boots", &fast)]).verdict, Verdict::Same);
}

#[test]
fn it_says_what_is_missing() {
    let r = compare(boots(30, 60), &Build::sample().items, &BTreeMap::new(), Some(20)).unwrap();
    assert_eq!((r.verdict, r.slot.as_str(), r.worn), (Verdict::Unknown, "Boots", None));
    assert_eq!(r.needs, ["level 33. You are level 20.", "24 Intelligence. You have less."]);
    let r = check(gear(&BOOTS.replace("Item Level: 40", "Unidentified")), &[]);
    assert_eq!(r.verdict, Verdict::Unidentified);
}

fn ring(name: &str, life: u32) -> Gear {
    gear(&format!(
        "Item Class: Rings\nRarity: Rare\n{name}\nSapphire Ring\n--------\nItem Level: 40\n--------\n+20% to Cold Resistance (implicit)\n--------\n+{life} to maximum Life\nAdds 4 to 6 Physical Damage to Attacks\n"
    ))
}

#[test]
fn a_ring_takes_the_place_of_the_worse_one() {
    let (a, b) = (ring("A", 90), ring("B", 20));
    let r = check(ring("C", 60), &[("Ring 1", &a), ("Ring 2", &b)]);
    assert_eq!((r.verdict, r.slot.as_str()), (Verdict::Swap, "Ring 2"));
    let r = check(ring("C", 60), &[("Ring 1", &a)]);
    assert_eq!((r.verdict, r.slot.as_str()), (Verdict::Keep, "Ring 1"));
    assert_eq!(r.notes, ["Not known what you wear in: Ring 2."]);
    // Saying that it is worn must not write over the ring that is known.
    assert_eq!(r.wear_in(), Some("Ring 2"));
    assert_eq!(check(b.clone(), &[("Ring 1", &a), ("Ring 2", &b)]).slot, "Ring 2");
}

fn dagger(name: &str, class: &str, base: &str, phys: &str) -> Gear {
    gear(&format!(
        "Item Class: {class}\nRarity: Rare\n{name}\n{base}\n--------\nPhysical Damage: {phys} (augmented)\nCritical Hit Chance: 12.00%\nAttacks per Second: 1.40\n--------\nItem Level: 40\n--------\n60% increased Physical Damage\n"
    ))
}

#[test]
fn weapons_go_by_their_own_damage_and_the_kind_the_build_uses() {
    let (a, b) = (dagger("A", "Daggers", "Glass Shank", "20-40"), dagger("B", "Daggers", "Glass Shank", "30-60"));
    let r = check(dagger("C", "Daggers", "Glass Shank", "28-50"), &[("Weapon 1", &a), ("Weapon 2", &b)]);
    assert_eq!((r.verdict, r.slot.as_str()), (Verdict::Swap, "Weapon 1"));
    // The other hand is known too, and the damage can still decide for it.
    assert_eq!(r.to_try(), ["Weapon 1", "Weapon 2"]);
    let mut o = r.clone();
    o.choose("Weapon 2");
    assert_eq!((o.verdict, o.worn.as_deref(), o.to_try()), (Verdict::Keep, Some("B"), vec!["Weapon 2".to_owned(), "Weapon 1".into()]));
    assert_eq!(o.title(), "Keep what you wear: Off hand");
    o.choose("Weapon 2");
    o.choose("Weapon 1");
    assert_eq!(o, r);
    // The modifier is part of the damage, so it is not counted twice.
    assert_eq!(texts(&r.gains), ["+9 Physical Damage"]);
    let r = check(dagger("D", "Bows", "Crude Bow", "300-500"), &[("Weapon 1", &a)]);
    assert_eq!((r.verdict, r.notes), (Verdict::WrongKind, vec!["It uses a Dagger there.".to_owned()]));
    // The second set is only looked at when something is in it.
    let r = check(dagger("C", "Daggers", "Glass Shank", "28-50"), &[("Weapon 1", &b), ("Weapon 2", &b), ("Weapon 1 Swap", &a)]);
    assert_eq!((r.verdict, r.slot.as_str()), (Verdict::Swap, "Weapon 1 Swap"));
    assert_eq!(r.to_try(), ["Weapon 1 Swap"], "the damage of two weapon sets is not compared");
}

#[test]
fn joined_resistances_are_compared_one_by_one() {
    let with = |l: &str| gear(&format!("Item Class: Belts\nRarity: Rare\nX {l}\nLinen Belt\n--------\nItem Level: 40\n--------\n{l}\n"));
    let r = check(with("+10% to all Elemental Resistances"), &[("Belt", &with("+16% to Lightning and Chaos Resistances"))]);
    assert_eq!((texts(&r.gains), texts(&r.losses)), (vec!["+10% to Cold Resistance", "+10% to Fire Resistance"], vec!["−16% to Chaos Resistance", "−6% to Lightning Resistance"]));
}

#[test]
fn a_saved_character_knows_what_it_wears() {
    let xml = |item: &str| {
        format!(
            "<PathOfBuilding2><Build level=\"40\" className=\"Shadow\"/><Tree activeSpec=\"1\"><Spec nodes=\"1,2,3\"/></Tree><Items activeItemSet=\"1\"><Item id=\"1\">{item}</Item><ItemSet id=\"1\"><Slot name=\"Weapon 1\" itemId=\"1\"/><Slot name=\"Weapon 1 Swap\" itemId=\"9\"/></ItemSet></Items></PathOfBuilding2>"
        )
    };
    let i = pob::read_import(
        &xml("\n\t\t\tRarity: RARE\nDoom Bite\nWinged Dagger\nQuality: 20\nLevelReq: 61\nImplicits: 0\n100% increased Physical Damage\nAdds 10 to 20 Physical Damage\n10% increased Attack Speed\n"),
        "2026/12/20 10:00:00".into(),
        None,
    )
    .unwrap();
    let g = &i.gear["Weapon 1"];
    assert_eq!((g.name.as_str(), g.kind.as_str(), g.level), ("Doom Bite", "Dagger", 61));
    // (46 from the base + 15) doubled, and a fifth more for quality.
    assert_eq!((g.values["Physical Damage"], g.values["Attacks per Second"]), (146.4, 1.54));
    assert_eq!(i.gear.len(), 1);
    // Defences that the save writes down are taken from there.
    let shoes = pob::read_import(&xml("\nRarity: RARE\nStorm Trail\nFrayed Shoes\nEvasion: 77\nImplicits: 0\n+10 to maximum Life\n"), "2026/12/20 10:00:00".into(), None).unwrap();
    assert_eq!(shoes.gear["Weapon 1"].values["Evasion Rating"], 77.0);

    let mut w = Worn::default();
    let at = |d: &str| format!("2026/12/{d} 10:00:00");
    w.wear("Tester", "Weapon 1", at("19"), boots(10, 10));
    w.wear("Tester", "Boots", at("19"), boots(10, 10));
    // The save is newer for the weapon, and says nothing about boots.
    let all = w.of("Tester", Some((&i.at, &i.gear)));
    assert_eq!((all["Weapon 1"].kind.as_str(), all["Boots"].kind.as_str()), ("Dagger", "Boots"));
    let copied = |w: &Worn, slot: &str| w.copied_at("Tester", slot, Some((&i.at, &i.gear))).cloned();
    assert_eq!((copied(&w, "Weapon 1"), copied(&w, "Boots"), copied(&w, "Helmet")), (None, Some(at("19")), None));
    w.wear("Tester", "Weapon 1", at("21"), dagger("New", "Daggers", "Glass Shank", "1-2"));
    assert_eq!(w.of("Tester", Some((&i.at, &i.gear)))["Weapon 1"].name, "New");
    // Only those go to the damage calculation, on top of the save.
    assert_eq!(w.newer("Tester", Some((&i.at, &i.gear))).into_keys().collect::<Vec<_>>(), ["Boots", "Weapon 1"]);
    assert_eq!(w.copied_at("Tester", "Weapon 1", Some((&i.at, &i.gear))), Some(&at("21")));
    assert!(w.of("Other", None).is_empty());
}

#[test]
fn damage_has_a_say_in_the_advice() {
    let with = |name: &str, life: u32| gear(&format!("Item Class: Rings\nRarity: Rare\n{name}\nSapphire Ring\n--------\nItem Level: 40\n--------\n+{life} to maximum Life\n"));
    let after = |new, old, better| {
        let mut r = check(with("New", new), &[("Ring 1", &with("Old", old))]);
        r.with_damage(better);
        r.verdict
    };
    assert_eq!([after(80, 30, Some(true)), after(80, 30, None), after(80, 30, Some(false))], [Verdict::Swap, Verdict::Swap, Verdict::Either]);
    assert_eq!([after(30, 80, Some(true)), after(30, 80, None), after(30, 80, Some(false))], [Verdict::Either, Verdict::Keep, Verdict::Keep]);
    assert_eq!([after(50, 50, Some(true)), after(50, 50, None), after(50, 50, Some(false))], [Verdict::Swap, Verdict::Same, Verdict::Keep]);
}

#[test]
fn a_little_of_a_stat_counts_for_little() {
    let with = |name: &str, life: u32, last: &str| gear(&format!("Item Class: Rings\nRarity: Rare\n{name}\nSapphire Ring\n--------\nItem Level: 40\n--------\n+{life} to maximum Life\n{last}\n"));
    let r = check(with("New", 80, ""), &[("Ring 1", &with("Old", 30, "+3% to Fire Resistance"))]);
    assert_eq!(r.verdict, Verdict::Swap);
}

#[test]
fn the_age_of_a_save_is_in_words() {
    assert_eq!([-5, 0, 1, 59, 60, 1439, 1440, 9000].map(ago), ["just now", "just now", "1 minute ago", "59 minutes ago", "1 hour ago", "23 hours ago", "1 day ago", "6 days ago"]);
}

#[test]
fn gear_marked_before_the_log_is_connected_is_kept() {
    let mut w = Worn::default();
    w.wear("", "Boots", "2026/12/19 10:00:00".into(), boots(10, 10));
    w.name("");
    assert_eq!(w.of("", None).len(), 1);
    w.wear("Tester", "Ring 1", "2026/12/18 10:00:00".into(), ring("A", 10));
    w.name("Tester");
    assert_eq!(w.of("Tester", None).into_keys().collect::<Vec<_>>(), ["Boots", "Ring 1"]);
    // It belongs to that one only, and does not take the place of what is known about it.
    w.wear("", "Boots", "2026/12/20 10:00:00".into(), boots(30, 10));
    w.name("Tester");
    assert_eq!(w.of("Tester", None)["Boots"].name, "Boots 10 10");
    w.name("Other");
    assert!(w.of("Other", None).is_empty() && w.of("", None).is_empty());
}

fn sold(text: &str) -> autobuild_core::market::Search {
    compare(gear(text), &[], &BTreeMap::new(), None).unwrap().similar.unwrap()
}

#[test]
fn an_items_worth_is_searched_by_its_best_modifiers() {
    // The rune is not searched, although its resistance would count.
    let s = sold(BOOTS);
    assert_eq!(s.words(), "Boots with at least 24% increased Movement Speed, 48 to maximum Life, 20% to Cold Resistance");
    assert_eq!(s.left_out, [("+12% to Fire Resistance".to_owned(), "comes with the base or from a rune")]);

    // A poor roll of life is worth less than a good one of resistance.
    let ring = "Item Class: Rings\nRarity: Rare\nDoom Loop\nSapphire Ring\n--------\nItem Level: 80\n--------\n+30% to Cold Resistance (implicit)\n--------\n+12 to maximum Life\nAdds 6 to 10 Physical Damage to Attacks\n+44% to Fire Resistance\n+30% to Cold Resistance\n40% increased Sparkle\n";
    let s = sold(ring);
    assert_eq!(s.words(), "Ring with at least 6.4 Physical Damage to Attacks, 35% to Fire Resistance, 24% to Cold Resistance");
    assert_eq!(s.left_out[1], ("40% increased Sparkle".to_owned(), NOT_KNOWN));
    // With Ctrl+Alt+C, the game writes what kind of modifier it is above it.
    let long = ring.replace("+30% to Cold Resistance (implicit)", "{ Implicit Modifier }\n+30(20-30)% to Cold Resistance (implicit)").replace("+12 to", "{ Prefix Modifier }\n+12(10-19) to");
    assert_eq!(sold(&long).words(), s.words());
}

#[test]
fn an_item_without_modifiers_or_with_a_name_is_searched_by_that() {
    assert_eq!(sold("Item Class: Bows\nRarity: Normal\nSuperior Warmonger Bow\n--------\nItem Level: 82\n").words(), "Warmonger Bow");
    let s = sold("Item Class: Daggers\nRarity: Unique\nBelmund's Bane\nWinged Dagger\n--------\nItem Level: 80\n--------\n100% increased Physical Damage\n");
    assert_eq!((s.words().as_str(), s.query()["name"].as_str()), ("Belmund's Bane", Some("Belmund's Bane")));
    let unknown = gear("Item Class: Daggers\nRarity: Unique\nWinged Dagger\n--------\nItem Level: 80\n--------\nUnidentified\n");
    assert_eq!(compare(unknown, &[], &BTreeMap::new(), None).unwrap().similar, None);
}

#[test]
fn jewels_and_charms_are_not_compared_but_can_be_sold() {
    let jewel = gear(
        "Item Class: Jewels\nRarity: Rare\nEmpyrean Joy\nRuby\n--------\nItem Level: 80\n--------\n15% increased Fire Damage\n--------\nPlace into an allocated Jewel Socket on the Passive Skill Tree. Right click to remove from the Socket.\n",
    );
    let r = check(jewel, &[]);
    assert_eq!((r.verdict, r.wear_in()), (Verdict::NotCompared, None));
    assert_eq!(r.similar.unwrap().words(), "Jewel with at least 12% increased Fire Damage");
    // What it does comes from its base, so another charm is not like it. The site adds a word to its modifier.
    assert_eq!(sold("Item Class: Charms\nRarity: Magic\nMedic's Ruby Charm\n--------\nItem Level: 82\n--------\n20% increased Duration\n").words(), "Ruby Charm with at least 16% increased Duration (Charm)");
    let flask = "Item Class: Life Flasks\nRarity: Magic\nBubbling Ultimate Life Flask\n--------\nItem Level: 82\n--------\n25% of Recovery applied Instantly\n";
    assert_eq!(sold(flask).words(), "Life Flask with at least 20% of Recovery applied Instantly");
}

#[test]
fn an_item_of_a_kind_the_site_does_not_have_is_not_searched() {
    // Without a kind, the search would be for any item with these modifiers.
    let base = autobuild_core::items::ItemData::get().bases.iter().find(|b| b.kind == "Transcendent Limb").unwrap();
    let limb = gear(&format!("Item Class: Limbs\nRarity: Rare\nDoom Loop\n{}\n--------\nItem Level: 80\n--------\n+30 to maximum Life\n", base.name));
    assert!(compare(limb, &[], &BTreeMap::new(), None).is_none());
}
