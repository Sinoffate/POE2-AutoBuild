//! A new character right after another one was played. Both level up within the hour, as two players in a party do.

use autobuild_core::log::Event;
use autobuild_core::tracker::{Saved, Tracker};

fn at(minute: u32) -> String {
    format!("2026/12/23 {:02}:{:02}:00", 10 + minute / 60, minute % 60)
}
fn level(minute: u32, name: &str, class: &str, level: u8) -> Event {
    Event::Level { at: at(minute), name: name.into(), class: class.into(), level }
}
fn enters(minute: u32, id: &str, level: u8) -> Event {
    Event::Area { at: at(minute), level, id: id.into(), seed: None }
}
/// The first point of a class, right next to where it starts.
fn point(t: &Tracker, minute: u32, class: &str) -> Event {
    let first = t.data.links(t.data.class(class).unwrap().start).iter().find_map(|i| t.data.node(*i)).unwrap();
    Event::Take { at: at(minute), key: first.key.clone() }
}
/// An Infiltrator who reaches level 33, the last levels within an hour.
fn played() -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed((30..=33).map(|l| level((l as u32 - 30) * 12, "Main", "Infiltrator", l)).collect());
    let first = point(&t, 37, "Shadow");
    t.feed(vec![first]);
    t
}
fn listed(t: &Tracker) -> Vec<&str> {
    t.characters.all.iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn a_new_character_shows_with_its_first_point() {
    let mut t = played();
    t.feed(vec![enters(40, "G1_1", 1), level(45, "New", "Witch", 2)]);
    t.feed(vec![point(&t, 46, "Witch")]);
    assert_eq!((listed(&t), t.characters.current.as_deref()), (vec!["Main", "New"], Some("New")));
    assert_eq!((t.characters.get("New").unwrap().have.len(), t.characters.get("Main").unwrap().have.len()), (1, 1));
    // Going back and forth within the hour changes nothing.
    t.feed(vec![enters(50, "G1_2", 2), level(52, "New", "Witch", 3), level(58, "Main", "Infiltrator", 34), level(64, "New", "Witch", 4), level(70, "Main", "Infiltrator", 35)]);
    assert_eq!((listed(&t), t.characters.current.as_deref()), (vec!["Main", "New"], Some("Main")));
}

#[test]
fn a_friend_who_starts_is_not_taken_for_your_new_character() {
    // You help with a new character, and take points of your own.
    let mut t = played();
    t.feed(vec![enters(40, "G1_1", 1), level(45, "Friend", "Witch", 2), enters(47, "G1_2", 2), level(50, "Friend", "Witch", 3)]);
    assert_eq!(listed(&t), ["Main"]);
    // Later you start one of the same class, and its first point says nothing about the friend.
    t.feed(vec![enters(300, "G1_1", 1), level(305, "New", "Witch", 2), point(&t, 306, "Witch")]);
    assert_eq!(listed(&t), ["Main", "New"]);
    // Both start together, and either is first.
    for mine_first in [true, false] {
        let mut t = Tracker::new(Saved::default());
        t.live = true;
        t.feed(vec![enters(0, "G1_1", 1)]);
        for l in 2..8u8 {
            let m = l as u32 * 8;
            let mut both = [level(m, "Mine", "Witch", l), level(m + 2, "Friend", "Shadow", l)];
            if !mine_first {
                both = [level(m, "Friend", "Shadow", l), level(m + 2, "Mine", "Witch", l)];
            }
            t.feed(both.to_vec());
            if l == 2 {
                t.feed(vec![point(&t, m + 3, "Witch")]);
            }
        }
        assert_eq!(listed(&t), ["Mine"], "{mine_first}");
    }
}

/// The app finds it in the log it already has, so nothing has to be played again.
#[test]
fn a_character_that_was_hidden_before_shows_after_the_update() {
    let mut t = played();
    let events = vec![enters(40, "G1_1", 1), level(45, "New", "Shadow", 2), point(&t, 46, "Shadow"), level(48, "New", "Shadow", 3), level(58, "Main", "Infiltrator", 34)];
    t.feed(events);
    let again = Tracker::resume(t.saved, t.log);
    assert_eq!(listed(&again), ["Main", "New"]);
    assert_eq!(again.characters.get("New").unwrap().level, 3);
}

/// Your older character does not level up any more, so the log only has the friend's name before the new one.
#[test]
fn a_friend_who_helps_your_new_character_is_not_yours() {
    for class in ["Warrior", "Witch"] {
        let mut t = Tracker::new(Saved::default());
        t.live = true;
        t.feed(vec![level(0, "Friend", class, 40), level(20, "Friend", class, 41)]);
        t.feed(vec![enters(30, "G1_1", 1), level(35, "New", "Witch", 2), point(&t, 36, "Witch")]);
        assert!(listed(&t).contains(&"New"), "{class}");
        for l in 3..6u8 {
            let m = 20 + u32::from(l) * 10;
            t.feed(vec![level(m, "New", "Witch", l), level(m + 5, "Friend", class, 39 + l)]);
        }
        assert_eq!((listed(&t), t.characters.current.as_deref()), (vec!["New"], Some("New")), "{class}");
    }
}

/// The log can begin when the older character already had its first points, so none of them fit. Playing it before is no reason to hide the new one.
#[test]
fn an_older_character_whose_first_points_are_not_in_the_log_does_not_hide_a_new_one() {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed((30..=33).map(|l| level((l as u32 - 30) * 12, "Main", "Infiltrator", l)).collect());
    t.feed(vec![enters(40, "G1_1", 1), level(45, "New", "Witch", 2), point(&t, 46, "Witch"), level(50, "New", "Witch", 3)]);
    assert_eq!((listed(&t), t.characters.current.as_deref()), (vec!["Main", "New"], Some("New")));
}
