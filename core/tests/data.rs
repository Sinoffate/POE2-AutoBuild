//! Checks that the game data is complete and fits together. Most of it is made by `tools/data`.

use autobuild_core::check::ACTS;
use autobuild_core::data::{ENDGAME, GameData, Gem, GemKind, family, rank};
use autobuild_core::items::{ItemData, Origin};
use autobuild_core::market::LEAGUE;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Area {
    id: String,
    zone: String,
    level: u8,
}

/// The rewards are written by hand.
#[test]
fn rewards_are_in_real_areas() {
    let areas: Vec<Area> = serde_json::from_str(include_str!("../data/areas.json")).unwrap();
    let kinds = ["", "pts", "spirit", "life", "mana", "fire", "cold", "light", "asc1", "asc2", "asc3", "asc4", "boon"];
    let mut ids = HashSet::new();
    for r in &GameData::get().rewards {
        assert!(kinds.contains(&r.kind.as_str()), "{}: {} is not a kind", r.id, r.kind);
        assert!(!r.task.is_empty() && !r.reward.is_empty(), "{}", r.id);
        assert!(ids.insert(&r.id), "{} is there twice", r.id);
        // Path of Building only has the areas of the campaign.
        if r.act() == ENDGAME {
            assert!(["", "G_Endgame_Town"].contains(&r.area.as_str()), "{}: {} is not checked", r.id, r.area);
            continue;
        }
        let a = areas.iter().find(|a| a.id == r.area).unwrap_or_else(|| panic!("{}: there is no area {}", r.id, r.area));
        assert_eq!((&a.zone, a.level), (&r.zone, r.level), "{}", r.id);
        assert!((1..=6).contains(&r.act()), "{}", r.id);
    }
    assert!(!ids.is_empty());
}

/// Gem and item sets named after an act are used from the level at which the act begins.
#[test]
fn acts_begin_at_the_level_of_their_first_area() {
    let areas: Vec<Area> = serde_json::from_str(include_str!("../data/areas.json")).unwrap();
    for (i, from) in ACTS.iter().enumerate() {
        let act = format!("G{}_", i + 1);
        // Towns are level 1 in the data.
        let first = areas.iter().filter(|a| a.id.starts_with(&act) && (i == 0 || a.level > 1)).map(|a| a.level).min();
        assert_eq!(first, Some(*from), "act {}", i + 1);
    }
}

/// What Path of Building says about things that are typed by hand in the app.
#[derive(Deserialize)]
struct ByHand {
    gem_levels: Vec<GemLevel>,
    leagues: Vec<League>,
}
#[derive(Deserialize)]
struct GemLevel {
    level: u8,
}
#[derive(Deserialize)]
struct League {
    n: String,
}
fn by_hand() -> ByHand {
    serde_json::from_str(include_str!("by-hand.json")).unwrap()
}

#[test]
fn gems_need_the_level_that_path_of_building_says() {
    let (d, levels) = (GameData::get(), by_hand().gem_levels);
    let gems: Vec<Gem> = serde_json::from_str(include_str!("../data/gems.json")).unwrap();
    for g in gems.iter().filter(|g| g.kind != GemKind::Support && g.tier > 0) {
        assert_eq!(d.skill_level(&g.name), levels[g.tier as usize - 1].level.max(1), "{}: SKILL_LEVEL in core/src/data.rs is out of date", g.name);
    }
}

/// A league that is neither the current one nor a past one is new, so LEAGUE has to change.
#[test]
fn the_current_league_is_the_newest() {
    const PAST: [&str; 4] = ["Dawn of the Hunt", "Rise of the Abyssal", "Fate of the Vaal", "Runes of Aldur"];
    assert!(!PAST.contains(&LEAGUE));
    for League { n } in by_hand().leagues {
        assert!(n == LEAGUE || PAST.contains(&n.as_str()), "{n} is new. If it is the current league, put it in LEAGUE in core/src/market.rs. Then add the old one to PAST here.");
    }
}

