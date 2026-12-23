//! Checks what goes in a backup, and that a damaged, newer or made-up one can do no harm.

use autobuild_core::backup::{Backup, MOST, Portable};
use autobuild_core::build::{Build, Set};
use autobuild_core::data::{GameData, NodeKind};
use autobuild_core::gear::{Gear, Worn};
use autobuild_core::tracker::{Saved, Tracker};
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
    let b = build();
    Backup::new("0.21.0", 5, settings, vec![b.clone()], b.id, ticks, worn)
}
fn file() -> Value {
    serde_json::from_slice(&backup().write().unwrap()).unwrap()
}
fn read(v: &Value) -> Result<(Backup, usize), String> {
    Backup::read(v.to_string().as_bytes(), GameData::get())
}

#[test]
fn a_backup_comes_back_as_it_was() {
    let (b, left_out) = Backup::read(&backup().write().unwrap(), GameData::get()).unwrap();
    assert_eq!(left_out, 0);
    let (was, now) = (serde_json::to_value(backup()).unwrap(), serde_json::to_value(&b).unwrap());
    assert_eq!(was, now);
    assert_eq!(b.says(), "1 added build, ticked steps of 1 character and 1 worn item");
}

#[test]
fn a_file_that_is_not_a_whole_backup_of_this_version_is_refused() {
    let whole = backup().write().unwrap();
    let data = GameData::get();
    // Cut off anywhere, or with one letter lost.
    for end in (0..whole.len()).step_by(97) {
        assert!(Backup::read(&whole[..end], data).is_err(), "{end}");
    }
    assert!(Backup::read(&whole[..whole.len() - 1], data).unwrap_err().contains("damaged"));
    for (other, why) in [("", "not a backup"), ("{}", "not a backup"), ("[1]", "not a backup"), ("\u{0}PNG", "not a backup"), (r#"{"app":"Something else","format":1}"#, "not a backup")] {
        assert!(Backup::read(other.as_bytes(), data).unwrap_err().contains(why), "{other}");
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
    assert!(Backup::read(&vec![b' '; MOST as usize + 1], data).is_err());
    assert!(Backup::read("[".repeat(1_000_000).as_bytes(), data).is_err());
    let mut f = file();
    f["builds"][0]["notes"] = json!("x".repeat(8001));
    assert!(read(&f).is_err());
    let mut f = file();
    f["ticks"]["Zoë"] = (0..5001).map(|i| (i.to_string(), json!(true))).collect::<serde_json::Map<_, _>>().into();
    assert!(read(&f).is_err());
}

/// A change to a build, and its name in the tests.
type Change = (&'static str, fn(&mut Value));

#[test]
fn a_build_that_cannot_be_followed_is_left_out() {
    let changes: [Change; 9] = [
        ("a node that is not there", |b| b["route"]["999999"] = json!(["s", 3])),
        ("level 0", |b| *b["route"].as_object_mut().unwrap().values_mut().next().unwrap() = json!(["s", 0])),
        ("level 255", |b| *b["route"].as_object_mut().unwrap().values_mut().next().unwrap() = json!(["s", 255])),
        ("no nodes", |b| b["route"] = json!({})),
        ("no such class", |b| b["class"] = json!("Wizard")),
        ("no such start", |b| b["starts_at"] = json!(5)),
        ("no such ascendancy node", |b| b["ascendancy_nodes"] = json!([5])),
        ("no id", |b| b["id"] = json!("")),
        ("the id of the sample", |b| b["id"] = json!("sample")),
    ];
    for (what, change) in changes {
        let mut f = file();
        change(&mut f["builds"][0]);
        let (b, left_out) = read(&f).unwrap();
        assert_eq!((b.builds.len(), left_out), (0, 1), "{what}");
    }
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
    assert!(b.builds[0].name.chars().count() == 100 && b.builds[0].name.starts_with("Abb"));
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
        let (got, left_out) = Backup::read(&all.write().unwrap(), data).unwrap();
        assert_eq!(left_out, 0);
        let mut t = Tracker::new(Saved::default());
        t.restore(got.builds, &got.build, got.ticks);
        assert!(!t.build().is_sample());
        for level in [1, 2, 30, 65, 100] {
            t.browse = Some(level);
            t.refresh();
            assert!(!t.steps.is_empty());
        }
    }
}
