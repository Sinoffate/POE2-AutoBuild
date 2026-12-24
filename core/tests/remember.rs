//! What the app remembers between runs, and how it continues in the game's log.

use autobuild_core::data::GameData;
use autobuild_core::follow::{Follower, LogUpdate, follow_log};
use autobuild_core::log::{Event, Log, PARSER};
use autobuild_core::pob::Import;
use autobuild_core::store;
use autobuild_core::tracker::{News, Saved, Tracker};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// A folder of its own for each test, removed when the test ends.
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("autobuild-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn line(minute: u32, text: &str) -> String {
    format!("2026/12/20 {:02}:{:02}:00 1 a [INFO Client 1] {text}\r\n", minute / 60, minute % 60)
}
fn level(minute: u32, name: &str, level: u8) -> String {
    line(minute, &format!(": {name} (Shadow) is now level {level}"))
}
fn area(minute: u32, id: &str) -> String {
    line(minute, &format!("Generating level 5 area \"{id}\" with seed 1"))
}
/// The first nodes of the sample build, in order.
fn nodes(n: usize) -> Vec<u32> {
    let t = Tracker::new(Saved::default());
    let mut r: Vec<_> = t.build().route.iter().filter(|r| r.1.0 == autobuild_core::build::Set::Shared).map(|(i, r)| (r.1, *i)).collect();
    r.sort();
    r.into_iter().take(n).map(|x| x.1).collect()
}
fn take(minute: u32, id: u32) -> String {
    let n = GameData::get().node(id).unwrap();
    line(minute, &format!("Successfully allocated passive skill id: {}, name: {}", n.key, n.name))
}
fn append(path: &Path, text: &str) {
    fs::OpenOptions::new().append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
}

/// The app without its windows: a tracker that follows a log.
struct Run {
    t: Tracker,
    rx: Receiver<LogUpdate>,
    _follow: Follower,
    /// Events that came from the log, before anything was left out.
    read: usize,
    news: Vec<News>,
}
impl Run {
    fn start(path: &Path, saved: Saved, log: Log) -> Self {
        let (tx, rx) = channel();
        let t = Tracker::resume(saved, log);
        let follow = follow_log(path.to_owned(), t.log.mark.clone(), Duration::from_millis(10), move |u| {
            let _ = tx.send(u);
        });
        Run { t, rx, _follow: follow, read: 0, news: vec![] }
    }
    fn next(&mut self) -> bool {
        match self.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            LogUpdate::Read(r) => {
                self.read += r.events.len();
                self.news.push(self.t.read(r));
                false
            }
            LogUpdate::Live => {
                self.t.live = true;
                self.t.refresh();
                true
            }
            LogUpdate::Lost(_) => false,
        }
    }
    fn until_live(mut self) -> Self {
        while !self.next() {}
        self
    }
    /// What is on disk after closing the app, read back.
    fn close(self) -> (Saved, Log) {
        let disk = serde_json::to_vec(&(&self.t.saved, &self.t.log)).unwrap();
        serde_json::from_slice(&disk).unwrap()
    }
}
fn levels(log: &Log) -> Vec<u8> {
    log.events.iter().filter_map(|e| if let Event::Level { level, .. } = e { Some(*level) } else { None }).collect()
}

#[test]
fn only_newer_lines_are_read_and_they_are_not_live() {
    let (d, n) = (Dir::new("newer"), nodes(2));
    let path = d.file("Client.txt");
    fs::write(&path, level(1, "Tester", 2) + &take(2, n[0]) + &area(3, "G1_4") + &line(4, "[SCENE] Set Source [The Grelwood]")).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();

    append(&path, &(level(5, "Tester", 3) + &take(6, n[1]) + &area(7, "G1_5")));
    let r = Run::start(&path, saved, log);
    let me = r.t.me.as_ref().expect("the character shows before the log is read");
    assert_eq!((me.name.as_str(), me.level, me.known), ("Tester", 2, 1));
    let a = r.t.log.area.as_ref().unwrap();
    assert_eq!((a.id.as_str(), a.name.as_deref()), ("G1_4", Some("The Grelwood")));

    let mut r = r.until_live();
    assert_eq!(r.read, 3);
    let me = r.t.me.as_ref().unwrap();
    assert_eq!((me.level, me.known), (3, 2));
    assert_eq!(r.t.log.points, 2);
    assert!(r.news.iter().all(|n| *n == News::default()), "catching up is not live: {:?}", r.news);

    append(&path, &(area(8, "G1_6") + &take(9, nodes(3)[2])));
    while r.t.log.points < 3 {
        r.next();
    }
    assert!(r.news.iter().any(|n| n.zone) && r.news.iter().any(|n| n.took == Some(nodes(3)[2])));
}

