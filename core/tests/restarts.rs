//! Closes and opens the app at many moments of made-up sessions. What it knows must be the same as if it had never closed.

use autobuild_core::data::GameData;
use autobuild_core::follow::{LogUpdate, follow_log};
use autobuild_core::log::Log;
use autobuild_core::store;
use autobuild_core::tracker::{Saved, Step, Tracker};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        static USED: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("autobuild-restarts-{name}-{}-{}", std::process::id(), USED.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The same made-up numbers every time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % below
    }
}

/// A character levelled along the sample build, with refunds, zones, rewards, chat and a friend. Several lines share a second.
fn session(dice: &mut Dice) -> Vec<String> {
    let data = GameData::get();
    let t = Tracker::new(Saved::default());
    let mut route: Vec<_> = t.build().route.iter().filter(|r| r.1.0 == autobuild_core::build::Set::Shared).map(|(i, r)| (r.1, *i)).collect();
    route.sort();
    let mut out = vec![];
    for (n, (_, id)) in route.iter().enumerate().take(24) {
        let (minute, key) = (n * 7 + 1, &data.node(*id).unwrap().key);
        let mut say = |s: String| out.push(format!("2026/12/20 {:02}:{:02}:00 1 a [INFO Client 1] {s}\r\n", 10 + minute / 60, minute % 60));
        say(format!(": Tester (Shadow) is now level {}", n + 2));
        say(format!("Successfully allocated passive skill id: {key}, name: x"));
        match dice.roll(5) {
            0 => {
                say(format!("Successfully unallocated passive skill id: {key}, name: x"));
                say(format!("Successfully allocated passive skill id: {key}, name: x"));
            }
            1 => {
                say("Generating level 11 area \"G1_12\" with seed 1".into());
                say("[SCENE] Set Source [Freythorn]".into());
            }
            2 => say(": You have received a Passive Skill Point".into()),
            3 => say(format!(": Friend (Witch) is now level {}", n + 2)),
            _ => say("#Someone: grüße, is now level 9".into()),
        }
    }
    out
}

/// Opens the app, lets it read to the end of the log, and closes it. What it keeps goes through the disk.
fn open_and_close(dir: &Path, log: &Path) -> Tracker {
    let (state, kept) = (dir.join("state.json"), dir.join("log.json"));
    let mut t = Tracker::resume(store::load::<Saved>(&state).0.unwrap_or_default(), store::load::<Log>(&kept).0.unwrap_or_default());
    let (tx, rx) = channel();
    let f = follow_log(log.to_owned(), t.log.mark.clone(), Duration::from_millis(1), move |u| _ = tx.send(u));
    loop {
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            LogUpdate::Read(r) => _ = t.read(r),
            LogUpdate::Live => break,
            LogUpdate::Lost(e) => panic!("{e}"),
        }
    }
    drop(f);
    t.live = true;
    t.refresh();
    store::save(&state, &t.saved).unwrap();
    store::save(&kept, &t.log).unwrap();
    t
}
type Seen = (String, u8, Vec<u32>, Option<i32>, Vec<Step>, usize, Option<String>);
/// What the person would see.
fn seen(t: &Tracker) -> Seen {
    let me = t.me.as_ref().unwrap();
    let mut have: Vec<u32> = me.have.iter().copied().collect();
    have.sort();
    (me.name.clone(), me.level, have, me.free, t.steps.clone(), t.log.points, t.log.area.as_ref().and_then(|a| a.name.clone()))
}
fn never_closed(lines: &[String]) -> Tracker {
    let d = Dir::new("whole");
    let log = d.0.join("Client.txt");
    fs::write(&log, lines.concat()).unwrap();
    open_and_close(&d.0, &log)
}

#[test]
fn closing_the_app_at_any_moment_changes_nothing() {
    let mut dice = Dice(1);
    let lines = session(&mut dice);
    let want = never_closed(&lines);
    let all = lines.concat().into_bytes();
    for round in 0..6 {
        let d = Dir::new("cut");
        let log = d.0.join("Client.txt");
        // Cut anywhere, also in the middle of a line or of a letter.
        let mut cuts: Vec<usize> = (0..6).map(|_| dice.roll(all.len())).chain([all.len()]).collect();
        cuts.sort();
        let mut from = 0;
        let mut last = None;
        for to in cuts {
            fs::OpenOptions::new().create(true).append(true).open(&log).unwrap().write_all(&all[from..to]).unwrap();
            from = to;
            last = Some(open_and_close(&d.0, &log));
        }
        let got = last.unwrap();
        assert_eq!(got.log.events, want.log.events, "round {round}");
        assert_eq!(seen(&got), seen(&want), "round {round}");
    }
}

#[test]
fn a_log_that_is_trimmed_or_replaced_between_runs_loses_nothing() {
    let mut dice = Dice(2);
    let lines = session(&mut dice);
    let want = never_closed(&lines);
    for round in 0..6 {
        let d = Dir::new("trim");
        let log = d.0.join("Client.txt");
        let (mut from, mut to) = (0, 0);
        let mut last = None;
        while to < lines.len() {
            to = (to + 1 + dice.roll(20)).min(lines.len());
            fs::write(&log, lines[from..to].concat()).unwrap();
            last = Some(open_and_close(&d.0, &log));
            // Before the next run, the game drops some or all of what was read. Sometimes it cuts through one second.
            from += dice.roll(to - from + 1);
        }
        let got = last.unwrap();
        assert_eq!(got.log.events, want.log.events, "round {round}");
        assert_eq!(seen(&got), seen(&want), "round {round}");
    }
}

#[test]
fn a_damaged_file_costs_nothing_while_the_log_is_there() {
    let lines = session(&mut Dice(3));
    let want = never_closed(&lines);
    let d = Dir::new("damaged");
    let log = d.0.join("Client.txt");
    fs::write(&log, lines[..30].concat()).unwrap();
    open_and_close(&d.0, &log);
    fs::write(&log, lines[..50].concat()).unwrap();
    open_and_close(&d.0, &log);
    // The last good copy is from the run before. The game's log no longer has what that run read.
    fs::write(d.0.join("log.json"), "{\"events\":[{").unwrap();
    fs::write(&log, lines[30..].concat()).unwrap();
    assert_eq!(seen(&open_and_close(&d.0, &log)), seen(&want));
    // Both gone: the whole log is read.
    fs::write(&log, lines.concat()).unwrap();
    fs::write(d.0.join("log.json"), "").unwrap();
    fs::write(d.0.join("log.backup.json"), "").unwrap();
    assert_eq!(seen(&open_and_close(&d.0, &log)), seen(&want));
}

/// Going back to an older version must not lose the builds either.
#[test]
fn a_file_from_a_newer_version_still_loads() {
    let s: Saved = serde_json::from_str(r#"{"build":"sample","ticks":{"Tester":{"g:Spark":true}},"something_new":{"a":[1]}}"#).unwrap();
    assert!(s.ticks["Tester"]["g:Spark"]);
    let l: Log = serde_json::from_str(r#"{"events":[],"something_new":1}"#).unwrap();
    assert!(l.events.is_empty() && l.mark.is_none());
}
