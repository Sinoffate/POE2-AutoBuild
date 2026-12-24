//! An item copied from the inventory's own slots is one that is worn.

use autobuild_core::gear::Gear;
use autobuild_core::inventory::{known, slot_at, worn_in};
use std::collections::BTreeMap;

/// The middle of each item in the picture that the places were measured on.
const SEEN: [((f32, f32), &str); 10] = [
    ((2725.0, 300.0), "Weapon 1"),
    ((3275.0, 300.0), "Weapon 2"),
    ((2998.0, 215.0), "Helmet"),
    ((2998.0, 400.0), "Body Armour"),
    ((2998.0, 565.0), "Belt"),
    ((3135.0, 325.0), "Amulet"),
    ((2860.0, 410.0), "Ring 1"),
    ((3135.0, 410.0), "Ring 2"),
    ((2825.0, 530.0), "Gloves"),
    ((3170.0, 530.0), "Boots"),
];
fn item(class: &str, name: &str, base: &str) -> Gear {
    Gear::copied(&format!("Item Class: {class}\nRarity: Rare\n{name}\n{base}\n--------\nItem Level: 40\n--------\n+30 to maximum Life\n")).unwrap()
}

#[test]
fn every_slot_is_found_where_it_was_seen() {
    let screen = (3440.0, 1440.0);
    for (p, slot) in SEEN {
        assert_eq!(slot_at(p, screen), Some(slot));
        // The same place on another screen, from the right edge and by the height.
        for other in [(1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0), (1920.0, 1200.0), (2560.0, 1080.0)] {
            let k = other.1 / screen.1;
            assert_eq!(slot_at((other.0 - (screen.0 - p.0) * k, p.1 * k), other), Some(slot), "{other:?}");
        }
    }
    // The bag, the flasks, a charm, the other weapon set at the side, between two slots, and the open world.
    for p in [(2610.0, 1100.0), (2820.0, 690.0), (2930.0, 687.0), (2607.0, 235.0), (2998.0, 296.0), (900.0, 300.0)] {
        assert_eq!(slot_at(p, screen), None, "{p:?}");
    }
    for odd in [(5120.0, 1440.0), (1440.0, 1080.0), (1080.0, 1920.0), (0.0, 0.0)] {
        assert!(!known(odd) && slot_at((odd.0 - 300.0, 325.0), odd).is_none(), "{odd:?}");
    }
}

#[test]
fn only_an_item_that_fits_the_slot_is_worn_there() {
    let ring = item("Rings", "Doom Loop", "Sapphire Ring");
    let none = BTreeMap::new();
    assert_eq!(worn_in("Ring 2", &ring, &none, None).as_deref(), Some("Ring 2"));
    assert_eq!(worn_in("Ring 2", &ring, &none, Some("Amulet")).as_deref(), Some("Ring 2"), "the build has no say in what is worn");
    assert_eq!(worn_in("Amulet", &ring, &none, None), None);
    assert_eq!(worn_in("Weapon 1", &ring, &none, None), None);
}

#[test]
fn a_weapon_set_is_not_guessed() {
    let (a, b) = (item("Daggers", "Doom Bite", "Glass Shank"), item("Daggers", "Rune Fang", "Glass Shank"));
    let bow = item("Bows", "Storm Song", "Crude Bow");
    assert_eq!((a.kind.as_str(), bow.kind.as_str()), ("Dagger", "Bow"));
    let at = |g: &Gear, first: Option<&Gear>, second: Option<&Gear>, build: Option<&str>| {
        let worn: BTreeMap<&str, &Gear> = [("Weapon 1", first), ("Weapon 1 Swap", second)].into_iter().filter_map(|(s, g)| Some((s, g?))).collect();
        worn_in("Weapon 1", g, &worn, build)
    };
    let (one, two) = (Some("Weapon 1".to_owned()), Some("Weapon 1 Swap".to_owned()));
    // One that is known already says which set it is in.
    assert_eq!(at(&a, Some(&a), Some(&b), None), one);
    assert_eq!(at(&b, Some(&a), Some(&b), None), two);
    // So does its kind, when the other set has another one.
    assert_eq!(at(&b, Some(&a), Some(&bow), None), one);
    assert_eq!(at(&b, Some(&bow), Some(&a), None), two);
    assert_eq!(at(&b, Some(&a), None, None), one);
    assert_eq!(at(&a, None, None, Some("Dagger")), one);
    // Here it could be either.
    assert_eq!(at(&bow, Some(&a), None, None), None);
    assert_eq!(at(&bow, None, None, Some("Dagger")), None);
    // Two of the same unique, one in each set. Only the rest of its text can tell them apart.
    let twin = |life: u8| Gear::copied(&format!("Item Class: Daggers\nRarity: Unique\nTwin\nGlass Shank\n--------\nItem Level: 40\n--------\n+{life} to maximum Life\n")).unwrap();
    let (low, high) = (twin(10), twin(20));
    assert_eq!(at(&low, Some(&low), Some(&high), None), one);
    assert_eq!(at(&high, Some(&low), Some(&high), None), two);
    assert_eq!(at(&twin(30), Some(&low), Some(&high), None), None);
    let c = item("Daggers", "Grim Sting", "Glass Shank");
    assert_eq!(at(&c, Some(&a), Some(&b), None), None);
}
