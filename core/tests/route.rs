//! The campaign route: the data, and the steps for a character that plays through each act.

use autobuild_core::data::{GameData, act_of};
use autobuild_core::log::Event;
use autobuild_core::route::Route;
use autobuild_core::tracker::{Saved, Step, Tracker};
use std::collections::HashMap;

struct Walk {
    t: Tracker,
    minute: u32,
    levels: HashMap<String, u8>,
}
impl Walk {
    fn new() -> Self {
        let areas: Vec<serde_json::Value> = serde_json::from_str(include_str!("../data/areas.json")).unwrap();
        let levels = areas.iter().map(|a| (a["id"].as_str().unwrap().to_owned(), a["level"].as_u64().unwrap() as u8)).collect();
        let mut w = Walk { t: Tracker::new(Saved::default()), minute: 0, levels };
        w.t.live = true;
        w.level(2);
        w
    }
    fn at(&mut self) -> String {
        self.minute += 1;
        format!("2026/12/20 {:02}:{:02}:00", 10 + self.minute / 60, self.minute % 60)
    }
    fn level(&mut self, level: u8) {
        let at = self.at();
        self.t.feed(vec![Event::Level { at, name: "Tester".into(), class: "Shadow".into(), level }]);
    }
    /// Enters a zone, at the zone's own level.
    fn enter(&mut self, id: &str) {
        let level = self.levels[id];
        if !id.ends_with("_town") && self.t.me.as_ref().is_some_and(|m| m.level < level) {
            self.level(level);
        }
        let at = self.at();
        self.t.feed(vec![Event::Area { at, level, id: id.into() }]);
    }
    /// The step of the route: the one that can be ticked as a visit.
    fn leg(&self) -> Option<&Step> {
        self.t.steps.iter().find(|s| s.tick.as_ref().is_some_and(|k| k.starts_with("w:")))
    }
    /// Goes through zones in this order. In each of them the route says something with these words.
    fn led(&mut self, zones: &[(&str, &str)]) {
        for (zone, says) in zones {
            self.enter(zone);
            let s = self.leg().unwrap_or_else(|| panic!("nothing to do in {zone}: {:?}", self.titles()));
            assert!(s.title.starts_with("Here in ") && s.title.contains(says), "{zone}: {}", s.title);
        }
    }
    fn place(&self, title: &str) -> Option<usize> {
        self.t.steps.iter().position(|s| s.title.starts_with(title))
    }
    fn titles(&self) -> Vec<&str> {
        self.t.steps.iter().map(|s| s.title.as_str()).collect()
    }
}

#[test]
fn the_route_was_checked_for_the_patch_of_the_game_data() {
    for a in &Route::get().0 {
        assert_eq!(a.patch, GameData::get().source.patch, "check core/data/route/act{}.json by hand for the new patch, then change its patch and day", a.act);
    }
}

#[test]
fn every_visit_is_complete_and_can_be_reached() {
    let (r, known) = (Route::get(), Walk::new().levels);
    assert!(r.0.iter().map(|a| a.act).eq(1..=r.0.len() as u8), "the acts are in order and none is left out");
    for a in &r.0 {
        for l in &a.legs {
            assert!(known.contains_key(&l.area) && l.after.iter().all(|z| known.contains_key(z)), "{l:?}");
            assert_eq!(l.task.is_empty(), l.go.is_empty(), "{l:?}");
            assert_eq!(act_of(&l.area), Some(a.act), "{l:?}");
            assert!([&l.task, &l.go].into_iter().chain(&l.optional).all(|t| !t.ends_with('.')), "{l:?}");
            let found = r.leg(&l.area, &[&l.after[..], std::slice::from_ref(&l.area)].concat());
            assert_eq!(found.map(|x| x.key()), Some(l.key()), "another visit hides {l:?}");
        }
        assert!(a.sources.len() >= 2);
        let mut keys: Vec<String> = a.legs.iter().map(|l| l.key()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), a.legs.len());
    }
}

