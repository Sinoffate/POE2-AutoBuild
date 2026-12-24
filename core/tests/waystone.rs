//! Which modifiers of a copied waystone are dangerous for a build.

use autobuild_core::build::Build;
use autobuild_core::pob::read_export;
use autobuild_core::rotation::{Choice, Fight, From, Plan};
use autobuild_core::tracker::{Saved, Tracker};
use autobuild_core::waystone::{Defences, Waystone, Waystones, Whose};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

fn text(mods: &str) -> String {
    format!(
        "Item Class: Waystones\r\nRarity: Rare\r\nGrim Passage\r\nWaystone (Tier 14)\r\n--------\r\nMonster Level: 78\r\nRevives Available: 2 (augmented)\r\nItem Rarity: +52% (augmented)\r\nWaystone Drop Chance: +95% (augmented)\r\n--------\r\nItem Level: 82\r\n--------\r\n{}\r\n--------\r\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\r\n--------\r\nCorrupted\r\n",
        mods.replace('\n', "\r\n")
    )
}
/// A build at level 90 with everything in order: resistances at 75% and some to spare, and mostly life.
fn build(change: &[(&str, f64)]) -> Defences {
    let mut stats: HashMap<String, f64> = [("Life", 2500.0), ("EnergyShield", 100.0), ("Armour", 900.0), ("Evasion", 900.0), ("ChaosResist", 30.0), ("ChaosResistOverCap", 0.0)].map(|(k, v)| (k.to_owned(), v)).into();
    for e in ["Fire", "Cold", "Lightning"] {
        stats.extend([(format!("{e}Resist"), 75.0), (format!("{e}ResistOverCap"), 12.0)]);
    }
    stats.extend(change.iter().map(|(k, v)| ((*k).to_owned(), *v)));
    Defences::new(90, &stats).unwrap()
}
fn check(mods: &str, d: &Defences) -> Waystone {
    Waystone::check(&text(mods), Some((d, Whose::Build))).unwrap()
}
/// The reasons for a single modifier. None when the app is not sure about it.
fn why(line: &str, change: &[(&str, f64)]) -> Option<Vec<String>> {
    let mut w = check(line, &build(change));
    assert!(w.unknown.is_empty(), "{line}");
    if w.unsure.is_empty() { Some(w.dangers.pop().map(|d| d.1).unwrap_or_default()) } else { None }
}
fn one(why: Option<Vec<String>>) -> String {
    why.unwrap().join(" + ")
}

#[test]
fn a_waystone_without_dangers_says_so() {
    let w = check("23% more Monster Life\nMonsters are Armoured\nMonsters deal 17% of Damage as Extra Fire", &build(&[]));
    assert_eq!((w.name.as_str(), w.mods), ("Waystone (Tier 14)", 3));
    assert!(w.dangers.is_empty() && w.unsure.is_empty() && w.unknown.is_empty());
    assert_eq!(w.title(), "No danger that your build shows");
}

#[test]
fn a_dangerous_waystone_names_the_modifier_and_the_reason() {
    // As with Ctrl+Alt+C, which adds the ranges and the names of the modifiers.
    let mods =
        "{ Prefix Modifier \"Profane\" (Tier: 1) }\nMonsters deal 17(15-19)% of Damage as Extra Fire\n{ Suffix Modifier \"of Fatigue\" (Tier: 1) }\nPlayers have 27(30-25)% less Cooldown Recovery Rate — Unscalable Value";
    let w = check(mods, &build(&[("FireResist", 42.4), ("FireResistOverCap", 0.0)]));
    assert_eq!(w.dangers, [("Monsters deal 17% of Damage as Extra Fire".to_owned(), vec!["Fire resistance is 42%".to_owned()])]);
    assert_eq!(w.unsure, ["Players have 27% less Cooldown Recovery Rate"]);
    assert_eq!((w.mods, w.title().as_str()), (2, "1 modifier is dangerous for you"));
    assert!(w.basis().contains("finished build at level 90"));
}

#[test]
fn a_modifier_that_is_not_in_the_list_is_named() {
    let w = check("Monsters throw 3 Snowballs\nMonsters are Evasive", &build(&[]));
    assert_eq!((w.unknown.as_slice(), w.dangers.len()), (["Monsters throw 3 Snowballs".to_owned()].as_slice(), 0));
    assert_eq!(w.title(), "No danger found, but not all of it is known");
}

