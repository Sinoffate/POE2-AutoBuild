//! Time per act and area, and deaths, from log files that are written while they are followed.

use autobuild_core::follow::{Follower, LogUpdate, follow_log};
use autobuild_core::history::Run;
use autobuild_core::log::{Event, Log, parse};
use autobuild_core::tracker::{Saved, Tracker};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const OPENING: &str = "***** LOG FILE OPENING *****";
const SELECT: &str = "[SCENE] Set Source [(unknown)]";

fn at(minute: u32, text: &str) -> String {
    let head = if text == OPENING { "" } else { "1 a [INFO Client 1] " };
    format!("2026/12/{:02} {:02}:{:02}:00 {head}{text}\n", 20 + minute / 1440, minute / 60 % 24, minute % 60)
}
/// Goes to an area the way the game writes it, with the moment where no scene is known.
fn go(minute: u32, id: &str) -> String {
    at(minute, &format!("Generating level 5 area \"{id}\" with seed 1")) + &at(minute, "[SCENE] Set Source [(null)]") + &at(minute, SELECT) + &at(minute, "[SCENE] Set Source [Somewhere]")
}
fn level(minute: u32, name: &str, level: u8) -> String {
    at(minute, &format!(": {name} (Witch) is now level {level}"))
}
fn died(minute: u32, name: &str) -> String {
    at(minute, &format!(": {name} has been slain."))
}

struct Game {
    log: PathBuf,
    t: Tracker,
    follow: Option<(Follower, Receiver<LogUpdate>)>,
}
impl Game {
    fn new(name: &str) -> Self {
        let log = std::env::temp_dir().join(format!("autobuild-history-{name}-{}.txt", std::process::id()));
        fs::write(&log, "").unwrap();
        Game { log, t: Tracker::new(Saved::default()), follow: None }
    }
    /// Opens the app, or lets it go on, and waits until it has read everything.
    fn write(&mut self, lines: &[String]) -> &mut Self {
        fs::OpenOptions::new().append(true).open(&self.log).unwrap().write_all(lines.concat().as_bytes()).unwrap();
        self.follow = None;
        let (tx, rx) = channel();
        let f = follow_log(self.log.clone(), self.t.log.mark.clone(), Duration::from_millis(5), move |u| _ = tx.send(u));
        loop {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                LogUpdate::Read(r) => _ = self.t.read(r),
                LogUpdate::Live => break,
                LogUpdate::Lost(e) => panic!("{e}"),
            }
        }
        self.follow = Some((f, rx));
        self
    }
    /// Closes the app and opens it again.
    fn restart(&mut self) -> &mut Self {
        let log: Log = serde_json::from_str(&serde_json::to_string(&self.t.log).unwrap()).unwrap();
        self.t = Tracker::resume(Saved::default(), log);
        self.t.refresh();
        self
    }
    fn run(&self) -> &Run {
        self.t.run().unwrap().0
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        self.follow = None;
        let _ = fs::remove_file(&self.log);
    }
}
/// Minutes and deaths in the first acts, and after them.
fn acts(r: &Run) -> Vec<(u32, u32)> {
    r.parts.iter().filter(|p| p.reached.is_some()).map(|p| (p.secs / 60, p.deaths)).collect()
}

#[test]
fn time_and_deaths_go_to_the_area_they_were_in() {
    let mut g = Game::new("areas");
    g.write(&[at(0, OPENING), at(1, SELECT), go(5, "G1_1"), level(12, "Tester", 2), go(15, "G1_town"), go(17, "G1_2"), died(20, "Tester"), died(21, "Stranger"), level(30, "Tester", 3)]);
    g.write(&[go(40, "G2_1"), go(70, "G1_2"), at(75, ": Tester has committed suicide."), go(80, "MapSunTemple"), level(90, "Tester", 4)]);
    let r = g.run();
    assert_eq!(acts(r), [(35 + 10, 2), (30, 0), (10, 0)]);
    assert_eq!((r.secs / 60, r.deaths, r.level), (85, 2, 4));
    let zones: Vec<_> = r.zones.iter().map(|z| (z.name(), z.secs / 60, z.visits, z.deaths)).collect();
    assert_eq!(zones[0], ("The Riverbank".into(), 10, 1, 0));
    assert_eq!(zones[2], ("Clearfell".into(), 33, 2, 2));
    assert_eq!(zones[4], ("Sun Temple".into(), 10, 1, 0));
    assert_eq!((r.at_level(3), r.at_level(9), r.missing_before()), (Some(25 * 60), None, None));
    assert_eq!(r.parts[1].reached, Some(35 * 60));
}

