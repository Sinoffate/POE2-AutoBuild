//! The way to the first Atlas points: the data, and the steps for a character that has finished the campaign.

use autobuild_core::atlas::Atlas;
use autobuild_core::data::GameData;
use autobuild_core::log::Event;
use autobuild_core::tracker::{Saved, Step, Tracker};
use std::collections::{HashMap, HashSet};

const REFUGE: &str = "G_Endgame_Town";
const TOWER: &str = "MapUniqueInitialTower";
const GATEWAY: &str = "MapUniqueReactor_02";
const MONOLITH: &str = "MapUberBoss_Monolith";

struct Walk {
    t: Tracker,
    minute: u32,
}
impl Walk {
    /// An Infiltrator of level 65 who came through these areas.
    fn through(areas: &[&str]) -> Self {
        let mut w = Walk { t: Tracker::new(Saved::default()), minute: 0 };
        w.t.live = true;
        let at = w.at();
        w.t.feed(vec![Event::Level { at, name: "Tester".into(), class: "Infiltrator".into(), level: 65 }]);
        areas.iter().for_each(|a| w.enter(a));
        w
    }
    fn at(&mut self) -> String {
        self.minute += 1;
        format!("2026/12/20 {:02}:{:02}:00", 10 + self.minute / 60, self.minute % 60)
    }
    fn enter(&mut self, id: &str) {
        let at = self.at();
        self.t.feed(vec![Event::Area { at, level: 65, id: id.into() }]);
    }
    fn tick(&mut self, id: &str, on: bool) {
        self.t.tick(&format!("atlas:{id}"), Some(on));
    }
    fn step(&self) -> Option<&Step> {
        let mut all = self.t.steps.iter().filter(|s| s.tick.as_ref().is_some_and(|k| k.starts_with("atlas:")));
        let one = all.next();
        assert!(all.next().is_none(), "only one step at a time: {:#?}", self.t.steps);
        one
    }
    fn title(&self) -> &str {
        self.step().map_or("", |s| &s.title)
    }
}

#[test]
fn the_data_was_checked_for_the_patch_of_the_game_data() {
    assert_eq!(Atlas::get().patch, GameData::get().source.patch, "check core/data/atlas.json by hand for the new patch, then change its patch and day");
}

#[test]
fn every_area_is_in_the_game_and_has_the_name_we_use() {
    let known: serde_json::Value = serde_json::from_str(include_str!("by-hand.json")).unwrap();
    let known: HashMap<&str, &str> = known["endgame_areas"].as_array().unwrap().iter().map(|a| (a["id"].as_str().unwrap(), a["n"].as_str().unwrap())).collect();
    let a = Atlas::get();
    for s in &a.steps {
        for area in &s.areas {
            assert_eq!(known.get(area.as_str()), Some(&s.name.as_str()), "{area}");
        }
        assert!(s.opens.iter().all(|z| known.contains_key(z.as_str())), "{}: {:?}", s.id, s.opens);
    }
    let sites: HashSet<&str> = a.sources.iter().map(|s| s.split('/').nth(2).unwrap()).collect();
    assert!(sites.len() >= 2, "{sites:?}");
    assert_eq!(a.steps.iter().map(|s| &s.id).collect::<HashSet<_>>().len(), a.steps.len(), "no two steps share a tick");
}

#[test]
fn the_texts_are_short_enough_for_the_overlay_and_never_push_to_spend_points() {
    for s in &Atlas::get().steps {
        for text in [&s.go, &s.why, &s.here, &s.then] {
            assert!(text.len() < 260, "{}: {}", s.id, text.len());
            assert!(!text.to_lowercase().contains("spend"), "{text}");
        }
        assert_eq!(s.areas.is_empty(), s.here.is_empty(), "{}", s.id);
        assert!(!s.go.is_empty() && s.why.ends_with('.'), "{}", s.id);
    }
}

#[test]
fn it_waits_for_the_end_of_the_campaign() {
    for areas in [&["G6_6_2"][..], &["G2_13", "HideoutCanal"]] {
        assert_eq!(Walk::through(areas).title(), "", "{areas:?}");
    }
}

