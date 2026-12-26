//! How the state behaves for the player, whatever it is made of inside: what is kept, what is said and what the overlay does.
//! Not tested here: anything that needs the real pointer, clipboard, keys, file dialogs or websites.
//! What must survive an update of the app is in `keeps.rs`.

use super::builds::seconds;
use super::files::VIEW_WAITS;
use super::items::Short;
use super::*;
use crate::damage::{Counted, Told};
use crate::guide::passive::Looks;
use autobuild_core::build::{Build, Credit};
use autobuild_core::damage::{Effect, percent};
use autobuild_core::gear::Verdict;
use autobuild_core::log::Log;
use autobuild_core::own_notes::{Note, When};
use autobuild_core::rotation::{self, Choice, From};
use autobuild_core::stack::Stack;
use autobuild_core::store;
use autobuild_core::tracker::{Modes, Saved, gem_key};
use autobuild_core::waystone::{Defences, Whose};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Instant, SystemTime};

/// A home folder of its own, which is gone afterwards.
struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        static USED: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("autobuild-state-{}-{}", std::process::id(), USED.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("app")).unwrap();
        // The sites were asked just now, so they are not asked again.
        fs::write(d.join("app/popular.json"), format!(r#"{{"at":{},"items":[]}}"#, seconds())).unwrap();
        Home(d)
    }
    fn own(&self, name: &str) -> PathBuf {
        self.0.join("app").join(name)
    }
    fn kept(&self, name: &str) -> String {
        fs::read_to_string(self.own(name)).unwrap_or_default()
    }
    fn open(&self) -> App<'_> {
        let s = State::open(&egui::Context::default(), self.0.join("app"), self.0.clone(), vec![self.0.join("Documents")]);
        App { s, home: self }
    }
    /// Opens the app with this log chosen, and lets it read to the end.
    fn play(&self, lines: &[String]) -> App<'_> {
        self.log("Client.txt", lines);
        let mut s = self.open();
        s.post.send(Msg::LogFile(self.0.join("Client.txt")));
        until(&mut s, |s| s.tracker.live);
        s
    }
    fn log(&self, name: &str, lines: &[String]) -> PathBuf {
        let file = self.0.join(name);
        let mut f = OpenOptions::new().create(true).append(true).open(&file).unwrap();
        f.write_all(lines.concat().as_bytes()).unwrap();
        file
    }
    fn game(&self, documents: &str) -> PathBuf {
        let d = self.0.join(documents).join("My Games/Path of Exile 2");
        fs::create_dir_all(&d).unwrap();
        d
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The open app.
struct App<'a> {
    s: State,
    home: &'a Home,
}
impl App<'_> {
    /// The game writes this, and the app notices.
    fn happens(&mut self, line: String, seen: impl Fn(&State) -> bool) {
        self.home.log("Client.txt", &[line]);
        until(&mut self.s, seen);
    }
}
impl Drop for App<'_> {
    fn drop(&mut self) {
        self.s.files.writer.flush(); // nothing may be written after the folder is gone
    }
}
impl Deref for App<'_> {
    type Target = State;
    fn deref(&self) -> &State {
        &self.s
    }
}
impl DerefMut for App<'_> {
    fn deref_mut(&mut self) -> &mut State {
        &mut self.s
    }
}

fn until(s: &mut State, done: impl Fn(&State) -> bool) {
    let from = Instant::now();
    loop {
        s.pump();
        if done(s) {
            return;
        }
        assert!(from.elapsed() < Duration::from_secs(20), "it never happened. The app says: {:?}", s.say);
        thread::sleep(Duration::from_millis(2));
    }
}
fn tell(s: &mut State, m: Msg) {
    s.post.send(m);
    s.pump();
}
fn press(s: &mut State, k: Shortcut) {
    tell(s, Msg::Shortcut(k));
}

fn line(minute: usize, what: &str) -> String {
    format!("2026/12/20 {:02}:{:02}:00 1 a [INFO Client 1] {what}\r\n", 10 + minute / 60, minute % 60)
}
/// The nodes of the sample build in the order they are taken.
fn route(t: &Tracker) -> Vec<u32> {
    let mut route: Vec<_> = t.build().route.iter().filter(|r| r.1.0 == autobuild_core::build::Set::Shared).map(|(i, r)| (r.1, *i)).collect();
    route.sort();
    route.into_iter().map(|r| r.1).collect()
}
fn took(minute: usize, id: u32) -> String {
    line(minute, &format!("Successfully allocated passive skill id: {}, name: x", autobuild_core::data::GameData::get().node(id).unwrap().key))
}
fn entered(minute: usize) -> String {
    line(minute, "Generating level 11 area \"G1_12\" with seed 1")
}
/// A character of this level that follows the sample build, with one point left to spend.
fn levelled(name: &str, to: usize) -> Vec<String> {
    let nodes = route(&Tracker::new(Saved::default()));
    let mut out = vec![];
    for l in 2..=to {
        out.push(line(l * 2, &format!(": {name} (Shadow) is now level {l}")));
        if l < to {
            out.push(took(l * 2 + 1, nodes[l - 2]));
        }
    }
    out
}

const BOOTS: &str =
    "Item Class: Boots\nRarity: Rare\nStorm Trail\nFrayed Shoes\n--------\nEvasion Rating: 80\n--------\nRequires: Level 3\n--------\nItem Level: 40\n--------\n30% increased Movement Speed\n+60 to maximum Life\n";
/// What Path of Building saves for a level 12 Shadow with the first ten nodes of the sample build.
fn export() -> String {
    let nodes: Vec<_> = route(&Tracker::new(Saved::default())).iter().take(10).map(u32::to_string).collect();
    let tree = nodes.join(",");
    format!(
        r#"<PathOfBuilding2><Build level="12" className="Shadow" ascendClassName="None"/><Tree activeSpec="1"><Spec nodes="{tree}"/></Tree><Skills><SkillSet id="1"><Skill><Gem nameSpec="Spark"/></Skill></SkillSet></Skills></PathOfBuilding2>"#
    )
}

fn compared(s: &mut State) {
    s.compare(Some(BOOTS.into()));
    until(s, |s| s.items.until.is_some());
}

// ---- windows ----

fn screen(x: f32, y: f32, scale: f32) -> Monitor {
    Monitor { name: String::new(), origin: (x, y), size: (1920.0, 1080.0), scale }
}

#[test]
fn a_window_comes_back_only_where_it_can_be_reached() {
    let two = [screen(0.0, 0.0, 1.0), screen(-1920.0, 200.0, 1.0)];
    let ok = |x, y, m: &[Monitor]| reachable((x, y), 800.0, m);
    assert!(ok(100, 100, &two) && ok(-1500, 300, &two));
    assert!(ok(-8, -8, &two[..1]), "against the corner on Windows");
    assert!(ok(-600, 300, &two[..1]), "partly outside");
    assert!(!ok(-1500, 300, &two[..1]), "that screen is gone");
    assert!(!ok(-750, 300, &two[..1]) && !ok(1880, 300, &two[..1]), "too little to grab");
    assert!(!ok(100, 1070, &two[..1]) && !ok(100, -200, &two[..1]), "the title bar is outside");
    assert!(!ok(0, 0, &[]));
}

fn left() -> Monitor {
    screen(0.0, 0.0, 1.0)
}

// ---- saving ----

#[test]
fn a_first_start_asks_for_the_log_and_shows_the_map_around_the_character() {
    let home = Home::new();
    let mut s = home.open();
    s.pump();
    assert!(s.say.1 && s.say.0.starts_with("The game's log was not found. Choose Client.txt"), "{:?}", s.say);
    assert!(s.recentre && !s.settings.overlay && s.log.path.is_none() && s.overlay.glow_from.is_none());
    assert_eq!(s.monitor(), None);
    until(&mut s, |s| !s.builds.popular.busy && s.builds.popular.at > 0);
    assert!(s.builds.popular.wrong.is_empty(), "the sites were asked a moment ago");
}

#[test]
fn everything_is_back_after_a_restart() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    s.add_build(&export(), ["Mine".into(), "Someone".into()]);
    s.keep_view("Tree".into(), Some((1.0, 2.0, 0.5)));
    s.settings.league = "Hardcore".into();
    s.done("some step");
    s.save_all();
    let (me, followed) = (s.tracker.me.clone().unwrap(), s.tracker.build().id.clone());
    drop(s);

    let s = home.open();
    assert_eq!((s.tracker.build().id.as_str(), s.tracker.build().name.as_str()), (followed.as_str(), "Mine"));
    assert_eq!(s.settings.page.as_deref(), Some("Tree"));
    assert_eq!(s.settings.map, Some((1.0, 2.0, 0.5)));
    assert_eq!((s.settings.league.as_str(), s.tracker.ticked("some step")), ("Hardcore", Some(true)));
    assert_eq!(s.settings.log, Some(home.0.join("Client.txt")));
    assert!(!s.recentre, "the map was somewhere already");
    // Before the log is read again.
    let again = s.tracker.me.clone().unwrap();
    assert_eq!((again.name, again.level, again.have), (me.name, me.level, me.have));
}

#[test]
fn the_view_waits_before_it_is_saved_but_other_changes_do_not() {
    let home = Home::new();
    let mut s = home.open();
    s.keep_view("Gems".into(), None);
    s.pump();
    s.files.writer.flush();
    assert!(!home.own("state.json").exists());
    s.touch();
    s.pump();
    s.files.writer.flush();
    assert!(home.kept("state.json").contains("Gems"), "it goes along with the next save");

    s.keep_view("Tree".into(), None);
    s.files.view_unsaved = Instant::now().checked_sub(VIEW_WAITS);
    s.pump();
    s.files.writer.flush();
    assert!(home.kept("state.json").contains("Tree"));
}

