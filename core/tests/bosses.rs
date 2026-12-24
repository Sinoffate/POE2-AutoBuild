//! The boss advice, and the steps that show it.

use autobuild_core::bosses::Bosses;
use autobuild_core::data::GameData;
use autobuild_core::log::Event;
use autobuild_core::tracker::{Saved, Step, Tracker};
use std::collections::HashSet;

fn standing(level: u8, id: &str, zone: u8) -> Tracker {
    let at = |m: u32| format!("2026/12/20 10:{m:02}:00");
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(vec![Event::Level { at: at(10), name: "Tester".into(), class: "Shadow".into(), level }, Event::Area { at: at(11), level: zone, id: id.into(), seed: None }]);
    t
}
fn step<'a>(t: &'a Tracker, title: &str) -> Option<&'a Step> {
    t.steps.iter().find(|s| s.title.starts_with(title))
}

#[test]
fn the_advice_was_checked_for_the_patch_of_the_game_data() {
    assert_eq!(Bosses::get().patch, GameData::get().source.patch, "check core/data/bosses.json by hand for the new patch, then change its patch and day");
}

#[test]
fn every_boss_is_complete_and_short_enough_for_the_overlay() {
    let areas: Vec<serde_json::Value> = serde_json::from_str(include_str!("../data/areas.json")).unwrap();
    let areas: HashSet<&str> = areas.iter().map(|a| a["id"].as_str().unwrap()).collect();
    let all = &Bosses::get().bosses;
    assert_eq!(all.iter().map(|b| b.act()).collect::<HashSet<_>>(), (1..=6).collect());
    for b in all {
        assert!(areas.contains(b.area.as_str()) && b.before.iter().all(|z| areas.contains(z.as_str())), "{}", b.name);
        let known = ["physical", "fire", "cold", "lightning", "chaos"];
        assert!(!b.damage.is_empty() && b.damage.iter().all(|d| known.contains(&d.as_str())), "{}", b.name);
        assert!(b.resist.iter().all(|r| b.damage.contains(r)), "{}", b.name);
        let sites: HashSet<&str> = b.sources.iter().map(|s| s.split('/').nth(2).unwrap()).collect();
        assert!(sites.len() >= 2, "{} needs two sources", b.name);
        assert!(!b.avoid.is_empty() && b.avoid.iter().all(|a| a.ends_with('.')), "{}", b.name);
        let text = format!("{} {}", b.damage_line(|_| Some(0.0)), b.avoid.join(" "));
        assert!(text.len() < 300, "{}: {}", b.name, text.len());
    }
}

#[test]
fn the_line_goes_by_the_characters_own_resistances() {
    let b = Bosses::get().of("G5_16").unwrap();
    assert_eq!(b.damage_line(|_| None), "Deals physical, fire and lightning damage. Raise your fire and lightning resistance.");
    assert_eq!(b.damage_line(|r| Some(if r == "Fire" { 40.0 } else { 75.0 })), "Deals physical, fire and lightning damage. Raise your fire and lightning resistance. You had 40% fire at your last import.");
    assert_eq!(b.damage_line(|_| Some(75.0)), "Deals physical, fire and lightning damage. Your fire and lightning resistance was full at your last import.");
    assert!(Bosses::get().of("G6_5").unwrap().damage_line(|_| Some(0.0)).contains("do not help"));
}

#[test]
fn a_boss_is_announced_one_zone_early_and_in_its_own_zone() {
    let t = standing(31, "G2_11", 30);
    let s = step(&t, "Boss in the next zone: Jamanra, the Abomination").expect("a step");
    assert!(s.detail.contains("lightning") && s.detail.contains("pillars"), "{s:?}");
    assert_ne!(t.steps[0].title, s.title, "it is not the first thing to do yet");
    assert!(step(&t, "Boss here").is_none());

    let t = standing(31, "G2_12", 31);
    assert!(step(&t, "Boss here: Jamanra, the Abomination").is_some());
    assert!(step(&t, "Boss in").is_none());
    assert!(step(&standing(31, "G2_1", 16), "Boss").is_none());
}

#[test]
fn a_reward_comes_before_the_boss_of_the_same_zone() {
    let t = standing(15, "G1_15", 15);
    let place = |title: &str| t.steps.iter().position(|s| s.title.starts_with(title)).unwrap();
    assert!(place("Here in Ogham Manor") < place("Boss here: Count Geonor"));
}

#[test]
fn someone_far_above_the_zone_does_not_need_the_advice() {
    assert!(step(&standing(60, "G1_15", 15), "Boss").is_none());
}
