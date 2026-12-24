//! Prices, with a few lines of the real file as it was collected on December 23, 2026.

use autobuild_core::prices::{age, read};

const FILE: &str = r#"{"league":"Conquerors of Wraeclast","at":1798051375,"divine":307,
"uniques":[["Runeseeker's Call","Runic Fork",99696,71],["Runeseeker's Call","Runemastered Runic Fork",91125,29],["Makoto","Cursed Blade",1488,309]],
"other":[["Orb of Alchemy","Currency",1.2],["Exalted Orb","Currency",1],["Chaos Orb","Currency",12.01],["Divine Orb","Currency",307],["Orb of Annulment","Currency",130],
["Adept Rune","Runes",4.69],["Essence of Battle","Essences",0.02]]}"#;

#[test]
fn a_unique_is_found_by_its_name_and_base() {
    let p = read(FILE.as_bytes()).unwrap();
    let price = |name, base| p.unique(name, base).map(|u| u.price);
    assert_eq!(price("Runeseeker's Call", "Runic Fork"), Some(99696.0));
    assert_eq!(price("runeseeker's call", "Runemastered Runic Fork"), Some(91125.0));
    assert_eq!(price("Runeseeker's Call", ""), Some(91125.0), "the cheapest, when the base is not known");
    assert_eq!(price("Doom Song", "Runic Fork"), None, "a rare item has no price");
}

#[test]
fn prices_are_said_as_players_do() {
    let p = read(FILE.as_bytes()).unwrap();
    for (price, said) in [(0.02, "under 1 exalted"), (1.0, "1 exalted"), (1.2, "1.2 exalted"), (9.97, "10 exalted"), (130.0, "130 exalted"), (307.0, "1 divine"), (1488.0, "4.8 divine"), (99696.0, "325 divine")] {
        assert_eq!(p.say(price), said, "{price}");
    }
}

#[test]
fn things_are_looked_up_by_words() {
    let p = read(FILE.as_bytes()).unwrap();
    let names = |text, most| p.find(text, most).into_iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names("", 8), ["Divine Orb", "Chaos Orb", "Orb of Annulment"], "the common ones that have a price");
    assert_eq!(names("orb", 3), ["Orb of Alchemy", "Orb of Annulment", "Chaos Orb"], "names that begin with it come first");
    assert_eq!(names("rune adept", 8), ["Adept Rune"]);
    assert_eq!(names("cursed", 8), ["Makoto"], "uniques too, by their base");
    assert!(names("nothing", 8).is_empty());
    assert_eq!(p.find("divine", 1)[0].price, "307 exalted");
    assert_eq!(p.find("essence", 1)[0].price, "under 1 exalted");
}

#[test]
fn they_are_only_for_one_league() {
    let p = read(FILE.as_bytes()).unwrap();
    assert!(p.are_for("") && p.are_for("Conquerors of Wraeclast"));
    assert!(!p.are_for("Standard"));
    assert!(!autobuild_core::prices::Prices::default().are_for(""), "none were loaded yet");
}

#[test]
fn their_age_is_shown_and_old_ones_are_known() {
    let p = read(FILE.as_bytes()).unwrap();
    let hour = 3600;
    for (after, said) in [(-50, "just now"), (59, "just now"), (60, "1 minute ago"), (hour, "1 hour ago"), (47 * hour, "47 hours ago"), (72 * hour, "3 days ago")] {
        assert_eq!(age(p.at, p.at + after), said);
    }
    assert!(!p.old(p.at + 24 * hour));
    assert!(p.old(p.at + 25 * hour));
}

#[test]
fn a_file_that_is_not_right_is_an_error() {
    let lines = [String::new(), "{}".into(), "[]".into(), FILE.replace("307,\n", "0,\n"), FILE.replace("\"Runic Fork\",99696", "99696"), FILE.replace("99696", "null")];
    for (i, f) in lines.iter().enumerate() {
        assert!(read(f.as_bytes()).is_err(), "{i}");
    }
}

