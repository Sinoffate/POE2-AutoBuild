//! Which character a save from Path of Building belongs to. The save has no name in it.

use autobuild_core::log::Event;
use autobuild_core::pob::{Import, Origin};
use autobuild_core::tracker::{Saved, Tracker};

fn at(hour: u32) -> String {
    format!("2026/12/{:02} {:02}:00:00", 10 + hour / 24, hour % 24)
}
fn new() -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t
}
/// Far enough apart that nobody looks like a party.
fn plays(t: &mut Tracker, name: &str, class: &str, level: u8, hour: u32) {
    t.feed(vec![Event::Level { at: at(hour), name: name.into(), class: class.into(), level }]);
    assert_eq!(t.characters.current.as_deref(), Some(name));
}
fn save(t: &Tracker, level: u8, hour: u32, file: &str) -> Import {
    let start = t.data.class("Shadow").unwrap().start;
    let have = vec![start, t.data.links(start)[0]];
    let stats = [("FireResist".to_owned(), 40.0)].into();
    Import { at: at(hour), level, class: "Shadow".into(), have, stats, file: Some(file.into()), origin: Some(Origin::File(file.into())), ..Default::default() }
}
/// Who is shown, at which level, and with how much fire resistance from a save.
fn shown(t: &Tracker) -> (&str, u8, Option<f64>) {
    let me = t.me.as_ref().unwrap();
    assert_eq!(t.save().is_some(), !me.stats.is_empty());
    (&me.name, me.level, me.stats.get("FireResist").copied())
}
fn asked(t: &Tracker) -> Vec<Vec<String>> {
    t.unclear().map(|u| u.1.to_vec()).collect()
}

#[test]
fn a_new_character_of_the_same_class_starts_from_its_own_log() {
    let mut t = new();
    plays(&mut t, "Main", "Infiltrator", 61, 1);
    t.import(save(&t, 61, 3, "Main.xml"));
    assert_eq!(shown(&t), ("Main", 61, Some(40.0)));
    plays(&mut t, "Second", "Shadow", 2, 5);
    assert_eq!((shown(&t), t.me.as_ref().unwrap().known), (("Second", 2, None), 0));
    assert!(!t.steps.iter().any(|s| s.title.contains("resistances")), "{:?}", t.steps);
    assert!(asked(&t).is_empty());
    // The first one still has it.
    plays(&mut t, "Main", "Infiltrator", 62, 9);
    assert_eq!(shown(&t), ("Main", 62, Some(40.0)));
}

#[test]
fn a_save_from_before_the_log_is_nobodys_new_character() {
    let mut t = new();
    t.import(save(&t, 61, 1, "Main.xml"));
    assert_eq!(t.level(), 61, "nobody is known yet");
    plays(&mut t, "Second", "Shadow", 2, 5);
    assert_eq!(shown(&t), ("Second", 2, None));
    // One that is further than the save can be the one in it.
    let mut t = new();
    t.import(save(&t, 61, 1, "Main.xml"));
    plays(&mut t, "Main", "Infiltrator", 62, 5);
    assert_eq!(shown(&t), ("Main", 62, Some(40.0)));
}

#[test]
fn the_level_at_that_time_decides_between_two() {
    let mut t = new();
    plays(&mut t, "Main", "Infiltrator", 61, 1);
    plays(&mut t, "Second", "Shadow", 30, 5);
    t.import(save(&t, 61, 7, "Main.xml"));
    assert_eq!(shown(&t), ("Second", 30, None));
    assert_eq!((t.saved_as("Main").unwrap().0.level, asked(&t).len()), (61, 0));
    // The other one is saved too, and both keep their own.
    t.import(save(&t, 30, 8, "Second.xml"));
    assert_eq!(shown(&t), ("Second", 30, Some(40.0)));
    assert_eq!([61, 30], ["Main", "Second"].map(|n| t.saved_as(n).unwrap().0.level));
    // What comes later does not change whose it was.
    for l in 31..=62 {
        plays(&mut t, "Second", "Shadow", l, 10 + 2 * l as u32);
    }
    assert_eq!(t.saved_as("Main").unwrap().0.file.as_deref(), Some("Main.xml"));
    assert_eq!(t.saved_as("Second").unwrap().0.file.as_deref(), Some("Second.xml"));
}

