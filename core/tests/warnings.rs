//! The steps that warn about a zone's level and about missing attributes.

use autobuild_core::data::GameData;
use autobuild_core::gear::Gear;
use autobuild_core::log::Event;
use autobuild_core::pob::{Import, Item};
use autobuild_core::tracker::{Modes, Saved, Step, Tracker, gem_key};
use autobuild_core::warnings::{Zone, gem_needs, risky, zone};
use std::collections::HashMap;

fn at(minute: u32) -> String {
    format!("2026/12/20 {:02}:{:02}:00", minute / 60, minute % 60)
}
fn area(m: u32, id: &str, level: u8) -> Event {
    Event::Area { at: at(m), level, id: id.into(), seed: None }
}
/// A Shadow of this level who has just entered a zone.
fn standing(level: u8, id: &str, zone: u8) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(vec![Event::Level { at: at(10), name: "Tester".into(), class: "Shadow".into(), level }, area(11, id, zone)]);
    t
}
fn step<'a>(t: &'a Tracker, title: &str) -> Option<&'a Step> {
    t.steps.iter().find(|s| s.title.contains(title))
}

#[test]
fn only_zones_well_outside_the_safe_range_count() {
    // At level 20 full experience reaches 4 levels each way, and one more is let pass.
    assert_eq!((15..=25).filter_map(|z| zone(20, z)).count(), 0);
    assert_eq!(zone(20, 26), Some(Zone::Above(24)));
    assert_eq!(zone(20, 14), Some(Zone::Below(16)));
    assert_eq!(zone(1, 5), None);
    // Nobody has measured the rule above level 70.
    assert_eq!((zone(70, 60), zone(71, 40)), (Some(Zone::Below(63)), None));
}

#[test]
fn a_zone_far_above_you_is_named_and_goes_away() {
    let mut t = standing(4, "G1_13_1", 12);
    let s = step(&t, "far above your level").expect("a step").clone();
    assert!(s.detail.contains("level 12") && s.detail.contains("you are 4") && s.detail.contains("level 7"), "{s:?}");
    assert_ne!(t.steps[0], s, "it is never the first thing to do");
    assert!(s.tick.is_none());
    t.feed(vec![area(20, "G1_4", 5)]);
    assert!(step(&t, "your level").is_none());
}

#[test]
fn hardcore_warns_about_a_zone_earlier() {
    // Two levels above the character is normal in the campaign, and nothing is said about maps.
    assert_eq!([22, 23, 26].map(|z| risky(20, z)), [None, Some(21), Some(24)]);
    assert_eq!((risky(70, 73), risky(71, 80), risky(255, 255)), (Some(71), None, None));

    let mut t = standing(4, "G1_4", 7);
    assert!(step(&t, "above your level").is_none(), "only hardcore says so");
    t.set_modes(Modes { hardcore: true, solo: false });
    let s = step(&t, "above your level").expect("a step").clone();
    assert!(s.detail.contains("level 7") && s.detail.contains("you are 4") && s.detail.contains("reach level 5"), "{s:?}");
    assert_ne!(t.steps[0], s, "it is never the first thing to do");
    t.feed(vec![Event::Level { at: at(12), name: "Tester".into(), class: "Shadow".into(), level: 5 }]);
    assert!(step(&t, "above your level").is_none(), "it goes away at the level it names");
    // One far above says it once, and a zone far below is still named.
    t.feed(vec![area(20, "G1_13_1", 12)]);
    assert_eq!(t.steps.iter().filter(|s| s.title.contains("your level")).count(), 1);
    t.feed(vec![Event::Level { at: at(21), name: "Tester".into(), class: "Shadow".into(), level: 25 }, area(22, "G1_4", 5)]);
    assert!(step(&t, "far below your level").is_some());
}

#[test]
fn hardcore_names_low_resistances_an_act_earlier() {
    let low = |level: u8, fire: f64, hardcore: bool| {
        let mut t = standing(level, "G3_town", level);
        let stats = HashMap::from([("FireResist".to_owned(), fire), ("ColdResist".to_owned(), 75.0), ("LightningResist".to_owned(), 75.0)]);
        let have = t.build().start(t.data);
        let near = t.data.links(have)[0];
        t.import(Import { class: "Shadow".into(), level, have: [have, near].into(), stats, at: at(12), ..Default::default() });
        t.set_modes(Modes { hardcore, solo: false });
        step(&t, "Raise your resistances").map(|s| s.detail.clone())
    };
    assert_eq!([32, 33, 44, 45].map(|l| low(l, 40.0, false).is_some()), [false, false, false, true]);
    assert_eq!([32, 33, 44, 45].map(|l| low(l, 40.0, true).is_some()), [false, true, true, true]);
    assert!(low(33, 40.0, true).unwrap().contains("Fire 40%"));
    assert!(low(33, 75.0, true).is_none());
}

