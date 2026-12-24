//! Which build each character follows, and groups of characters with their builds.

use autobuild_core::backup::{Backup, MOST, Portable};
use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::gear::Worn;
use autobuild_core::log::{Event, Log, Read};
use autobuild_core::roster::{Follows, Group, MOST_GROUPS, Roster};
use autobuild_core::tracker::{Choice, Saved, Tracker};

/// Where reading stopped, which does not matter here.
const MARK: &str = r#"{"path":"","pos":0,"tail":"","parser":0}"#;
const SHADOW: (&str, &str) = ("Sneaky", "Shadow");
const OTHER: (&str, &str) = ("Second", "Shadow");
const WITCH: (&str, &str) = ("Hexer", "Witch");

/// This character levels up, long after whatever came before. That is how the app knows who is being played.
fn plays(t: &mut Tracker, (name, class): (&str, &str), hour: u32) {
    let level = t.characters.get(name).map_or(2, |c| c.level + 1);
    t.feed(vec![
        Event::Away { at: format!("2026/12/20 {hour:02}:00:00") },
        Event::Area { at: format!("2026/12/20 {hour:02}:01:00"), level: 1, id: "G1_1".into(), seed: None },
        Event::Level { at: format!("2026/12/20 {hour:02}:30:00"), name: name.into(), class: class.into(), level },
    ]);
    assert_eq!(t.characters.current.as_deref(), Some(name));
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
/// Three characters: two Shadows that follow a build each, and a Witch with hers. The Witch is being played.
fn three() -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    plays(&mut t, SHADOW, 1);
    t.add(named("one", "Shadow"));
    plays(&mut t, OTHER, 2);
    t.add(named("two", "Shadow"));
    plays(&mut t, WITCH, 3);
    t.add(named("witch", "Witch"));
    t
}
fn who_and_what(t: &Tracker) -> (&str, &str) {
    (t.me.as_ref().map_or("", |m| &m.name), &t.build().id)
}

#[test]
fn the_build_comes_with_the_character_that_is_played() {
    let mut t = three();
    assert_eq!(who_and_what(&t), ("Hexer", "witch"));
    plays(&mut t, SHADOW, 4);
    assert_eq!(who_and_what(&t), ("Sneaky", "one"));
    plays(&mut t, OTHER, 5);
    assert_eq!(who_and_what(&t), ("Second", "two"));
    // The next level-up of the same one changes nothing.
    plays(&mut t, OTHER, 6);
    assert_eq!(who_and_what(&t), ("Second", "two"));
}

#[test]
fn the_build_comes_with_the_character_that_is_chosen() {
    let mut t = three();
    for (who, id) in [("Sneaky", "one"), ("Second", "two"), ("Hexer", "witch")] {
        t.choose_character(who);
        assert_eq!(who_and_what(&t), (who, id));
        t.refresh();
        assert_eq!(who_and_what(&t), (who, id), "it stays");
    }
}

/// Looking at a character ends when somebody else is played, and does not come back with the one that was played then.
#[test]
fn a_character_that_was_looked_at_does_not_come_back_later() {
    let mut t = three();
    plays(&mut t, SHADOW, 4);
    t.choose_character("Hexer");
    plays(&mut t, SHADOW, 5);
    assert_eq!(who_and_what(&t), ("Hexer", "witch"), "it stays while the same one is played");
    plays(&mut t, WITCH, 6);
    plays(&mut t, SHADOW, 7);
    assert_eq!(who_and_what(&t), ("Sneaky", "one"));
    // The same with a third one in between.
    t.choose_character("Hexer");
    plays(&mut t, OTHER, 8);
    plays(&mut t, SHADOW, 9);
    assert_eq!(who_and_what(&t), ("Sneaky", "one"));
}

fn level(name: &str, class: &str, level: u8, hour: u32) -> [Event; 2] {
    [Event::Away { at: format!("2026/12/20 {hour:02}:00:00") }, Event::Level { at: format!("2026/12/20 {hour:02}:30:00"), name: name.into(), class: class.into(), level }]
}