#[test]
fn a_character_is_led_from_the_start_to_the_act_boss() {
    let mut w = Walk::new();
    w.led(&[
        ("G1_1", "Bloated Miller"),
        ("G1_town", "first uncut gem"),
        ("G1_2", "way to The Grelwood"),
        ("G1_4", "find the Tree of Souls"),
        ("G1_5", "The Rust King"),
        ("G1_town", "three rune pieces"),
        ("G1_4", "break the three seals"),
        ("G1_6", "Una clear the roots"),
        ("G1_7", "talk to Lachlann"),
        ("G1_8", "kill Draven"),
        ("G1_7", "talk to Lachlann"),
        ("G1_9", "kill Asinia"),
        ("G1_7", "open the Memorial Gate"),
        ("G1_town", "the ring from Lachlann"),
        ("G1_7", "open the Memorial Gate"),
        ("G1_11", "way to Freythorn"),
        ("G1_12", "three small altars"),
        ("G1_11", "way to the Ogham Farmlands"),
        ("G1_13_1", "way to Ogham Village"),
        ("G1_town", "her lute"),
        ("G1_13_2", "The Executioner"),
        ("G1_town", "Leitis"),
        ("G1_14", "way into Ogham Manor"),
    ]);
    w.enter("G1_15");
    assert!(w.leg().is_none(), "the reward and the boss say it all");
    assert!(w.place("Here in Ogham Manor: Kill Candlemass").unwrap() < w.place("Boss here: Count Geonor").unwrap());
    w.enter("G1_town");
    assert!(w.leg().unwrap().title.contains("Hooded One"));
    // Act 1 is not repeated on a visit back from the next act.
    w.enter("G2_1");
    assert!(w.leg().unwrap().title.contains("Rathbreaker"));
    w.enter("G1_town");
    assert!(w.leg().is_none(), "{:?}", w.titles());
}

#[test]
fn a_character_is_led_through_act_2_to_its_boss() {
    let mut w = Walk::new();
    w.led(&[
        ("G2_1", "Rathbreaker"),
        ("G2_town", "the Hooded One, then to Sekhema Asala"),
        ("G2_10_1", "way to Mawdun Mine"),
        ("G2_10_2", "Rudja"),
        ("G2_town", "Risu"),
        ("G2_2", "way up to The Halani Gates"),
        ("G2_3", "Jamanra, the Risen King"),
        ("G2_town", "talk to Zarka"),
    ]);
    // The trial is a reward, and the route goes on after it.
    w.enter("G2_13");
    assert!(w.leg().is_none() && w.place("Here in Trial of the Sekhemas: Finish the trial").is_some(), "{:?}", w.titles());
    w.led(&[
        ("G2_town", "talk to Zarka"),
        ("G2_5_1", "way to The Bone Pits"),
        ("G2_5_2", "Mastodon Tusks"),
        ("G2_town", "Mastodon Tusks"),
        ("G2_4_1", "way to The Lost City"),
        ("G2_4_2", "way to the Buried Shrines"),
        ("G2_4_3", "Essence of Water"),
        ("G2_town", "what you brought"),
        ("G2_6", "Ancient Seals"),
        ("G2_7", "Flame Ruby"),
        ("G2_town", "sound it"),
        ("G2_8", "way to the Path of Mourning"),
        ("G2_9_1", "way to The Spires of Deshar"),
        ("G2_9_2", "Tor Gul"),
        ("G2_town", "Final Letter"),
    ]);
    w.enter("G2_12");
    assert!(w.leg().is_none() && w.place("Boss here: Jamanra, the Abomination").is_some(), "{:?}", w.titles());
    w.led(&[("G2_town", "once Jamanra is dead"), ("G3_1", "Ziggurat Encampment")]);
}