#[test]
fn only_time_in_the_game_counts() {
    let mut g = Game::new("closed");
    g.write(&[at(0, OPENING), go(1, "G1_1"), level(10, "Tester", 2)]);
    // Ten minutes in the character selection, and the same area again.
    g.write(&[at(20, SELECT), go(30, "G1_1")]);
    // A panel that hides the scene, and the area goes on.
    g.write(&[at(35, SELECT), at(40, "[SCENE] Set Source [The Riverbank]")]);
    // Closed without a word five minutes later. The app is closed too, and both start again the next hour.
    g.write(&[at(45, "@From Someone: hi")]).restart().write(&[at(110, OPENING), at(111, SELECT), go(115, "G1_2"), level(120, "Tester", 3)]);
    assert_eq!(g.run().secs / 60, 19 + 15 + 5);
    assert_eq!(acts(g.run()), [(39, 0)]);
    // Hours without a line are nobody playing either.
    g.write(&[go(125, "G1_4"), level(500, "Tester", 4)]);
    assert_eq!(g.run().secs / 60, 39 + 5);
}

#[test]
fn it_is_the_same_after_a_restart_and_when_all_is_read_again() {
    let mut g = Game::new("again");
    g.write(&[at(0, OPENING), go(1, "G1_1"), level(10, "Tester", 2), died(11, "Tester"), at(20, SELECT)]);
    let before = g.t.runs().to_vec();
    assert_eq!(g.restart().t.runs(), before);
    g.write(&[go(30, "G1_2"), level(35, "Tester", 3)]);
    let (all, saved) = (g.t.runs().to_vec(), g.t.log.events.len());
    // The same file, moved: it is read from its start.
    g.t.log.mark = None;
    g.write(&[]);
    assert_eq!((g.t.runs(), g.t.log.events.len()), (&all[..], saved));
    let mut fresh = Game::new("fresh");
    fresh.write(&[fs::read_to_string(&g.log).unwrap()]);
    assert_eq!(fresh.t.runs(), all);
}

#[test]
fn each_character_has_its_own_run() {
    let mut g = Game::new("characters");
    g.write(&[at(0, OPENING), go(0, "G1_1"), level(10, "First", 2), go(20, "G1_2"), level(60, "First", 3), at(80, SELECT)]);
    // The new one plays before its first level-up, which is what tells who it is.
    g.write(&[go(90, "G1_1"), level(95, "Second", 2), died(96, "Second"), level(100, "Second", 3), at(110, SELECT)]);
    let (now, last) = g.t.run().unwrap();
    assert_eq!((now.name.as_str(), now.secs / 60, now.deaths), ("Second", 20, 1));
    assert_eq!(last.map(|l| (l.name.as_str(), l.secs / 60, l.deaths)), Some(("First", 80, 0)));
    // Back to the first one hours later, and then a new one with the same name.
    g.write(&[go(220, "G1_2"), level(230, "First", 4), at(240, SELECT), go(320, "G1_1"), level(325, "First", 2)]);
    let runs: Vec<_> = g.t.runs().iter().map(|r| (r.name.as_str(), r.level, r.secs / 60)).collect();
    assert_eq!(runs, [("First", 4, 100), ("Second", 3, 20), ("First", 2, 5)]);
    g.t.forget();
    assert!(g.t.runs().is_empty() && g.t.run().is_none() && !g.t.names().contains(&"Second"));
}

#[test]
fn chat_cannot_pass_for_the_game() {
    for text in ["#Someone: Tester has been slain.", "Someone: ***** LOG FILE OPENING *****", ": Some One has been slain.", ": Tester has been slain. Haha"] {
        assert_eq!(parse(at(1, text).trim_end()), None, "{text}");
    }
    assert!(matches!(parse(at(1, OPENING).trim_end()), Some(Event::Away { .. })));
}

#[test]
fn a_long_log_is_quick_and_stays_small() {
    let mut g = Game::new("long");
    let mut lines = vec![at(0, OPENING)];
    for m in 1..20_000_u32 {
        lines.push(if m.is_multiple_of(250) { level(m, "Tester", (m / 250) as u8 + 1) } else { go(m, ["MapSunTemple", "HideoutLimestone", "MapRiver"][m as usize % 3]) });
    }
    g.write(&lines);
    // Nothing is kept of the moments between two areas.
    assert_eq!(g.t.log.events.len(), 19_999);
    let began = Instant::now();
    assert_eq!(autobuild_core::history::runs(&g.t.log, &g.t.characters), g.t.runs());
    assert!(began.elapsed() < Duration::from_millis(500));
}

