//! What a copied tablet adds, and which of its modifiers to look out for.
//! Both real texts come from the tests of other open source tools, and from an earlier patch. No tablet from 1.0 was seen yet.

use autobuild_core::tablet::{Tablet, Tablets};
use std::collections::HashSet;

const RITUAL: &str = "Item Class: Tablet\r\nRarity: Rare\r\nPlanar Injunction\r\nRitual Precursor Tablet\r\n--------\r\nItem Level: 77\r\n--------\r\nAdds Ritual Altars to a Map (implicit)\r\n10 uses remaining (implicit)\r\n--------\r\n18% increased Rarity of Items found in Map\r\nMap has 40% increased number of Rare Monsters\r\nMonsters Sacrificed at Ritual Altars in Map grant 18% increased Tribute\r\nDeferring Favours at Ritual Altars in Map costs 25% reduced Tribute\r\n--------\r\nCan be used in a personal Map Device to add modifiers to a Map.\r\n";
/// With Ctrl+Alt+C.
const DELIRIUM: &str = "Item Class: Tablet\nRarity: Rare\nPlanar Challenge\nDelirium Precursor Tablet\n--------\nItem Level: 84\n--------\n{ Implicit Modifier }\nAdds a Mirror of Delirium to a Map\n17 uses remaining\n--------\n{ Prefix Modifier \"Breeding\" }\n7(4-10)% increased Pack Size in Map\n{ Prefix Modifier \"Teeming\" }\nMap has 16(25-70)% increased Magic Monsters\n{ Suffix Modifier \"of the Simulacrum\" (Tier: 1) }\n6(10-30)% increased Stack size of Simulacrum Splinters found in Map\n{ Suffix Modifier \"of Phobia\" (Tier: 1) }\nDelirium Encounters in Map are 5(10-30)% more likely to spawn Unique Bosses\n--------\nCan be used in a personal Map Device to add modifiers to a Map.\n--------\nCorrupted\n--------\nNote: ~b/o 1 exalted\n";

/// One as patch 1.0 should write it, which is our own reading of poe2db.tw.
fn tablet(name: &str, adds: &str, mods: &str) -> Tablet {
    let text = format!(
        "Item Class: Tablet\nRarity: Magic\n{name}\n--------\nItem Level: 80\n--------\n{adds} (implicit)\n1 uses remaining (implicit)\n--------\n{mods}\n--------\nCan be used in a personal Map Device to add modifiers to a Map.\n"
    );
    Tablet::check(&text).unwrap()
}
fn ritual(mods: &str) -> Tablet {
    tablet("Ritual Tablet", "Adds Ritual Altars to a Map", mods)
}

#[test]
fn a_tablet_says_what_it_adds_and_what_makes_the_map_harder() {
    let t = Tablet::check(RITUAL).unwrap();
    assert_eq!((t.name.as_str(), t.title().as_str(), t.uses, t.mods), ("Ritual Precursor Tablet", "Adds Ritual Altars", Some(10), 4));
    assert!(t.unknown.is_empty() && t.harder.is_empty() && t.less.is_empty(), "{t:?}");
    assert_eq!(t.line(), "Good for 10 more maps. Nothing the app knows of makes the map harder or does less than it says.");

    let t = Tablet::check(DELIRIUM).unwrap();
    assert_eq!((t.title().as_str(), t.uses, t.mods), ("Adds a Mirror of Delirium", Some(17), 4));
    assert_eq!((t.harder.as_slice(), t.unknown.len()), (["Delirium Encounters in Map are 5% more likely to spawn Unique Bosses".to_owned()].as_slice(), 0));
    assert_eq!(t.line(), "Good for 17 more maps.");
}

#[test]
fn each_kind_of_tablet_is_known_under_every_name() {
    for k in &Tablets::get().kinds {
        for name in [k.name.clone(), format!("Teeming {} of the Hunt", k.name), k.name.replace(" Tablet", " Precursor Tablet")] {
            let t = tablet(&name, &k.adds, "5% increased Pack Size in Map");
            assert_eq!((t.name.as_str(), t.adds.as_deref(), t.uses, t.mods), (name.as_str(), Some(k.adds.as_str()), Some(1), 1), "{name}");
            assert!(!t.title().ends_with("Map to a Map") && t.unknown.is_empty(), "{name}");
        }
    }
    let t = tablet("Irradiated Tablet", "Adds Irradiated to a Map", "5% increased Pack Size in Map");
    assert!(t.about.unwrap().contains("The tier of waystones stays the same"));
    assert_eq!(tablet("Overseer Tablet", "Empowers the Map Boss of a Map", "x").title(), "Empowers the Map Boss");
}