#[test]
fn a_character_is_led_through_act_3_to_its_boss() {
    let mut w = Walk::new();
    w.led(&[("G3_1", "Ziggurat Encampment"), ("G3_town", "the Hooded One and Alva"), ("G3_3", "way to The Venom Crypts")]);
    w.enter("G3_4");
    assert!(w.leg().is_none() && w.place("Here in The Venom Crypts: Take the Corpse-snake Venom").is_some(), "{:?}", w.titles());
    w.led(&[("G3_town", "Corpse-snake Venom"), ("G3_3", "way to the Infested Barrens"), ("G3_2_1", "way to the Chimeral Wetlands"), ("G3_5", "Xyclucian"), ("G3_10_Airlock", "Ultimatum")]);
    w.enter("G3_10");
    assert!(w.leg().is_none() && w.place("Here in The Trial of Chaos").is_some(), "{:?}", w.titles());
    w.led(&[
        ("G3_6_1", "Small Soul Cores"),
        ("G3_6_2", "Zicoatl"),
        ("G3_3", "Large Soul Core"),
        ("G3_2_2", "pressure plates"),
        ("G3_7", "Ghastly Spear"),
        ("G3_town", "Ghastly Spear"),
        ("G3_8", "way to the Apex of Filth"),
        ("G3_9", "Mektul"),
        ("G3_town", "Hammer of Kamasa"),
        ("G3_8", "way to the Apex of Filth"),
        ("G3_11", "Queen of Filth"),
        ("G3_town", "Temple Door Idol"),
        ("G3_12", "Ketzuli"),
        ("G3_town", "time portal"),
        ("G3_14", "Viper Napuatzi"),
        ("G3_16", "way to The Black Chambers"),
    ]);
    w.enter("G3_17");
    assert!(w.leg().is_none() && w.place("Boss here: Doryani").is_some(), "{:?}", w.titles());
    w.led(&[("G3_town", "Gateway")]);
}

#[test]
fn the_parts_of_the_horn_can_be_found_in_any_order() {
    // The zone with each part, the first zone on the way to it and what that one is called.
    let parts = [("G2_5_2", "G2_5_1", "Mastodon Badlands"), ("G2_4_3", "G2_4_1", "Keth"), ("G2_7", "G2_6", "Valley of the Titans")];
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut w = Walk::new();
        w.enter("G2_3");
        for (n, i) in order.iter().enumerate() {
            w.enter(parts[*i].1);
            w.enter(parts[*i].0);
            w.enter("G2_town");
            let (s, left) = (w.leg().unwrap(), &order[n + 1..]);
            if left.is_empty() {
                assert!(s.title.contains("sound it"), "{order:?}: {s:?}");
            } else {
                assert!(left.iter().any(|j| s.detail.contains(parts[*j].2)), "{order:?} leads back to a zone that is done: {s:?}");
            }
        }
    }
}

/// Players go to town between zones to sell things. What was said there before would send them back.
#[test]
fn a_trip_to_town_repeats_no_old_visit() {
    let mut w = Walk::new();
    for zone in ["G2_1", "G2_town", "G2_5_2", "G2_4_3", "G2_7", "G2_town", "G2_8", "G2_9_1"] {
        w.enter(zone);
    }
    w.enter("G2_town");
    assert!(w.leg().is_none(), "{:?}", w.titles());

    let mut w = Walk::new();
    ["G3_1", "G3_town", "G3_3", "G3_4", "G3_town", "G3_3"].iter().for_each(|z| w.enter(z));
    for zone in ["G3_2_1", "G3_5", "G3_10", "G3_6_1"] {
        w.enter(zone);
        w.enter("G3_town");
        assert!(w.leg().is_none(), "after {zone}: {:?}", w.titles());
    }
    w.enter("G3_6_2");
    w.led(&[("G3_town", "go back to the Jungle Ruins"), ("G3_3", "Large Soul Core")]);
}

#[test]
fn the_second_tomb_leads_back_to_the_cemetery() {
    let mut w = Walk::new();
    ["G1_7", "G1_9"].iter().for_each(|z| w.enter(z));
    assert!(w.leg().unwrap().detail.contains("Mausoleum"));
    w.enter("G1_8");
    assert!(w.leg().unwrap().detail.contains("back to the Cemetery"));
}