#[test]
fn an_unchanged_log_is_not_read_again() {
    let d = Dir::new("same");
    let path = d.file("Client.txt");
    fs::write(&path, level(1, "Tester", 2)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    let r = Run::start(&path, saved, log).until_live();
    assert_eq!((r.read, levels(&r.t.log)), (0, vec![2]));
}

#[test]
fn a_log_that_was_started_over_adds_to_what_is_known() {
    let d = Dir::new("over");
    let path = d.file("Client.txt");
    fs::write(&path, level(1, "Tester", 2) + &level(2, "Tester", 3)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    // The new file is longer than the old one, so its size alone does not give it away.
    fs::write(&path, level(10, "Tester", 4) + &level(11, "Tester", 5) + &level(12, "Tester", 6)).unwrap();
    let mut r = Run::start(&path, saved, log).until_live();
    assert_eq!(levels(&r.t.log), [2, 3, 4, 5, 6]);
    // The same while the app is open.
    r.news.clear();
    fs::write(&path, "").unwrap();
    let mut r = r.until_live();
    assert_eq!(levels(&r.t.log), [2, 3, 4, 5, 6]);
    assert!(r.news.iter().all(|n| *n == News::default()));
    // What the game writes from then on is live again.
    let id = nodes(1)[0];
    append(&path, &take(20, id));
    while r.t.log.points == 0 {
        r.next();
    }
    assert_eq!((levels(&r.t.log), r.news.last().unwrap().took), (vec![2, 3, 4, 5, 6], Some(id)));
}

#[test]
fn a_deleted_log_leaves_the_character() {
    let d = Dir::new("gone");
    let path = d.file("Client.txt");
    fs::write(&path, level(1, "Tester", 9)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    fs::remove_file(&path).unwrap();
    let mut r = Run::start(&path, saved, log);
    assert!(!r.next());
    assert_eq!(r.t.me.as_ref().unwrap().level, 9);
    fs::write(&path, "").unwrap();
    let r = r.until_live();
    assert_eq!(r.t.me.as_ref().unwrap().level, 9);
}

#[test]
fn a_shortened_log_counts_nothing_twice() {
    let (d, n) = (Dir::new("short"), nodes(3));
    let path = d.file("Client.txt");
    let end = take(2, n[0]) + &take(2, n[1]) + &level(3, "Tester", 3);
    fs::write(&path, level(1, "Tester", 2) + &end).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    // Its first lines were cut off, and it has one new line, in the same minute as the last one.
    fs::write(&path, end + &take(3, n[2])).unwrap();
    let r = Run::start(&path, saved, log).until_live();
    assert_eq!((r.t.log.events.len(), r.t.log.points, levels(&r.t.log)), (5, 3, vec![2, 3]));
}

#[test]
fn older_lines_that_come_back_go_first() {
    let d = Dir::new("older");
    let path = d.file("Client.txt");
    fs::write(&path, level(5, "Tester", 6)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    fs::write(&path, level(1, "Tester", 4) + &level(2, "Tester", 5) + &level(5, "Tester", 6) + &level(6, "Tester", 7)).unwrap();
    let r = Run::start(&path, saved, log).until_live();
    assert_eq!(levels(&r.t.log), [4, 5, 6, 7]);
}

#[test]
fn a_new_parser_reads_the_whole_log_once_more() {
    let d = Dir::new("parser");
    let path = d.file("Client.txt");
    fs::write(&path, level(1, "Tester", 2)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    fs::write(&path, level(10, "Tester", 3) + &level(11, "Tester", 4)).unwrap();
    let (saved, mut log) = Run::start(&path, saved, log).until_live().close();
    // As if an older version had misread level 3 and missed level 4.
    log.events.truncate(2);
    if let Event::Level { level, .. } = &mut log.events[1] {
        *level = 33;
    }
    log.mark.as_mut().unwrap().parser = PARSER - 1;
    let (saved, log) = Run::start(&path, saved, log).until_live().close();
    assert_eq!(levels(&log), [2, 3, 4], "level 2 is from a log that is gone, and stays");
    assert_eq!(Run::start(&path, saved, log).until_live().read, 0);
}

#[test]
fn half_a_line_at_the_end_is_read_once_it_is_whole() {
    let d = Dir::new("half");
    let path = d.file("Client.txt");
    let l = level(2, "Tester", 3);
    fs::write(&path, level(1, "Tester", 2) + &l[..40]).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    append(&path, &l[40..]);
    assert_eq!(levels(&Run::start(&path, saved, log).until_live().t.log), [2, 3]);
}

#[test]
fn chat_is_not_in_the_saved_file() {
    let d = Dir::new("chat");
    let path = d.file("Client.txt");
    fs::write(&path, level(1, "Tester", 2) + &line(2, "@From Bob: secret")).unwrap();
    let (_, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    let bytes = serde_json::to_string(&log).unwrap();
    assert!(!bytes.contains("secret") && !bytes.contains("Bob"), "{bytes}");
}

#[test]
fn a_mark_knows_its_own_log() {
    let d = Dir::new("mark");
    let (path, other) = (d.file("Client.txt"), d.file("Other.txt"));
    fs::write(&path, level(1, "Tester", 2)).unwrap();
    fs::write(&other, level(1, "Someone", 2)).unwrap();
    let (_, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    let m = log.mark.unwrap();
    assert!(m.is_for(&path) && !m.is_for(&other));
    fs::copy(&path, &other).unwrap();
    assert!(m.is_for(&other), "the same log in another place");
    fs::write(&path, "").unwrap();
    assert!(m.is_for(&path), "the same place, started over");
}

#[test]
fn the_chosen_character_and_build_come_back() {
    let d = Dir::new("chosen");
    let path = d.file("Client.txt");
    let witch = |m, l| line(m, &format!(": Hexer (Witch) is now level {l}"));
    fs::write(&path, level(1, "Tester", 2) + &level(200, "Tester", 3) + &witch(1000, 2) + &witch(1200, 3)).unwrap();
    let mut r = Run::start(&path, Saved::default(), Log::default()).until_live();
    assert_eq!(r.t.characters.current.as_deref(), Some("Hexer"));
    let mut own = r.t.build().clone();
    (own.id, own.name) = ("own".into(), "Mine".into());
    (own.class, own.ascendancy) = ("Witch".into(), "Lich".into());
    r.t.add(own);
    r.t.pick("sample");
    assert_eq!(r.t.build().id, "sample");
    // The sample is for another class, so choosing the character brings its own build back.
    r.t.choose_character("Hexer");
    assert_eq!((r.t.build().id.as_str(), r.t.me.as_ref().unwrap().name.as_str()), ("own", "Hexer"));
    let (saved, log) = r.close();
    let mut r = Run::start(&path, saved, log).until_live();
    assert_eq!((r.t.build().id.as_str(), r.t.me.as_ref().unwrap().name.as_str()), ("own", "Hexer"));
    r.t.forget();
    assert!(r.t.me.is_none() && r.t.log.events.is_empty() && r.t.log.mark.is_none());
    assert!(!serde_json::to_string(&r.t.saved).unwrap().contains("Hexer"));
    assert_eq!(r.t.builds().count(), 2, "builds stay");
}

#[test]
fn a_state_file_from_0_2_0_still_loads() {
    let s: Saved = serde_json::from_str(r#"{"builds":[],"build":"sample","ticks":{"Tester":{"g:Spark":true}},"imports":{},"weapons":[null,null]}"#).unwrap();
    assert!(s.ticks["Tester"]["g:Spark"]);
}

#[test]
fn a_damaged_file_falls_back_to_the_last_good_one() {
    let d = Dir::new("store");
    let f = d.file("state.json");
    assert_eq!(store::load::<Vec<u8>>(&f), (None, false));
    store::save(&f, &vec![1]).unwrap();
    store::save(&f, &vec![2]).unwrap();
    assert_eq!(store::load::<Vec<u8>>(&f), (Some(vec![2]), false));
    fs::write(&f, "[3").unwrap();
    assert_eq!(store::load::<Vec<u8>>(&f), (Some(vec![1]), true));
    // The damaged one never becomes the copy.
    fs::remove_file(&f).unwrap();
    assert_eq!(store::load::<Vec<u8>>(&f), (Some(vec![1]), false));
    store::save(&f, &vec![4]).unwrap();
    fs::write(&f, "").unwrap();
    assert_eq!(store::load::<Vec<u8>>(&f), (Some(vec![1]), true));
    store::remove(&f).unwrap();
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 0);
}

#[test]
fn writing_in_the_background_keeps_the_order_and_reports_problems() {
    let d = Dir::new("writer");
    let (tx, rx) = channel();
    let w = store::Writer::new(move |f, e| tx.send((f.to_owned(), e.to_string())).unwrap());
    let f = d.file("log.json");
    for i in 0..20 {
        w.save(&f, &vec![i]);
    }
    w.flush();
    assert_eq!(store::load::<Vec<u8>>(&f), (Some(vec![19]), false));
    assert!(rx.try_recv().is_err());
    let nowhere = d.file("missing/log.json");
    w.save(&nowhere, &vec![1]);
    w.flush();
    assert_eq!(rx.try_recv().unwrap().0, nowhere);
}

/// Levels the character up along the build, spending every point.
fn play(from: u8, to: u8) -> String {
    let n = nodes(to as usize);
    (from..=to).map(|l| level(l as u32 * 2, "Tester", l) + &take(l as u32 * 2 + 1, n[l as usize - 2])).collect()
}

#[test]
fn unspent_points_and_the_first_step_survive_a_restart_and_a_deleted_log() {
    let d = Dir::new("points");
    let path = d.file("Client.txt");
    let gain = line(50, ": You have received 2 Weapon Set Passive Skill Points");
    fs::write(&path, play(2, 10) + &gain + &level(51, "Tester", 11)).unwrap();
    let r = Run::start(&path, Saved::default(), Log::default()).until_live();
    let seen = |t: &Tracker| {
        let m = t.me.as_ref().unwrap();
        (m.from_start, m.free, t.characters.get("Tester").unwrap().set_points, t.steps[0].clone())
    };
    let before = seen(&r.t);
    assert_eq!((before.0, before.1, before.2), (true, Some(3), 2));
    let (saved, log) = r.close();
    let r = Run::start(&path, saved, log).until_live();
    assert_eq!(seen(&r.t), before);
    let (saved, log) = r.close();
    // The next log goes on where the old one ended.
    fs::write(&path, take(60, nodes(10)[9]) + &level(61, "Tester", 12)).unwrap();
    let r = Run::start(&path, saved, log).until_live();
    let after = seen(&r.t);
    assert_eq!((after.0, after.1, after.2), (true, Some(3), 2));
}

#[test]
fn levels_missed_between_two_logs_leave_the_points_unknown() {
    let d = Dir::new("gap");
    let path = d.file("Client.txt");
    fs::write(&path, play(2, 5)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    // Levels 6 to 8 were in a log that was deleted before the app saw it.
    fs::write(&path, level(100, "Tester", 9)).unwrap();
    let r = Run::start(&path, saved, log).until_live();
    let me = r.t.me.as_ref().unwrap();
    assert_eq!((me.level, me.known, me.from_start, me.free), (9, 4, false, None));
    let s = r.t.steps.iter().find(|s| s.title.starts_with("Take ")).unwrap();
    assert!(s.maybe_owned && s.detail.contains("missing some"), "{s:?}");
    // It stays that way after a restart, until a saved character says what was taken.
    let (saved, log) = r.close();
    let mut r = Run::start(&path, saved, log).until_live();
    assert_eq!(r.t.me.as_ref().unwrap().free, None);
    let have = std::iter::once(r.t.build().start(r.t.data)).chain(nodes(8)).collect();
    r.t.import(Import { at: "2026/12/20 01:50:00".into(), level: 9, class: "Shadow".into(), have, ..Default::default() });
    append(&path, &level(120, "Tester", 10));
    while r.t.me.as_ref().unwrap().level < 10 {
        r.next();
    }
    assert_eq!(r.t.me.as_ref().unwrap().free, Some(1));
}

#[test]
fn levels_missed_before_a_log_that_starts_empty_are_noticed_too() {
    let d = Dir::new("empty-gap");
    let path = d.file("Client.txt");
    fs::write(&path, play(2, 5)).unwrap();
    let (saved, log) = Run::start(&path, Saved::default(), Log::default()).until_live().close();
    // The log was deleted, and the app opens before the game has written anything that counts.
    fs::write(&path, line(90, "Connecting to instance server")).unwrap();
    let (saved, log) = Run::start(&path, saved, log).until_live().close();
    append(&path, &level(100, "Tester", 9));
    let r = Run::start(&path, saved, log).until_live();
    let me = r.t.me.as_ref().unwrap();
    assert_eq!((me.level, me.from_start, me.missed, me.free), (9, false, true, None));
}