#[test]
fn says_where_the_data_is_from() {
    let s = &GameData::get().source;
    assert!(s.patch.split('.').count() >= 2 && s.patch.split('.').all(|n| n.parse::<u8>().is_ok()), "{}", s.patch);
    assert_eq!(s.commit.len(), 40);
    assert_eq!(s.date.len(), 10);
}

#[test]
fn a_ring_has_its_modifiers_in_tiers() {
    let d = ItemData::get();
    let mods = d.mods_for(d.base("Sapphire Ring").unwrap(), Origin::Item);
    let life: Vec<_> = mods.iter().filter(|(m, _)| m.group == "IncreasedLife").collect();
    assert_eq!(life.iter().map(|(_, t)| *t).collect::<Vec<_>>(), (1..=life.len()).collect::<Vec<_>>());
    assert!(life.windows(2).all(|w| w[0].0.level > w[1].0.level));
    assert!(life.iter().all(|(m, _)| !m.suffix && m.stats[0].0.ends_with("to maximum Life")));
    // Boots only.
    assert!(mods.iter().all(|(m, _)| !m.stats[0].0.contains("Movement Speed")));
}

#[test]
fn a_modifier_can_rule_an_item_out() {
    let d = ItemData::get();
    let speed = |base| d.mods_for(d.base(base).unwrap(), Origin::Item).iter().any(|(m, _)| m.group == "MovementVelocity");
    assert!(speed("Rawhide Boots"));
    assert!(!speed("Sapphire Ring"));
}

#[test]
fn every_kind_of_item_has_modifiers() {
    let d = ItemData::get();
    for b in d.bases.iter().filter(|b| !b.special) {
        let origin = match b.kind.as_str() {
            "Jewel" => Origin::Jewel,
            "Flask" => Origin::Flask,
            "Charm" => Origin::Charm,
            // No modifiers of their own.
            "Fishing Rod" | "Prospero's Coin" | "Transcendent Limb" => continue,
            _ => Origin::Item,
        };
        assert!(!d.mods_for(b, origin).is_empty(), "{} ({})", b.name, b.kind);
    }
}

#[test]
fn essences_and_runes_are_complete() {
    let d = ItemData::get();
    let mut unknown = vec![];
    for e in &d.essences {
        // Path of Building does not say what this one does.
        assert!(!e.mods.is_empty() || e.name == "Essence of the Abyss", "{}", e.name);
        unknown.extend(e.mods.keys().filter(|m| d.modifier(m).is_none()).map(|m| (e.name.as_str(), m.as_str())));
    }
    // Nor what this one adds.
    unknown.retain(|u| *u != ("Essence of Delirium", "EssenceGrantedPassive"));
    assert_eq!(unknown, []);
    assert!(d.runes.iter().all(|r| !r.effects.is_empty() && r.effects.iter().all(|e| !e.items.is_empty() && !(e.stats.is_empty() && e.bonded.is_empty()))));
    assert!(d.mods.iter().all(|m| !m.stats.is_empty() && m.stats.iter().all(|s| s.1 > 0)));
}

#[test]
fn every_support_lists_its_versions() {
    let d = GameData::get();
    let gems: Vec<serde_json::Value> = serde_json::from_str(include_str!("../data/gems.json")).unwrap();
    for name in gems.iter().filter(|g| g["k"] == "support").map(|g| g["n"].as_str().unwrap()) {
        let v = d.versions(name);
        assert!(v.iter().any(|v| v.name == name), "{name} is one of its own versions");
        assert!(v.is_sorted_by_key(|v| v.tier) && v.iter().all(|v| family(&v.name) == family(name) && rank(&v.name) <= rank(name)), "{name}: {v:?}");
    }
}

#[test]
fn a_skill_gem_can_have_the_highest_level_its_owner_can_use() {
    let d = GameData::get();
    for (level, gem) in [(0, 1), (1, 1), (2, 1), (3, 2), (28, 8), (30, 8), (31, 9), (89, 19), (90, 20), (100, 20)] {
        assert_eq!(d.gem_level(level), gem, "character level {level}");
    }
}