#[test]
fn each_reason_comes_from_the_numbers_of_the_build() {
    let none = Some(vec![]);
    let pen = "Monster Damage Penetrates 7% Elemental Resistances";
    assert_eq!(why(pen, &[]), none);
    assert_eq!(one(why(pen, &[("ColdResist", 60.0), ("LightningResist", -5.0)])), "Cold resistance is 60% + Lightning resistance is -5%");

    let chaos = "Monsters deal 12% of Damage as Extra Chaos";
    assert_eq!(why(chaos, &[]), none);
    assert_eq!(one(why(chaos, &[("ChaosResist", -20.0)])), "Chaos resistance is -20%");
    assert!(one(why(chaos, &[("EnergyShield", 4000.0)])).starts_with("Chaos damage takes twice as much from energy shield"));
    // With Chaos Inoculation.
    let immune = [("Life", 1.0), ("EnergyShield", 6000.0), ("ChaosResist", -60.0)];
    let (poison, bleeding) = ("Monsters have 30% chance to Poison on Hit", "Monsters have 18% chance to inflict Bleeding on Hit");
    assert_eq!([chaos, poison, bleeding].map(|m| why(m, &immune)), [none.clone(), none.clone(), none.clone()]);
    assert_eq!(why(bleeding, &[]), None);

    let less = "-5% maximum Player Resistances";
    assert_eq!(one(why(less, &[])), "You take up to 20% more damage from fire, cold and lightning");
    assert_eq!(one(why(less, &[("FireResist", 40.0), ("FireResistOverCap", 0.0), ("ColdResist", 80.0)])), "You take up to 25% more damage from cold and lightning");
    let weakness = "Players are periodically Cursed with Elemental Weakness";
    assert_eq!(why(weakness, &[]), none);
    assert_eq!(one(why(weakness, &[("ColdResistOverCap", 0.0)])), "You have no cold resistance to spare");

    let (armour, accuracy) = ("Monsters Break Armour equal to 36% of Physical Damage dealt", "Monsters have 15% increased Accuracy Rating");
    assert_eq!((why(armour, &[]), why(accuracy, &[])), (none.clone(), none));
    assert_eq!(one(why(armour, &[("Armour", 9000.0)])), "Armour is your main defence");
    assert_eq!(one(why(accuracy, &[("Evasion", 9000.0)])), "Evasion is your main defence");
}

#[test]
fn nothing_is_said_about_numbers_that_are_not_known() {
    let mods = "Monsters deal 17% of Damage as Extra Fire\nMonsters are Evasive";
    let mut low = build(&[]);
    low.level = 40;
    for d in [None, Some((&low, Whose::Build))] {
        let w = Waystone::check(&text(mods), d).unwrap();
        assert_eq!((w.whose.is_none(), w.unsure.len(), w.dangers.len()), (true, 1, 0));
        assert_eq!(w.title(), "Not checked against your build");
        assert!(w.basis().contains("does not know your resistances"));
    }
    assert_eq!(Defences::new(90, &HashMap::from([("Life".to_owned(), 2000.0)])), None);
    // A shared build can say anything.
    let odd = build(&[("FireResist", 1e300), ("ColdResist", f64::NAN), ("Life", -5.0)]);
    assert_eq!((odd.resist[0], odd.resist[1], odd.life), (None, None, None));
    assert_eq!(check(mods, &odd).unsure.len(), 1);
}

#[test]
fn only_a_waystone_is_read() {
    let plain = "Item Class: Waystones\nRarity: Normal\nWaystone (Tier 1)\n--------\nMonster Level: 65\n--------\nItem Level: 65\n--------\nCan be used in a Map Device, allowing you to enter a Map. Waystones can only be used once.\n";
    assert_eq!(Waystone::check(plain, None).unwrap().title(), "It has no modifiers");
    let magic = plain.replace("Normal\nWaystone (Tier 1)", "Magic\nEnduring Waystone (Tier 1) of Evasion");
    assert_eq!(Waystone::check(&magic, None).unwrap().name, "Enduring Waystone (Tier 1) of Evasion");
    assert_eq!(Waystone::check(&format!("{plain}--------\nUnidentified\n"), None).unwrap().title(), "Identify it first");
    for other in ["", "Item Class: Waystones", "Item Class: Boots\nRarity: Rare\nStorm Trail\nWaystone (Tier 1)", "a password", &plain.replace("Item Class", "x")] {
        assert_eq!(Waystone::check(other, None), None, "{other}");
    }
    assert_eq!(Waystone::check(&format!("{plain}{}", "x".repeat(9000)), None), None);
}

