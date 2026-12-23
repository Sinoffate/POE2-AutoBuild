//! Checks the texts for the game's search box against item text written the way the game shows it. The game itself was not used.

use autobuild_core::build::Build;
use autobuild_core::items::{ItemData, Origin};
use autobuild_core::pob::Item;
use autobuild_core::search_text::{LIMIT, Place, SearchText, build, slot};
use autobuild_core::tracker::{Saved, Tracker, gem_key};
use regex::{Regex, RegexBuilder};

/// The search box: it highlights an item when every quoted text is on one of its lines.
struct SearchBox(Vec<Regex>);
impl SearchBox {
    fn new(text: &str) -> Self {
        assert!(!text.is_empty() && text.matches('"').count().is_multiple_of(2), "{text}");
        SearchBox(text.split('"').filter(|t| !t.trim().is_empty()).map(|t| RegexBuilder::new(t).case_insensitive(true).build().unwrap()).collect())
    }
    fn lights(&self, item: &str) -> bool {
        self.0.iter().all(|r| r.is_match(item))
    }
}
fn lights(text: &str, item: &str) -> bool {
    SearchBox::new(text).lights(item)
}
fn at(level: u8, b: Build) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.add(b);
    t.browse = Some(level);
    t.refresh();
    t
}
fn item(slot: &str, base: &str, implicits: usize, mods: &[&str]) -> Item {
    Item { slot: slot.into(), name: "Sorrow Nail".into(), base: base.into(), mods: mods.iter().map(|m| m.to_string()).collect(), implicits, ..Default::default() }
}
fn with(items: Vec<Item>) -> Build {
    Build { id: "own-test".into(), items, guide: None, ..Build::sample() }
}
fn short(s: &SearchText) {
    assert!(s.text.chars().count() <= LIMIT, "{} {}", s.text.chars().count(), s.text);
}

#[test]
fn a_slot_finds_its_kind_with_a_wanted_stat() {
    let s = slot(&item("Boots", "Bound Boots", 0, &["30% increased Movement Speed", "+30% to Fire Resistance", "+30% to Cold Resistance"]), 60);
    short(&s);
    for yes in ["Bound Boots\n10% increased Movement Speed", "Doom Track\nBronze Greaves\n+12% to Cold Resistance", "Flax Sandals\n+5% to all Elemental Resistances"] {
        assert!(lights(&s.text, yes), "{} {yes}", s.text);
    }
    for no in ["Bound Boots\n+12 to Strength", "Sapphire Ring\n+12% to Cold Resistance", "Bound Boots\n+12% to Chaos Resistance", "Bronze Greaves\n+12% to Lightning Resistance"] {
        assert!(!lights(&s.text, no), "{} {no}", s.text);
    }
}

#[test]
fn a_weapons_own_damage_is_found_and_other_damage_is_not() {
    let s = slot(&item("Weapon 1", "Simple Dagger", 0, &["Adds 15 to 26 Physical Damage", "+3 to Level of all Projectile Skills"]), 100);
    assert!(lights(&s.text, "Simple Dagger\nPhysical Damage: 4-9\nAdds 1 to 3 Physical Damage"), "{}", s.text);
    assert!(lights(&s.text, "Simple Dagger\n+1 to Level of all Projectile Skills"));
    assert!(!lights(&s.text, "Simple Dagger\nPhysical Damage: 4-9\nAdds 1 to 3 Fire Damage\n12% increased Physical Damage"), "{}", s.text);
}

/// Every slot of the sample, at several levels: each stat it names is found, and no other modifier is.
#[test]
fn only_wanted_stats_are_found() {
    let modifiers: Vec<&str> = ItemData::get().mods.iter().filter(|m| m.origin == Origin::Item).flat_map(|m| m.stats.iter().map(|s| s.0.as_str())).collect();
    let numbers = Regex::new(r"[+-]?(\([\d.]+-[\d.]+\)|[\d.]+)%? ").unwrap();
    for i in Build::sample().items.iter().filter(|i| !i.unique) {
        for level in [1, 100] {
            let s = slot(i, level);
            short(&s);
            assert!(!s.finds.is_empty(), "{}", i.slot);
            let stats = s.text.rsplit('"').nth(1).unwrap();
            let alone = SearchBox::new(stats);
            // The line as the list of finds says it, without its numbers.
            let said = |line: &str| {
                let line = numbers.replace_all(line, "#").to_lowercase().replace("#to #", "#");
                s.finds.iter().map(|f| f.to_lowercase()).any(|f| match f.strip_prefix("adds ") {
                    Some(damage) => line.contains(&format!("adds #{damage}")),
                    None => line.contains(&format!("#{f}")) || line.contains(&format!("#to {f}")),
                })
            };
            for m in &modifiers {
                assert_eq!(alone.lights(&m.replace(['(', ')'], "")), said(m), "{} {stats} {m}", i.slot);
            }
        }
    }
}