/// The same when the app only sees it afterwards, because it was closed or the lines came at once.
#[test]
fn a_character_that_was_looked_at_does_not_come_back_after_a_break() {
    for live in [true, false] {
        let mut t = three();
        plays(&mut t, SHADOW, 4);
        t.choose_character("Hexer");
        let read = |t: &Tracker, events: Vec<Event>| {
            let mut t = Tracker::resume(t.saved.clone(), t.log.clone());
            assert_eq!(who_and_what(&t), ("Hexer", "witch"), "it is still there after a restart");
            t.live = live;
            t.read(Read { events, mark: serde_json::from_str(MARK).unwrap(), whole: false });
            t.live = true;
            t.refresh();
            t
        };
        // Somebody in the party levels up too, and is no character of the player.
        let friend = |minute: u8| Event::Level { at: format!("2026/12/20 05:{minute}:00"), name: "Friend".into(), class: "Monk".into(), level: 40 };
        let mut events = level("Sneaky", "Shadow", 4, 5).to_vec();
        events.extend([friend(35), level("Sneaky", "Shadow", 5, 5)[1].clone()]);
        assert_eq!(who_and_what(&read(&t, events)), ("Hexer", "witch"));
        let both = [level("Hexer", "Witch", 3, 5), level("Sneaky", "Shadow", 4, 7)].concat();
        assert_eq!(who_and_what(&read(&t, both.clone())), ("Sneaky", "one"));
        // A build that was only looked at.
        t.choose_character("Sneaky");
        t.pick("witch");
        assert_eq!(t.build().id, "witch");
        t.read(Read { events: both, mark: serde_json::from_str(MARK).unwrap(), whole: false });
        assert_eq!(who_and_what(&t), ("Sneaky", "one"));
    }
}

#[test]
fn a_build_picked_for_a_chosen_character_is_remembered_for_that_one() {
    let mut t = three();
    plays(&mut t, OTHER, 4);
    t.choose_character("Sneaky");
    t.pick("sample");
    assert_eq!(who_and_what(&t), ("Sneaky", "sample"));
    t.choose_character("Second");
    assert_eq!(who_and_what(&t), ("Second", "two"));
    t.choose_character("Sneaky");
    assert_eq!(who_and_what(&t), ("Sneaky", "sample"));
}

#[test]
fn looking_at_a_build_for_another_class_changes_nobody() {
    let mut t = three();
    let before = t.saved.roster.clone();
    t.pick("sample");
    assert_eq!(t.build().id, "sample");
    assert_eq!(t.saved.roster, before);
    plays(&mut t, SHADOW, 4);
    assert_eq!(who_and_what(&t), ("Sneaky", "one"));
}

/// The sample, with two sets of gems and gear.
fn staged() -> Build {
    let mut b = named("staged", "Shadow");
    b.gem_sets = vec![b.gems.clone(), b.gems.clone()];
    b.item_sets = vec![b.items.clone(), b.items.clone()];
    b.check = serde_json::from_value(serde_json::json!({
        "level": 90, "trees": [],
        "gems": [{ "name": "Early" }, { "name": "Late" }], "items": [{ "name": "Early" }, { "name": "Late" }],
    }))
    .unwrap();
    b
}

#[test]
fn two_characters_can_follow_one_build_at_different_stages() {
    let mut t = three();
    plays(&mut t, SHADOW, 4);
    t.add(staged());
    t.choose_sets([Some(0), Some(0)]);
    plays(&mut t, OTHER, 5);
    t.pick("staged");
    t.choose_sets([Some(1), None]);
    plays(&mut t, SHADOW, 6);
    assert_eq!((t.build().id.as_str(), t.chosen_sets()), ("staged", [Some(0), Some(0)]));
    t.choose_character("Second");
    assert_eq!((t.build().id.as_str(), t.chosen_sets()), ("staged", [Some(1), None]));
}

