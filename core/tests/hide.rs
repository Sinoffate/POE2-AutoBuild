//! What characters are called while their names are hidden.

use autobuild_core::log::{Event, Log};
use autobuild_core::tracker::{IMPORTED, Saved, Tracker};

fn plays(t: &mut Tracker, name: &str, class: &str, hour: u32) {
    t.feed(vec![
        Event::Away { at: format!("2026/12/20 {hour:02}:00:00") },
        Event::Area { at: format!("2026/12/20 {hour:02}:01:00"), level: 1, id: "G1_1".into(), seed: None },
        Event::Level { at: format!("2026/12/20 {hour:02}:30:00"), name: name.into(), class: class.into(), level: 2 },
    ]);
}

#[test]
fn a_character_is_called_by_its_class() {
    let mut t = Tracker::resume(Saved::default(), Log::default());
    t.live = true;
    plays(&mut t, "Zed", "Shadow", 1);
    assert_eq!(t.shown("Zed"), "Zed");
    t.hide_names = true;
    assert_eq!(t.shown("Zed"), "Shadow");
    // Two of a class get a number, and who was first stays first.
    plays(&mut t, "Abe", "Shadow", 3);
    plays(&mut t, "Mia", "Witch", 5);
    assert_eq!(["Zed", "Abe", "Mia"].map(|n| t.shown(n).into_owned()), ["Shadow 1", "Shadow 2", "Witch"]);
    // Somebody the log does not have, and what is no name at all.
    assert_eq!(t.shown("Nobody"), "Character");
    assert_eq!(t.shown(IMPORTED), IMPORTED);
}