#[test]
fn a_zone_far_below_you_counts_only_when_nothing_is_left_there() {
    assert!(step(&standing(25, "G1_4", 5), "far below your level").is_some());
    let reward = &GameData::get().rewards[0];
    let mut t = standing(25, &reward.area, reward.level);
    assert!(step(&t, "far below your level").is_none(), "there is still a reward to get here");
    let here: Vec<String> = GameData::get().rewards.iter().filter(|r| r.area == reward.area).map(|r| r.id.clone()).collect();
    here.iter().for_each(|id| t.tick(id, Some(true)));
    assert!(step(&t, "far below your level").is_some());
}

#[test]
fn towns_and_hideouts_have_nothing_to_fight() {
    for id in ["G1_town", "HideoutFelled", "MapHideoutShrine"] {
        assert!(step(&standing(2, id, 15), "your level").is_none(), "{id}");
        assert!(step(&standing(60, id, 15), "your level").is_none(), "{id}");
    }
}

#[test]
fn a_gem_needs_what_the_game_says() {
    let gem = |n: &str| GameData::get().gem(n).unwrap();
    assert_eq!(gem("Ice Nova").attributes, [0, 0, 100]);
    assert_eq!(gem("Whirling Blades").attributes, [0, 50, 50]);
    // Path of Building's "in-game formula", worked out by hand.
    assert_eq!(gem_needs(gem("Ice Nova"), 90), [0, 0, 157]);
    assert_eq!(gem_needs(gem("Whirling Blades"), 41), [0, 41, 41]);
    assert_eq!(gem_needs(gem("Ice Nova"), 1), [0, 0, 0]);
}

/// A Shadow of level 30 with a saved character, whose build's only skill is Whirling Blades and who has no gem yet.
fn saved(stats: &[(&str, f64)], more: impl FnOnce(&mut Tracker, &mut Import)) -> Tracker {
    let mut t = standing(30, "G1_town", 15);
    let mut b = t.build().clone();
    b.id = "own".into();
    b.gems.retain(|g| g.skill == "Whirling Blades");
    b.items.clear();
    assert_eq!(b.gems.len(), 1);
    t.add(b);
    let start = t.build().start(t.data);
    let mut i =
        Import { at: at(5), level: 30, class: "Shadow".into(), have: vec![start, t.data.links(start)[0]], stats: stats.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect::<HashMap<_, _>>(), ..Default::default() };
    more(&mut t, &mut i);
    assert!(t.import(i));
    t
}
const TITLE: &str = "more ";

#[test]
fn the_next_gem_says_which_attributes_are_missing() {
    let t = saved(&[("Str", 10.0), ("Dex", 500.0), ("Int", 7.0)], |_, _| {});
    assert!(step(&t, "Get Whirling Blades").is_some());
    let [_, _, need] = gem_needs(t.data.gem("Whirling Blades").unwrap(), t.data.skill_level("Whirling Blades"));
    let s = step(&t, TITLE).expect("a step");
    assert_eq!(s.title, format!("Get {} more Intelligence", need - 7));
    assert!(s.detail.contains("Whirling Blades") && s.detail.contains(&format!("{need} Intelligence")) && s.detail.contains("December 20"), "{s:?}");
    assert_ne!(t.steps[0], *s);
}

#[test]
fn no_attribute_step_without_a_reason() {
    assert!(step(&saved(&[("Str", 0.0), ("Dex", 500.0), ("Int", 500.0)], |_, _| {}), TITLE).is_none(), "enough");
    assert!(step(&saved(&[], |_, _| {}), TITLE).is_none(), "not known");
    let mut t = saved(&[("Str", 0.0), ("Dex", 0.0), ("Int", 0.0)], |_, _| {});
    t.tick(&gem_key("Whirling Blades", None), Some(true));
    assert!(step(&t, TITLE).is_none(), "the gem is there already");
    let reduced = |t: &mut Tracker, i: &mut Import| i.have.push(t.data.nodes.iter().find(|n| n.name == "Reduced Attribute Requirements").unwrap().id);
    assert!(step(&saved(&[("Str", 0.0), ("Dex", 0.0), ("Int", 0.0)], reduced), TITLE).is_none(), "its needs are not the usual ones");
}