#[test]
fn a_modifier_that_does_less_than_it_seems_says_why() {
    let t = ritual("35% increased Quantity of Waystones found in Map\nMap has 80% increased chance to contain Shrines");
    assert_eq!(t.less.len(), 2, "{t:?}");
    assert!(t.less[0].1.contains("Crisis Fragments") && t.less[1].1.contains("does not promise"));
    assert!(ritual("20% increased Quantity of Waystones dropped by Map Bosses").less.is_empty(), "another modifier");
}

#[test]
fn a_modifier_can_do_less_and_still_make_the_map_harder() {
    let t = ritual("Unstable Breaches in Map have 30% increased chance to contain Vruun, Marshal of Xesht");
    assert_eq!((t.less.len(), t.harder.len(), t.mods), (1, 1, 1), "{t:?}");
}

/// The modifiers are the game's. The story and its place are our own guess, from how the game writes other uniques.
#[test]
fn the_story_of_a_unique_is_not_a_modifier() {
    let unique = |mods: &str| {
        let text = format!(
            "Item Class: Tablet\nRarity: Unique\nCruel Hegemony\nOverseer Tablet\n--------\nItem Level: 80\n--------\nEmpowers the Map Boss of a Map (implicit)\n10 uses remaining (implicit)\n--------\n{mods}\n--------\nThey bowed once,\nand never rose again.\n--------\nCan be used in a personal Map Device to add modifiers to a Map.\n"
        );
        Tablet::check(&text).unwrap()
    };
    let t = unique("Map Bosses have 1 additional Modifiers");
    assert_eq!((t.mods, t.harder.len(), t.unknown.len()), (1, 1, 0), "{t:?}");
    // What the app does not know next to that is still named.
    let t = unique("Map Bosses have 1 additional Modifiers\nMap is made of Cheese");
    assert_eq!((t.mods, t.unknown.as_slice()), (2, ["Map is made of Cheese".to_owned()].as_slice()));
}

#[test]
fn an_unknown_modifier_or_kind_is_named() {
    let t = ritual("Map is made of Cheese\n5% increased Pack Size in Map");
    assert_eq!((t.unknown.as_slice(), t.mods), (["Map is made of Cheese".to_owned()].as_slice(), 2));
    assert_eq!(t.line(), "Good for 1 more map.");
    let t = tablet("Cheese Tablet", "Adds Cheese to a Map", "5% increased Pack Size in Map");
    assert_eq!((t.title().as_str(), t.unknown.as_slice()), ("The app does not know this kind", ["Adds Cheese to a Map".to_owned()].as_slice()));
}

#[test]
fn a_plain_an_unidentified_and_a_broken_one() {
    let plain = "Item Class: Tablet\nRarity: Normal\nBreach Tablet\n--------\nItem Level: 70\n--------\nAdds an Otherworldy Breach to a Map (implicit)\n10 uses remaining (implicit)\n";
    assert_eq!(Tablet::check(plain).unwrap().line(), "Good for 10 more maps. It has no modifiers.");
    let t = Tablet::check(&format!("{plain}--------\nUnidentified\n")).unwrap();
    assert_eq!((t.title().as_str(), t.line().as_str()), ("Identify it first", "Good for 10 more maps."));
    let bare = Tablet::check("Item Class: Tablet\nRarity: Normal\nBreach Tablet").unwrap();
    assert_eq!((bare.uses, bare.line().as_str()), (None, "It has no modifiers."));
    for other in ["", "Item Class: Tablet", "Item Class: Tablet\nRarity: Rare\nPlanar Cha", "Item Class: Boots\nRarity: Rare\nBreach Tablet", "a password", &format!("{plain}{}", "x".repeat(9000))] {
        assert_eq!(Tablet::check(other), None, "{other:.60}");
    }
}

#[test]
fn every_modifier_in_the_list_is_found() {
    let data = Tablets::get();
    let all: HashSet<&str> = data.mods.iter().map(|m| m.text.as_str()).collect();
    assert_eq!((all.len(), data.kinds.len()), (data.mods.len(), 8));
    assert!(!data.patch.is_empty() && !data.checked.is_empty() && !data.sources.is_empty() && !data.unverified.is_empty());
    for m in &data.mods {
        let line = m.text.replace('#', "3");
        let t = ritual(&line);
        assert!(t.unknown.is_empty(), "{line}");
        assert_eq!((t.less.len(), t.harder.len()), (usize::from(m.note.is_some()), usize::from(m.harder)), "{line}");
    }
    // For one of something the game leaves out the ending and the number, and it breaks a long line.
    for one in ["Map contains an additional Shrine", "Map contains an additional Strongbox", "Map contains an additional Abyss", "Map contains an additional Essence", "Unique Monsters have an additional Rare Modifier"] {
        assert!(ritual(one).unknown.is_empty(), "{one}");
    }
    let long = ritual("Map contains Xilozoma, the Maw-Beast and many\npacks of beasts infused with the elements\nMap is overrun by the Abyssal");
    assert_eq!((long.mods, long.harder.len(), long.unknown.len()), (2, 2, 0), "{long:?}");
}