#[test]
fn what_the_log_says_is_saved_at_once_when_caught_up_and_waits_after_that() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 5));
    s.files.writer.flush();
    assert!(home.kept("log.json").contains("Tester"));
    s.happens(line(50, ": Tester (Shadow) is now level 6"), |s| s.tracker.level() == 6);
    s.files.writer.flush();
    let level = |home: &Home| Tracker::resume(Saved::default(), store::load::<Log>(&home.own("log.json")).0.unwrap()).level();
    assert_eq!(level(&home), 5);
    s.save_all();
    assert_eq!(level(&home), 6);
}

#[test]
fn a_replaced_app_no_longer_writes() {
    let home = Home::new();
    let mut s = home.open();
    s.replaced = true;
    s.settings.league = "Old".into();
    s.save_all();
    assert!(!home.own("state.json").exists());
}

#[test]
fn unreadable_files_do_not_stop_the_app() {
    let home = Home::new();
    fs::write(home.own("state.json"), "{ half a fi").unwrap();
    fs::write(home.own("log.json"), "{ half a fi").unwrap();
    let s = home.open();
    assert!(s.tracker.build().is_sample());
    assert_eq!(home.kept("state-unreadable.json"), "{ half a fi");
    assert!(!home.own("state.json").exists() && !home.own("log.json").exists());
}

#[test]
fn forgetting_reads_the_log_again_and_leaves_nothing_behind() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 6));
    s.keep_view("Tree".into(), Some((1.0, 2.0, 0.5)));
    s.settings.league = "Hardcore".into();
    s.save_all();
    s.recentre = false;
    s.forget();
    assert!(!home.own("log.json").exists() && s.tracker.me.is_none() && s.recentre);
    assert_eq!((s.settings.page.clone(), s.settings.map, s.settings.league.as_str()), (None, None, "Hardcore"));
    assert_eq!(s.say, ("Reading your game log…".into(), false));
    until(&mut s, |s| s.tracker.live);
    assert_eq!(s.tracker.level(), 6);
}

#[test]
fn problems_from_other_threads_are_told() {
    let home = Home::new();
    let mut s = home.open();
    tell(&mut s, Msg::Unsaved("state.json could not be saved: full".into()));
    assert_eq!(s.say, ("state.json could not be saved: full".into(), true));
    tell(&mut s, Msg::NoDialog);
    assert_eq!(s.say, (dialog::NONE.into(), true));
    tell(&mut s, Msg::Update(Status::Checking));
    assert!(matches!(s.updates.status, Status::Checking));
}

// ---- the game's log ----

#[test]
fn catching_up_is_quiet_and_a_new_step_glows() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    assert_eq!(s.say, ("Live, waiting for the game".into(), false));
    assert!(s.recentre && s.overlay.glow_from.is_none());
    s.recentre = false;
    s.happens(entered(30), |s| s.tracker.log.area.is_some());
    assert!(s.say.0.starts_with("Live in ") && !s.recentre, "{:?}", s.say);
    s.overlay.glow_from = None;
    let next = route(&s.tracker)[6];
    s.happens(took(31, next), |s| s.tracker.got(next));
    assert!(s.recentre && s.overlay.glow_from.is_some());
}

#[test]
fn the_map_moves_to_the_character_once_unless_it_was_somewhere_already() {
    let home = Home::new();
    let level = [line(1, ": Tester (Shadow) is now level 2")];
    for (map, moves) in [(None, true), (Some((1.0, 2.0, 0.5)), false)] {
        let mut s = home.open();
        s.keep_view("Tree".into(), map);
        s.save_all();
        drop(s);
        let mut s = home.open();
        s.recentre = false;
        let log = home.log("Client.txt", &level);
        tell(&mut s, Msg::LogFile(log));
        until(&mut s, |s| s.tracker.live);
        assert_eq!(s.recentre, moves);
    }
}

#[test]
fn another_log_starts_over_and_the_same_one_does_not() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    let same = home.0.join("Client.txt");
    tell(&mut s, Msg::LogFile(same));
    assert_eq!(s.tracker.me.as_ref().map(|m| m.name.as_str()), Some("Tester"));
    // Not even while the other one cannot be read.
    tell(&mut s, Msg::LogFile(home.0.join("Other.txt")));
    assert!(s.tracker.me.is_none() && s.say.1, "{:?}", s.say);
    let other = home.log("Other.txt", &levelled("Second", 4));
    tell(&mut s, Msg::LogFile(other.clone()));
    until(&mut s, |s| s.tracker.live);
    assert_eq!((s.tracker.me.as_ref().unwrap().name.as_str(), s.tracker.level()), ("Second", 4));
    assert_eq!(s.settings.log, Some(other));
}

#[test]
fn an_older_reader_is_not_listened_to() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 3));
    let run = s.log.run;
    s.start_log();
    until(&mut s, |s| s.tracker.live);
    tell(&mut s, Msg::Log(run, LogUpdate::Lost("old".into())));
    assert!(!s.say.1, "{:?}", s.say);
    let run = s.log.run;
    tell(&mut s, Msg::Log(run, LogUpdate::Lost("new".into())));
    assert_eq!(s.say, ("The game's log could not be read: new".into(), true));
}

#[test]
fn a_missing_log_still_shows_the_character() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 5));
    s.save_all();
    drop(s);
    fs::remove_file(home.0.join("Client.txt")).unwrap();
    let s = home.open();
    assert!(s.say.1 && s.say.0.contains("This is your character as the app last saw it."), "{:?}", s.say);
    assert_eq!(s.tracker.level(), 5);
}

// ---- builds and characters ----

#[test]
fn an_added_build_is_followed() {
    let home = Home::new();
    let mut s = home.open();
    s.recentre = false;
    s.add_build("not a build", Default::default());
    assert!(s.builds.adding.1 && !s.builds.added && s.tracker.build().is_sample() && !s.recentre);
    s.add_build(&format!("  {}\n", export()), [format!(" {} ", "n".repeat(70)), "Someone".into()]);
    let b = s.tracker.build().clone();
    assert_eq!((b.name.as_str(), b.class.as_str(), b.url.clone()), ("n".repeat(60).as_str(), "Shadow", None));
    assert_eq!(b.credit, Credit::typed("Someone"));
    assert!(b.id.starts_with("own-") && s.builds.added && s.recentre);
    assert_eq!(s.builds.adding, (format!("Added {}. You are following it now.", b.name), false));
    assert_eq!(s.say, (format!("Now following {}.", b.name), false));
}

#[test]
fn builds_also_come_from_links_and_files() {
    let home = Home::new();
    let mut s = home.open();
    tell(&mut s, Msg::Fetched(Ok(export()), Default::default(), "https://pobb.in/abc".into()));
    assert_eq!(s.tracker.build().url.as_deref(), Some("https://pobb.in/abc"));
    tell(&mut s, Msg::Fetched(Err("pobb.in could not be reached.".into()), Default::default(), String::new()));
    assert_eq!(s.builds.adding, ("pobb.in could not be reached.".into(), true));
    s.add_build("https://pobb.in/abc", Default::default());
    assert_eq!(s.builds.adding, ("Getting the build…".into(), false));
    until(&mut s, |s| s.builds.adding.1);

    let file = home.0.join("saved.xml");
    fs::write(&file, export()).unwrap();
    tell(&mut s, Msg::BuildFile(file));
    assert_eq!((s.tracker.build().is_sample(), s.tracker.build().url.clone()), (false, None));
    tell(&mut s, Msg::BuildFile(home.0.join("gone.xml")));
    assert!(s.builds.adding.1);
}

#[test]
fn an_imported_character_is_used() {
    let home = Home::new();
    let mut s = home.open();
    s.recentre = false;
    s.import_character("nonsense");
    assert!(s.say.1 && !s.recentre && s.tracker.me.is_none());
    assert_eq!(s.source(None), None);
    s.import_character(&export());
    assert_eq!(s.say, ("Imported your level 12 Shadow with 10 passives.".into(), false));
    assert!(s.recentre && s.tracker.level() == 12);
    assert!(s.source(None).unwrap().starts_with("from Path of Building, "));
    assert_eq!(s.source(Some("Boots")), None);
}

#[test]
fn the_build_goes_in_the_game_and_out_again() {
    let home = Home::new();
    let mut s = home.open();
    tell(&mut s, Msg::PlannerFolder(home.0.join("app")));
    assert!(s.builds.planning.1 && s.builds.planning.0.starts_with("That is not the game's folder."));
    let count = |d: &Path| fs::read_dir(d.join("BuildPlanner")).map_or(0, |d| d.count());

    let first = home.game("Documents");
    s.show_in_game();
    assert!(!s.builds.planning.1 && s.builds.planning.0.contains(&s.tracker.build().name), "{:?}", s.builds.planning);
    assert_eq!((count(&first), s.settings.planned.clone()), (1, Some(s.tracker.build().id.clone())));

    let second = home.game("Elsewhere");
    tell(&mut s, Msg::PlannerFolder(second.clone()));
    assert_eq!((count(&first), count(&second)), (0, 1), "no older one is left behind");
    s.take_out_of_game();
    assert_eq!((count(&second), s.settings.planned.clone(), s.settings.planned_in.clone()), (0, None, None));
    assert_eq!(s.builds.planning, ("Taken out of the game.".into(), false));
}