fn map(minute: u32, id: &str, seed: u64) -> String {
    at(minute, &format!("Generating level 70 area \"{id}\" with seed {seed}"))
}
fn maps(g: &Game) -> Vec<(String, u32, u32, u32)> {
    g.run().maps.iter().map(|m| (m.name(), m.secs / 60, m.visits, m.deaths)).collect()
}

#[test]
fn a_map_goes_on_after_a_trip_to_town() {
    let mut g = Game::new("maps");
    let town = |m| go(m, "HideoutLimestone");
    g.write(&[at(0, OPENING), go(0, "G_Endgame_Town"), level(1, "Tester", 70), map(10, "MapSunTemple", 77), town(15), map(17, "MapSunTemple", 77), died(20, "Tester"), died(21, "Stranger"), town(22)]);
    // The same area right after it is another map, and so is one with an old seed in another area.
    g.write(&[map(30, "MapSunTemple", 78), town(34), map(40, "MapRiver", 77), town(60)]);
    let all = [("Sun Temple".into(), 10, 2, 1), ("Sun Temple".into(), 4, 1, 0), ("River".into(), 20, 1, 0)];
    assert_eq!(maps(&g), all);
    // Time in town belongs to no map, and the campaign has none.
    assert_eq!(g.run().secs / 60, 60);
    // Sun Temple has the only death. River takes the most time.
    let areas: Vec<_> = g.run().map_areas.iter().map(|a| (a.name.as_str(), a.maps, a.each() / 60, a.deaths)).collect();
    assert_eq!(areas, [("Sun Temple", 2, 7, 1), ("River", 1, 20, 0)]);
    // Back into a friend's map from before, after the app was closed.
    g.restart().write(&[map(61, "MapSunTemple", 78), town(63)]);
    assert_eq!(maps(&g)[1], ("Sun Temple".into(), 6, 2, 0));
    let before = maps(&g);
    g.t.log.mark = None;
    g.write(&[]);
    assert_eq!(maps(&g), before);
}

#[test]
fn maps_from_a_log_without_seeds_are_told_apart_by_what_came_between() {
    let mut g = Game::new("no-seeds");
    let old = |m, id: &str| at(m, &format!("Generating level 70 area \"{id}\""));
    g.write(&[at(0, OPENING), go(0, "G_Endgame_Town"), level(1, "Tester", 70), old(10, "MapSunTemple"), go(12, "HideoutLimestone"), old(14, "MapSunTemple"), old(20, "MapRiver"), old(25, "MapSunTemple"), go(30, "G1_1")]);
    assert_eq!(maps(&g), [("Sun Temple".into(), 8, 2, 0), ("River".into(), 5, 1, 0), ("Sun Temple".into(), 5, 1, 0)]);
}

#[test]
fn a_claimed_hideout_is_not_a_map() {
    let mut g = Game::new("claimed");
    g.write(&[level(0, "Tester", 45), go(1, "G4_town"), map(5, "MapHideoutShoreline_Claimable", 7), go(8, "G4_town"), level(9, "Tester", 46)]);
    assert_eq!(maps(&g), []);
}

#[test]
fn only_maps_keep_their_seed() {
    let seed = |id: &str, seed: &str| match parse(at(1, &format!("Generating level 70 area \"{id}\" with seed {seed}")).trim_end()) {
        Some(Event::Area { seed, .. }) => seed,
        e => panic!("{e:?}"),
    };
    assert_eq!(seed("MapSunTemple", "3000000001"), Some(3_000_000_001));
    // A number that is too large is not a reason to lose the area.
    assert_eq!([seed("MapSunTemple", "1"), seed("MapSunTemple", "99999999999999999999999"), seed("G1_2", "5"), seed("HideoutFelled", "5")], [None; 4]);
    // A saved log from before has none, and one without a seed is saved as it was then.
    let event = r#"{"Area":{"at":"2026/12/20 10:00:00","level":70,"id":"MapRiver"}}"#;
    let e: Event = serde_json::from_str(event).unwrap();
    assert_eq!(serde_json::to_string(&e).unwrap(), event);
}

/// The areas a character goes to, each this many minutes after its first one, and a level-up in the first.
fn plays(g: &mut Game, start: u32, name: &str, way: &[(u32, &str)]) {
    let mut lines = vec![at(start, SELECT)];
    for (i, (m, id)) in way.iter().enumerate() {
        lines.push(go(start + m, id));
        if i == 0 {
            lines.push(level(start + m + 1, name, 2));
        }
    }
    g.write(&lines).t.live = true;
    g.t.refresh();
}
fn race(g: &Game) -> Option<(String, i64)> {
    g.t.race().map(|r| (r.zone, r.ahead / 60))
}
fn at_zone(zone: &str, ahead: i64) -> Option<(String, i64)> {
    Some((zone.into(), ahead))
}

