//! What the app says after a death, from a log file that is written while it is followed.

use autobuild_core::data::GameData;
use autobuild_core::follow::{Follower, LogUpdate, follow_log};
use autobuild_core::pob::Import;
use autobuild_core::tracker::{Lacking, News, Saved, Tracker, gem_key};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

fn line(text: &str) -> String {
    format!("2026/12/20 10:00:00 1 a [INFO Client 1] {text}\n")
}
fn level(name: &str, level: u8) -> String {
    line(&format!(": {name} (Shadow) is now level {level}"))
}
fn enters(id: &str, level: u8) -> String {
    line(&format!("Generating level {level} area \"{id}\" with seed 1"))
}
fn died(name: &str) -> String {
    line(&format!(": {name} has been slain."))
}
const SAVED: &str = "2026/12/18 09:00:00";

/// The app following a Shadow called Tester, whose build wants two gems.
struct Game {
    log: PathBuf,
    t: Tracker,
    _follow: Follower,
    rx: Receiver<LogUpdate>,
}
impl Game {
    /// `stats` are the ones in Path of Building. Without any there is no saved character.
    fn new(lines: &[String], stats: &[(&str, f64)]) -> Self {
        static USED: AtomicUsize = AtomicUsize::new(0);
        let log = std::env::temp_dir().join(format!("autobuild-death-{}-{}.txt", std::process::id(), USED.fetch_add(1, Ordering::Relaxed)));
        fs::write(&log, lines.concat()).unwrap();
        let mut t = Tracker::new(Saved::default());
        let mut b = t.build().clone();
        b.id = "own".into();
        b.gems.retain(|g| g.skill == "Whirling Blades");
        assert_eq!(b.gems.len(), 1);
        t.add(b);
        if !stats.is_empty() {
            let start = t.build().start(t.data);
            let stats = stats.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
            assert!(t.import(Import { at: SAVED.into(), level: 2, class: "Shadow".into(), have: vec![start, t.data.links(start)[0]], stats, gems: vec![vec!["Spark".into()]], ..Default::default() }));
        }
        let (tx, rx) = channel();
        let follow = follow_log(log.clone(), None, Duration::from_millis(5), move |u| _ = tx.send(u));
        let mut g = Game { log, t, _follow: follow, rx };
        loop {
            match g.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                LogUpdate::Read(r) => assert_eq!(g.t.read(r), News::default(), "nothing is news while it catches up"),
                LogUpdate::Live => break,
                LogUpdate::Lost(e) => panic!("{e}"),
            }
        }
        g.t.live = true;
        g.t.refresh();
        g
    }
    /// The game writes these at once, and the app reads them.
    fn write(&mut self, lines: &[String]) -> Option<Lacking> {
        fs::OpenOptions::new().append(true).open(&self.log).unwrap().write_all(lines.concat().as_bytes()).unwrap();
        match self.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            LogUpdate::Read(r) => self.t.read(r).died,
            _ => panic!("the log was not read"),
        }
    }
    fn dies(&mut self) -> Option<String> {
        self.write(&[died("Tester")]).expect("a death").line("2 days ago")
    }
    /// The player has every gem the build wants.
    fn has_all_gems(mut self) -> Self {
        let row = self.t.gem_rows()[0].clone();
        self.t.tick(&gem_key(&row.skill, None), Some(true));
        row.supports(self.t.boss).iter().for_each(|s| self.t.tick(&gem_key(&row.skill, Some(s)), Some(true)));
        self
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.log);
    }
}
fn in_zone(at: u8, zone: u8, stats: &[(&str, f64)]) -> Game {
    Game::new(&[level("Tester", at), enters("G1_4", zone)], stats)
}
const CAPPED: [(&str, f64); 3] = [("FireResist", 75.0), ("ColdResist", 76.0), ("LightningResist", 75.0)];

#[test]
fn levels_below_the_zone() {
    assert_eq!(in_zone(60, 66, &CAPPED).has_all_gems().dies().unwrap(), "When you died: 6 levels below the zone");
    assert_eq!(in_zone(60, 64, &CAPPED).has_all_gems().dies().unwrap(), "When you died: 4 levels below the zone");
    assert_eq!(in_zone(75, 80, &CAPPED).has_all_gems().dies().unwrap(), "When you died: 5 levels below the zone", "also in maps");
}

#[test]
fn a_low_resistance_with_the_age_of_the_save() {
    let mut g = in_zone(60, 60, &[("FireResist", 40.0), ("ColdResist", 75.0), ("LightningResist", -12.0), ("ChaosResist", 0.0)]).has_all_gems();
    assert_eq!(g.dies().unwrap(), "When you died: Fire 40% and Lightning -12% resistance (Path of Building, 2 days ago)");
    let mut early = in_zone(44, 44, &[("FireResist", 0.0)]).has_all_gems();
    assert_eq!(early.dies(), None, "the campaign does not need them full yet");
}