#[test]
fn a_loot_filter_is_saved_only_when_asked() {
    let home = Home::new();
    let folder = home.game("Documents");
    let ours = folder.join("POE2 AutoBuild.filter");
    fs::write(folder.join("One.filter"), "Show\n").unwrap();
    let mut s = home.open();
    s.check_loot();
    until(&mut s, |s| s.loot.found.is_some());
    assert_eq!((s.own_filter(), s.loot_changed()), (Some("One.filter"), false), "the only one needs no choice");
    assert!(!ours.exists());

    fs::write(folder.join("Two.filter"), "Show\n").unwrap();
    s.save_filter();
    assert_eq!(s.loot.said, ("Choose the filter you use first.".into(), true));
    assert!(!ours.exists());
    s.settings.loot.under = Some("Two.filter".into());
    s.save_filter();
    assert!(!s.loot.said.1 && s.loot.said.0.contains("choose \"POE2 AutoBuild\""), "{:?}", s.loot.said);
    assert!(fs::read_to_string(&ours).unwrap().ends_with("Import \"Two.filter\"\n"));
    assert!(!s.loot_changed());

    s.tracker.browse = Some(60);
    s.tracker.refresh();
    s.check_loot();
    assert!(s.loot_changed());
    // A filter that is gone has to be chosen again, or the game would show an error.
    fs::remove_file(folder.join("Two.filter")).unwrap();
    fs::write(folder.join("Three.filter"), "Show\n").unwrap();
    s.save_filter();
    assert!(s.loot.said.1);
    s.save_all();
    drop(s);
    assert_eq!(home.open().settings.loot.under.as_deref(), Some("Two.filter"));
}

/// What the saved filter is for, from its second line.
fn filter_level(folder: &Path) -> String {
    fs::read_to_string(folder.join("POE2 AutoBuild.filter")).unwrap().lines().nth(1).unwrap_or_default().to_owned()
}

/// Ticks off the skill gem that the build needs next, so that the filter should look for another one.
fn got_gem(s: &mut State) {
    let t = &s.tracker;
    let next = t.build().gems.iter().find(|g| t.data.skill_level(&g.skill) <= t.level() && !t.has_gem(&g.skill, None)).map(|g| gem_key(&g.skill, None));
    let before = autobuild_core::loot::wants(t);
    s.done(&next.unwrap());
    assert!(autobuild_core::loot::wants(&s.tracker) != before);
    s.pump();
}

#[test]
fn a_saved_loot_filter_keeps_up_with_the_character() {
    let home = Home::new();
    let folder = home.game("Documents");
    fs::write(folder.join("One.filter"), "Show\n").unwrap();
    let ours = folder.join("POE2 AutoBuild.filter");
    let mut s = home.play(&levelled("Tester", 8));
    s.happens(line(40, ": Tester (Shadow) is now level 20"), |s| s.tracker.level() == 20);
    for _ in 0..5 {
        s.pump();
    }
    assert!(!ours.exists(), "it is never made without asking");
    s.save_filter();
    assert!(!s.loot.said.1, "{:?}", s.loot.said);
    assert!(filter_level(&folder).ends_with("level 20") && s.loot.load_until.is_none());

    // A level that is only looked at is not played.
    s.tracker.browse = Some(80);
    s.tracker.refresh();
    s.touch();
    s.pump();
    s.tracker.browse = None;
    s.tracker.refresh();
    assert!(filter_level(&folder).ends_with("level 20"));

    s.happens(line(41, ": Tester (Shadow) is now level 45"), |s| s.loot.load_until.is_some());
    assert!(filter_level(&folder).ends_with("level 45"));
    assert!(fs::read_to_string(&ours).unwrap().ends_with("Import \"One.filter\"\n"));
    assert_eq!(fs::read_to_string(folder.join("One.filter")).unwrap(), "Show\n");
    assert!(!s.loot.said.1 && s.loot.said.0.contains("/reloaditemfilter"), "{:?}", s.loot.said);

    press(&mut s, Shortcut::CopyLoad);
    assert!(s.loot.load_until.is_none(), "the line goes away once the command is copied");
    let copied = s.post.ctx.output(|o| o.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == "/reloaditemfilter")));
    assert!(copied);

    // Another filter under it is a change too.
    fs::write(folder.join("Two.filter"), "Show\n").unwrap();
    s.settings.loot.under = Some("Two.filter".into());
    s.touch();
    until(&mut s, |s| s.loot.load_until.is_some());
    assert!(fs::read_to_string(&ours).unwrap().ends_with("Import \"Two.filter\"\n"));

    s.settings.loot.by_hand = true;
    got_gem(&mut s);
    assert!(!s.loot.keeping_now() && filter_level(&folder).ends_with("level 45"), "it can be turned off");

    // One that the player deleted does not come back.
    fs::remove_file(&ours).unwrap();
    s.settings.loot.by_hand = false;
    s.touch();
    until(&mut s, |s| s.settings.loot.wants.is_empty());
    got_gem(&mut s);
    assert!(!ours.exists() && !s.loot.keeping_now());
}

#[test]
fn a_loot_filter_that_cannot_be_kept_up_says_why_once() {
    let home = Home::new();
    let folder = home.game("Documents");
    fs::write(folder.join("One.filter"), "Show\n").unwrap();
    let mut s = home.play(&levelled("Tester", 8));
    s.save_filter();
    fs::remove_file(folder.join("One.filter")).unwrap();
    s.happens(line(41, ": Tester (Shadow) is now level 45"), |s| s.loot.said.1);
    assert_eq!(s.loot.said.0, "The filter could not be brought up to date: your own filter is no longer there.");
    assert!(filter_level(&folder).ends_with("level 8") && s.loot.load_until.is_none());
    s.pump();
    s.pump();
    assert!(!s.loot.keeping_now(), "it does not go on trying by itself");
}

#[test]
fn a_chosen_folder_is_looked_at_before_anything_is_saved() {
    let home = Home::new();
    let mut s = home.open();
    tell(&mut s, Msg::FilterFolder(home.0.join("app")));
    assert!(s.loot.said.1);
    let folder = home.game("Elsewhere");
    fs::write(folder.join("One.filter"), "Show\n").unwrap();
    tell(&mut s, Msg::FilterFolder(folder.clone()));
    s.check_loot();
    until(&mut s, |s| s.loot.found.as_ref().is_some_and(|f| !f.is_empty()));
    assert!(!folder.join("POE2 AutoBuild.filter").exists());
    s.save_filter();
    assert!(folder.join("POE2 AutoBuild.filter").exists());
}

// ---- passives ----