/// Two Shadows of about the same level, and a save that fits both.
fn two() -> Tracker {
    let mut t = new();
    plays(&mut t, "Main", "Infiltrator", 61, 1);
    plays(&mut t, "Second", "Shadow", 60, 5);
    t.import(save(&t, 61, 7, "Main.xml"));
    t
}

#[test]
fn when_two_fit_only_the_player_can_tell() {
    let mut t = two();
    assert_eq!((shown(&t), asked(&t)), (("Second", 60, None), vec![vec!["Main".to_owned(), "Second".into()]]));
    t.choose_character("Main");
    assert_eq!(shown(&t), ("Main", 61, None), "the log only");
    t.give_save("Shadow", "Main");
    assert_eq!((shown(&t), asked(&t).len()), (("Main", 61, Some(40.0)), 0));
    t.choose_character("Second");
    assert_eq!(shown(&t), ("Second", 60, None));

    // It is remembered, also for the next save of the same file.
    let mut t = Tracker::resume(serde_json::from_str(&serde_json::to_string(&t.saved).unwrap()).unwrap(), t.log);
    t.live = true;
    t.refresh();
    for hour in [8, 9] {
        t.import(save(&t, 61, hour, "Main.xml"));
        assert_eq!((asked(&t).len(), t.saved_as("Main").unwrap().0.at.clone()), (0, at(hour)));
    }
    // Another file is another question, and the save from before stays until it is answered.
    t.import(save(&t, 61, 10, "New.xml"));
    assert_eq!((asked(&t).len(), t.saved_as("Main").unwrap().0.at.clone()), (1, at(9)));
    // A wrong answer can be put right.
    t.give_save("Shadow", "Main");
    assert_eq!(t.saved_as("Main").unwrap().1, ["Main", "Second"]);
    t.give_save("Shadow", "Second");
    assert!(t.saved_as("Main").is_none());
    assert_eq!(shown(&t), ("Second", 61, Some(40.0)));
}

#[test]
fn the_log_wins_over_an_answer_that_cannot_be() {
    let mut t = two();
    t.give_save("Shadow", "Second");
    assert_eq!(shown(&t), ("Second", 61, Some(40.0)));
    // It only now reaches level 60 again after a new start under the same name.
    plays(&mut t, "Second", "Shadow", 2, 12);
    assert_eq!(shown(&t), ("Second", 2, None));
    assert_eq!(t.saved_as("Main").unwrap().0.level, 61, "nobody else is left");
}

#[test]
fn a_party_member_of_the_class_gets_nothing() {
    let mut t = new();
    let level = |minute: u32, name: &str, class: &str, level| Event::Level { at: format!("2026/12/10 01:{minute:02}:00"), name: name.into(), class: class.into(), level };
    t.feed((0..5).flat_map(|i| [level(i * 4, "Main", "Infiltrator", 57 + i as u8), level(i * 4 + 2, "Friend", "Shadow", 57 + i as u8)]).chain([level(30, "Main", "Infiltrator", 62)]).collect());
    t.import(save(&t, 62, 3, "Main.xml"));
    assert_eq!((shown(&t), asked(&t).len()), (("Main", 62, Some(40.0)), 0));
}

#[test]
fn an_older_version_left_no_owner_and_forgetting_takes_the_names() {
    let mut t = two();
    t.give_save("Shadow", "Main");
    let mut old = serde_json::to_value(&t.saved).unwrap();
    old.as_object_mut().unwrap().remove("owned");
    let before = Tracker::resume(serde_json::from_value(old).unwrap(), t.log.clone());
    assert_eq!(asked(&before).len(), 1);
    t.forget();
    assert!(t.saved.owned.is_empty() && t.unclear().count() == 0);
    assert!(!serde_json::to_string(&t.saved).unwrap().contains("Main\""));
}
