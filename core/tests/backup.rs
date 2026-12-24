//! Checks what goes in a backup, and that a damaged, newer or made-up one can do no harm.

use autobuild_core::backup::{Backup, MOST, MOST_KEPT, Portable};
use autobuild_core::build::{Build, Set};
use autobuild_core::check::{Check, Stage};
use autobuild_core::data::{GameData, NodeKind};
use autobuild_core::gear::{Gear, Worn};
use autobuild_core::tracker::{Choice, Saved, Tracker};
use serde_json::{Value, json};
use std::collections::HashMap;

const BOW: &str = "Item Class: Bows\nRarity: Rare\nDoom Song\nCrude Bow\n--------\nItem Level: 5\n--------\n+20 to maximum Life\n";

fn build() -> Build {
    let saved: Value = serde_json::from_str(include_str!("saved-0.2.0.json")).unwrap();
    let mut b: Build = serde_json::from_value(saved["builds"][0].clone()).unwrap();
    b.url = Some("https://pobb.in/abcdefgh".into());
    b
}
fn backup() -> Backup {
    let mut worn = Worn::default();
    worn.wear("Zoë", "Weapon 1", "2026/12/20 10:00:00".into(), Gear::copied(BOW).unwrap());
    let ticks = HashMap::from([("Zoë".to_owned(), HashMap::from([("t:1".to_owned(), true)]))]);
    let settings = Portable { tree_key: Some(79), zoom: Some(1.25), league: "Standard".into(), ..Default::default() };
    let mut b = build();
    let named = |n: &str| Stage { name: n.into(), passives: None };
    b.check = Some(Check { gems: vec![named("Act 1"), named("Endgame")], open_gems: 1, ..Default::default() });
    b.gem_sets = vec![b.gems[..1].to_vec(), b.gems.clone()];
    let sets = HashMap::from([(b.id.clone(), Choice { gems: Some((0, "Act 1".into())), items: None })]);
    let mut saved = Saved::default();
    (saved.builds, saved.ticks, saved.sets) = (vec![b.clone()], ticks, sets);
    Backup::new("0.21.0", 5, settings, &saved, b.id, worn)
}
fn file() -> Value {
    serde_json::from_slice(&backup().write(MOST).unwrap()).unwrap()
}
fn read(v: &Value) -> Result<(Backup, usize), String> {
    Backup::read(v.to_string().as_bytes(), MOST, GameData::get())
}

#[test]
fn a_backup_comes_back_as_it_was() {
    let (b, left_out) = Backup::read(&backup().write(MOST).unwrap(), MOST, GameData::get()).unwrap();
    assert_eq!(left_out, 0);
    let (was, now) = (serde_json::to_value(backup()).unwrap(), serde_json::to_value(&b).unwrap());
    assert_eq!(was, now);
    // A backup from before builds had several sets.
    let mut old = file();
    old.as_object_mut().unwrap().remove("sets");
    assert!(read(&old).unwrap().0.sets.is_empty());
    let mut t = Tracker::new(Saved::default());
    t.restore(b.builds.clone(), &b.build, b.ticks.clone(), b.sets.clone());
    assert_eq!((t.chosen_sets(), t.build().gems.len()), ([Some(0), None], 1));
    assert_eq!(b.says(), "1 added build, ticked steps of 1 character and 1 worn item");
}