#[test]
fn a_group_switches_the_whole_set() {
    let mut t = three();
    assert!(t.add_group("  League\nstart "));
    assert_eq!(t.saved.roster.groups[0].name, "League start");
    t.set_build("Sneaky", "two");
    t.set_build("Second", "one");
    assert!(!t.group_in_use(&t.saved.roster.groups[0].clone()));
    assert!(t.add_group("Swapped"));
    assert!(t.group_in_use(&t.saved.roster.groups[1].clone()));

    t.use_group(0);
    assert!(t.group_in_use(&t.saved.roster.groups[0].clone()));
    assert_eq!(who_and_what(&t), ("Hexer", "witch"));
    plays(&mut t, SHADOW, 4);
    assert_eq!(who_and_what(&t), ("Sneaky", "one"));
    t.use_group(1);
    assert_eq!(who_and_what(&t), ("Sneaky", "two"), "at once for the one being played");
    plays(&mut t, OTHER, 5);
    assert_eq!(who_and_what(&t), ("Second", "one"));
}

#[test]
fn a_group_is_changed_and_deleted_without_touching_builds_or_progress() {
    let mut t = three();
    t.tick("some step", Some(true));
    t.add_group("Main");
    t.rename_group(0, "Mine");
    t.rename_group(0, " ");
    t.set_member(0, "Sneaky", "two");
    t.remove_member(0, "Second");
    let g = &t.saved.roster.groups[0];
    assert_eq!((g.name.as_str(), g.members.len(), g.members["Sneaky"].build.as_str()), ("Mine", 2, "two"));
    assert_eq!(t.saved.roster.follows["Sneaky"].build, "one", "only the group changed");
    t.add_member(0, "Second");
    t.update_group(0);
    assert!(t.group_in_use(&t.saved.roster.groups[0].clone()));

    let (builds, follows) = (t.builds().count(), t.saved.roster.follows.clone());
    let gone = t.remove_group(0).unwrap();
    assert!(t.saved.roster.groups.is_empty() && t.remove_group(0).is_none());
    assert_eq!((t.builds().count(), &t.saved.roster.follows, t.ticked("some step")), (builds, &follows, Some(true)));
    t.put_back_group(0, gone);
    assert_eq!(t.saved.roster.groups[0].members.len(), 3);
}

#[test]
fn a_deleted_build_is_missing_and_not_replaced() {
    let mut t = three();
    t.add_group("Main");
    plays(&mut t, SHADOW, 4);
    t.remove("one");
    assert_eq!(t.missing_build(), Some("Build one"));
    assert_eq!(t.saved.roster.groups[0].members["Sneaky"].build, "one");
    plays(&mut t, WITCH, 5);
    assert_eq!((t.build().id.as_str(), t.missing_build()), ("witch", None));
    // Another build for its class is there, but it is not taken.
    plays(&mut t, SHADOW, 6);
    assert_eq!(t.build().id, "witch");
    t.use_group(0);
    assert_eq!(t.saved.roster.follows["Sneaky"].name, "Build one");
    t.choose_character("Sneaky");
    assert_eq!((who_and_what(&t), t.missing_build()), (("Sneaky", "witch"), Some("Build one")));
    // Picking one ends it.
    t.pick("two");
    assert_eq!((who_and_what(&t), t.missing_build()), (("Sneaky", "two"), None));
}

#[test]
fn everything_is_there_after_a_restart() {
    let mut t = three();
    t.add_group("Main");
    let roster = serde_json::to_string(&t.saved.roster).unwrap();
    let mut saved: Saved = serde_json::from_str(&serde_json::to_string(&t.saved).unwrap()).unwrap();
    saved.roster = serde_json::from_str(&roster).unwrap();
    let mut t = Tracker::resume(saved, t.log);
    assert_eq!(who_and_what(&t), ("Hexer", "witch"));
    t.live = true;
    t.refresh();
    plays(&mut t, SHADOW, 7);
    assert_eq!(who_and_what(&t), ("Sneaky", "one"));
    assert_eq!(t.saved.roster.groups[0].members.len(), 3);
}

#[test]
fn a_character_from_before_this_is_remembered_with_the_build_it_has() {
    let mut old = three();
    old.saved.roster = Roster::default();
    let mut t = Tracker::resume(old.saved, old.log);
    assert!(t.saved.roster.follows.is_empty(), "not while it reads the log");
    t.live = true;
    t.refresh();
    assert_eq!(t.saved.roster.follows["Hexer"].build, "witch");
    assert_eq!(t.saved.roster.follows.len(), 1);
}

