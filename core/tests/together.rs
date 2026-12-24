//! What came after 1.0.0, two or more features at a time: the death line, own notes, solo and hardcore, bosses, the route,
//! a build for each character, groups, backups, signed updates and the rotation.

use autobuild_core::backup::{Backup, MOST, Portable};
use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::gear::{Gear, Verdict, Worn, compare};
use autobuild_core::log::{Event, Mark, Read};
use autobuild_core::own_notes::{Note, OwnNotes, When};
use autobuild_core::roster::Roster;
use autobuild_core::rotation::{Choice as Rotation, From, Plan};
use autobuild_core::tracker::{Modes, News, Saved, Tracker, gem_key};
use autobuild_core::update::{Update, newer, ours};
use std::collections::BTreeMap;

const SHADOW: (&str, &str) = ("Sneaky", "Shadow");
const OTHER: (&str, &str) = ("Second", "Shadow");
const WITCH: (&str, &str) = ("Hexer", "Witch");

fn at(minute: usize) -> String {
    format!("2026/12/{:02} {:02}:{:02}:00", 1 + minute / 1440, minute / 60 % 24, minute % 60)
}
fn named(id: &str, class: &str) -> Build {
    let mut b = Build::sample();
    (b.id, b.name, b.class) = (id.into(), format!("Build {id}"), class.into());
    if class != "Shadow" {
        b.ascendancy = "Lich".into();
    }
    b.guide = None;
    b
}
/// The build with only one of its skills, so that the gem to get tells which build is asked.
fn only(id: &str, skill: &str) -> Build {
    let mut b = named(id, "Shadow");
    b.gems.retain(|g| g.skill == skill);
    assert_eq!(b.gems.len(), 1, "{skill}");
    b
}
/// The sample, with two sets of gems.
fn staged(id: &str) -> Build {
    let mut b = named(id, "Shadow");
    b.gem_sets = vec![b.gems.clone(), b.gems.clone()];
    b.check = serde_json::from_value(serde_json::json!({ "level": 90, "trees": [], "gems": [{ "name": "Early" }, { "name": "Late" }], "items": [] })).unwrap();
    b
}