#[test]
fn rewards_and_the_boss_are_in_one_list_with_the_route() {
    let mut w = Walk::new();
    ["G1_11", "G1_12"].iter().for_each(|z| w.enter(z));
    let place = |w: &Walk, title: &str| w.titles().iter().position(|t| t.starts_with(title));
    assert!(place(&w, "Here in Freythorn: Kill The King") < place(&w, "Here in Freythorn: use the three small altars"));
    // The reward proves that the altars are done.
    let spirit = GameData::get().rewards.iter().find(|r| r.area == "G1_12").unwrap();
    w.t.tick(&spirit.id, Some(true));
    assert!(place(&w, "Go back to the Hunting Grounds").is_some() && w.leg().is_none(), "{:?}", w.titles());
    w.enter("G1_14");
    let route = place(&w, "Here in The Manor Ramparts").unwrap();
    assert_eq!(place(&w, "Boss in the next zone: Count Geonor"), Some(route + 1));
}

#[test]
fn a_done_visit_says_where_to_go() {
    let mut w = Walk::new();
    w.enter("G1_4");
    let key = w.leg().unwrap().tick.clone().unwrap();
    w.t.tick(&key, Some(true));
    assert!(w.leg().is_none());
    let s = w.t.steps.iter().find(|s| s.title == "Go to The Red Vale").expect("where to go");
    assert!(s.detail.starts_with("Optional: The Brambleghast"), "{s:?}");
    // The next visit to the zone is another one.
    ["G1_5", "G1_4"].iter().for_each(|z| w.enter(z));
    assert!(w.leg().unwrap().title.contains("seals"));
}

#[test]
fn only_a_reward_that_was_passed_by_is_called_back() {
    let mut w = Walk::new();
    w.enter("G1_4");
    let still = |w: &Walk| w.titles().iter().find(|t| t.starts_with("Still in Act")).map(|t| t.to_string());
    assert_eq!(still(&w).as_deref(), Some("Still in Act 1: go to Clearfell"));
    let cold = GameData::get().rewards.iter().find(|r| r.area == "G1_2").unwrap();
    w.t.tick(&cold.id, Some(true));
    assert_eq!(still(&w), None, "the route gets to the others by itself");
    w.enter("G1_13_1");
    assert_eq!(still(&w).as_deref(), Some("Still in Act 1: go to Hunting Grounds"));
}

/// Enters these zones and looks for these words in what to do there, or for no step of the route.
fn follow(w: &mut Walk, way: &[(&str, &str)]) {
    for (zone, says) in way {
        w.enter(zone);
        match w.leg() {
            Some(s) => assert!(!says.is_empty() && format!("{} {}", s.title, s.detail).contains(says), "{zone}: {s:?}"),
            None => assert!(says.is_empty(), "nothing to do in {zone}: {:?}", w.titles()),
        }
    }
}

#[test]
fn act_4_leads_over_the_islands_to_its_boss() {
    let mut w = Walk::new();
    follow(
        &mut w,
        &[
            ("G4_town", "sail to Whakapanu Island"),
            ("G4_3_1", "way to the Singing Caverns"),
            ("G4_3_2", "kill Diamora"),
            ("G4_town", "sail to Kedge Bay"),
            ("G4_2_1", "way to Journey's End"),
            ("G4_2_2", "free Freya"),
            ("G4_town", "sail to the Abandoned Prison"),
            ("G4_5_1", "way to Solitary Confinement"),
            ("G4_5_2", "kill The Prisoner"),
            ("G4_town", "sail to the Isle of Kin"),
            ("G4_1_1", "way to the Volcanic Warrens"),
            ("G4_1_2", "kill Krutog"),
            ("G4_town", "sail to Shrike Island"),
            ("G4_7", "kill the Scourge of the Skies"),
            ("G4_town", "sail to the Eye of Hinekora"),
            ("G4_4_1", "Well of Passing"),
            ("G4_4_2", ""),
            ("G4_4_3", "talk to Navali"),
            ("G4_town", "sail to Arastas"),
            ("G4_8a", "kill Torvian"),
            ("G4_8b", "kill Torvian"),
            ("G4_10", "kill Benedictus"),
            ("G4_town", "sail to Ngakanu"),
            ("G4_11_1a", "Heart of the Tribe"),
        ],
    );
    assert!(w.titles().iter().any(|t| t.starts_with("Boss in the next zone: Tavakai")), "{:?}", w.titles());
    follow(&mut w, &[("G4_11_2", ""), ("G4_town", "sail to Oriath"), ("G5_1", "free Cedrus"), ("G4_town", "")]);
}