#[test]
fn the_race_goes_by_the_time_played_up_to_the_same_area() {
    let mut g = Game::new("race");
    plays(&mut g, 0, "First", &[(0, "G1_1"), (10, "G1_2"), (30, "G1_4"), (60, "G2_1")]);
    assert_eq!(race(&g), None, "there is nobody to race");
    plays(&mut g, 600, "Second", &[(0, "G1_1")]);
    assert_eq!(race(&g), None, "both began at 0");
    // An hour in the character selection is not time played.
    g.write(&[go(604, "G1_2"), at(605, SELECT), go(665, "G1_2")]);
    assert_eq!(race(&g), at_zone("Clearfell", 6));
    assert_eq!(g.t.race().unwrap().name, "First");
    // An area that the first one never saw changes nothing, and neither does going back.
    g.write(&[go(670, "G1_3"), go(675, "G1_1")]);
    assert_eq!(race(&g), at_zone("Clearfell", 6));
    g.write(&[go(700, "G1_4")]);
    assert_eq!(race(&g), at_zone("The Grelwood", -10));
    // The same after a restart, and when all of the log is read again.
    g.restart().write(&[]).t.live = true;
    assert_eq!(race(&g), at_zone("The Grelwood", -10));
    g.t.log.mark = None;
    g.write(&[]).t.live = true;
    assert_eq!(race(&g), at_zone("The Grelwood", -10));
    // In an act that the first one never saw, there is nothing to compare.
    g.write(&[go(705, "G2_1")]);
    assert_eq!(race(&g), at_zone("Vastiri Outskirts", 15));
    g.write(&[go(706, "G3_1")]);
    assert_eq!(race(&g), None);
    // Without the game's log nobody is being played.
    g.t.live = false;
    assert_eq!(race(&g), None);
}

#[test]
fn areas_in_another_order_do_not_upset_the_race() {
    let mut g = Game::new("order");
    // The Red Vale only came once Act 2 was done, so it says nothing about how far Act 1 was.
    plays(&mut g, 0, "First", &[(0, "G1_1"), (10, "G1_2"), (20, "G1_3"), (30, "G1_4"), (60, "G2_1"), (90, "G1_5"), (100, "G2_2")]);
    plays(&mut g, 600, "Second", &[(0, "G1_1"), (5, "G1_4")]);
    assert_eq!(race(&g), at_zone("The Grelwood", 25));
    g.write(&[go(610, "G1_2"), go(612, "G1_3"), go(615, "G1_5")]);
    assert_eq!(race(&g), at_zone("The Grelwood", 25));
    g.write(&[go(640, "G2_1"), go(650, "G1_5"), go(720, "G2_2")]);
    assert_eq!(race(&g), at_zone("Traitor's Passage", -20));
}

#[test]
fn the_race_ends_after_the_campaign() {
    let mut g = Game::new("finish");
    plays(&mut g, 0, "First", &[(0, "G1_1"), (100, "G6_1"), (120, "G_Endgame_Town"), (130, "MapRiver")]);
    plays(&mut g, 600, "Second", &[(0, "G1_1"), (100, "G6_1"), (110, "G_Endgame_Town")]);
    assert_eq!(g.t.race().unwrap().ahead, 600);
    g.write(&[go(715, "HideoutLimestone")]);
    assert!(g.t.race().is_some());
    g.write(&[go(720, "MapRiver"), go(730, "G_Endgame_Town")]);
    assert_eq!(race(&g), None);
}

#[test]
fn there_is_no_race_when_the_log_lacks_a_part() {
    // The first one was already level 9 when the log began.
    let mut g = Game::new("no-start");
    g.write(&[at(0, OPENING), go(0, "G1_1"), level(5, "First", 9), go(10, "G1_2")]);
    plays(&mut g, 600, "Second", &[(0, "G1_1"), (5, "G1_2")]);
    assert_eq!(race(&g), None);
    // The log was deleted in the middle, and levels went by before the new one.
    let mut g = Game::new("gap");
    plays(&mut g, 0, "First", &[(0, "G1_1"), (20, "G1_2")]);
    plays(&mut g, 600, "Second", &[(0, "G1_1"), (5, "G1_2")]);
    assert_eq!(race(&g), at_zone("Clearfell", 15));
    fs::write(&g.log, at(900, OPENING)).unwrap();
    g.write(&[go(901, "G1_4"), level(905, "Second", 8)]).t.live = true;
    g.t.refresh();
    assert_eq!(race(&g), None);
}