/// Shows the map's tooltips for these passives, the one under the pointer and the clicked one, at a time in seconds.
fn look(ctx: &egui::Context, looks: &mut Looks, s: &mut State, time: f64, pointed: Option<u32>, picked: Option<u32>) -> String {
    let input = egui::RawInput { time: Some(time), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        looks.ask(ui, s);
        looks.at(ui, pointed, picked);
        for id in [pointed, picked].into_iter().flatten() {
            looks.tip(ui, id, Some(true));
        }
    });
    out.textures_delta.clear(); // nothing is really drawn
    let texts = out.shapes.iter().filter_map(|c| match &c.shape {
        egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("\n")
}
fn told(title: &str) -> Told {
    Told { title: title.into(), lines: vec![Effect::plain("+3.0% life")], way: vec![7], taken: false }
}

#[test]
fn a_passive_is_worked_out_once_the_pointer_rests_on_it() {
    let (home, ctx) = (Home::new(), egui::Context::default());
    let mut s = home.open();
    s.import_character(&export());
    s.items.exe = None; // no engine, the answers come from here
    let ids = route(&s.tracker);
    let mut looks = Looks::default();
    // On the way over many of them nothing is asked, however long it takes in all.
    for (i, id) in ids.iter().enumerate() {
        let shown = look(&ctx, &mut looks, &mut s, i as f64 * 0.1, Some(*id), None);
        assert!(shown.contains("Working out"), "{shown}");
    }
    let (time, a, b) = (ids.len() as f64 * 0.1, ids[0], ids[1]);
    assert_eq!(s.passives.asked, (0, None));
    look(&ctx, &mut looks, &mut s, time, Some(a), None);
    look(&ctx, &mut looks, &mut s, time + 0.2, Some(a), None);
    assert_eq!(s.passives.asked, (0, None));
    // Then once, although it is drawn many times.
    for i in 0..9 {
        look(&ctx, &mut looks, &mut s, time + 0.4 + f64::from(i), Some(a), None);
    }
    assert_eq!(s.passives.asked, (1, Some(a)));
    // An answer to an older question is not shown.
    look(&ctx, &mut looks, &mut s, time + 20.0, Some(b), None);
    look(&ctx, &mut looks, &mut s, time + 21.0, Some(b), None);
    s.passives.answered(1, told("old"));
    assert_eq!(s.passives.asked, (2, Some(b)));
    s.passives.answered(2, told("new"));
    let _ = look(&ctx, &mut looks, &mut s, time + 22.0, Some(b), None);
    let shown = look(&ctx, &mut looks, &mut s, time + 22.1, Some(b), None);
    assert!(shown.contains("new\n+3.0% life") && shown.contains("does not have it yet") && shown.contains("Your save: from Path of Building"), "{shown}");
    assert_eq!(looks.way().collect::<Vec<_>>(), [7]);
    // It is remembered, also for a click.
    look(&ctx, &mut looks, &mut s, time + 30.0, None, None);
    assert_eq!(s.passive(b), Some(told("new")));
    assert_eq!(s.passives.asked, (2, None));
}

#[test]
fn a_clicked_passive_keeps_its_answer_beside_another() {
    let (home, ctx) = (Home::new(), egui::Context::default());
    let mut s = home.open();
    s.import_character(&export());
    s.items.exe = None;
    let (a, b) = (route(&s.tracker)[0], route(&s.tracker)[1]);
    let mut looks = Looks::default();
    for i in 0..9 {
        look(&ctx, &mut looks, &mut s, f64::from(i), Some(b), Some(a));
    }
    // One after the other, so that neither takes the place of the other for ever.
    assert_eq!(s.passives.asked, (1, Some(b)));
    s.passives.answered(1, told("pointed"));
    look(&ctx, &mut looks, &mut s, 10.0, Some(b), Some(a));
    assert_eq!(s.passives.asked, (2, Some(a)));
    s.passives.answered(2, told("clicked"));
    look(&ctx, &mut looks, &mut s, 11.0, Some(b), Some(a));
    let shown = look(&ctx, &mut looks, &mut s, 12.0, Some(b), Some(a));
    assert!(shown.contains("pointed") && shown.contains("clicked"), "{shown}");
    // It stays on screen while the character changes, and then says what is right for that.
    look(&ctx, &mut looks, &mut s, 12.5, None, Some(a));
    s.set_rotation(Choice { no_flasks: true, ..Default::default() });
    look(&ctx, &mut looks, &mut s, 13.0, None, Some(a));
    assert_eq!(s.passives.asked, (3, Some(a)));
    assert!(look(&ctx, &mut looks, &mut s, 13.1, None, Some(a)).contains("Working out"));
    s.passives.answered(3, told("without flasks"));
    look(&ctx, &mut looks, &mut s, 13.2, None, Some(a));
    let shown = look(&ctx, &mut looks, &mut s, 13.3, None, Some(a));
    assert!(shown.contains("without flasks") && !shown.contains("clicked"), "{shown}");
}

#[test]
fn passives_are_worked_out_again_for_another_character_or_way_of_playing() {
    let home = Home::new();
    let mut s = home.open();
    let id = route(&s.tracker)[0];
    assert!(s.passive(id).unwrap().title.contains("save your character"));
    assert_eq!(s.passives.asked.0, 0);
    s.import_character(&export());
    s.items.exe = None;
    let ask = |s: &mut State, n: u64| {
        assert_eq!(s.passive(id), None);
        assert_eq!(s.passives.asked, (n, Some(id)));
        s.passives.answered(n, told("x"));
        assert!(s.passive(id).is_some());
    };
    ask(&mut s, 1);
    s.set_rotation(Choice { no_flasks: true, ..Default::default() });
    ask(&mut s, 2);
    // An answer that comes after such a change is about something else.
    s.set_rotation(Choice::default());
    assert_eq!(s.passive(id), None);
    s.set_rotation(Choice { no_flasks: true, ..Default::default() });
    assert_eq!(s.passive(id), None);
    s.passives.answered(3, told("late"));
    assert_eq!(s.passive(id), None);
}

// ---- items ----

#[test]
fn a_copied_item_is_compared_and_remembered() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    press(&mut s, Shortcut::Wear);
    assert_eq!(s.overlay.note, "Point at an item and press Ctrl+C first.");
    compared(&mut s);
    assert!(s.overlay.note.is_empty() && s.items.compared.is_some());
    // Without a saved character there is nothing to work the damage out from.
    assert!(matches!(&s.items.damage, Some(Damage::Unknown(why)) if why.contains("save your character")));

    press(&mut s, Shortcut::Wear);
    assert_eq!(s.overlay.note, "Remembered: you wear Storm Trail (Boots).");
    assert!(s.items.until.is_none() && s.items.damage.is_none());
    assert_eq!(s.items.compared.as_ref().unwrap().verdict, Verdict::Wearing);
    assert_eq!(s.wears()["Boots"].name, "Storm Trail");
    assert!(s.source(Some("Boots")).unwrap().starts_with("copied "));
}

#[test]
fn an_item_marked_before_the_log_is_known_goes_to_its_character() {
    let home = Home::new();
    let mut s = home.open();
    compared(&mut s);
    s.wear("Boots");
    assert!(s.items.worn.0.contains_key(""));
    let log = home.log("Client.txt", &levelled("Tester", 4));
    tell(&mut s, Msg::LogFile(log));
    until(&mut s, |s| s.tracker.live);
    assert!(s.items.worn.0.contains_key("Tester") && !s.items.worn.0.contains_key(""));
}

/// How many links the app asked the browser to open.
fn opened(s: &State) -> usize {
    s.post.ctx.output(|o| o.commands.iter().filter(|c| matches!(c, egui::OutputCommand::OpenUrl(_))).count())
}

#[test]
fn the_worth_key_only_works_while_an_item_shows() {
    let home = Home::new();
    let mut s = home.open();
    let press = |s: &mut State| tell(s, Msg::Key(Some(Signal::Similar)));
    press(&mut s);
    assert_eq!(opened(&s), 0, "nothing was copied");
    compared(&mut s);
    press(&mut s);
    assert_eq!(opened(&s), 1);
    tell(&mut s, Msg::Key(Some(Signal::Escape)));
    press(&mut s);
    assert_eq!(opened(&s), 1, "it was closed");
}

#[test]
fn solo_self_found_opens_no_trade_site_and_both_modes_are_remembered() {
    let home = Home::new();
    let mut s = home.open();
    assert_eq!(s.settings.modes, Modes::default(), "both are off at first");
    let modes = Modes { solo: true, hardcore: true };
    s.set_modes(modes);
    compared(&mut s);
    tell(&mut s, Msg::Key(Some(Signal::Similar)));
    s.see_similar();
    assert_eq!(opened(&s), 0);
    drop(s);
    let mut s = home.open();
    assert_eq!((s.settings.modes, s.tracker.modes), (modes, modes));
    s.set_modes(Modes::default());
    assert_eq!(s.tracker.modes, Modes::default());
}

#[test]
fn a_comparison_goes_away_and_old_answers_are_dropped() {
    let home = Home::new();
    let mut s = home.open();
    compared(&mut s);
    let asked = s.items.asked;
    tell(&mut s, Msg::Damage(asked - 1, Damage::Unknown("old".into())));
    assert!(!matches!(&s.items.damage, Some(Damage::Unknown(why)) if why == "old"));
    tell(&mut s, Msg::Damage(asked, Damage::Unknown("new".into())));
    assert!(matches!(&s.items.damage, Some(Damage::Unknown(why)) if why == "new"));
    assert!(s.items.until.is_some());
    tell(&mut s, Msg::Key(Some(Signal::Escape)));
    assert!(s.items.until.is_none() && s.items.compared.is_some());
    tell(&mut s, Msg::Damage(asked, Damage::Unknown("late".into())));
    assert!(s.items.until.is_none(), "it does not come back");

    s.items.until = Some(Instant::now());
    s.pump();
    assert!(s.items.until.is_none());
    // An item no build can wear closes the last comparison.
    compared(&mut s);
    tell(&mut s, Msg::Compared(None));
    assert!(s.items.until.is_none() && s.items.compared.is_some());
}

/// The answer about a ring with this name that was copied in the game and changes the damage by this much.
fn ring(s: &mut State, name: &str, by: f32) -> Short {
    s.compare(Some(format!("Item Class: Rings\nRarity: Rare\n{name}\nSapphire Ring\n--------\nItem Level: 40\n--------\n+90 to maximum Life\n")));
    until(s, |s| s.items.compared.as_ref().is_some_and(|r| r.gear.name == name));
    s.items.in_game = true;
    let e = Effect { text: format!("{} DPS with the boss rotation", percent(by.into())), good: (by.abs() >= 2.0).then_some(by > 0.0), change: Some(by) };
    let e = if e.good.is_none() { Effect { text: "About the same DPS with the boss rotation".into(), ..e } } else { e };
    let (id, plan) = (s.items.asked, s.plan());
    let round = rotation::round(&plan, &Default::default(), &Default::default());
    tell(s, Msg::Damage(id, Damage::Known(vec![e], Box::new(Counted { plan, round, slot: String::new(), other: None }))));
    s.items.in_short(false).unwrap()
}

#[test]
fn the_best_of_several_items_is_named() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    let a = ring(&mut s, "Storm Whorl", 8.0);
    assert_eq!((a.title.as_str(), a.change), ("Swap", Some(("+8% DPS".into(), Some(true)))));
    assert!(a.lines.len() <= 3 && a.lines.iter().any(|l| l.contains("mark it in the app")), "{:?}", a.lines);
    let b = ring(&mut s, "Grim Turn", -3.0);
    assert_eq!(b.title, "Keep yours");
    assert!(b.lines.contains(&"Most DPS of 2: Storm Whorl, +8%".to_owned()), "{:?}", b.lines);
    assert_eq!(ring(&mut s, "Rune Coil", -1.0).change, Some(("Same DPS".into(), None)), "a small change is no reason for either");
    // The same one again is not another one.
    ring(&mut s, "Grim Turn", -3.0);
    assert!(ring(&mut s, "Doom Loop", 9.0).lines.contains(&"The most DPS of 4 so far".to_owned()));
    // Another slot, or something new to compare with, starts over.
    s.items.until = None;
    compared(&mut s);
    assert!(s.items.in_short(false).unwrap().lines.iter().all(|l| !l.contains("DPS of")));
    s.wear("Boots");
    assert_eq!(s.items.in_short(false).unwrap().title, "You wear this");
    assert!(ring(&mut s, "Storm Whorl", 8.0).lines.iter().all(|l| !l.contains("DPS of")));
    s.follow_build(Build { id: "own-1".into(), name: "Other Build".into(), guide: None, ..Build::sample() });
    assert!(ring(&mut s, "Grim Turn", 3.0).lines.iter().all(|l| !l.contains("DPS of")), "another build counts other damage");
}