#[test]
fn the_islands_can_be_done_in_another_order() {
    let mut w = Walk::new();
    follow(&mut w, &[("G4_town", "Whakapanu"), ("G4_7", "Scourge"), ("G4_town", "Whakapanu"), ("G4_3_2", "Diamora"), ("G4_town", "Kedge Bay")]);
    // Kedge Bay is left out. It is called back for its reward, and the others go on.
    follow(&mut w, &[("G4_5_2", "The Prisoner"), ("G4_town", "Isle of Kin")]);
    let still = |w: &Walk| w.titles().iter().filter(|t| t.starts_with("Still in Act 4")).count();
    assert_eq!(still(&w), 1, "{:?}", w.titles());
    follow(&mut w, &[("G4_1_2", "Krutog"), ("G4_town", "Eye of Hinekora")]);
}

#[test]
fn act_5_leads_through_oriath_to_its_boss() {
    let mut w = Walk::new();
    follow(
        &mut w,
        &[
            ("G5_1", "free Cedrus"),
            ("G5_town", "talk to Cedrus"),
            ("G5_2", "way to The Cisterns"),
            ("G5_3_1", "The Vermin Lord"),
            ("G5_5", "look for The Grand Arena"),
            ("G5_6", ""),
            ("G5_town", "bring Veronica"),
            ("G5_5", "way to the Eternal Pantheon"),
            ("G5_7", "Temple of Innocence"),
            ("G5_town", ""),
            ("G5_8_1", "look for the Blighted Crypt"),
            ("G5_8_2", ""),
            ("G5_town", "Elwynian for an uncut skill gem"),
            ("G5_8_1", "way to the Gardens of Cecilia"),
            ("G5_9", "way to the Fallen Estates"),
            ("G5_10", "reach the gate"),
            ("G5_11", "four busts"),
            ("G5_12", "look for the Den of Pleasure"),
            ("G5_4", ""),
            ("G5_12", "way to the Cradle of the Nine"),
            ("G5_13", "kill Paulius"),
            ("G5_14", "kill Nero"),
            ("G5_15", "Sea Gate"),
        ],
    );
    assert!(w.titles().iter().any(|t| t.starts_with("Boss in the next zone: Lumerius")), "{:?}", w.titles());
    follow(&mut w, &[("G5_16", "")]);
}

#[test]
fn the_dreams_of_act_6_can_be_done_in_any_order() {
    let names = [("G6_2", "Asala"), ("G6_3", "Doryani"), ("G6_4", "Tavakai")];
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut w = Walk::new();
        follow(&mut w, &[("G6_town", "Hooded One"), ("G6_1", "opens three dreams")]);
        for (n, i) in order.into_iter().enumerate() {
            follow(&mut w, &[(names[i].0, "open the cocoon")]);
            w.enter("G6_1");
            let next = w.leg().unwrap();
            if n < 2 {
                let left: Vec<_> = order[n + 1..].iter().map(|i| names[*i].1).collect();
                assert!(left.iter().any(|l| next.title.contains(l)), "{order:?}, {left:?} left: {next:?}");
            } else {
                assert!(next.detail.contains("Oriana's Dream"), "{next:?}");
            }
        }
        follow(&mut w, &[("G6_5", "find Oriana")]);
        // The way on starts in Oriana's Dream, so there is nothing left to do here.
        w.enter("G6_1");
        assert!(w.leg().is_none(), "{:?}", w.leg());
        follow(&mut w, &[("G6_6_1", "way to the Nexus"), ("G6_6_2", "")]);
    }
}