/// The app and a game that goes on, a minute at a time.
struct Game {
    t: Tracker,
    minute: usize,
}
impl Game {
    fn new(saved: Saved) -> Self {
        let mut t = Tracker::new(saved);
        t.live = true;
        Game { t, minute: 0 }
    }
    /// Two Shadows and a Witch, each with a build. The Witch is being played.
    fn three() -> Self {
        let mut g = Game::new(Saved::default());
        g.plays(SHADOW, 60);
        g.t.add(only("one", "Whirling Blades"));
        g.plays(OTHER, 60);
        g.t.add(only("two", "Despair"));
        g.plays(WITCH, 60);
        g.t.add(named("witch", "Witch"));
        g
    }
    fn at(&mut self) -> String {
        self.minute += 1;
        at(self.minute)
    }
    fn read(&mut self, events: Vec<Event>) -> News {
        let mark: Mark = serde_json::from_str(r#"{"path":"","pos":0,"tail":"","parser":0}"#).unwrap();
        self.t.read(Read { events, mark, whole: false })
    }
    fn level(&mut self, (name, class): (&str, &str), level: u8) -> Event {
        Event::Level { at: self.at(), name: name.into(), class: class.into(), level }
    }
    fn area(&mut self, id: &str, level: u8) -> Event {
        Event::Area { at: self.at(), level, id: id.into() }
    }
    fn death(&mut self, name: &str) -> Event {
        Event::Death { at: self.at(), name: name.into() }
    }
    /// Another evening, so that the characters are not taken for a party.
    fn plays(&mut self, who: (&str, &str), level: u8) {
        self.minute += 120;
        let e = vec![Event::Away { at: at(self.minute) }, self.level(who, level)];
        self.read(e);
        assert_eq!(self.t.characters.current.as_deref(), Some(who.0));
    }
    fn enters(&mut self, id: &str, level: u8) {
        let e = self.area(id, level);
        self.read(vec![e]);
    }
    fn dies(&mut self, name: &str) -> Option<String> {
        let e = self.death(name);
        self.read(vec![e]).died.and_then(|l| l.line("today"))
    }
    fn titles(&self) -> Vec<&str> {
        self.t.steps.iter().map(|s| s.title.as_str()).collect()
    }
    fn step(&self, title: &str) -> bool {
        self.titles().iter().any(|t| t.contains(title))
    }
    fn now(&self) -> (&str, &str) {
        (self.t.me.as_ref().map_or("", |m| &m.name), &self.t.build().id)
    }
    /// The visit of the route that can be ticked.
    fn visit(&self) -> Option<String> {
        self.t.steps.iter().find_map(|s| s.tick.clone().filter(|k| k.starts_with("w:")))
    }
}
fn text(when: When, text: &str) -> Note {
    Note { when, text: text.into() }
}
fn notes(all: Vec<&Note>) -> Vec<&str> {
    all.into_iter().map(|n| n.text.as_str()).collect()
}

#[test]
fn a_death_right_after_a_switch_goes_by_the_new_characters_build() {
    let mut g = Game::three();
    // The app can only speak about gems once one was ticked.
    for who in ["Sneaky", "Second"] {
        g.t.choose_character(who);
        g.t.tick(&gem_key("Spark", None), Some(true));
    }
    g.plays(SHADOW, 61);
    assert_eq!(g.dies("Sneaky").unwrap(), "When you died: you could already use Whirling Blades");
    g.minute += 120;
    // The game wrote all of this before the app looked again.
    let e = vec![Event::Away { at: at(g.minute) }, g.area("G1_4", 70), g.level(OTHER, 61), g.death("Second")];
    let died = g.read(e).died.unwrap();
    assert_eq!(died.line("").unwrap(), "When you died: 9 levels below the zone, you could already use Despair");
    assert_eq!(g.now(), ("Second", "two"));
    assert_eq!(g.dies("Sneaky"), None, "that one is not being played");
}

#[test]
fn a_death_goes_by_the_build_that_the_group_put_on() {
    let mut g = Game::three();
    g.plays(SHADOW, 61);
    g.t.tick(&gem_key("Spark", None), Some(true));
    assert!(g.t.add_group("Main"));
    g.t.set_member(0, "Sneaky", "two");
    assert!(g.dies("Sneaky").unwrap().ends_with("Whirling Blades"));
    g.t.use_group(0);
    assert!(g.dies("Sneaky").unwrap().ends_with("Despair"));
}

#[test]
fn a_switch_of_groups_brings_the_sets_of_the_same_build() {
    let mut g = Game::three();
    g.t.add(staged("staged"));
    for who in ["Sneaky", "Second"] {
        g.t.choose_character(who);
        g.t.pick("staged");
    }
    g.plays(SHADOW, 61);
    g.t.choose_sets([Some(0), None]);
    g.t.add_group("Early");
    g.t.choose_sets([Some(1), None]);
    g.t.add_group("Late");
    for (group, set, name) in [(0, 0, "Early"), (1, 1, "Late"), (0, 0, "Early")] {
        g.t.use_group(group);
        assert_eq!((g.t.chosen_sets(), g.t.using()[0]), ([Some(set), None], set));
        assert!(g.t.set_in_use(0).unwrap().contains(&format!("{name}, chosen by you")));
        assert!(g.t.group_in_use(&g.t.saved.roster.groups[group].clone()) && !g.t.group_in_use(&g.t.saved.roster.groups[1 - group].clone()));
    }
    // The other one never chose a set, although it follows the same build.
    g.plays(OTHER, 61);
    assert_eq!((g.now(), g.t.chosen_sets()), (("Second", "staged"), [None, None]));
}

#[test]
fn a_build_that_is_added_again_ends_missing_for_everyone_who_had_it() {
    let mut g = Game::three();
    g.plays(SHADOW, 61);
    g.t.add_group("Main");
    g.t.remove("one");
    assert_eq!(g.t.missing_build(), Some("Build one"));
    // Added while another character is played, as from the same link.
    g.plays(OTHER, 61);
    let two = g.t.build().id.clone();
    g.t.add(only("one", "Whirling Blades"));
    g.t.pick(&two);
    g.plays(SHADOW, 62);
    assert_eq!((g.now(), g.t.missing_build()), (("Sneaky", "one"), None));
    assert!(g.t.group_in_use(&g.t.saved.roster.groups[0].clone()));
}

#[test]
fn the_route_and_its_ticks_are_each_characters_own() {
    let mut g = Game::new(Saved::default());
    g.plays(SHADOW, 5);
    for id in ["G1_1", "G1_town", "G1_2", "G1_4"] {
        g.enters(id, 5);
    }
    let first = g.visit().unwrap();
    g.enters("G1_5", 5);
    g.enters("G1_4", 5);
    let second = g.visit().unwrap();
    assert_ne!(first, second, "it comes back with the runes");
    g.t.tick(&second, Some(true));
    assert_eq!(g.visit(), None);

    // Another character is there for the first time, with nothing ticked.
    g.plays(OTHER, 5);
    for id in ["G1_1", "G1_town", "G1_2", "G1_4"] {
        g.enters(id, 5);
    }
    assert_eq!(g.visit(), Some(first));
    g.enters("G1_5", 5);
    g.enters("G1_4", 5);
    assert_eq!(g.visit(), Some(second));
    // Back to the one before, whose tick is still there.
    g.plays(SHADOW, 6);
    g.enters("G1_4", 5);
    assert_eq!(g.visit(), None);
}

#[test]
fn a_group_changes_the_build_and_not_the_place_on_the_route() {
    let mut g = Game::three();
    g.t.add_group("Main");
    g.t.set_member(0, "Sneaky", "two");
    g.plays(SHADOW, 5);
    for id in ["G1_1", "G1_town", "G1_2", "G1_4"] {
        g.enters(id, 5);
    }
    let visit = g.visit().unwrap();
    let boss_before = g.titles().iter().filter(|t| t.starts_with("Boss")).count();
    g.t.use_group(0);
    assert_eq!((g.now(), g.visit()), (("Sneaky", "two"), Some(visit)));
    assert_eq!(g.titles().iter().filter(|t| t.starts_with("Boss")).count(), boss_before);
}

#[test]
fn the_boss_goes_away_with_the_character_that_stood_there() {
    let mut g = Game::three();
    g.plays(SHADOW, 15);
    g.enters("G1_15", 15);
    assert!(g.step("Boss here: Count Geonor"), "{:?}", g.titles());
    // Looking at another character does not take the boss along.
    g.t.choose_character("Hexer");
    assert!(!g.step("Boss"), "{:?}", g.titles());
    g.t.choose_character("Sneaky");
    assert!(g.step("Boss here: Count Geonor"));
}

#[test]
fn hardcore_warns_about_the_zone_and_still_names_the_boss() {
    let mut g = Game::three();
    g.plays(SHADOW, 11);
    g.enters("G1_14", 15);
    let boss = "Boss in the next zone: Count Geonor";
    assert!(g.step(boss) && !g.step("above your level"));
    g.t.set_modes(Modes { hardcore: true, solo: true });
    let titles = g.titles();
    let place = |s: &str| titles.iter().position(|t| t.contains(s)).unwrap_or_else(|| panic!("{s}: {titles:?}"));
    assert!(place(boss) < place("above your level"), "what to do comes before the warning");
    // The switches are about the player, so they stay with every character and group.
    g.t.add_group("Main");
    g.t.use_group(0);
    g.plays(OTHER, 11);
    g.enters("G1_14", 15);
    assert!(g.step("above your level") && g.t.modes == Modes { hardcore: true, solo: true });
}

#[test]
fn own_notes_go_by_the_character_that_is_followed() {
    let mut n = OwnNotes::default();
    assert!(n.add(text(When::Level(61), "sixty-one")) && n.add(text(When::Zone("The Grelwood".into()), "tree")));
    assert!(n.add(text(When::Level(59), "an earlier level")) && n.add(text(When::Zone("Freythorn".into()), "another zone")));
    let here = |g: &Game| notes(n.here(g.t.here(), g.t.me.as_ref().unwrap().level)).join(", ");
    let mut g = Game::three();
    g.plays(SHADOW, 61);
    g.enters("G1_4", 4);
    assert_eq!(here(&g), "sixty-one, tree");
    // Another character is neither at that level nor in that zone.
    g.t.choose_character("Second");
    assert_eq!(here(&g), "");
    g.t.choose_character("Sneaky");
    // A death does not take a note away, and the plan for another level brings none.
    g.dies("Sneaky");
    g.t.browse = Some(12);
    g.t.refresh();
    assert_eq!(here(&g), "sixty-one, tree");
}

/// Puts a backup in place, in the same order as the app.
fn load(t: &mut Tracker, b: Backup) {
    t.set_modes(b.settings.modes);
    t.saved.roster = b.roster.unwrap();
    t.restore(b.builds, &b.build, b.ticks, b.sets);
}

#[test]
fn a_backup_moves_characters_groups_notes_and_switches_to_another_computer() {
    let mut old = Game::three();
    old.t.add(staged("staged"));
    old.t.choose_character("Second");
    old.t.pick("staged");
    old.t.choose_sets([Some(1), None]);
    old.t.tick("w:G1_4/", Some(true));
    old.t.add_group("Main");
    old.t.set_build("Second", "two");
    let modes = Modes { hardcore: true, solo: true };
    let mut b = Backup::new("1.9.0", 5, Portable { modes, ..Default::default() }, &old.t.saved, old.t.build().id.clone(), Worn::default());
    let mut n = OwnNotes::default();
    n.add(text(When::Slot("Boots".into()), "fast\nones"));
    b.notes = Some(n.clone());
    let (b, left_out) = Backup::read(&b.write(MOST).unwrap(), MOST, GameData::get()).unwrap();
    assert_eq!((left_out, b.notes.as_ref()), (0, Some(&n)));
    assert_eq!(n.all()[0].text, "fast\nones");

    // The other computer has a character of its own, and the log of these ones is not there yet.
    let mut new = Game::new(Saved::default());
    new.plays(("Local", "Shadow"), 9);
    load(&mut new.t, b);
    assert_eq!(new.t.modes, modes);
    assert!(!old.t.saved.sets.is_empty() && new.t.saved.sets == old.t.saved.sets);
    assert_eq!(new.t.saved.roster.groups, old.t.saved.roster.groups);
    let mut follows = new.t.saved.roster.follows.clone();
    follows.remove("Local"); // it is noticed at once
    assert_eq!(follows, old.t.saved.roster.follows);
    new.plays(OTHER, 61);
    assert_eq!((new.now(), new.t.ticked("w:G1_4/")), (("Second", "two"), Some(true)));
    new.t.use_group(0);
    assert_eq!((new.now(), new.t.chosen_sets()), (("Second", "staged"), [Some(1), None]));
    new.plays(WITCH, 61);
    assert_eq!(new.now(), ("Hexer", "witch"));
}

#[test]
fn a_build_that_a_backup_could_not_bring_is_missing_in_its_groups() {
    let mut old = Game::three();
    old.t.add_group("Main");
    let mut b = Backup::new("1.9.0", 5, Portable::default(), &old.t.saved, "witch".into(), Worn::default());
    // From a time when the tree had other passives.
    let gone = b.builds.iter_mut().find(|b| b.id == "one").unwrap();
    let first = *gone.route.values().next().unwrap();
    gone.route = [(4_000_000_000, first)].into();
    let (b, left_out) = Backup::read(&b.write(MOST).unwrap(), MOST, GameData::get()).unwrap();
    assert_eq!(left_out, 1);
    let mut new = Game::new(Saved::default());
    load(&mut new.t, b);
    new.plays(SHADOW, 61);
    assert_eq!(new.t.build().id, "witch", "although there is another one for a Shadow");
    new.t.use_group(0);
    assert_eq!(new.t.missing_build(), Some("Build one"));
    assert_eq!(new.t.saved.roster.follows["Sneaky"].build, "one", "nothing took its place");
}

/// What 1.0.0 wrote, by running its own code. That version had no groups, and characters did not keep their build.
#[test]
fn what_version_1_0_0_saved_is_all_there() {
    let saved: Saved = serde_json::from_str(include_str!("saved-1.0.0.json")).unwrap();
    assert!(saved.roster == Roster::default());
    let mut g = Game::new(saved);
    assert_eq!((g.t.build().id.as_str(), g.t.chosen_sets(), g.t.using()[0]), ("mine", [Some(1), None], 1));
    g.minute = 30 * 1440; // after the save of the character
    g.plays(SHADOW, 62);
    assert_eq!(g.t.ticked(&gem_key("Whirling Blades", None)), Some(true));
    assert_eq!((g.now(), g.t.saved.roster.follows["Sneaky"].build.as_str()), (("Sneaky", "mine"), "mine"));
    assert_eq!(g.t.saved.roster.follows["Sneaky"].sets, g.t.saved.sets["mine"], "with the sets that were chosen");
    assert!(g.dies("Sneaky").unwrap().contains("Fire 40% resistance (Path of Building, today)"));
}

/// The files that players have by now, as 1.9.0 writes them. A change of a name in the code would empty them without a word.
#[test]
fn files_of_these_versions_can_still_be_read() {
    const CHARACTERS: &str = r#"{"follows":{"Sneaky":{"build":"one","name":"Build one","sets":{"gems":[1,"Late"],"items":null}}},"groups":[{"name":"Main","members":{"Hexer":{"build":"witch","name":"Build witch","sets":{"gems":null,"items":null}}}}]}"#;
    const NOTES: &str = r#"[{"when":{"zone":"Freythorn"},"text":"a"},{"when":{"level":31},"text":"b"},{"when":{"slot":"Boots"},"text":"c"}]"#;
    const ROTATION: &str = r#"{"maps":true,"uses":[null,[["Spark",3]]],"no_flasks":true,"no_charms":false,"off":["multiplierRage"]}"#;
    const MODES: &str = r#"{"solo":true,"hardcore":true}"#;
    let r: Roster = serde_json::from_str(CHARACTERS).unwrap();
    assert_eq!((r.follows["Sneaky"].build.as_str(), r.follows["Sneaky"].sets.gems.clone()), ("one", Some((1, "Late".into()))));
    assert_eq!((r.groups[0].name.as_str(), r.groups[0].members["Hexer"].name.as_str()), ("Main", "Build witch"));
    let n: OwnNotes = serde_json::from_str(NOTES).unwrap();
    assert_eq!(n.all().iter().map(|n| n.when.clone()).collect::<Vec<_>>(), [When::Zone("Freythorn".into()), When::Level(31), When::Slot("Boots".into())]);
    let c: Rotation = serde_json::from_str(ROTATION).unwrap();
    assert!(c.maps && c.no_flasks && !c.no_charms && c.off.contains("multiplierRage") && c.uses[1] == Some(vec![("Spark".into(), 3)]));
    let m: Modes = serde_json::from_str(MODES).unwrap();
    assert!(m.solo && m.hardcore);
    // What is written has the same shape, so an earlier version can read it too after going back.
    assert_eq!(serde_json::to_string(&r).unwrap(), CHARACTERS);
    assert_eq!(serde_json::to_string(&n).unwrap(), NOTES);
    assert_eq!(serde_json::to_string(&c).unwrap(), ROTATION);
    assert_eq!(serde_json::to_string(&m).unwrap(), MODES);
}

#[test]
fn a_file_from_a_later_version_can_be_read_after_going_back() {
    let r: Roster = serde_json::from_str(r#"{"follows":{"Sneaky":{"build":"one","later":1}},"party":[],"groups":[{"name":"Main","colour":"red"}]}"#).unwrap();
    assert_eq!((r.follows["Sneaky"].build.as_str(), r.groups[0].name.as_str()), ("one", "Main"));
    let m: Modes = serde_json::from_str(r#"{"hardcore":true,"later":true}"#).unwrap();
    assert!(m.hardcore && !m.solo);
    let c: Rotation = serde_json::from_str(r#"{"maps":true,"later":{}}"#).unwrap();
    assert!(c.maps && c.uses == [None, None]);
}

/// The first signed release, as GitHub lists it, under another version number and with other files.
fn listed(tag: &str, file: &str, sha256: &str) -> String {
    let url = "https://api.github.com/repos/Sinoffate/POE2-AutoBuild/releases/assets/";
    serde_json::json!({ "tag_name": tag, "assets": [
        { "name": file, "url": format!("{url}1"), "size": 5, "digest": format!("sha256:{sha256}") },
        { "name": format!("poe2-autobuild-{tag}.sigstore.json"), "url": format!("{url}2"), "size": 5 },
    ] })
    .to_string()
}
fn offered(tag: &str, file: &str, sha256: &str) -> Option<Update> {
    newer(&listed(tag, file, sha256), "1.0.0", "linux-x64").ok().flatten()
}

#[test]
fn only_the_real_file_of_a_release_is_offered_and_proven() {
    const FILE: &str = "poe2-autobuild-v1.1.0-linux-x64.zip";
    const HASH: &str = "1ed9c888c071d5e4f1332f10af5d79cc5f1f64ffc30b30260cc4e44e0e356545";
    const WINDOWS: &str = "43f4a3067c3f6638a8222ae3d3462e17673a584e806194a902ff5809c6cd17e4";
    let proof = include_bytes!("proof-1.1.0.json");
    let real = offered("v1.1.0", FILE, HASH).unwrap();
    assert!(ours(&real, proof));
    assert!(ours(&offered("v1.1.0", FILE, &HASH.to_uppercase()).unwrap(), proof), "however GitHub writes it");
    // An old release that is listed as a new one, so that everyone goes back to it.
    let old = offered("v9.0.0", "poe2-autobuild-v9.0.0-linux-x64.zip", HASH).unwrap();
    assert!(!ours(&old, proof));
    assert!(offered("v9.0.0", FILE, HASH).is_none(), "nor under its own name");
    // Another file, and the one for another system.
    assert!(!ours(&offered("v1.1.0", FILE, &HASH.replace('1', "2")).unwrap(), proof));
    assert!(!ours(&offered("v1.1.0", FILE, WINDOWS).unwrap(), proof));
    assert!(!ours(&real, b"{}"));
    // A release that is taken back leaves an older one as the newest. Nobody is moved to that.
    for mine in ["1.1.0", "1.1.1", "1.10.0", "2.0.0"] {
        assert_eq!(newer(&listed("v1.1.0", FILE, HASH), mine, "linux-x64"), Ok(None), "{mine}");
    }
}

#[test]
fn the_rotation_goes_with_the_build_and_the_level_of_the_character() {
    let mut g = Game::new(Saved::default());
    g.plays(SHADOW, 5);
    let none = Rotation::default();
    let plan = |g: &Game| Plan::new(g.t.build(), g.t.level(), &none);
    let early = plan(&g);
    g.plays(SHADOW, 90);
    let late = plan(&g);
    assert_eq!((early.from, late.from), (From::Bosses, From::Bosses));
    assert_ne!(early.skills, late.skills, "the sample has other steps at a low level");
    g.plays(OTHER, 90);
    let mut full = named("full", "Shadow");
    full.fight = serde_json::from_value(serde_json::json!({ "full": [["Spark", 2]], "charms": true, "conditions": { "conditionEnemyShocked": true } })).unwrap();
    g.t.add(full);
    assert_eq!((plan(&g).from, plan(&g).skills, plan(&g).charms), (From::Full, vec![("Spark".to_owned(), 2)], true));
    g.t.choose_character("Sneaky");
    assert_eq!(plan(&g), late);
}

const RING: &str = "Item Class: Rings\nRarity: Rare\nGale Loop\nSapphire Ring\n--------\nItem Level: 60\n--------\n+30% to Cold Resistance (implicit)\n--------\n";

#[test]
fn a_copied_item_is_compared_with_what_that_character_wears() {
    let ring = |name: &str, mods: &str| Gear::copied(&format!("{}{mods}\n", RING.replace("Gale Loop", name))).unwrap();
    let (weak, strong) = (ring("Weak Loop", "+5 to maximum Life"), ring("Strong Loop", "+120 to maximum Life\n+40% to Fire Resistance"));
    let mut worn = Worn::default();
    for slot in ["Ring 1", "Ring 2"] {
        worn.wear("Sneaky", slot, at(1), weak.clone());
        worn.wear("Second", slot, at(1), strong.clone());
    }
    let mut g = Game::three();
    let mut build = named("rings", "Shadow");
    build.items.clear();
    g.t.add(build);
    let mut verdict = |who| {
        g.t.choose_character(who);
        let me = g.t.me.as_ref().unwrap();
        let of: BTreeMap<&str, &Gear> = worn.of(&me.name, None);
        compare(ring("New Loop", "+60 to maximum Life\n+20% to Fire Resistance"), &g.t.build().items, &of, Some(me.level)).unwrap().verdict
    };
    assert_eq!((verdict("Sneaky"), verdict("Second"), verdict("Hexer")), (Verdict::Swap, Verdict::Keep, Verdict::Unknown));
}

/// Numbers that look random and are the same on every run.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }
}

/// Everything a player can do with characters, builds and groups, in any order. After each step the promises have to hold.
#[test]
fn no_order_of_changes_breaks_who_follows_what() {
    const WHO: [(&str, &str); 3] = [SHADOW, OTHER, WITCH];
    const IDS: [&str; 5] = ["one", "two", "staged", "witch", "sample"];
    let build = |id: &str| match id {
        "witch" => named(id, "Witch"),
        "staged" => staged(id),
        _ => named(id, "Shadow"),
    };
    let (mut missing, mut used, mut came) = (0, 0, 0);
    for seed in 1..=25 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let mut g = Game::three();
        g.t.add(build("staged"));
        // Who was chosen by hand last, and who was being played then.
        let mut looked = (String::new(), None);
        for step in 0..60 {
            let before = g.t.saved.roster.clone();
            let ((who, class), id) = (WHO[dice.roll(3)], IDS[dice.roll(5)]);
            let group = dice.roll(g.t.saved.roster.groups.len().max(1));
            // The page only offers builds for the character's class.
            let theirs = if class == "Witch" { "witch" } else { ["one", "two", "staged", "sample"][dice.roll(4)] };
            let what = dice.roll(12);
            let case = format!("seed {seed}, step {step}: {what} with {who}, {id} or {theirs}, group {group}");
            let (mut groups_stay, mut follows_stay) = (true, false);
            match what {
                0 | 1 => {
                    let played = g.t.characters.current.clone();
                    let level = g.t.characters.get(who).map_or(60, |c| (c.level + 1).min(99));
                    g.plays((who, class), level);
                    let had = before.follows.get(who).filter(|f| g.t.builds().any(|b| b.id == f.build && b.class == class));
                    // The next level of the same one keeps what the player looks at. Left out too: a character that was looked at
                    // comes back with the one that was played then (issue 66).
                    let kept = played.as_deref() == Some(who) || looked.0 != who && looked.1.as_deref() == Some(who);
                    if let Some(f) = had.filter(|_| !kept) {
                        came += 1;
                        assert_eq!(g.now(), (who, f.build.as_str()), "{case}");
                    }
                    follows_stay = before.follows.contains_key(who);
                }
                2 => {
                    looked = (who.to_owned(), g.t.characters.current.clone());
                    g.t.choose_character(who);
                }
                3 => g.t.pick(id),
                4 => g.t.set_build(who, theirs),
                5 if id != "sample" => {
                    g.t.remove(id);
                    follows_stay = true;
                    assert_ne!(g.t.build().id, id, "{case}");
                }
                6 if id != "sample" => g.t.add(build(id)),
                7 => {
                    g.t.add_group("New");
                    (groups_stay, follows_stay) = (false, true);
                }
                8 => {
                    g.t.use_group(group);
                    if let Some(all) = before.groups.get(group) {
                        used += 1;
                        assert!(g.t.group_in_use(all), "{case}");
                    }
                }
                9 => {
                    let sets = [[None, Some(0), Some(1)][dice.roll(3)], None];
                    g.t.choose_sets(sets);
                }
                10 => {
                    g.t.set_member(group, who, theirs);
                    (groups_stay, follows_stay) = (false, true);
                }
                _ => {
                    // The app is closed and opened again.
                    let (build, roster) = (g.t.build().id.clone(), g.t.saved.roster.clone());
                    let mut saved: Saved = serde_json::from_str(&serde_json::to_string(&g.t.saved).unwrap()).unwrap();
                    saved.roster = roster;
                    g.t = Tracker::resume(saved, g.t.log.clone());
                    g.t.live = true;
                    g.t.refresh();
                    assert_eq!(g.t.build().id, build, "{case}");
                    follows_stay = true;
                }
            }
            let t = &g.t;
            assert!(!groups_stay || t.saved.roster.groups == before.groups, "{case}: the groups changed");
            assert!(!follows_stay || t.saved.roster.follows == before.follows, "{case}: {:?} is now {:?}", before.follows, t.saved.roster.follows);
            assert_eq!(t.build().id, t.saved.build, "{case}");
            assert!(t.has_build(&t.build().id), "{case}");
            for (who, class) in WHO {
                let Some(f) = t.saved.roster.follows.get(who) else { continue };
                let fits = t.builds().find(|b| b.id == f.build).is_none_or(|b| b.class == class);
                assert!(fits, "{case}: {who} follows {}", f.build);
                missing += usize::from(!t.has_build(&f.build));
            }
            if let Some(name) = t.missing_build() {
                assert!(name.starts_with("Build "), "{case}: {name}");
            }
        }
    }
    assert!(missing > 100 && used > 50 && came > 50, "{missing} {used} {came}"); // it was not too plain
}