#[test]
fn the_title_says_which_hand_to_replace() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 40));
    let text = |name: &str, phys: &str| {
        format!("Item Class: Daggers\nRarity: Rare\n{name}\nGlass Shank\n--------\nPhysical Damage: {phys} (augmented)\nAttacks per Second: 1.40\n--------\nItem Level: 40\n--------\n60% increased Physical Damage\n")
    };
    let copy = |s: &mut State, name: &str, phys: &str| {
        s.compare(Some(text(name, phys)));
        until(s, |s| s.items.compared.as_ref().is_some_and(|r| r.gear.name == name));
    };
    for (name, phys, slot) in [("Weak Fang", "20-40", "Weapon 1"), ("Strong Fang", "30-60", "Weapon 2")] {
        copy(&mut s, name, phys);
        s.wear(slot);
    }
    copy(&mut s, "New Fang", "60-90");
    s.items.damage = Some(Damage::Working);
    assert_eq!(s.items.in_short(false).unwrap().title, "Swap", "it can still turn out to be the other one");
    let up = |by: f32| Effect { text: format!("{} DPS with your rotation", percent(by.into())), good: Some(true), change: Some(by) };
    let (id, plan) = (s.items.asked, s.plan());
    let round = rotation::round(&plan, &Default::default(), &Default::default());
    tell(&mut s, Msg::Damage(id, Damage::Known(vec![up(12.0)], Box::new(Counted { plan, round, slot: "Weapon 2".into(), other: Some(("Weapon 1".into(), up(4.0))) }))));
    let short = s.items.in_short(false).unwrap();
    assert_eq!((short.title.as_str(), short.change.unwrap().0.as_str(), short.lines[0].as_str()), ("Replace off hand", "+12% DPS", "Main hand: +4% DPS"));
    assert_eq!(short.lines.last().unwrap(), "Next to Off hand: Strong Fang");
    assert_eq!(s.items.compared.as_ref().unwrap().title(), "Swap it in: Off hand");
    s.items.compared.as_mut().unwrap().verdict = Verdict::Keep;
    assert_eq!(s.items.in_short(false).unwrap().title, "Keep both");
}

#[test]
fn an_answer_goes_with_the_pointer_and_says_when_there_is_none() {
    let home = Home::new();
    let mut s = home.open();
    ring(&mut s, "Storm Whorl", 8.0);
    let left = |s: &State| s.items.until.unwrap().saturating_duration_since(Instant::now());
    assert!(s.items.in_sight() && left(&s) > Duration::from_secs(15));
    tell(&mut s, Msg::LeftItem);
    assert!(left(&s) < Duration::from_secs(2));
    // One that is not ready yet stays until it was read.
    s.items.until = Some(Instant::now() + Duration::from_secs(20));
    s.items.damage = Some(Damage::Working);
    tell(&mut s, Msg::LeftItem);
    assert!(left(&s) > Duration::from_secs(15));

    tell(&mut s, Msg::NoItem("Why."));
    let short = s.items.in_short(true).unwrap();
    assert_eq!((short.title.as_str(), short.lines), ("Nothing to compare", vec!["Why.".to_owned()]));
    s.items.until = None;
    compared(&mut s);
    assert!(s.items.no_item.is_none() && !s.items.in_sight(), "one that was pasted shows in the window only");
}

#[test]
fn an_item_answers_after_enter_was_not_about_chat() {
    let home = Home::new();
    let mut s = home.open();
    let copy = |s: &mut State| {
        s.items.in_game = false;
        tell(s, Msg::Key(Some(Signal::Copy)));
        s.items.in_game
    };
    tell(&mut s, Msg::Key(Some(Signal::Enter)));
    assert!(!copy(&mut s), "chat is open");
    s.overlay.typing_from = Instant::now().checked_sub(Duration::from_secs(21));
    assert!(copy(&mut s), "it was another Enter");
    tell(&mut s, Msg::Key(Some(Signal::Enter)));
    assert!(copy(&mut s), "chat is closed");
}

#[test]
fn an_answer_belongs_to_its_item_and_to_the_game() {
    let home = Home::new();
    let mut s = home.open();
    // The key press before found nothing, and says so only now.
    compared(&mut s);
    let answer = s.items.compared.clone().map(Box::new);
    tell(&mut s, Msg::NoItem("Why."));
    let similar = opened(&s);
    s.key(Some(Signal::Similar));
    assert_eq!(opened(&s), similar, "there is no item to look for");
    tell(&mut s, Msg::Compared(answer));
    assert!(s.items.no_item.is_none());
    tell(&mut s, Msg::Key(Some(Signal::Similar)));
    assert_eq!(opened(&s), similar + 1);

    s.items.in_game = true;
    s.settings.overlay = true;
    tell(&mut s, Msg::Key(Some(Signal::Front(false))));
    assert!(s.items.in_sight());
    s.settings.overlay = false;
    tell(&mut s, Msg::Key(Some(Signal::Front(false))));
    assert!(!s.items.in_sight(), "it would cover another program");
}

#[test]
fn the_pointer_is_only_watched_while_an_answer_shows() {
    let home = Home::new();
    let mut s = home.open();
    let near = |s: &State| s.overlay.watched_near();
    let place = Some(((5.0, 5.0), 100.0, Instant::now() + Duration::from_secs(1)));
    ring(&mut s, "Storm Whorl", 8.0);
    s.watch_near(place);
    s.pump();
    assert_eq!(near(&s).unwrap().2, s.items.until.unwrap(), "as long as the answer");
    tell(&mut s, Msg::Key(Some(Signal::Escape)));
    assert!(near(&s).is_none());

    // It ends by itself.
    ring(&mut s, "Grim Turn", 8.0);
    s.watch_near(place);
    s.pump();
    s.items.until = Some(Instant::now());
    s.pump();
    assert!(near(&s).is_none());

    // One that is still being read keeps its place, and comparing that is turned off does not.
    s.watch_near(place);
    s.pump();
    assert!(near(&s).is_some());
    s.settings.no_compare = true;
    s.watch_keys();
    assert!(near(&s).is_none());
}

#[test]
fn the_answer_for_a_controller_does_not_go_by_the_pointer() {
    let home = Home::new();
    let mut s = home.open();
    s.settings.controller = true;
    s.compare(None);
    assert!(s.items.in_game && s.overlay.watched_near().is_none(), "the pointer is not where the item is");
    // Nor is an item taken for a worn one because the pointer was left over that slot.
    let over_ring = Some(((3440.0 - 300.0, 400.0), (3440.0, 1440.0)));
    assert_eq!(s.worn_at(over_ring), (false, None));
    s.settings.controller = false;
    assert_eq!(s.worn_at(over_ring), (true, Some("Ring 2")));
    s.settings.controller = true;
    // It goes with a backup.
    let file = home.0.join("low.json");
    s.backup_to(&file);
    s.settings.controller = false;
    tell(&mut s, Msg::LoadBackup(file));
    s.load_backup();
    assert!(s.settings.controller);
}

#[test]
fn what_the_player_sets_about_the_rotation_is_kept_for_each_build() {
    let home = Home::new();
    let mut s = home.open();
    s.follow_build(Build { id: "own-1".into(), name: "Other Build".into(), guide: None, ..Build::sample() });
    s.tracker.pick("sample");
    let by_build = s.plan();
    assert_eq!(by_build.from, From::Bosses);
    let mut c = Choice { no_flasks: true, ..Default::default() };
    *c.own() = Some(vec![("Whirling Blades".into(), 3)]);
    compared(&mut s);
    let asked = s.items.asked;
    s.set_rotation(c);
    assert!(s.items.asked > asked, "the damage is worked out again");
    s.save_all();
    drop(s);

    let mut s = home.open();
    let p = s.plan();
    assert_eq!((p.from, p.flasks, p.skills), (From::Player, false, vec![("Whirling Blades".to_owned(), 3)]));
    s.tracker.pick("own-1");
    assert_eq!((s.plan().from, s.plan().flasks), (From::Save, true));
    s.tracker.pick("sample");
    s.set_rotation(Choice::default());
    assert_eq!(s.plan(), by_build);
    assert!(s.settings.rotations.is_empty());
}

const WAYSTONE: &str = "Item Class: Waystones\nRarity: Magic\nBurning Waystone (Tier 5)\n--------\nMonster Level: 69\n--------\nItem Level: 70\n--------\nMonsters deal 17% of Damage as Extra Fire\n";

