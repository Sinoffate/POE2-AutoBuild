//! Notes that players write themselves: when each one shows, and what a file with them can hold.

use autobuild_core::backup::{Backup, MOST, Portable};
use autobuild_core::data::GameData;
use autobuild_core::gear::Worn;
use autobuild_core::log::Area;
use autobuild_core::own_notes::{LONGEST, MOST_NOTES, Note, OwnNotes, When, zones};
use autobuild_core::tracker::Saved;

fn note(when: When, text: &str) -> Note {
    Note { when, text: text.into() }
}
fn zone(name: &str) -> When {
    When::Zone(name.into())
}
fn area(id: &str, name: Option<&str>) -> Area {
    Area { id: id.into(), level: 1, name: name.map(str::to_owned) }
}
fn texts(all: Vec<&Note>) -> Vec<&str> {
    all.into_iter().map(|n| n.text.as_str()).collect()
}

#[test]
fn a_zone_note_shows_in_that_zone_only() {
    let mut n = OwnNotes::default();
    assert!(n.add(note(zone("Freythorn"), "Kill the boss first")));
    assert_eq!(texts(n.here(Some(&area("G1_12", None)), 1)), ["Kill the boss first"]);
    assert!(n.here(Some(&area("G1_11", None)), 1).is_empty() && n.here(None, 1).is_empty());
}

#[test]
fn a_zone_is_found_by_the_name_the_game_shows_too() {
    let mut n = OwnNotes::default();
    n.add(note(zone(" sun temple "), "Map"));
    n.add(note(zone("Flussufer"), "German"));
    assert_eq!(texts(n.here(Some(&area("MapSunTemple", None)), 1)), ["Map"]);
    assert_eq!(texts(n.here(Some(&area("G1_1", Some("Flussufer"))), 1)), ["German"]);
}

#[test]
fn a_level_note_shows_at_that_level() {
    let mut n = OwnNotes::default();
    n.add(note(When::Level(12), "Buy a ring"));
    let shows = |l| !n.here(None, l).is_empty();
    assert_eq!((shows(11), shows(12), shows(13)), (false, true, false));
}

#[test]
fn a_slot_note_shows_with_that_slot() {
    let mut n = OwnNotes::default();
    n.add(note(When::Slot("Ring 1".into()), "Needs cold resistance"));
    assert_eq!(texts(n.for_slots(&["Ring 1", "Ring 2"])), ["Needs cold resistance"]);
    assert!(n.for_slots(&["Belt"]).is_empty() && n.here(None, 1).is_empty());
}

#[test]
fn a_note_is_changed_deleted_and_put_back() {
    let mut n = OwnNotes::default();
    n.add(note(When::Level(1), "One"));
    n.add(note(When::Level(2), "Two"));
    assert!(n.change(0, note(When::Level(3), "Three")));
    let gone = n.remove(0).unwrap();
    assert_eq!((gone.text.as_str(), n.all().len()), ("Three", 1));
    n.put_back(0, gone);
    assert_eq!(n.all().iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["Three", "Two"]);
    assert!(n.remove(7).is_none() && !n.change(7, note(When::Level(1), "x")));
}

#[test]
fn a_note_that_could_never_show_is_not_kept() {
    let mut n = OwnNotes::default();
    for bad in [note(When::Level(5), "  \n"), note(When::Level(0), "x"), note(When::Level(101), "x"), note(zone(" "), "x"), note(When::Slot("Hat".into()), "x")] {
        assert!(!n.add(bad.clone()), "{bad:?}");
    }
    assert!(n.add(note(When::Level(5), &"é".repeat(LONGEST + 5))));
    assert_eq!(n.all()[0].text.chars().count(), LONGEST);
    for _ in 0..MOST_NOTES + 5 {
        n.add(note(When::Level(5), "x"));
    }
    assert_eq!(n.all().len(), MOST_NOTES);
}

#[test]
fn zones_are_offered_by_part_of_their_name() {
    assert_eq!(zones("freyth", 5), ["Freythorn"]);
    assert!(zones("", 5).is_empty() && zones("e", 5).len() == 5);
    let all = zones("the ", 500);
    let mut once = all.clone();
    once.dedup();
    assert_eq!(all, once);
}

fn backup(notes: Option<OwnNotes>) -> Backup {
    let mut b = Backup::new("1.3.0", 5, Portable::default(), &Saved::default(), "sample".into(), Worn::default());
    b.notes = notes;
    b
}

#[test]
fn a_backup_has_the_notes() {
    let mut n = OwnNotes::default();
    n.add(note(zone("Freythorn"), "Kill the boss first"));
    let b = Backup::read(&backup(Some(n.clone())).write(MOST).unwrap(), MOST, GameData::get()).unwrap().0;
    assert_eq!(b.notes, Some(n));
    assert_eq!(b.says(), "0 added builds, ticked steps of 0 characters, 0 worn items and 1 note");
}

#[test]
fn a_backup_from_before_notes_does_not_say_there_are_none() {
    let bytes = backup(None).write(MOST).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("notes"));
    let b = Backup::read(&bytes, MOST, GameData::get()).unwrap().0;
    assert_eq!(b.notes, None);
    assert_eq!(b.says(), "0 added builds, ticked steps of 0 characters and 0 worn items");
}

#[test]
fn notes_in_a_backup_from_anyone_are_checked() {
    let mut f: serde_json::Value = serde_json::from_slice(&backup(Some(OwnNotes::default())).write(MOST).unwrap()).unwrap();
    f["notes"] = serde_json::json!([
        { "when": { "level": 200 }, "text": "x" },
        { "when": { "slot": "Hat" }, "text": "x" },
        { "when": { "level": 5 }, "text": "\u{202e}\u{200b}" },
        { "when": { "level": 5 }, "text": "y".repeat(LONGEST + 9) },
        { "when": { "zone": "Frey\u{200b}thorn" }, "text": "One\u{202e}\u{7}\nTwo" },
    ]);
    let n = Backup::read(f.to_string().as_bytes(), MOST, GameData::get()).unwrap().0.notes.unwrap();
    assert_eq!(n.all().len(), 2);
    assert_eq!(n.all()[0].text.len(), LONGEST);
    assert_eq!(n.all()[1], note(zone("Freythorn"), "One\nTwo"));
}