#[test]
fn a_gem_that_can_be_taken_already() {
    let mut g = in_zone(60, 60, &CAPPED).has_all_gems();
    let row = g.t.gem_rows()[0].clone();
    g.t.tick(&gem_key(&row.skill, None), Some(false));
    assert_eq!(g.dies().unwrap(), "When you died: you could already use Whirling Blades");

    g.t.tick(&gem_key(&row.skill, None), Some(true));
    let support = row.supports(g.t.boss).iter().find(|s| GameData::get().version_at(s, 60).is_some_and(|v| v.tier > 0)).unwrap().clone();
    g.t.tick(&gem_key(&row.skill, Some(&support)), Some(false));
    assert_eq!(g.dies(), None, "the other four fill the sockets that it can have at this level");
    g.t.tick(&gem_key(&row.skill, row.supports(g.t.boss).last().map(String::as_str)), Some(false));
    let named = GameData::get().version_at(&support, 60).unwrap().name;
    assert_eq!(g.dies().unwrap(), format!("When you died: you could already use {named} with Whirling Blades"));
}

#[test]
fn gems_the_app_knows_nothing_about_are_not_called_missing() {
    let mut g = in_zone(60, 60, &[]);
    assert!(g.t.steps.iter().any(|s| s.title == "Get Whirling Blades"));
    assert_eq!(g.dies(), None);
}

#[test]
fn all_reasons_are_one_line() {
    let mut g = in_zone(60, 66, &[("FireResist", 40.0)]);
    assert_eq!(g.dies().unwrap(), "When you died: 6 levels below the zone, Fire 40% resistance (Path of Building, 2 days ago), you could already use Whirling Blades");
}

#[test]
fn nothing_when_nothing_is_missing() {
    let mut g = in_zone(60, 63, &CAPPED).has_all_gems();
    assert_eq!(g.dies(), None);
    let mut above = in_zone(60, 20, &CAPPED).has_all_gems();
    assert_eq!(above.dies(), None);
}

#[test]
fn points_to_spend_are_never_mentioned() {
    let mut g = Game::new(&(2..=12).map(|l| level("Tester", l)).chain([enters("G1_4", 12)]).collect::<Vec<_>>(), &[]);
    assert_eq!(g.t.me.as_ref().unwrap().free, Some(11));
    assert_eq!(g.dies(), None);
}

#[test]
fn two_deaths_in_a_row_each_count_for_their_own_zone() {
    let mut g = in_zone(60, 66, &CAPPED).has_all_gems();
    assert!(g.dies().unwrap().contains("6 levels"));
    assert!(g.dies().unwrap().contains("6 levels"));
    assert_eq!(g.write(&[level("Tester", 63)]), None);
    assert_eq!(g.dies(), None, "it caught up");
    // In one go, the last one counts.
    let last = g.write(&[enters("G1_4", 80), died("Tester"), enters("G1_4", 70), died("Tester")]).unwrap();
    assert!(last.line("").unwrap().contains("7 levels"));
}

#[test]
fn the_zone_is_the_one_the_character_died_in() {
    let mut g = in_zone(60, 66, &CAPPED).has_all_gems();
    let lacking = g.write(&[died("Tester"), enters("G1_town", 15)]).unwrap();
    assert!(lacking.line("").unwrap().contains("6 levels"));
}

#[test]
fn a_party_members_death_is_not_yours() {
    let mut g = in_zone(60, 66, &CAPPED);
    assert_eq!(g.write(&[died("Friend")]), None);
}

#[test]
fn a_death_from_before_the_app_was_opened_is_not_news() {
    // `new` checks that nothing is news while it reads this.
    let mut g = Game::new(&[level("Tester", 60), enters("G1_4", 66), died("Tester")], &CAPPED);
    assert_eq!(g.write(&[enters("G1_4", 66)]), None);
}

#[test]
fn a_character_of_another_class_is_not_measured_by_this_build() {
    let mut g = Game::new(&[line(": Other (Witch) is now level 60"), enters("G1_4", 66)], &[("FireResist", 10.0)]);
    g.t.choose_character("Other");
    let l = g.write(&[died("Other")]).unwrap();
    assert_eq!(l.line("").unwrap(), "When you died: 6 levels below the zone");
}

#[test]
fn hardcore_names_low_resistances_at_the_level_of_its_warning() {
    use autobuild_core::tracker::Modes;
    const COLD: [(&str, f64); 3] = [("FireResist", 75.0), ("ColdResist", 40.0), ("LightningResist", 75.0)];
    let after = |level: u8, hardcore: bool| {
        let mut g = in_zone(level, level, &COLD).has_all_gems();
        g.t.set_modes(Modes { hardcore, solo: false });
        g.dies().is_some_and(|l| l.contains("Cold 40%"))
    };
    assert_eq!([after(32, true), after(33, true), after(33, false), after(45, false)], [false, true, false, true]);
}
