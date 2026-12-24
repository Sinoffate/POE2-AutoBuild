//! What tooltips say, read from the file that `tools/data` writes.

use autobuild_core::tips::{GemTip, gem, unique};

fn part<'a>(tip: &'a GemTip, title: &str) -> &'a [String] {
    &tip.parts.iter().find(|p| p.title == title).unwrap_or_else(|| panic!("no part {title} in {tip:?}")).lines
}
fn has(lines: &[String], line: &str) {
    assert!(lines.iter().any(|l| l == line), "{line} is not in {lines:?}");
}

/// Compared with poe2db.tw on Dec 24 2026, for patch 1.0.
#[test]
fn a_gem_says_what_it_does_at_its_level() {
    let (low, high) = (gem("Ice Nova", 1).unwrap(), gem("Ice Nova", 20).unwrap());
    has(part(&low, ""), "Cost: 7 Mana");
    has(part(&low, ""), "Deals 6 to 8 Cold Damage");
    has(part(&high, ""), "Cost: 74 Mana");
    has(part(&high, ""), "Deals 131 to 196 Cold Damage");

    let spark = gem("Spark", 20).unwrap();
    has(part(&spark, "Base"), "Deals 11 to 216 Lightning Damage");
    has(part(&spark, "Cold-Infused"), "Deals 207 to 310 Cold Damage");
    assert_eq!(spark.quality, ["30% increased Projectile Speed"]);
}

#[test]
fn a_level_past_the_last_one_counts_as_the_last() {
    assert_eq!(gem("Ice Nova", 0), gem("Ice Nova", 1));
    assert_eq!(gem("Ice Nova", 200), gem("Ice Nova", 40));
    assert_ne!(gem("Ice Nova", 39), gem("Ice Nova", 40));
}

#[test]
fn a_unique_says_what_it_can_roll() {
    let belt = unique("Headhunter", "Heavy Belt").unwrap();
    has(&belt.implicit, "Has (1-3) Charm Slot");
    has(&belt.lines, "+(40-60) to maximum Life");
    let amulet = unique("Xoph's Blood", "Amber Amulet").unwrap();
    has(&amulet.lines, "+(50-100)% to Fire Resistance");
    assert!(amulet.implicit.iter().chain(&amulet.lines).all(|l| !l.starts_with("Requires")));
}

#[test]
fn an_unknown_name_has_no_tooltip() {
    for name in ["", "Ice", "ice nova", "\"", "Headhunter"] {
        assert_eq!(gem(name, 1), None, "{name}");
    }
    assert_eq!(unique("Ice Nova", ""), None);
}

/// All of them have a row that can be read. Path of Building says nothing about the ones in `nothing`.
#[test]
fn every_gem_and_every_unique_has_a_tooltip() {
    let names = |list: &serde_json::Value| -> Vec<(String, String)> {
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
        list.as_array().unwrap().iter().map(|v| (text(&v["n"]), text(&v["b"]))).collect()
    };
    let gems = names(&serde_json::from_str(include_str!("../data/gems.json")).unwrap());
    assert!(gems.len() > 1000);
    for (name, _) in gems {
        let nothing = [("Daze", 1), ("Daze", 20), ("Daze", 40), ("Wild Protector", 1)];
        for level in [1, 20, 40] {
            let tip = gem(&name, level).unwrap_or_else(|| panic!("{name}"));
            assert!(!tip.parts.is_empty() || nothing.contains(&(&name, level)), "{name} at level {level}");
            assert!(tip.parts.iter().flat_map(|p| &p.lines).chain(&tip.quality).all(|l| !l.contains(['#', '{'])), "{tip:?}");
        }
    }
    let market: serde_json::Value = serde_json::from_str(include_str!("../data/market.json")).unwrap();
    for (name, base) in names(&market["uniques"]) {
        assert_eq!(unique(&name, &base).unwrap_or_else(|| panic!("{name}")).base, base, "{name}");
    }
}