#[test]
fn every_modifier_in_the_list_is_found_once() {
    let data = Waystones::get();
    let all: HashSet<&str> = data.mods.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(all.len(), data.mods.len());
    assert!(!data.patch.is_empty() && !data.checked.is_empty() && !data.sources.is_empty() && !data.unverified.is_empty());
    for m in &data.mods {
        let line = m.text.replace('#', "3");
        assert!(check(&line, &build(&[])).unknown.is_empty(), "{line}");
    }
    // The game leaves out the ending for one of something, and breaks a long line.
    let w = check("Rare Monsters have 1 additional Modifier\nPlayers are Marked for Death for 10 seconds\nafter killing a Rare or Unique monster\nArea contains 1 additional Abyss", &build(&[]));
    assert_eq!((w.unsure.len(), w.unknown.len(), w.mods), (2, 0, 3), "{w:?}");
}

#[test]
fn a_shared_build_brings_its_numbers_along() {
    let route: Vec<String> = Build::sample().route.keys().map(u32::to_string).collect();
    let xml = format!(
        r#"<PathOfBuilding2><Build level="91" className="Shadow" ascendClassName="None"><PlayerStat stat="FireResist" value="61"/><PlayerStat stat="Life" value="2100"/></Build><Tree activeSpec="1"><Spec nodes="{}"/></Tree><Skills><SkillSet id="1"><Skill><Gem nameSpec="Spark"/></Skill></SkillSet></Skills></PathOfBuilding2>"#,
        route.join(",")
    );
    let t = Tracker::new(Saved::default());
    let new = Build { id: "one".into(), url: Some("https://pobb.in/abcdefgh".into()), ..Build::from_export(read_export(&xml).unwrap(), t.data).unwrap() };
    let d = new.defences.clone().unwrap();
    assert_eq!((d.level, d.resist[0], d.life, d.armour), (91, Some(61.0), Some(2100.0), None));
    // One that was followed before the app read them gets them from the list.
    let mut t = Tracker::new(Saved::default());
    t.add(Build { defences: None, ..new.clone() });
    assert!(t.add_sets(std::slice::from_ref(&new)));
    assert_eq!(t.build().defences, Some(d));
    assert!(!t.add_sets(&[new]), "nothing new the second time");
}

#[test]
fn a_build_followed_before_the_app_read_fights_gets_its_own() {
    let route: Vec<String> = Build::sample().route.keys().map(u32::to_string).collect();
    let xml = format!(
        r#"<PathOfBuilding2><Build level="91" className="Shadow" ascendClassName="None"/><Tree activeSpec="1"><Spec nodes="{}"/></Tree><Skills><SkillSet id="1"><Skill enabled="true" includeInFullDPS="true"><Gem nameSpec="Spark" enabled="true"/></Skill></SkillSet></Skills><Config activeConfigSet="1"><ConfigSet id="1"><Input name="conditionEnemyShocked" boolean="true"/></ConfigSet></Config></PathOfBuilding2>"#,
        route.join(",")
    );
    let mut t = Tracker::new(Saved::default());
    let new = Build { id: "one".into(), url: Some("https://pobb.in/abcdefgh".into()), ..Build::from_export(read_export(&xml).unwrap(), t.data).unwrap() };
    let plan = |b: &Build| Plan::new(b, 91, &Choice::default());
    assert!(plan(&new).from == From::Full && plan(&new).conditions.contains_key("conditionEnemyShocked"), "{:?}", plan(&new));
    t.add(Build { fight: None, ..new.clone() });
    assert!(plan(t.build()).from == From::Save && plan(t.build()).conditions.is_empty());
    assert!(t.add_sets(std::slice::from_ref(&new)));
    assert_eq!(plan(t.build()), plan(&new));
    assert_eq!(t.saved.builds[0].fight, new.fight, "it is saved with the build");
    assert!(!t.add_sets(std::slice::from_ref(&new)), "nothing new the second time");
    // What a build already has stays.
    let other = Build { fight: Some(Fight::default()), ..new };
    assert!(!t.add_sets(&[other]) && plan(t.build()).from == From::Full);
}

#[test]
fn a_check_is_quick() {
    let (t, d) = (text("Monsters deal 17% of Damage as Extra Fire\nMonsters throw 3 Snowballs\n23% more Monster Life"), build(&[]));
    Waystone::check(&t, None);
    let start = Instant::now();
    (0..100).for_each(|_| drop(Waystone::check(&t, Some((&d, Whose::Build)))));
    assert!(start.elapsed().as_millis() < 1000, "{:?}", start.elapsed());
}