#[test]
fn what_is_said_to_be_missing_is_missing() {
    let d = GameData::get();
    let said = |what: &str| d.source.missing.iter().any(|m| m.contains(what));
    let rolls = ItemData::get().mods_for(ItemData::get().base("Sapphire Ring").unwrap(), Origin::Item);
    let old = rolls.iter().any(|(m, _)| m.stats[0].0.ends_with("increased Fire Damage") && m.stats[0].0.contains("(8-12)"));
    let gems = d.gem("Toxic Residue").is_none() && d.gem("Scattered Fragments").is_none();
    assert_eq!((said("damage rolls"), said("Toxic Residue")), (old, gems), "correct \"missing\" in core/data/source.json");
}

/// The off-hand slot, the crafting help and the search text go by these names, and Path of Building has changed its own.
#[test]
fn shields_and_quarterstaves_have_the_names_the_app_goes_by() {
    let items = ItemData::get();
    for (name, kind, sub) in [
        ("Leather Buckler", "Shield", "Evasion"),
        ("Mosaic Targe", "Shield", "Armour/Evasion"),
        ("Blazon Crest Shield", "Shield", "Armour/Energy Shield"),
        ("Painted Tower Shield", "Shield", "Armour"),
        ("Warding Quarterstaff", "Staff", "Warstaff"),
    ] {
        let b = items.base(name).unwrap();
        assert_eq!((b.kind.as_str(), b.sub_kind.as_str()), (kind, sub), "{name}");
    }
}

#[test]
fn a_gem_names_every_weapon_it_works_with() {
    let needs = |name: &str| GameData::get().gem(name).unwrap().needs();
    for name in ["Parry", "Shield Throw"] {
        assert_eq!(needs(name).as_deref(), Some("a buckler or targe"));
    }
    assert_eq!(needs("Spark"), None);
    let mut all: Vec<_> = GameData::get().gems().filter_map(|g| Some((g.weapon.as_str(), g.needs()?))).collect();
    all.sort_unstable();
    all.dedup();
    let all: Vec<String> = all.into_iter().map(|(from, to)| format!("{from}: {to}")).collect();
    // A new one here is right if it reads well.
    let expected = [
        "Any Martial Weapon: any martial weapon",
        "Any Martial Weapon, Unarmed: any martial weapon or bare hands",
        "Any Melee Martial Weapon: any melee martial weapon",
        "Any Melee Martial Weapon or Unarmed: any melee martial weapon or bare hands",
        "Any Shield: any shield",
        "Any non-Talisman Martial Weapon: any non-talisman martial weapon",
        "Any non-Talisman Melee Martial Weapon: any non-talisman melee martial weapon",
        "Armoured Shield: an armoured shield",
        "Bow: a bow",
        "Buckler, Targe: a buckler or targe",
        "Crossbow: a crossbow",
        "Dagger: a dagger",
        "Dagger & Parrying Shield, Dual Daggers: a dagger and parrying shield or two daggers",
        "Dual Swords: two swords",
        "Dual Swords, Two Hand Sword: two swords or a two-handed sword",
        "One Hand Mace: a one-handed mace",
        "One Hand Mace, Two Hand Mace: a mace",
        "One Hand Sword: a one-handed sword",
        "One Hand Sword, Two Hand Sword: a sword",
        "Quarterstaff: a quarterstaff",
        "Spear: a spear",
        "Spear, Bow: a spear or bow",
        "Spear, Bow, Crossbow: a spear, bow or crossbow",
        "Talisman: a talisman",
        "The Unborn Lich: The Unborn Lich",
        "Two Hand Mace: a two-handed mace",
        "Two Hand Sword: a two-handed sword",
        "Unarmed: bare hands",
    ];
    assert_eq!(all, expected);
}
