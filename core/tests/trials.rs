//! What the app says before each ascendancy trial.

use autobuild_core::data::{GameData, Reward};
use autobuild_core::log::Event;
use autobuild_core::tracker::{Modes, Saved, Step, Tracker};
use autobuild_core::trials::{Trials, resistances};
use std::collections::HashSet;

const REFUGE: &str = "G_Endgame_Town";

fn at(m: u32) -> String {
    format!("2026/12/20 10:{m:02}:00")
}
fn standing(level: u8, zones: &[&str]) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    let mut all = vec![Event::Level { at: at(1), name: "Tester".into(), class: "Shadow".into(), level }];
    all.extend(zones.iter().enumerate().map(|(i, z)| Event::Area { at: at(2 + i as u32), level, id: (*z).into(), seed: None }));
    t.feed(all);
    t
}
fn step<'a>(t: &'a Tracker, title: &str) -> Option<&'a Step> {
    t.steps.iter().find(|s| s.title.starts_with(title))
}
fn about_trials(t: &Tracker) -> Vec<&Step> {
    t.steps.iter().filter(|s| ["Next trial", "Trial here", "Before the"].iter().any(|b| s.title.starts_with(b))).collect()
}
fn reward(kind: &str) -> &'static Reward {
    GameData::get().rewards.iter().find(|r| r.kind == kind).unwrap()
}
fn done(t: &mut Tracker, kinds: &[&str]) {
    kinds.iter().for_each(|k| t.tick(&reward(k).id, Some(true)));
}

#[test]
fn the_facts_were_checked_for_the_patch_of_the_game_data() {
    assert_eq!(Trials::get().patch, GameData::get().source.patch, "check core/data/trials.json by hand for the new patch, then change its patch and day");
}

#[test]
fn every_trial_is_complete_and_has_two_sources() {
    let areas: Vec<serde_json::Value> = serde_json::from_str(include_str!("../data/areas.json")).unwrap();
    let areas: HashSet<&str> = areas.iter().map(|a| a["id"].as_str().unwrap()).collect();
    for t in &Trials::get().trials {
        assert!(areas.contains(t.area.as_str()) && t.key_areas.iter().all(|z| areas.contains(z.as_str())), "{}", t.name);
        assert_eq!(reward(&t.reward).area, t.area);
        assert_eq!(reward(&t.reward).level, t.level);
        let sites: HashSet<&str> = t.sources.iter().map(|s| s.split('/').nth(2).unwrap()).collect();
        assert!(sites.len() >= 2 && !t.left_out.is_empty(), "{}", t.name);
        for (pair, again) in [(1, false), (2, false), (2, true), (3, true), (4, true)] {
            assert!(t.key(pair, again).ends_with('.'), "{} {pair}", t.name);
        }
    }
}

#[test]
fn a_zone_belongs_to_its_trial() {
    let at = |z: &str| Trials::get().at(z).map(|t| t.reward.as_str());
    for z in ["G2_13", "Sanctum_1", "Sanctum_1_Foyer_1", "Sanctum_4_Foyer_3"] {
        assert_eq!(at(z), Some("asc1"), "{z}");
    }
    assert_eq!((at("G3_10"), at("G3_10_Airlock")), (Some("asc2"), Some("asc2")));
    // Jiquani's Sanctum is not a trial.
    assert_eq!((at("G3_6_2"), at("G3_1"), at("G4_4_3")), (None, None, None));
}

#[test]
fn the_first_trial_shows_once_its_key_can_drop() {
    assert!(about_trials(&standing(17, &["G2_1"])).is_empty());
    for t in [standing(19, &["G2_1", "G2_2"]), standing(22, &["G2_3"])] {
        let s = step(&t, "Next trial: Trial of the Sekhemas").expect("a step");
        assert!(s.detail.contains("Balbala's Barya") && s.detail.contains("Honour runs out") && !s.detail.contains("too low"), "{s:?}");
        assert_eq!(about_trials(&t).len(), 1);
    }
}

#[test]
fn inside_a_trial_it_says_so() {
    for zone in ["G2_13", "Sanctum_1_Foyer_2"] {
        let t = standing(23, &[zone]);
        assert!(step(&t, "Trial here: Trial of the Sekhemas").is_some(), "{zone}");
        assert_eq!(about_trials(&t).len(), 1, "{zone}");
    }
    assert!(step(&standing(38, &["G3_10_Airlock"]), "Trial here: The Trial of Chaos").is_some());
}

#[test]
fn each_trial_goes_when_it_is_done_and_the_next_one_waits_for_its_turn() {
    let mut t = standing(24, &["G2_2", "G2_13"]);
    let key = step(&t, "Trial here").unwrap().tick.clone().unwrap();
    assert_eq!(key, reward("asc1").id);
    t.tick(&key, Some(true));
    // Still in the zone of the first one: a better key can be used there.
    assert!(step(&t, "Trial here").unwrap().detail.contains("2 floors"));
    t.feed(vec![Event::Area { at: at(20), level: 24, id: "G2_4_1".into(), seed: None }]);
    assert!(about_trials(&t).is_empty(), "{:#?}", t.steps);
    t.feed(vec![Event::Area { at: at(21), level: 36, id: "G3_5".into(), seed: None }]);
    let s = step(&t, "Next trial: The Trial of Chaos").expect("the second").clone();
    assert!(s.detail.contains("Chimeral") && s.detail.contains("when you die"), "{s:?}");
    t.tick(&s.tick.unwrap(), Some(true));
    assert!(about_trials(&t).is_empty());
}

