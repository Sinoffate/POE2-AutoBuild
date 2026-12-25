//! The steps after the campaign: the last book, the third and fourth ascendancy trials, and Olroth's Boon.

use autobuild_core::data::{ENDGAME, GameData, Reward};
use autobuild_core::log::Event;
use autobuild_core::tracker::{Saved, Section, Step, Tracker};

const REFUGE: &str = "G_Endgame_Town";

fn at(minute: u32) -> String {
    format!("2026/12/20 {:02}:{:02}:00", minute / 60, minute % 60)
}
fn area(m: u32, id: &str, level: u8) -> Event {
    Event::Area { at: at(m), level, id: id.into(), seed: None }
}
/// An Infiltrator of level 65 who came through these zones.
fn playing(zones: &[&str]) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    let mut events = vec![Event::Level { at: at(10), name: "Tester".into(), class: "Infiltrator".into(), level: 65 }];
    events.extend(zones.iter().enumerate().map(|(i, z)| area(11 + i as u32, z, 65)));
    t.feed(events);
    t
}
fn step<'a>(t: &'a Tracker, title: &str) -> Option<&'a Step> {
    t.steps.iter().find(|s| s.title.contains(title))
}
fn reward(kind: &str) -> &'static Reward {
    GameData::get().rewards.iter().find(|r| r.kind == kind).unwrap()
}
/// The first nodes of the sample build's ascendancy that cost a point, or the ones that do not.
fn nodes(free: bool) -> impl Iterator<Item = &'static str> {
    GameData::get().ascendancy_nodes().filter(move |a| !a.is_start() && a.is_free() == free).map(|a| a.key.as_str())
}

#[test]
fn the_steps_after_the_campaign_wait_until_it_is_over() {
    // Claiming a hideout in Act 4 looks like a map.
    for zones in [&["G6_6_2"][..], &["G2_13"], &["HideoutCanal"], &["MapHideoutShoreline_Claimable", "G4_town"]] {
        let t = playing(zones);
        assert!(!t.after_campaign(), "{zones:?}");
        assert!(step(&t, "After the campaign").is_none(), "{zones:?}");
    }
    // The town, a map without the town in the log, a hideout after it, and back in an act for a trial.
    for zones in [&[REFUGE][..], &["MapBloomingField"], &[REFUGE, "HideoutCanal"], &[REFUGE, "G2_13"]] {
        let t = playing(zones);
        assert!(t.after_campaign(), "{zones:?}");
        assert!(step(&t, "After the campaign: the third ascendancy trial").is_some(), "{zones:?}: {:#?}", t.steps);
    }
}

#[test]
fn the_fourth_trial_follows_the_third() {
    let mut t = playing(&[REFUGE]);
    let third = step(&t, "the third ascendancy trial").unwrap().clone();
    assert!(third.detail.contains("Djinn Barya") && third.detail.contains("Inscribed Ultimatum"), "{third:?}");
    assert!(step(&t, "the fourth ascendancy trial").is_none());
    t.tick(&third.tick.unwrap(), Some(true));
    assert!(step(&t, "the third ascendancy trial").is_none());
    let fourth = step(&t, "the fourth ascendancy trial").unwrap().clone();
    assert!(fourth.detail.contains("Trialmaster"), "{fourth:?}");
    t.tick(&fourth.tick.unwrap(), Some(true));
    assert!(step(&t, "ascendancy trial").is_none());
}

#[test]
fn spent_points_show_which_trials_are_done() {
    let mut t = playing(&[REFUGE]);
    let take = |m: u32, k: &str| Event::Take { at: at(m), key: k.into() };
    // A node that costs nothing says nothing about a trial.
    t.feed(nodes(true).map(|k| take(100, k)).collect());
    assert!(!t.has_reward(reward("asc3")));
    let paid: Vec<_> = nodes(false).take(7).collect();
    t.feed(paid[..4].iter().map(|k| take(101, k)).collect());
    assert!(!t.has_reward(reward("asc3")), "four points come from the campaign");
    t.feed(vec![take(102, paid[4])]);
    assert!(t.has_reward(reward("asc3")) && !t.has_reward(reward("asc4")));
    t.feed(vec![take(103, paid[5]), take(104, paid[6])]);
    assert!(t.has_reward(reward("asc4")));
    // What the player ticks or takes back counts too.
    let id = |k: &str| GameData::get().ascendancy_nodes().find(|a| a.key == k).unwrap().id;
    t.tick(&format!("a:{}", id(paid[6])), Some(false));
    assert!(!t.has_reward(reward("asc4")));
    t.tick(&format!("a:{}", id(paid[0])), Some(true));
    assert!(!t.has_reward(reward("asc4")), "it had that one already");
    t.tick(&format!("a:{}", id(nodes(false).nth(7).unwrap())), Some(true));
    t.tick(&format!("a:{}", id(nodes(true).next().unwrap())), Some(true));
    assert!(t.has_reward(reward("asc4")));
}

#[test]
fn the_last_book_comes_from_doryani_and_ticks_itself() {
    let mut t = playing(&["G6_6_2", REFUGE]);
    let s = step(&t, "Here in The Ziggurat Refuge").unwrap();
    assert!(s.detail.contains("2 weapon set points"), "{s:?}");
    assert!(s.title.contains("Doryani"), "{s:?}");
    t.feed(vec![area(20, "MapBloomingField", 65)]);
    assert!(step(&t, "go to The Ziggurat Refuge").is_some(), "{:#?}", t.steps);
    // The book can be read later, somewhere else.
    t.feed(vec![Event::Gain { at: at(21), text: "2 Weapon Set Passive Skill Points".into() }]);
    assert!(step(&t, "The Ziggurat Refuge").is_none());
}

#[test]
fn one_weapon_set_point_is_the_boon_and_not_a_book() {
    let mut t = playing(&[REFUGE, "MapBloomingField"]);
    assert!(step(&t, "Olroth's Boon").is_some());
    t.feed(vec![Event::Gain { at: at(20), text: "1 Weapon Set Passive Skill Point".into() }]);
    assert!(step(&t, "Olroth's Boon").is_none());
    assert!(step(&t, "go to The Ziggurat Refuge").is_some());
}

#[test]
fn rewards_left_in_the_acts_are_still_named_in_a_map() {
    let t = playing(&["MapBloomingField"]);
    let acts = GameData::get().rewards.iter().filter(|r| r.act() < ENDGAME && !t.has_reward(r)).count();
    let s = step(&t, "from earlier acts").unwrap();
    assert_eq!((s.title.as_str(), s.go), (format!("Check {acts} rewards from earlier acts").as_str(), Some(Section::Campaign)));
}

#[test]
fn going_back_for_a_trial_is_not_a_mistake() {
    let low = |t: &mut Tracker, m| t.feed(vec![area(m, "G2_13", 22)]);
    let mut t = playing(&[REFUGE]);
    low(&mut t, 20);
    assert!(step(&t, "far below your level").is_none());
    t.tick(&reward("asc3").id, Some(true));
    t.tick(&reward("asc4").id, Some(true));
    t.tick(&reward("asc1").id, Some(true));
    low(&mut t, 21);
    assert!(step(&t, "far below your level").is_some());
}

#[test]
fn nothing_after_the_campaign_talks_about_unspent_points() {
    let t = playing(&[REFUGE]);
    for s in t.steps.iter().filter(|s| s.title.starts_with("After the campaign")) {
        assert!(!format!("{} {}", s.title, s.detail).to_lowercase().contains("spend"), "{s:?}");
    }
}