#[test]
fn a_copied_waystone_takes_the_place_of_the_item() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    let copy = |s: &mut State| {
        s.items.copied = None;
        s.compare(Some(WAYSTONE.into()));
        until(s, |s| s.items.copied.is_some());
        let Some(Copied::Waystone(w)) = s.items.copied.clone() else { panic!("{:?}", s.items.copied) };
        w
    };
    compared(&mut s);
    let asked = s.items.asked;
    let w = copy(&mut s);
    assert!(w.whose.is_none() && w.dangers.is_empty() && s.items.until.is_some());
    assert!(s.items.compared.is_none() && s.items.damage.is_none());
    tell(&mut s, Msg::Damage(asked, Damage::Unknown("late".into())));
    assert!(s.items.damage.is_none());
    // The keys for an item do nothing to it.
    tell(&mut s, Msg::Key(Some(Signal::Similar)));
    assert_eq!(opened(&s), 0);
    press(&mut s, Shortcut::Wear);
    assert!(s.wears().is_empty());

    // The numbers of the build, until there are some of the character.
    let stats = |fire: f64| HashMap::from([("FireResist".to_owned(), fire)]);
    s.tracker.add(Build { id: "own-1".into(), guide: None, defences: Defences::new(90, &stats(20.0)), ..Build::sample() });
    let w = copy(&mut s);
    assert_eq!((w.whose.unwrap().0, w.dangers[0].1[0].as_str()), (Whose::Build, "Fire resistance is 20%"));
    let mut own = Import { level: 40, class: s.tracker.build().class.clone(), at: stamp(SystemTime::now()), stats: stats(-10.0), ..Default::default() };
    s.tracker.saved.imports.insert(own.class.clone(), own.clone());
    s.tracker.refresh();
    assert_eq!(copy(&mut s).whose.unwrap().0, Whose::Build, "too low for maps");
    (own.level, own.file, own.origin) = (70, Some("Mine.xml".into()), Some(autobuild_core::pob::Origin::File("Mine.xml".into())));
    s.tracker.saved.imports.insert(own.class.clone(), own);
    s.tracker.refresh();
    let w = copy(&mut s);
    assert_eq!((w.whose.unwrap(), w.dangers[0].1[0].as_str()), ((Whose::Own("just now".into()), 70), "Fire resistance is -10%"));

    compared(&mut s);
    until(&mut s, |s| s.items.compared.is_some());
    assert!(s.items.copied.is_none());
    copy(&mut s);
    s.forget();
    assert!(s.items.copied.is_none() && s.items.until.is_none());
}

const ORBS: &str = "Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 3/20\n";

#[test]
fn copied_currency_takes_the_place_of_the_item_but_not_in_solo_self_found() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    let orbs = Copied::Stack(Stack { name: "Chaos Orb".into(), count: 3 });
    compared(&mut s);
    s.compare(Some(ORBS.into()));
    until(&mut s, |s| s.items.copied.is_some());
    assert_eq!(s.items.copied.as_ref(), Some(&orbs));
    assert!(s.items.compared.is_none() && s.items.damage.is_none() && s.items.until.is_some());
    // The key for similar items does nothing to it.
    s.see_similar();
    assert_eq!(opened(&s), 0);
    s.compare(Some(WAYSTONE.into()));
    until(&mut s, |s| matches!(s.items.copied, Some(Copied::Waystone(_))));
    tell(&mut s, Msg::Copied(Box::new(orbs.clone())));
    assert_eq!(s.items.copied.as_ref(), Some(&orbs));
    s.compare(Some(BOOTS.into()));
    until(&mut s, |s| s.items.compared.is_some());
    assert!(s.items.copied.is_none());

    // What shows goes away with the switch, and nothing new comes.
    tell(&mut s, Msg::Copied(Box::new(orbs.clone())));
    s.set_modes(Modes { solo: true, hardcore: false });
    assert!(s.items.copied.is_none() && s.items.until.is_none());
    tell(&mut s, Msg::Copied(Box::new(orbs.clone())));
    assert!(s.items.copied.is_none() && s.items.until.is_none() && s.items.no_item.is_none());
    s.set_modes(Modes::default());
    tell(&mut s, Msg::Copied(Box::new(orbs)));
    s.forget();
    assert!(s.items.copied.is_none() && s.items.until.is_none());
}

#[test]
fn a_copied_gem_shows_also_in_solo_self_found_and_without_the_line_about_its_class() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    s.set_modes(Modes { solo: true, hardcore: false });
    let gem = |s: &State| if let Some(Copied::Gem(g)) = &s.items.copied { g.name.clone() } else { String::new() };
    for (text, name) in
        [("Item Class: Skill Gems\nRarity: Gem\nWhirling Blades\n--------\nLevel: 3\n", "Whirling Blades"), ("Rarity: Gem\nCast on Critical\n--------\nLevel: 19\n--------\nSockets: G G\n", "Cast on Critical")]
    {
        s.items.until = None;
        compared(&mut s);
        s.compare(Some(text.into()));
        until(&mut s, |s| s.items.copied.is_some());
        assert!(gem(&s) == name && s.items.compared.is_none() && s.items.until.is_some());
    }
}

#[test]
fn a_copied_tablet_shows_also_in_solo_self_found() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    s.set_modes(Modes { solo: true, hardcore: false });
    compared(&mut s);
    s.compare(Some("Item Class: Tablet\nRarity: Normal\nRitual Tablet\n--------\nItem Level: 70\n--------\nAdds Ritual Altars to a Map (implicit)\n9 uses remaining (implicit)\n".into()));
    until(&mut s, |s| s.items.copied.is_some());
    assert!(matches!(&s.items.copied, Some(Copied::Tablet(t)) if t.uses == Some(9)));
    assert!(s.items.compared.is_none() && s.items.until.is_some());
    s.set_modes(Modes { solo: true, hardcore: true });
    assert!(s.items.copied.is_some());
    // One that cannot be read changes nothing.
    s.compare(Some("Item Class: Tablet\nRarity: Rare\nCut off".into()));
    s.compare(Some(BOOTS.into()));
    until(&mut s, |s| s.items.compared.is_some());
    assert!(s.items.copied.is_none());
}

// ---- the build of each character ----

/// A character that levels up after a break, which is how the app knows that it is the one being played.
fn plays(minute: usize, name: &str, class: &str, level: u8) -> String {
    line(minute, "[SCENE] Set Source [(unknown)]") + &line(minute + 1, "Generating level 1 area \"G1_1\" with seed 1") + &line(minute + 30, &format!(": {name} ({class}) is now level {level}"))
}
fn build_of(s: &State, who: &str) -> String {
    s.tracker.saved.roster.follows.get(who).map(|f| f.name.clone()).unwrap_or_default()
}

#[test]
fn builds_of_characters_and_groups_outlive_a_restart_and_an_earlier_version() {
    let home = Home::new();
    let mut s = home.play(&[plays(0, "First", "Shadow", 2)]);
    s.save();
    s.files.writer.flush();
    assert!(home.kept("characters.json").contains("First"), "noticed at the start, and saved without a click");
    s.add_build(&export(), ["Mine".into(), String::new()]);
    s.happens(plays(100, "Second", "Shadow", 2), |s| s.tracker.characters.current.as_deref() == Some("Second"));
    s.tracker.pick("sample");
    assert!(s.tracker.add_group("Main"));
    s.save_all();
    let state = home.kept("state.json");
    drop(s);

    // An earlier version saves without what it does not know, and does not touch the other file.
    assert!(!state.contains("Main"));
    let mut s = home.open();
    until(&mut s, |s| s.tracker.live);
    assert_eq!((build_of(&s, "First"), s.tracker.saved.roster.groups.len(), s.tracker.builds().count()), ("Mine".into(), 1, 2));
    s.happens(plays(200, "First", "Shadow", 3), |s| s.tracker.build().name == "Mine");
    assert_eq!(s.tracker.me.as_ref().unwrap().name, "First");
}

#[test]
fn groups_go_with_a_backup_and_not_in_a_report() {
    let home = Home::new();
    let mut s = home.play(&[plays(0, "First", "Shadow", 2)]);
    s.add_build(&export(), ["Mine".into(), String::new()]);
    s.tracker.add_group("Secret group");
    let file = home.0.join("b.json");
    tell(&mut s, Msg::SaveBackup(file.clone()));
    s.open_report();
    let report = s.report.text.clone().unwrap();
    assert!(!report.contains("Secret group") && !report.contains("First"));

    s.tracker.remove_group(0);
    s.tracker.pick("sample");
    tell(&mut s, Msg::LoadBackup(file.clone()));
    assert!(s.backup.ask.as_ref().unwrap().contains("1 group"));
    s.load_backup();
    assert_eq!((build_of(&s, "First"), s.tracker.saved.roster.groups.len()), ("Mine".into(), 1));
    s.swap_back();
    assert_eq!((build_of(&s, "First"), s.tracker.saved.roster.groups.len()), (Build::sample().name, 0));

    // A backup from before there were groups leaves the present ones alone.
    s.tracker.add_group("New");
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("roster");
    fs::write(&file, old.to_string()).unwrap();
    tell(&mut s, Msg::LoadBackup(file));
    assert!(!s.backup.ask.as_ref().unwrap().contains("group"));
    s.load_backup();
    assert_eq!((s.tracker.build().name.as_str(), s.tracker.saved.roster.groups[0].name.as_str()), ("Mine", "New"));
    assert!(s.tracker.missing_build().is_none());
}

#[test]
fn forgetting_leaves_no_character_in_the_last_good_copy() {
    let home = Home::new();
    let mut s = home.play(&[plays(0, "First", "Shadow", 2)]);
    s.save_all();
    assert!(home.kept("characters.json").contains("First"));
    s.forget();
    for file in ["characters.json", "characters.backup.json"] {
        assert!(home.own(file).is_file() && !home.kept(file).contains("First"), "{file}");
    }
}

// ---- the player's own notes ----

fn note(when: When, text: &str) -> Note {
    Note { when, text: text.into() }
}
fn here(s: &State) -> Vec<String> {
    s.notes_here().iter().map(|n| n.text.clone()).collect()
}