#[test]
fn a_file_that_is_not_a_whole_backup_of_this_version_is_refused() {
    let whole = backup().write(MOST).unwrap();
    let data = GameData::get();
    // Cut off anywhere, or with one letter lost.
    for end in (0..whole.len()).step_by(97) {
        assert!(Backup::read(&whole[..end], MOST, data).is_err(), "{end}");
    }
    assert!(Backup::read(&whole[..whole.len() - 1], MOST, data).unwrap_err().contains("damaged"));
    for (other, why) in [("", "not a backup"), ("{}", "not a backup"), ("[1]", "not a backup"), ("\u{0}PNG", "not a backup"), (r#"{"app":"Something else","format":1}"#, "not a backup")] {
        assert!(Backup::read(other.as_bytes(), MOST, data).unwrap_err().contains(why), "{other}");
    }
    let mut f = file();
    f["format"] = json!(2);
    f["builds"] = json!("in a new way");
    assert!(read(&f).unwrap_err().contains("newer version"));
    for format in [json!(0), json!(-1), json!("1"), Value::Null] {
        f["format"] = format;
        assert!(read(&f).unwrap_err().contains("damaged"));
    }
    for part in ["settings", "builds", "build", "ticks", "worn"] {
        let mut f = file();
        f.as_object_mut().unwrap().remove(part);
        assert!(read(&f).is_err(), "without {part}");
        f[part] = json!(7);
        assert!(read(&f).is_err(), "{part} is a number");
    }
}

#[test]
fn a_file_that_is_too_large_is_refused() {
    let data = GameData::get();
    assert!(Backup::read(&vec![b' '; MOST as usize + 1], MOST, data).is_err());
    assert!(Backup::read("[".repeat(1_000_000).as_bytes(), MOST, data).is_err());
    let mut f = file();
    f["builds"][0]["notes"] = json!("x".repeat(8001));
    assert!(read(&f).is_err());
    let mut f = file();
    f["ticks"]["Zoë"] = (0..5001).map(|i| (i.to_string(), json!(true))).collect::<serde_json::Map<_, _>>().into();
    assert!(read(&f).is_err());
}

/// Items are worked out again when a file is loaded, and take more room then. What is loaded must still fit in the
/// app's own copy, or no other backup could be loaded after it.
#[test]
fn what_was_loaded_can_always_be_put_aside() {
    let data = GameData::get();
    let text = format!("{BOW}{}", "+1 to maximum Life\n".repeat(39));
    let bare = json!(["", { "name": "", "base": "", "kind": "", "unique": false, "level": 0, "needs": [0, 0, 0], "unmet": [], "unidentified": false, "values": {}, "mods": [], "text": text }]);
    let (mut fits, mut refused) = (0, 0);
    for items in [500, 2000, 4000, 6000] {
        let mut f = file();
        for i in 0..items {
            f["worn"][format!("c{}", i / 100)][format!("s{}", i % 100)] = bare.clone();
        }
        if f.to_string().len() as u64 > MOST {
            continue;
        }
        match read(&f) {
            Ok((b, _)) => {
                assert!(b.write(MOST).is_ok() && b.write(MOST_KEPT).is_ok());
                fits += 1;
            }
            Err(e) => {
                assert!(e.contains("too much"), "{e}");
                refused += 1;
            }
        }
    }
    assert!(fits > 0 && refused > 0, "{fits} {refused}");
    assert!(Backup::read(&vec![b' '; MOST_KEPT as usize + 1], MOST_KEPT, data).is_err());
}

#[test]
fn a_build_has_the_limits_of_a_shared_one() {
    let mut f = file();
    let b = &mut f["builds"][0];
    b["gems"] = (0..400).map(|i| json!({ "skill": format!("g{i}"), "supports": vec!["x"; 50], "boss_supports": vec!["x"; 50] })).collect();
    let mut item = b["items"][0].clone();
    item["mods"] = vec!["é".repeat(400); 30].into();
    b["items"] = vec![item; 40].into();
    b["item_sets"] = vec![json!([]); 45].into();
    b["item_sets"][0] = b["items"].clone();
    b["gem_sets"] = vec![json!([]); 45].into();
    b["gem_sets"][0] = b["gems"].clone();
    b["name"] = json!("Safe\u{202e}live");
    b["found_on"] = json!("Another site");
    f["settings"]["league"] = json!("Stan\u{202e}dard");
    let (got, _) = read(&f).unwrap();
    let b = &got.builds[0];
    assert_eq!((b.gems.len(), b.gems[0].supports.len(), b.items.len(), b.items[0].mods.len(), b.items[0].mods[0].chars().count()), (100, 20, 32, 24, 300));
    assert_eq!((b.item_sets.len(), b.item_sets[0].len(), b.gem_sets.len(), b.gem_sets[0].len()), (40, 32, 40, 100));
    assert_eq!((b.name.as_str(), b.found_on.as_str(), got.settings.league.as_str()), ("Safelive", "", "Standard"));
    f["builds"][0]["found_on"] = json!("PoE Builds");
    assert_eq!(read(&f).unwrap().0.builds[0].found_on, "PoE Builds");
}

/// What the player set for the damage goes along for the builds that do, with the limits of a build's own.
#[test]
fn what_counts_for_damage_comes_along_within_limits() {
    let mut f = file();
    let own = f["build"].as_str().unwrap().to_owned();
    // A file from before it was in one says nothing about it.
    assert!(f.get("rotations").is_none() && read(&f).unwrap().0.rotations.is_none());

    let mine = json!({ "maps": true, "uses": [null, [["Spark", 3], ["Orb of Storms", 0]]], "no_flasks": true, "no_charms": false, "off": ["conditionEnemyShocked"] });
    f["rotations"] = json!({ &own: mine, "sample": { "no_charms": true }, "gone": { "maps": true } });
    let (b, _) = read(&f).unwrap();
    let got = b.rotations.as_ref().unwrap();
    assert_eq!(serde_json::to_value(&got[&own]).unwrap(), mine);
    assert!(got.len() == 2 && got["sample"].no_charms);
    // And once more, through a file.
    let again = Backup::read(&b.write(MOST).unwrap(), MOST, GameData::get()).unwrap().0;
    assert_eq!(again.rotations, b.rotations);

    let mut skills = vec![json!(["Sp\u{202e}ark\n", 255]), json!(["\u{202e}", 1]), json!(["x".repeat(500), 1])];
    skills.extend((0..100).map(|i| json!([format!("s{i}"), 1])));
    let mut off = vec![json!("not a name"), json!("questAct1"), json!("x".repeat(61))];
    off.extend((0..100).map(|i| json!(format!("condition{i}"))));
    f["rotations"] = json!({ &own: { "uses": [skills, null], "off": off } });
    let c = &read(&f).unwrap().0.rotations.unwrap()[&own];
    let uses = c.uses[0].as_ref().unwrap();
    assert_eq!((uses.len(), &uses[0], uses[1].0.len()), (16, &("Spark".to_owned(), 20), 60));
    assert!(c.off.len() == 60 && c.off.iter().all(|k| k.starts_with("condition")));

    // Of a build that is left out, nothing stays.
    f["builds"][0]["class"] = json!("Wizard");
    assert!(read(&f).unwrap().0.rotations.unwrap().is_empty());
}

/// A change to a build, and its name in the tests.
type Change = (&'static str, fn(&mut Value));

#[test]
fn a_build_that_cannot_be_followed_is_left_out() {
    let changes: [Change; 8] = [
        ("only nodes that are not there", |b| b["route"] = json!({ "999999": ["s", 3] })),
        ("level 0", |b| *b["route"].as_object_mut().unwrap().values_mut().next().unwrap() = json!(["s", 0])),
        ("level 255", |b| *b["route"].as_object_mut().unwrap().values_mut().next().unwrap() = json!(["s", 255])),
        ("no nodes", |b| b["route"] = json!({})),
        ("no such class", |b| b["class"] = json!("Wizard")),
        ("no such start", |b| b["starts_at"] = json!(5)),
        ("no id", |b| b["id"] = json!("")),
        ("the id of the sample", |b| b["id"] = json!("sample")),
    ];
    for (what, change) in changes {
        let mut f = file();
        change(&mut f["builds"][0]);
        let (b, left_out) = read(&f).unwrap();
        assert_eq!((b.builds.len(), left_out), (0, 1), "{what}");
    }
    // The next tree may have a missing node again, so the build stays whole.
    let mut f = file();
    f["builds"][0]["route"]["999999"] = json!(["s", 3]);
    f["builds"][0]["ascendancy_nodes"] = json!([5]);
    let (b, left_out) = read(&f).unwrap();
    assert!(left_out == 0 && b.builds[0].route.contains_key(&999_999) && b.builds[0].ascendancy_nodes == [5]);
    // The start of a class cannot be taken either.
    let mut f = file();
    let start = GameData::get().classes[0].start;
    f["builds"][0]["route"][start.to_string()] = json!(["s", 3]);
    assert_eq!(read(&f).unwrap().1, 1);
    // The same build twice counts once.
    let mut f = file();
    let twice = f["builds"][0].clone();
    f["builds"].as_array_mut().unwrap().push(twice);
    assert_eq!(read(&f).unwrap().0.builds.len(), 1);
}

#[test]
fn a_backup_from_a_stranger_cannot_bring_links_or_made_up_items() {
    let mut f = file();
    let b = &mut f["builds"][0];
    b["name"] = json!(format!("A\u{7}\n{}", "b".repeat(500)));
    b["url"] = json!("https://evil.example/pobb.in/abcdefgh");
    b["credit"] = json!({ "author": "Someone\u{202e}", "page": "https://www.poebuilds.cc.evil.example/poe2/author/x", "guide": "file:///etc/passwd" });
    b["guide"] = serde_json::to_value(Build::sample().guide).unwrap();
    f["worn"]["Zoë"]["Ring 1"] =
        json!(["2026", { "name": "Best", "base": "", "kind": "", "unique": true, "level": 1, "needs": [0, 0, 0], "unmet": [], "unidentified": false, "values": {}, "mods": ["+999 to maximum Life"] }]);
    f["worn"]["Zoë"]["Weapon 1"][1]["mods"] = json!(["+999 to maximum Life"]);
    let (b, _) = read(&f).unwrap();
    let c = b.builds[0].credit.clone().unwrap();
    assert_eq!((c.author.as_str(), c.page, c.guide), ("Someone", None, None));
    assert!(b.builds[0].url.is_none() && !b.builds[0].is_sample());
    assert!(b.builds[0].name.chars().count() == 100 && b.builds[0].name.starts_with("A bb"));
    assert_eq!(b.worn.0["Zoë"].keys().collect::<Vec<_>>(), ["Weapon 1"]);
    assert_eq!(b.worn.0["Zoë"]["Weapon 1"].1.mods, ["+20 to maximum Life"]);
    // Real ones stay.
    f["builds"][0]["credit"] = json!({ "author": "Someone", "page": "https://www.poebuilds.cc/poe2/author/some-one", "guide": "https://youtu.be/abc" });
    let c = read(&f).unwrap().0.builds[0].credit.clone().unwrap();
    assert!(c.page.is_some() && c.guide.is_some());
}

/// Whatever nodes a build has, following it from the start to level 100 must not stop the app.
#[test]
fn an_accepted_build_can_always_be_followed() {
    let data = GameData::get();
    let every: Vec<u32> = data.nodes.iter().filter(|n| n.kind != NodeKind::Start).map(|n| n.id).collect();
    for (step, w2, class) in [(1, 0, 0), (7, 255, 1), (50, 16, 2), (every.len(), 100, 3)] {
        let mut b = build();
        b.class = data.classes[class].name.clone();
        (b.ascendancy, b.w2_from, b.starts_at) = ("Nothing".into(), w2, None);
        b.route = every.iter().step_by(step).enumerate().map(|(i, n)| (*n, ([Set::Shared, Set::One, Set::Two][i % 3], (i % 100 + 1) as u8))).collect();
        b.attributes = [(1, "x".to_owned())].into();
        b.gems.iter_mut().for_each(|g| g.supports = vec![String::new(), "No such gem".into(), "Rage III".into()]);
        (b.stages, b.unconnected) = (usize::MAX, usize::MAX);
        b.items.iter_mut().for_each(|i| i.implicits = usize::MAX);
        let mut all = backup();
        (all.build, all.builds) = (b.id.clone(), vec![b]);
        let (got, left_out) = Backup::read(&all.write(MOST).unwrap(), MOST, data).unwrap();
        assert_eq!(left_out, 0);
        let mut t = Tracker::new(Saved::default());
        t.restore(got.builds, &got.build, got.ticks, got.sets);
        assert!(!t.build().is_sample());
        for level in [1, 2, 30, 65, 100] {
            t.browse = Some(level);
            t.refresh();
            assert!(!t.steps.is_empty());
        }
    }
}