const DAY: i64 = 24 * 3600;
fn on(at: i64, divine: f64, unique: f64, listed: u64, rune: f64) -> autobuild_core::prices::Prices {
    read(format!(r#"{{"league":"Now","at":{at},"divine":{divine},"uniques":[["Makoto","Cursed Blade",{unique},{listed}]],"other":[["Adept Rune","Runes",{rune}]]}}"#).as_bytes()).unwrap()
}

#[test]
fn what_got_cheaper_or_dearer_is_told_in_percent() {
    let unique = |now: f64, then: f64| {
        let (now, then) = (on(9 * DAY, 100.0, now, 50, 1.0), on(2 * DAY, 100.0, then, 50, 1.0));
        now.unique_moved(now.unique("Makoto", "Cursed Blade").unwrap(), &then)
    };
    for (now, then, moved) in [(80.0, 100.0, Some(-20)), (60.0, 50.0, Some(20)), (110.0, 100.0, Some(10)), (109.0, 100.0, None), (91.0, 100.0, None), (50.0, 50.0, None), (300.0, 100.0, Some(200))] {
        assert_eq!(unique(now, then), moved, "{then} to {now}");
    }
    assert_eq!(unique(0.5, 0.1), None, "both only say under 1 exalted");
    assert_eq!(unique(0.5, 5.0), Some(-90));
    assert_eq!(unique(0.5, 5000.0), Some(-99), "it is not free");
    assert_eq!(unique(5.0, 0.0), None);
    let (now, then) = (on(9 * DAY, 100.0, 1.0, 50, 6.0), on(2 * DAY, 100.0, 1.0, 50, 4.0));
    assert_eq!(now.other_moved(now.other("Adept Rune").unwrap(), &then), Some(50));
}

#[test]
fn a_change_is_counted_in_what_the_price_is_said_in() {
    // It costs 2 Divine Orbs on both days, and those cost twice as many Exalted Orbs now.
    let (now, then) = (on(9 * DAY, 200.0, 400.0, 50, 20.0), on(2 * DAY, 100.0, 200.0, 50, 10.0));
    assert_eq!(now.unique_moved(now.unique("Makoto", "").unwrap(), &then), None);
    assert_eq!(now.other_moved(now.other("Adept Rune").unwrap(), &then), Some(100), "this one is said in Exalted Orbs");
}

#[test]
fn prices_that_cannot_be_compared_are_not() {
    let now = on(9 * DAY, 100.0, 50.0, 50, 1.0);
    let makoto = now.unique("Makoto", "Cursed Blade").unwrap();
    assert_eq!(now.unique_moved(makoto, &on(2 * DAY, 100.0, 100.0, 50, 1.0)), Some(-50));
    assert_eq!(now.unique_moved(makoto, &on(2 * DAY, 100.0, 100.0, 4, 1.0)), None, "few were for sale then");
    let few = on(9 * DAY, 100.0, 50.0, 4, 1.0);
    assert_eq!(few.unique_moved(few.unique("Makoto", "").unwrap(), &on(2 * DAY, 100.0, 100.0, 50, 1.0)), None, "few are for sale now");
    assert_eq!(now.unique_moved(makoto, &on(9 * DAY, 100.0, 100.0, 50, 1.0)), None, "the same day");
    let changed = |from: &str, to: &str| {
        let text = r#"{"league":"Now","at":0,"divine":100,"uniques":[["Makoto","Cursed Blade",100,50]],"other":[]}"#;
        now.unique_moved(makoto, &read(text.replace(from, to).as_bytes()).unwrap())
    };
    assert_eq!(changed("", ""), Some(-50));
    assert_eq!(changed("Now", "Before"), None, "another league");
    assert_eq!(changed("Cursed", "Other"), None, "another base has a price of its own");
    assert_eq!(changed("Makoto", "Agnar"), None);
}

#[test]
fn days_are_counted_by_date() {
    let now = on(9 * DAY + 3600, 100.0, 1.0, 1, 1.0);
    for (at, days) in [(2 * DAY + 2 * 3600, Some(7)), (2 * DAY + 60, Some(7)), (9 * DAY - 60, Some(1)), (9 * DAY, None), (10 * DAY, None)] {
        assert_eq!(now.days_since(&on(at, 100.0, 1.0, 1, 1.0)), days, "{at}");
    }
}