#[test]
fn own_notes_show_when_the_character_gets_there() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    s.own.notes.add(note(When::Zone("Freythorn".into()), "Zone"));
    s.own.notes.add(note(When::Level(9), "Level"));
    assert!(here(&s).is_empty());
    s.happens(entered(40), |s| s.tracker.here().is_some());
    assert_eq!(here(&s), ["Zone"]);
    s.happens(line(41, ": Tester (Shadow) is now level 9"), |s| s.tracker.level() == 9);
    assert_eq!(here(&s), ["Zone", "Level"]);
    s.happens(line(42, "Generating level 1 area \"G1_1\" with seed 1") + &line(43, ": Tester (Shadow) is now level 10"), |s| s.tracker.level() == 10);
    assert!(here(&s).is_empty());
}

#[test]
fn own_notes_outlive_a_restart_and_an_earlier_version() {
    let home = Home::new();
    let mut s = home.open();
    s.own.notes.add(note(When::Level(9), "Keep me"));
    s.save_own();
    s.save_all();
    drop(s);
    // An earlier version writes its saved state without anything it does not know, and leaves other files alone.
    assert!(!home.kept("state.json").contains("Keep me"));
    fs::write(home.own("state.json"), r#"{"settings":{},"saved":{}}"#).unwrap();
    let mut s = home.open();
    assert_eq!(s.own.notes.all().len(), 1);
    s.forget();
    s.delete_note(0);
    s.undo_delete();
    s.save_all();
    drop(s);
    assert_eq!(home.open().own.notes.all(), [note(When::Level(9), "Keep me")]);
}

#[test]
fn damaged_own_notes_are_put_aside_and_the_copy_is_used() {
    let home = Home::new();
    let mut s = home.open();
    for text in ["First", "Second"] {
        s.own.notes.add(note(When::Level(9), text));
        s.save_own();
    }
    s.save_all();
    drop(s);
    fs::write(home.own("my-notes.json"), "[{").unwrap();
    let s = home.open();
    assert_eq!(s.own.notes.all(), [note(When::Level(9), "First")]);
    assert_eq!(home.kept("my-notes-unreadable.json"), "[{");
}

#[test]
fn own_notes_go_with_a_backup_and_not_in_a_report() {
    let home = Home::new();
    let mut s = home.open();
    s.own.notes.add(note(When::Level(9), "Secret plan"));
    let file = home.0.join("b.json");
    tell(&mut s, Msg::SaveBackup(file.clone()));
    s.open_report();
    assert!(!s.report.text.as_ref().unwrap().contains("Secret plan"));
    s.delete_note(0);
    tell(&mut s, Msg::LoadBackup(file.clone()));
    s.load_backup();
    assert_eq!(s.own.notes.all(), [note(When::Level(9), "Secret plan")]);
    s.swap_back();
    assert!(s.own.notes.all().is_empty());

    // A backup from before there were notes leaves the present ones alone, and does not say otherwise.
    s.own.notes.add(note(When::Level(9), "New"));
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("notes");
    fs::write(&file, old.to_string()).unwrap();
    tell(&mut s, Msg::LoadBackup(file));
    assert!(!s.backup.ask.as_ref().unwrap().contains("note"));
    s.load_backup();
    assert_eq!(s.own.notes.all(), [note(When::Level(9), "New")]);
    // Swapping back leaves them alone too, with what was written in between.
    s.own.notes.add(note(When::Level(10), "Newer"));
    s.swap_back();
    assert_eq!(s.own.notes.all().len(), 2);
}

// ---- overlay ----

#[test]
fn without_keys_the_box_shows_for_a_while_after_a_point() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    tell(&mut s, Msg::Key(None));
    assert!(!s.overlay.keys_watched && s.overlay.note.starts_with("The tree key cannot be watched here"));
    let next = route(&s.tracker)[6];
    s.happens(took(30, next), |s| s.tracker.got(next));
    assert!(s.overlay.panel.open && s.overlay.box_until.is_some());
    s.overlay.box_until = Some(Instant::now());
    s.pump();
    assert!(!s.overlay.panel.open && s.overlay.box_until.is_none());
}

#[test]
fn a_death_says_what_is_missing_for_a_while() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 6));
    let died = |minute| line(minute, ": Tester has been slain.");
    let says = |s: &State| s.overlay.died.as_ref().map(|d| d.0.clone());
    s.happens(entered(30) + &died(31), |s| s.overlay.died.is_some());
    assert_eq!(says(&s).unwrap(), "When you died: 5 levels below the zone");

    // A second death starts its time again.
    s.overlay.died.as_mut().unwrap().1 = Instant::now() + Duration::from_secs(1);
    s.happens(died(32), |s| s.overlay.died.as_ref().is_some_and(|d| d.1 > Instant::now() + Duration::from_secs(5)));
    s.overlay.died.as_mut().unwrap().1 = Instant::now();
    s.pump();
    assert!(s.overlay.died.is_none(), "it goes away by itself");

    // With nothing missing, the line from the death before does not stay either.
    s.happens(died(33), |s| s.overlay.died.is_some());
    s.happens(line(34, ": Tester (Shadow) is now level 11") + &died(35), |s| s.overlay.died.is_none());

    s.happens(line(36, "Generating level 20 area \"G1_12\" with seed 1") + &died(37), |s| s.overlay.died.is_some());
    s.forget();
    assert!(s.overlay.died.is_none());
}

#[test]
fn a_death_names_the_age_of_the_saved_resistances() {
    let home = Home::new();
    let mut s = home.play(&[line(1, ": Tester (Shadow) is now level 60"), entered(2)]);
    let start = s.tracker.build().start(s.tracker.data);
    let have = vec![start, s.tracker.data.links(start)[0]];
    let at = crate::time::stamp(std::time::SystemTime::now() - Duration::from_secs(3 * 86400 + 60));
    s.tracker.import(autobuild_core::pob::Import { at, level: 60, class: "Shadow".into(), have, stats: [("FireResist".to_owned(), 40.0)].into(), ..Default::default() });
    s.happens(line(3, ": Tester has been slain."), |s| s.overlay.died.is_some());
    assert_eq!(s.overlay.died.as_ref().unwrap().0, "When you died: Fire 40% resistance (Path of Building, 3 days ago)");
}

#[test]
fn a_missed_tree_key_is_asked_about() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    s.settings.placement.scale = Some(0.1);
    tell(&mut s, Msg::Key(Some(Signal::Front(true))));
    assert!(s.overlay.keys_watched);
    let nodes = route(&s.tracker);
    s.happens(took(30, nodes[6]), |s| s.tracker.got(nodes[6]));
    assert!(s.overlay.panel.open && s.overlay.box_until.is_none());
    assert!(s.overlay.note.starts_with("Does P open your passive tree?"), "{}", s.overlay.note);
    s.choose_tree_key(b'K');
    assert!(s.overlay.note.is_empty() && s.tree_key() == b'K');
    // Entering a zone closes the tree, and a chosen key is not asked about again.
    s.happens(entered(31), |s| !s.overlay.panel.open);
    s.happens(line(32, ": Tester (Shadow) is now level 9"), |s| s.tracker.level() == 9);
    s.happens(took(33, nodes[7]), |s| s.tracker.got(nodes[7]));
    assert!(s.overlay.note.is_empty(), "{}", s.overlay.note);
}

#[test]
fn keys_open_and_close_the_tree() {
    let home = Home::new();
    let mut s = home.open();
    for (key, open) in [(Signal::TreeKey, true), (Signal::Escape, false), (Signal::TreeKey, true), (Signal::TreeKey, false)] {
        tell(&mut s, Msg::Key(Some(key)));
        assert_eq!(s.overlay.panel.open, open);
    }
}

#[test]
fn the_overlay_says_how_to_set_up_its_box() {
    let home = Home::new();
    let mut s = home.open();
    s.set_overlay(true);
    assert!(s.settings.overlay && s.overlay.note == "Press Alt+Shift+K with the passive tree open to set up the box.");
    s.set_overlay(false);
    assert!(!s.settings.overlay);
    s.settings.placement.scale = Some(0.1);
    s.set_overlay(true);
    assert!(s.overlay.note.is_empty());
}

#[test]
fn shortcuts_do_what_they_say() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    press(&mut s, Shortcut::Guide);
    assert!(s.raise);
    press(&mut s, Shortcut::Hide);
    assert!(s.overlay.hidden);
    press(&mut s, Shortcut::Hide);
    assert!(!s.overlay.hidden);
    for place in [4, 1, 2, 0] {
        press(&mut s, Shortcut::MoveCard);
        assert_eq!(s.settings.card_place, place);
    }
    press(&mut s, Shortcut::ToggleBox);
    assert!(s.overlay.panel.open && s.overlay.note == "Point at your last node and press Alt+Shift+A.");
    press(&mut s, Shortcut::ToggleBox);
    assert!(!s.overlay.panel.open);

    let next = s.node_label(s.tracker.next_path[0]);
    press(&mut s, Shortcut::CopyName);
    assert_eq!(s.overlay.note, format!("Copied \"{next}\". Paste it into the tree search in game."));
    let copied = s.post.ctx.output(|o| o.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if *t == next)));
    assert!(copied);

    // The overlay is not open, so nobody knows where the pointer is on it.
    for k in [Shortcut::SetUp, Shortcut::LineUp] {
        s.overlay.note.clear();
        press(&mut s, k);
        assert!(s.overlay.note.starts_with("The pointer's position cannot be read") && s.overlay.set_up.is_none());
    }
    s.settings.placement.scale = Some(0.1);
    press(&mut s, Shortcut::LineUp);
    assert_eq!(s.overlay.note, "No allocated node is known yet.");
}