/// A slot's names must be for that slot, for every kind of item and level.
#[test]
fn names_of_other_kinds_are_not_found() {
    let bases: Vec<_> = ItemData::get().bases.iter().filter(|b| !b.special).collect();
    for (kind, stat) in [
        ("Boots", "+30% to Fire Resistance"),
        ("Ring", "+30% to Fire Resistance"),
        ("Belt", "+30% to Fire Resistance"),
        ("Amulet", "+50 to Spirit"),
        ("Bow", "20% increased Attack Speed"),
        ("Helmet", "+30% to Fire Resistance"),
    ] {
        let base = bases.iter().find(|b| b.kind == kind).unwrap();
        for level in [5, 100] {
            let s = slot(&item(kind, &base.name, 0, &[stat]), level);
            short(&s);
            if s.left_out.iter().any(|l| l.0 == "The kind of item") {
                continue;
            }
            let search = SearchBox::new(&s.text);
            // "Ring" alone is the base of a few uniques.
            for b in bases.iter().filter(|b| b.level <= level && b.name != kind) {
                assert_eq!(search.lights(&format!("{}\n{stat}", b.name)), b.kind == kind, "{kind} {level} {} {}", b.name, s.text);
            }
        }
    }
}

#[test]
fn a_long_list_is_cut_by_what_matters_least() {
    let t = at(100, Build::sample());
    let stats: Vec<String> = ItemData::get().mods.iter().filter(|m| m.origin == Origin::Item).flat_map(|m| m.stats.iter().map(|s| s.0.clone())).collect();
    let items = stats.chunks(20).enumerate().map(|(i, c)| item(&format!("Ring {i}"), "Sapphire Ring", 0, &c.iter().map(String::as_str).collect::<Vec<_>>())).collect();
    for place in [Place::Vendor, Place::Stash] {
        short(&build(&t, place));
    }
    let s = build(&at(100, with(items)), Place::Stash);
    short(&s);
    assert!(s.text.chars().count() > LIMIT - 30, "{}", s.text);
    assert_eq!(s.finds[0], "Increased Movement Speed");
    assert!(s.left_out.iter().any(|l| l.1 == "no room"));
    // What was left out is not claimed, and what is claimed is not left out.
    assert!(s.left_out.iter().all(|l| !s.finds.contains(&l.0)));
}

#[test]
fn the_uncut_gem_has_to_be_high_enough() {
    let mut t = at(45, Build::sample());
    // Go through the skills as a player does, one after another.
    for row in t.build().gems.clone() {
        let s = build(&t, Place::Vendor);
        short(&s);
        let search = SearchBox::new(&s.text);
        for (word, kind) in [("Uncut Skill Gem", "skill"), ("Uncut Spirit Gem", "spirit"), ("Uncut Support Gem", "support")] {
            let need = s.finds.iter().find_map(|f| f.strip_prefix(word)?.strip_prefix(" (Level ")?.split(')').next()?.parse::<u8>().ok());
            for l in 1..=20 {
                assert_eq!(search.lights(&format!("{word} (Level {l})")), need.is_some_and(|n| l >= n), "{kind} {l} {need:?} {}", s.text);
            }
        }
        t.tick(&gem_key(&row.skill, None), Some(true));
    }
}

#[test]
fn bases_uniques_and_runes_wait_for_their_level_and_place() {
    let unique = Item { unique: true, name: "Belmund's Bane".into(), ..item("Weapon 1", "Winged Dagger", 0, &[]) };
    // The first line comes with the base, and the second from a rune.
    let boots = item("Boots", "Bound Boots", 1, &["+12% to Fire Resistance", "30% increased Movement Speed"]);
    let t = |level| at(level, with(vec![unique.clone(), boots.clone()]));
    let (vendor, stash) = (build(&t(100), Place::Vendor), build(&t(100), Place::Stash));
    assert!(!lights(&vendor.text, "Belmund's Bane\nWinged Dagger") && lights(&stash.text, "Belmund's Bane\nWinged Dagger"), "{stash:?}");
    let rune = ItemData::get().runes.iter().find(|r| r.effects.iter().any(|e| e.items.iter().any(|i| i == "armour") && e.stats.iter().any(|s| s.0.ends_with("to Fire Resistance")))).unwrap();
    assert!(lights(&stash.text, &rune.name) && !lights(&vendor.text, &rune.name), "{} {stash:?}", rune.name);
    assert!(lights(&vendor.text, "Bound Boots"), "{vendor:?}");
    let early = build(&t(1), Place::Stash);
    assert!(!lights(&early.text, "Belmund's Bane") && early.left_out.contains(&("Belmund's Bane".into(), "above your level")), "{early:?}");
}

#[test]
fn a_build_that_lists_nothing_gives_no_text() {
    let mut b = with(vec![]);
    b.gems.clear();
    assert_eq!(build(&at(50, b), Place::Stash), SearchText::default());
    let odd = slot(&item("Weapon 1", "No Such Base", 0, &["Something new"]), 50);
    assert_eq!(odd.text, "");
}

#[test]
fn a_flask_or_charm_is_found_by_its_base() {
    for (slot_name, base, other) in [("Life flask", "Ultimate Life Flask", "Ultimate Mana Flask"), ("Charm 1", "Thawing Charm", "Dousing Charm")] {
        let s = slot(&item(slot_name, base, 0, &["20% increased Charges"]), 90);
        assert!(lights(&s.text, &format!("Bountiful {base}\n14% increased Charges")), "{}", s.text);
        assert!(!lights(&s.text, other), "{}", s.text);
    }
}

#[test]
fn flasks_leave_the_room_in_the_builds_text_to_gear() {
    let gear = item("Boots", "Bound Boots", 0, &["30% increased Movement Speed"]);
    let flask = item("Flask 1", "Ultimate Life Flask", 0, &["20% increased Charges"]);
    for place in [Place::Vendor, Place::Stash] {
        assert_eq!(build(&at(90, with(vec![gear.clone(), flask.clone()])), place), build(&at(90, with(vec![gear.clone()])), place));
    }
}