#[test]
fn a_character_is_led_to_its_first_atlas_points() {
    let mut w = Walk::through(&["G6_6_2", REFUGE]);
    assert_eq!(w.title(), "Run your first map");
    assert!(w.step().unwrap().detail.contains("tier 1"));
    w.enter("MapBloomingField");
    assert_eq!(w.title(), "Run maps toward the nearest Precursor Tower");
    w.enter(REFUGE);
    w.enter(TOWER);
    assert_eq!(w.title(), "Here in Precursor Tower: kill the boss, then activate the Precursor Beacon");
    w.enter(REFUGE);
    assert_eq!(w.title(), "Go to the Ancient Gateway");
    assert!(w.step().unwrap().detail.contains("If you left the Precursor Tower early, finish it first."), "{:?}", w.step());
    w.enter(GATEWAY);
    assert!(w.title().starts_with("Here in Ancient Gateway: pull the four levers"), "{}", w.title());
    w.enter(REFUGE);
    assert_eq!(w.title(), "Run maps in the Fortress that have an icon");
    w.enter("MapBloomingField");
    assert_eq!(w.title(), "Run maps in the Fortress that have an icon", "the log does not say where on the Atlas a map is");
    w.enter(MONOLITH);
    assert_eq!(w.title(), "");
}

#[test]
fn going_back_into_an_unfinished_map_shows_its_step_again() {
    let mut w = Walk::through(&[REFUGE, TOWER, REFUGE, TOWER]);
    assert!(w.title().starts_with("Here in Precursor Tower"), "{}", w.title());
    // Once the Fortress is open, a tower is only a map.
    w.enter(GATEWAY);
    w.enter(TOWER);
    assert_eq!(w.title(), "Run maps in the Fortress that have an icon");
}

#[test]
fn the_order_of_the_maps_does_not_matter() {
    // The tower was the first map.
    assert!(Walk::through(&[REFUGE, TOWER]).title().starts_with("Here in Precursor Tower"));
    // The log misses the start.
    assert_eq!(Walk::through(&[GATEWAY, "MapBloomingField"]).title(), "Run maps in the Fortress that have an icon");
    assert_eq!(Walk::through(&["MapPrecursorTowerDesert"]).title(), "Run maps in the Fortress that have an icon", "it opens after the Ancient Gateway");
    for later in [MONOLITH, "MapUniqueReactor_01", "MapUniqueReactor_03", "MapMothersoul_Male_Quest", "MapUberBoss_Divinity"] {
        assert_eq!(Walk::through(&[later, "MapBloomingField"]).title(), "", "{later}");
    }
    // Many maps without a tower, and one of the maps that can be anywhere.
    assert_eq!(Walk::through(&["MapBloomingField", "MapSteppe", "MapUberBoss_JadeCitadel"]).title(), "Run maps toward the nearest Precursor Tower");
}

#[test]
fn finding_a_hideout_is_not_the_first_map() {
    assert_eq!(Walk::through(&[REFUGE, "MapHideoutCanal_Claimable"]).title(), "Run your first map");
}

#[test]
fn a_tick_by_hand_wins_over_the_log() {
    let mut w = Walk::through(&[REFUGE, TOWER]);
    w.tick("tower", true);
    assert_eq!(w.title(), "Go to the Ancient Gateway", "also while still in the tower");
    assert!(!w.step().unwrap().detail.contains("finish it first"), "{:?}", w.step());
    // Someone else's Ancient Gateway, in a party.
    w.enter(GATEWAY);
    w.enter(REFUGE);
    w.tick("tower", false);
    assert_eq!(w.title(), "Run maps toward the nearest Precursor Tower");
    w.tick("tower", true);
    w.tick("points", true);
    assert_eq!(w.title(), "");
}

#[test]
fn a_later_tick_covers_the_steps_before_it() {
    let mut w = Walk::through(&[REFUGE]);
    w.tick("gateway", true);
    assert_eq!(w.title(), "Run maps in the Fortress that have an icon");
}

#[test]
fn it_comes_before_what_can_wait_and_after_doryanis_book() {
    let w = Walk::through(&[REFUGE]);
    let place = |title: &str| w.t.steps.iter().position(|s| s.title.contains(title)).unwrap_or_else(|| panic!("{title}: {:#?}", w.t.steps));
    assert!(place("Doryani") < place("Run your first map"));
    assert!(place("Run your first map") < place("the third ascendancy trial"));
}

#[test]
fn a_trial_the_character_stands_in_comes_before_the_atlas() {
    let w = Walk::through(&[REFUGE, "Sanctum_1"]);
    let place = |what: &str| w.t.steps.iter().position(|s| s.title.starts_with(what) || s.tick.as_ref().is_some_and(|k| k.starts_with(what)));
    let (trial, atlas) = (place("Trial here").expect("the trial"), place("atlas:").expect("the atlas"));
    assert!(trial < atlas, "{:?}", w.t.steps.iter().map(|s| &s.title).collect::<Vec<_>>());
}
