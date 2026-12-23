//! Rules that hold for any item, checked on every base in the game data and on many made-up items.

use autobuild_core::build::Build;
use autobuild_core::gear::{Gear, Report, Verdict, Worn, compare};
use autobuild_core::items::ItemData;
use autobuild_core::market::{KINDS, kind_of};
use std::collections::BTreeMap;

fn check(g: &Gear, slot: &str, worn: &Gear) -> Report {
    compare(g.clone(), &Build::sample().items, &BTreeMap::from([(slot, worn)]), Some(90)).unwrap()
}
/// How the game writes the class of an item.
fn class(kind: &str) -> String {
    match kind {
        "Focus" => "Foci".into(),
        "Quarterstaff" => "Quarterstaves".into(),
        "Staff" => "Staves".into(),
        "Body Armour" | "Boots" | "Gloves" => kind.into(),
        k => format!("{k}s"),
    }
}

#[test]
fn every_base_is_recognised_whatever_its_name_has_around_it() {
    let mut wrong = vec![];
    for b in ItemData::get().bases.iter().filter(|b| !b.special) {
        let c = class(kind_of(b));
        // A base from a newer patch is still known by its class.
        let new = Gear::copied(&format!("Item Class: {c}\nRarity: Rare\nDoom Loop\nNot Known Yet\n--------\nItem Level: 40\n")).unwrap();
        if KINDS.iter().any(|k| k.0 == kind_of(b)) && new.kind != kind_of(b) {
            wrong.push(format!("{c}: {}", new.kind));
        }
        for (rarity, name) in [("Normal", b.name.clone()), ("Normal", format!("Superior {}", b.name)), ("Magic", format!("Crackling {} of the Brute", b.name)), ("Rare", format!("Doom Loop\n{}", b.name))] {
            let g = Gear::copied(&format!("Item Class: {c}\nRarity: {rarity}\n{name}\n--------\nItem Level: 40\n")).unwrap();
            if (g.base.as_str(), g.kind.as_str()) != (b.name.as_str(), kind_of(b)) {
                wrong.push(format!("{rarity} {name:?}: {} ({})", g.base, g.kind));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// Rings with every mix of a few modifiers, in several amounts.
fn rings() -> Vec<Gear> {
    let mods = ["+{} to maximum Life", "+{}% to Fire Resistance", "+{} to Dexterity", "{}% increased Rarity of Items found", "+{}% to all Elemental Resistances"];
    (0..3usize.pow(mods.len() as u32))
        .map(|n| {
            let lines: String = mods.iter().enumerate().map(|(i, m)| (m, n / 3usize.pow(i as u32) % 3)).filter(|x| x.1 > 0).map(|(m, a)| m.replace("{}", &(a * 17).to_string()) + "\n").collect();
            Gear::copied(&format!("Item Class: Rings\nRarity: Rare\nRing {n}\nSapphire Ring\n--------\nItem Level: 40\n--------\n+20% to Cold Resistance (implicit)\n--------\n{lines}")).unwrap()
        })
        .collect()
}

#[test]
fn two_items_never_both_beat_each_other() {
    let rings = rings();
    for a in rings.iter().step_by(17) {
        for b in rings.iter().step_by(11).filter(|b| b.name != a.name) {
            let (there, back) = (check(a, "Ring 1", b), check(b, "Ring 1", a));
            let turned = match there.verdict {
                Verdict::Swap => Verdict::Keep,
                Verdict::Keep => Verdict::Swap,
                v => v,
            };
            assert_eq!(back.verdict, turned, "{:?} and {:?}", a.mods, b.mods);
            assert_eq!((there.gains.len(), there.losses.len()), (back.losses.len(), back.gains.len()), "{:?} and {:?}", a.mods, b.mods);
        }
    }
}

#[test]
fn an_item_with_only_more_is_never_worse() {
    let rings = rings();
    let more = |a: &Gear, b: &Gear| b.mods.iter().all(|m| a.mods.contains(m)) && a.mods.len() > b.mods.len();
    let mut seen = 0;
    for a in rings.iter().step_by(3) {
        for b in rings.iter().step_by(4).filter(|b| more(a, b)) {
            seen += 1;
            let r = check(a, "Ring 1", b);
            assert!(r.losses.is_empty() && !r.gains.is_empty() && r.verdict != Verdict::Keep, "{:?} over {:?}: {:?}", a.mods, b.mods, r.verdict);
        }
    }
    assert!(seen > 100);
}

/// The clipboard can hold half an item, or an item with odd parts.
#[test]
fn cut_or_odd_text_never_stops_the_app() {
    let text = "Item Class: Quarterstaves\r\nRarity: Rare\r\nDoom Bite — Ünïque\r\nWrapped Quarterstaff\r\n--------\r\nQuality: +20% (augmented)\r\nPhysical Damage: 1,036-1,061 (augmented)\r\nAttacks per Second: 1.40\r\nEnergy Shield: 9999999999999999999999999999999999999999999\r\n--------\r\nRequires: Level 99999999999, 24 (unmet) Dex\r\n--------\r\n{ Prefix Modifier }\r\nAdds 4(3-5) to 6 Fire Damage\r\n+999999999999999999999999999999999999999999 to maximum Life\r\n";
    let build = Build::sample().items;
    let try_it = |t: &str| {
        if let Some(g) = Gear::copied(t) {
            assert!(g.values.values().all(|v| v.is_finite()), "{t}");
            for worn in [BTreeMap::new(), BTreeMap::from([("Weapon 1", &g)])] {
                if let Some(r) = compare(g.clone(), &build, &worn, None) {
                    assert!(!r.title().is_empty());
                    assert_eq!(r.wear_in().is_some_and(|slot| !slot.is_empty()), r.verdict != Verdict::NotCompared, "{t}");
                }
            }
        }
    };
    text.char_indices().for_each(|(i, _)| try_it(&text[..i]));
    let lines: Vec<&str> = text.lines().collect();
    for i in 0..lines.len() {
        let mut l = lines.clone();
        l.remove(i);
        try_it(&l.join("\n"));
        l.insert(i, "--------");
        try_it(&l.join("\n"));
    }
}

#[test]
fn what_is_worn_can_be_saved() {
    let mut w = Worn::default();
    for (i, g) in rings().into_iter().take(9).enumerate() {
        w.wear("Tester", if i % 2 == 0 { "Ring 1" } else { "Ring 2" }, format!("2026/12/20 10:00:0{i}"), g);
    }
    let back: Worn = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
    assert_eq!(back, w);
}