#[test]
fn a_step_is_only_ticked_off_by_hand_when_the_log_cannot_show_it() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    assert_eq!(s.tracker.steps[0].tick, None);
    press(&mut s, Shortcut::Done);
    assert_eq!((s.overlay.note.as_str(), s.undo.clone()), ("This step finishes by itself when the game log shows it.", None));
    let next = route(&s.tracker)[6];
    s.happens(took(30, next), |s| s.tracker.got(next));
    let key = s.tracker.steps[0].tick.clone().expect("a step that can be ticked off");
    press(&mut s, Shortcut::Done);
    assert_eq!((s.undo.clone(), s.tracker.ticked(&key)), (Some(key), Some(true)));
}

#[test]
fn the_chosen_screen_is_used_while_it_is_there() {
    let home = Home::new();
    let mut s = home.open();
    s.monitors = ["A", "B"].map(|n| Monitor { name: n.into(), ..left() }).into();
    assert_eq!(s.monitor().unwrap().name, "A");
    s.settings.monitor = Some("B".into());
    assert_eq!(s.monitor().unwrap().name, "B");
    s.settings.monitor = Some("C".into());
    assert_eq!(s.monitor().unwrap().name, "A");
}

#[test]
fn a_copied_item_shows_on_the_screen_with_the_game() {
    let home = Home::new();
    let mut s = home.open();
    // The second is a larger screen with a scale of its own, right of the first.
    s.monitors = vec![Monitor { name: "A".into(), size: (1920.0, 1080.0), ..left() }, Monitor { name: "B".into(), origin: (1920.0, 0.0), size: (3840.0, 2160.0), scale: 2.0 }];
    let on = |s: &mut State, x: f32, y: f32| {
        // The Mac gives the pointer in points.
        let k = if crate::platform::POINTER_IN_POINTS && x >= 1920.0 { 2.0 } else { 1.0 };
        s.game_is_at((x / k, y / k));
        s.monitor().unwrap().name.clone()
    };
    s.settings.overlay = false;
    assert_eq!(on(&mut s, 2500.0, 1500.0), "B");
    assert_eq!(on(&mut s, 100.0, 100.0), "A");
    // On the edge between them, each pixel belongs to one.
    assert_eq!(on(&mut s, 1920.0, 500.0), "B");
    assert_eq!(on(&mut s, 1919.0, 500.0), "A");
    // Where there is no screen, the last one stays.
    assert_eq!(on(&mut s, 500.0, 1500.0), "A");

    // The overlay stays on the screen that was chosen for it. The card alone goes where the game is.
    s.settings.monitor = Some("A".into());
    assert_eq!(on(&mut s, 2500.0, 1500.0), "B");
    s.settings.overlay = true;
    assert_eq!(s.monitor().unwrap().name, "A");
    s.settings.monitor = None;
    assert_eq!(s.monitor().unwrap().name, "B");
}

#[test]
fn nodes_have_names() {
    let home = Home::new();
    let s = home.open();
    let start = s.tracker.build().start(s.tracker.data);
    assert!(s.node_label(start).starts_with("the ") && s.node_label(start).ends_with(" start"));
    assert_eq!(s.node_label(0), "");
}

#[test]
fn the_reports_on_builds_follow_the_prices_and_the_league() {
    let home = Home::new();
    let mut s = home.open();
    s.check_builds();
    assert!(s.builds.report.cost.contains("price not known"), "{}", s.builds.report.cost);
    let json = br#"{"league":"Now","at":5,"divine":100,"uniques":[["Belmund's Bane","Winged Dagger",50,900]],"other":[]}"#;
    s.prices.list = autobuild_core::prices::read(json).unwrap();
    s.builds.popular.builds = vec![s.tracker.build().clone()];
    s.check_builds();
    assert!(s.builds.report.cost.contains("at least 50 exalted"), "{}", s.builds.report.cost);
    assert_eq!(s.builds.popular.reports, std::slice::from_ref(&s.builds.report));
    s.settings.modes.solo = true;
    s.check_builds();
    assert!(!s.builds.report.cost.contains("exalted") && !s.builds.report.cost.contains("price"), "{}", s.builds.report.cost);
    s.settings.modes.solo = false;
    s.settings.league = "Other".into();
    s.check_builds();
    assert!(s.builds.report.cost.contains("price not known"));
}

#[test]
fn the_card_stays_aside_when_the_tree_was_open_for_a_moment() {
    let home = Home::new();
    let mut s = home.open();
    let m = Monitor { name: "One".into(), origin: (0.0, 0.0), size: (1920.0, 1080.0), scale: 1.0 };
    let screen = (1920.0, 1080.0);
    s.settings.card_place = 4;
    s.watch_sides(&m, screen);
    tell(&mut s, Msg::Rests(Some(Side::Left)));
    // The watcher only speaks up when something changes, and the pointer did not move.
    s.overlay.panel.open = true;
    s.watch_sides(&m, screen);
    s.overlay.panel.open = false;
    s.watch_sides(&m, screen);
    assert_eq!(s.overlay.used, Some(Side::Left));
    s.settings.card_stays = true;
    s.watch_sides(&m, screen);
    assert_eq!(s.overlay.used, None);
}

#[test]
fn an_item_copied_from_its_own_slot_is_worn() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 8));
    ring(&mut s, "Storm Whorl", 8.0);
    let r = s.items.compared.clone().unwrap();
    let news = |s: &State| s.items.in_short(false).unwrap();
    s.items.copied = Some(Copied::Stack(Stack { name: "Chaos Orb".into(), count: 3 }));
    tell(&mut s, Msg::Worn(Box::new(r.clone()), "Ring 2".into()));
    assert!(s.items.copied.is_none(), "the currency from before does not stay");
    assert_eq!((news(&s).title.as_str(), news(&s).lines), ("Remembered: you wear this", vec!["Ring 2. Other items are compared with it.".to_owned()]));
    assert!(s.items.in_sight() && s.items.damage.is_none());
    assert_eq!(s.wears()["Ring 2"].name, "Storm Whorl");

    // Looking at it again changes nothing, also not which of several items was the best.
    ring(&mut s, "Grim Turn", 5.0);
    let before = s.items.worn.clone();
    tell(&mut s, Msg::Worn(Box::new(r), "Ring 2".into()));
    assert_eq!(news(&s).title, "You wear this");
    assert_eq!(s.items.worn, before);
    assert!(ring(&mut s, "Doom Loop", 3.0).lines.iter().any(|l| l.starts_with("Most DPS of 2: Grim Turn")));
    // An answer about any other item says nothing about wearing it.
    s.compare(Some(BOOTS.into()));
    until(&mut s, |s| s.items.compared.as_ref().is_some_and(|r| r.gear.kind == "Boots"));
    assert_ne!(news(&s).title, "Remembered: you wear this");
}
mod host;
/// As a program of its own, the server only runs on Linux.
#[cfg(target_os = "linux")]
mod party;
mod share;
mod updates;

// ---- the numbers of each save ----

fn saved(at: &str, life: f64) -> Import {
    let t = autobuild_core::data::GameData::get();
    let start = t.class("Shadow").unwrap().start;
    Import { at: at.into(), level: 5, class: "Shadow".into(), have: vec![start, t.links(start)[0]], stats: [("Life".to_owned(), life)].into(), ..Default::default() }
}
fn lives(s: &State) -> Vec<u64> {
    s.tracker.points(Some("Tester")).iter().map(|p| p.numbers.life).collect()
}

#[test]
fn the_numbers_of_each_save_outlive_a_restart_and_a_damaged_file() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 5));
    for (at, life) in [("2026/12/21 10:00:00", 100.0), ("2026/12/21 11:00:00", 120.0)] {
        tell(&mut s, Msg::Saves(vec![saved(at, life)]));
        s.save_all();
    }
    drop(s);
    // An earlier version leaves the file alone.
    assert!(home.kept("over-time.json").contains("Tester") && !home.kept("state.json").contains("over_time"));
    let s = home.open();
    assert_eq!(lives(&s), [100, 120]);
    drop(s);
    fs::write(home.own("over-time.json"), "{\"points\":[{").unwrap();
    assert_eq!(lives(&home.open()), [100], "the last good copy");
    assert!(home.own("over-time-unreadable.json").exists());
}

#[test]
fn forgetting_and_backups_have_the_numbers_of_each_save() {
    let home = Home::new();
    let mut s = home.play(&levelled("Tester", 5));
    tell(&mut s, Msg::Saves(vec![saved("2026/12/21 10:00:00", 100.0)]));
    let file = home.0.join("backup.json");
    s.backup_to(&file);
    tell(&mut s, Msg::Saves(vec![saved("2026/12/21 11:00:00", 120.0)]));
    // A backup from before there were any leaves them as they are.
    let mut old: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(old.as_object_mut().unwrap().remove("over_time").is_some());
    let earlier = home.0.join("earlier.json");
    fs::write(&earlier, old.to_string()).unwrap();
    tell(&mut s, Msg::LoadBackup(earlier));
    s.load_backup();
    assert_eq!(lives(&s), [100, 120]);
    tell(&mut s, Msg::LoadBackup(file));
    s.load_backup();
    assert_eq!(lives(&s), [100]);
    s.swap_back();
    assert_eq!(lives(&s), [100, 120]);

    s.forget();
    s.files.writer.flush();
    assert!(lives(&s).is_empty());
    for file in ["over-time.json", "over-time.backup.json"] {
        assert!(home.own(file).is_file() && !home.kept(file).contains("Tester"), "{file}");
    }
}