#[test]
fn attribute_nodes_taken_since_the_save_are_counted() {
    let mut t = saved(&[("Str", 0.0), ("Dex", 500.0), ("Int", 0.0)], |_, _| {});
    let missing: usize = step(&t, TITLE).unwrap().title.split(' ').nth(1).unwrap().parse().unwrap();
    let nodes: Vec<Event> = t.data.nodes.iter().filter(|n| n.name == "Attribute").take(missing.div_ceil(5)).map(|n| Event::Take { at: at(12), key: n.key.clone() }).collect();
    t.feed(nodes);
    assert!(step(&t, TITLE).is_none(), "they may well cover it");
}

#[test]
fn passives_that_give_attributes_by_name_are_counted_too() {
    let missing = |t: &Tracker| step(t, TITLE).map(|s| s.title.split(' ').nth(1).unwrap().parse::<u32>().unwrap());
    let take = |t: &mut Tracker, stat: &str, most: usize| {
        let nodes: Vec<Event> = t.data.nodes.iter().filter(|n| n.stats.iter().any(|s| s.ends_with(stat))).take(most).map(|n| Event::Take { at: at(12), key: n.key.clone() }).collect();
        assert!(!nodes.is_empty(), "{stat}");
        t.feed(nodes);
    };
    let bare = || saved(&[("Str", 0.0), ("Dex", 500.0), ("Int", 0.0)], |_, _| {});
    assert!(missing(&bare()).is_some());
    for (stat, most) in [(" to Intelligence", 99), (" to all Attributes", 99), ("% increased Intelligence", 1), ("% increased Attributes", 1)] {
        let mut t = bare();
        take(&mut t, stat, most);
        assert_eq!(missing(&t), None, "{stat}");
    }
}

#[test]
fn an_item_that_changes_requirements_is_not_guessed_at() {
    let wearing = |line: &str| {
        let gear = Gear { mods: vec![line.into()], ..Default::default() };
        saved(&[("Str", 0.0), ("Dex", 0.0), ("Int", 0.0)], |_, i| drop(i.gear.insert("Ring 1".into(), gear)))
    };
    assert!(step(&wearing("Equipment and Skill Gems have 12% reduced Attribute Requirements"), TITLE).is_none());
    assert!(step(&wearing("20% reduced Attribute Requirements"), TITLE).is_some(), "that is only about the item itself");

    let with = |line: &str| {
        let mut t = saved(&[("Str", 0.0), ("Dex", 2.0), ("Int", 500.0)], |_, _| {});
        let mut b = t.build().clone();
        b.items = vec![Item { slot: "Weapon 1".into(), name: "Test Edge".into(), base: "Crone Knife".into(), mods: vec![line.into()], ..Default::default() }];
        t.add(b);
        t.tick(&gem_key("Whirling Blades", None), Some(true));
        step(&t, TITLE).is_some()
    };
    assert!(with("+20 to maximum Life"));
    assert!(!with("35% reduced Attribute Requirements") && !with("Has no Attribute Requirements"));
}

#[test]
fn an_item_of_the_build_that_you_could_wear_is_checked_too() {
    let base = |level: u8| Item { slot: "Weapon 1".into(), name: "Test Edge".into(), base: if level < 30 { "Crone Knife" } else { "nothing known" }.into(), ..Default::default() };
    let stats = [("Str", 0.0), ("Dex", 2.0), ("Int", 500.0)];
    let with = |level| {
        let mut t = saved(&stats, |_, _| {});
        let mut b = t.build().clone();
        b.items = vec![base(level)];
        t.add(b);
        t.tick(&gem_key("Whirling Blades", None), Some(true));
        t
    };
    let t = with(5);
    let s = step(&t, TITLE).expect("a step");
    assert_eq!(s.title, "Get 7 more Dexterity");
    assert!(s.detail.contains("Crone Knife"), "{s:?}");
    assert!(step(&with(40), TITLE).is_none());
}

#[test]
fn a_base_says_which_attributes_are_missing() {
    let base = |n: &str| autobuild_core::items::ItemData::get().base(n).unwrap();
    let mitts = base("Ornate Mitts");
    let t = saved(&[("Str", 60.0), ("Dex", 0.0), ("Int", 0.0)], |_, _| {});
    assert!(mitts.needs[0] > 60 && mitts.needs[1..] == [0, 0]);
    let text = t.lacks(mitts).expect("too little Strength");
    assert!(text.starts_with("You had only 60 Strength in your Path of Building save from"), "{text}");
    assert_eq!(t.lacks(base("Ruby Ring")), None, "it needs nothing");
    assert_eq!(saved(&[("Str", 200.0), ("Dex", 0.0), ("Int", 0.0)], |_, _| {}).lacks(mitts), None, "enough");
    assert_eq!(saved(&[], |_, _| {}).lacks(mitts), None, "not known");
}