#[test]
fn the_trials_can_be_done_in_the_other_order() {
    // Ticked by hand
    let mut t = standing(40, &["G3_1"]);
    done(&mut t, &["asc2"]);
    let s = step(&t, "Next trial: Trial of the Sekhemas").unwrap().clone();
    assert!(s.detail.contains("Read its text first") && s.detail.contains("level 45"), "{s:?}");
    t.tick(&s.tick.unwrap(), Some(true));
    assert!(about_trials(&t).is_empty());

    // From the log: a point was spent, and only the Trial of Chaos was visited.
    let mut t = standing(40, &["G3_10", "G3_1"]);
    let first = GameData::get().ascendancy_nodes().find(|a| !a.is_start() && !a.is_free()).unwrap();
    t.feed(vec![Event::Take { at: at(20), key: first.key.clone() }]);
    let s = step(&t, "Next trial: Trial of the Sekhemas").expect("the one that is left").clone();
    t.tick(&s.tick.unwrap(), Some(true));
    assert!(about_trials(&t).is_empty(), "Done is enough");
}

#[test]
fn the_last_two_trials_warn_about_a_key_that_is_too_low() {
    let mut t = standing(68, &[REFUGE]);
    done(&mut t, &["asc1", "asc2"]);
    let place = |t: &Tracker, title: &str| t.steps.iter().position(|s| s.title.starts_with(title));
    let s = step(&t, "Before the third trial").unwrap().clone();
    assert!(s.detail.contains("gives no points") && s.detail.contains("Honour"), "{s:?}");
    assert!(place(&t, "After the campaign: the third") < place(&t, "Before the third"));
    t.feed(vec![Event::Area { at: at(20), level: 60, id: "Sanctum_3_Foyer_1".into(), seed: None }]);
    let here = step(&t, "Trial here").unwrap();
    assert!(here.detail.contains("level 60 or higher with 3 floors") && here.detail.contains("too low"), "{here:?}");
    assert!(step(&t, "This zone is far below").is_none());
    done(&mut t, &["asc3"]);
    assert!(step(&t, "Trial here").unwrap().detail.contains("level 75"));
    t.feed(vec![Event::Area { at: at(21), level: 68, id: REFUGE.into(), seed: None }]);
    assert!(step(&t, "Before the fourth trial").is_some());
    done(&mut t, &["asc4"]);
    assert!(about_trials(&t).is_empty() && t.next_trial().is_none());
}

#[test]
fn hardcore_asks_for_more_care() {
    let mut t = standing(23, &["G2_13"]);
    assert!(!step(&t, "Trial here").unwrap().detail.contains("hardcore"));
    t.set_modes(Modes { hardcore: true, solo: false });
    assert!(step(&t, "Trial here").unwrap().detail.contains("In hardcore"));
}

#[test]
fn it_goes_by_the_saved_character() {
    let chaos = Trials::get().of("asc2").unwrap();
    let sekhemas = Trials::get().of("asc1").unwrap();
    assert!(sekhemas.bring_line(|_| None).starts_with("Raise your elemental resistances. Relics"));
    let own = |stat: &str| {
        Some(if stat == "EffectiveMovementSpeedMod" {
            1.2
        } else if stat == "FireResist" {
            40.0
        } else {
            75.0
        })
    };
    let line = sekhemas.bring_line(own);
    assert!(line.contains("You had 40% fire at your last import.") && line.contains("movement speed was +20%"), "{line}");
    assert!(!chaos.bring_line(own).contains("movement speed"));
    assert_eq!(resistances(true, |r| (r != "ChaosResist").then_some(75.0)), "Raise your elemental and chaos resistances.");
    assert_eq!(resistances(false, |_| Some(75.0)), "Your elemental resistances were full at your last import.");
}

#[test]
fn nothing_talks_about_unspent_points_and_all_of_it_fits_the_overlay() {
    for (level, zone, kinds) in [(23, "G2_13", &[][..]), (40, "G3_10", &["asc1"]), (40, "G3_1", &["asc2"]), (68, REFUGE, &["asc1", "asc2"]), (80, "G3_10", &["asc1", "asc2", "asc3"])] {
        let mut t = standing(level, &[zone]);
        done(&mut t, kinds);
        for s in about_trials(&t) {
            let d = s.detail.to_lowercase();
            assert!(!d.contains("spend") && !d.contains("spent"), "{s:?}");
            assert!(s.detail.len() < 480, "{}: {}", s.detail.len(), s.detail);
        }
    }
}