#[test]
fn a_name_that_went_to_another_class_gets_a_build_for_that() {
    let mut t = three();
    t.saved.roster.follows.insert("Sneaky".into(), Follows { build: "witch".into(), ..Default::default() });
    plays(&mut t, SHADOW, 4);
    assert_eq!(t.me.as_ref().unwrap().name, "Sneaky");
    assert_eq!(t.build().class, "Shadow");
    assert_eq!(t.saved.roster.follows["Sneaky"].build, t.build().id);
}

#[test]
fn forgetting_keeps_the_groups_and_not_what_was_noticed() {
    let mut t = three();
    t.add_group("Main");
    t.forget();
    assert!(t.saved.roster.follows.is_empty());
    assert_eq!(t.saved.roster.groups[0].members.len(), 3);
    assert!(t.names().contains(&"Sneaky"), "so that a report takes the name out");
}

fn backup(saved: &Saved) -> Backup {
    Backup::new("1.7.0", 5, Portable::default(), saved, "sample".into(), Worn::default())
}

#[test]
fn a_backup_has_the_groups() {
    let mut t = three();
    t.add_group("Main");
    let b = Backup::read(&backup(&t.saved).write(MOST).unwrap(), MOST, GameData::get()).unwrap().0;
    assert_eq!(b.roster.as_ref(), Some(&t.saved.roster));
    assert_eq!(b.says(), "3 added builds, ticked steps of 0 characters, 0 worn items and 1 group");
    let mut old: serde_json::Value = serde_json::from_slice(&backup(&t.saved).write(MOST).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("roster");
    assert!(Backup::read(old.to_string().as_bytes(), MOST, GameData::get()).unwrap().0.roster.is_none());
}

#[test]
fn groups_from_a_strangers_backup_are_checked() {
    let f = |build: &str| Follows { build: build.into(), name: "a\u{202e}\nb".repeat(90), sets: Choice::default() };
    let group = |name: &str| Group { name: name.into(), members: [("X\u{200b}\tY".to_owned(), f("one")), ("Z".to_owned(), f(""))].into() };
    let mut groups = vec![group(" \n"), group(&"n".repeat(99))];
    groups.extend((0..MOST_GROUPS + 3).map(|_| group("g")));
    let r = Roster { groups, ..Default::default() }.checked();
    assert_eq!((r.groups.len(), r.groups[0].name.len()), (MOST_GROUPS, 40));
    assert_eq!(r.groups[0].members.keys().collect::<Vec<_>>(), ["X Y"]);
    assert!(r.groups[0].members["X Y"].name.chars().count() <= 100 && !r.groups[0].members["X Y"].name.contains(['\n', '\u{202e}']));
}

#[test]
fn nothing_is_remembered_without_a_character() {
    let mut t = Tracker::with(GameData::get(), Saved::default(), Log::default());
    t.live = true;
    t.add(named("one", "Shadow"));
    assert!(t.saved.roster.follows.is_empty() && !t.add_group("Empty") && t.missing_build().is_none());
}

#[test]
fn a_build_that_is_only_looked_at_stays_open_when_others_change() {
    let mut t = three();
    t.pick("sample");
    t.set_build("Sneaky", "two");
    assert_eq!(t.build().id, "sample");
    t.add_group("Main");
    t.remove_member(0, "Hexer");
    t.use_group(0);
    assert_eq!(t.build().id, "sample", "the one being played is not in the group");
    t.set_build("Hexer", "witch");
    assert_eq!(who_and_what(&t), ("Hexer", "witch"));
}

#[test]
fn names_of_sets_from_a_strangers_backup_are_checked() {
    let sets = Choice { gems: Some((1, "La\u{202e}te\n".into())), items: None };
    let follows = [("Sneaky".to_owned(), Follows { build: "one".into(), name: "One".into(), sets })].into();
    let r = Roster { follows, groups: vec![] }.checked();
    assert_eq!(r.follows["Sneaky"].sets, Choice { gems: Some((1, "Late".into())), items: None });
}
