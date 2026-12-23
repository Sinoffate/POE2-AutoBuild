//! Checks the files written for the game's own Build Planner.

use autobuild_core::build::{Build, Set};
use autobuild_core::data::{GameData, GemKind};
use autobuild_core::planner::{FILE, chosen, folder, left_out, plan, remove, write};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

fn read(b: &Build) -> Value {
    serde_json::from_str(&plan(b, GameData::get())).unwrap()
}
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("autobuild-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn every_part_of_the_sample_is_in_the_file() {
    let (b, data) = (Build::sample(), GameData::get());
    let v = read(&b);
    assert_eq!(v["name"], b.name.as_str());
    assert_eq!(v["ascendancy"], "Shadow2");
    let passives = v["passives"].as_array().unwrap();
    let ids: HashSet<&str> = passives.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), passives.len(), "each node once");
    for (i, (set, level)) in &b.route {
        let p = passives.iter().find(|p| p["id"] == data.node(*i).unwrap().key.as_str()).unwrap();
        assert_eq!(p["level_interval"], json!([level, 100]));
        let want = match set {
            Set::Shared => Value::Null,
            Set::One => json!(1),
            Set::Two => json!(2),
        };
        assert_eq!(p["weapon_set"], want);
    }
    for i in &b.ascendancy_nodes {
        assert!(ids.contains(data.ascendancy_node(*i).unwrap().key.as_str()));
    }
    assert_eq!(v["skills"].as_array().unwrap().len(), b.gems.len());
    assert_eq!(v["skills"][0]["id"], data.gem("Whirling Blades").unwrap().item.as_deref().unwrap());
    let slots: Vec<_> = v["inventory_slots"].as_array().unwrap().iter().map(|s| s["inventory_id"].as_str().unwrap()).collect();
    assert_eq!(slots.iter().collect::<HashSet<_>>().len(), slots.len());
    assert!(slots.contains(&"Helm1") && slots.contains(&"Weapon1"));
}

#[test]
fn a_support_grows_with_the_level() {
    let v = read(&Build::sample());
    let chain: Vec<_> = v["skills"][0]["support_skills"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["id"].as_str().unwrap().contains("Chain"))
        .map(|s| (s["level_interval"][0].as_u64().unwrap(), s["level_interval"][1].as_u64().unwrap()))
        .collect();
    assert_eq!(chain.last().unwrap().1, 100);
    assert!(chain.len() > 1 && chain.windows(2).all(|w| w[0].1 + 1 == w[1].0), "{chain:?}");
}

#[test]
fn game_data_has_the_ids() {
    let data = GameData::get();
    for c in &data.classes {
        for a in &c.ascendancies {
            assert!(data.ascendancy_id(a).unwrap().starts_with(&c.name), "{a}");
        }
    }
    assert_eq!(data.ascendancy_id("Titan"), Some("Warrior1"));
    let quake = data.gem("Earthquake").unwrap();
    assert_eq!(quake.item.as_deref(), Some("Metadata/Items/Gems/SkillGemEarthquake"));
    assert!(data.gem("Cast on Critical").unwrap().meta && !quake.meta);
}

#[test]
fn what_the_game_does_not_take_is_left_out() {
    let mut b = Build::sample();
    b.name = "<red>{Big} build".into();
    b.gems[0].skill = "Cast on Critical".into();
    b.gems[1].skill = "Dagger Stab".into(); // comes with the weapon, so there is no gem to cut
    b.ascendancy = String::new();
    assert!(GameData::get().gem("Dagger Stab").is_some_and(|g| g.kind == GemKind::Skill));
    b.items[0].name = format!("\u{7}{}", "x".repeat(1 << 20));
    let v = read(&b);
    assert_eq!(v["name"], "redBig build");
    let slots = v["inventory_slots"].as_array().unwrap();
    assert!(slots.iter().all(|s| s["additional_text"].as_str().is_some_and(|t| t.len() <= 2000 && !t.contains('\u{7}'))));
    assert_eq!(v["skills"].as_array().unwrap().len(), b.gems.len() - 2);
    assert_eq!(left_out(&b, GameData::get()), ["Cast on Critical"]);
    assert!(v.get("ascendancy").is_none());
}

#[test]
fn only_our_own_file_is_touched() {
    let d = scratch("own").join("BuildPlanner");
    let p = plan(&Build::sample(), GameData::get());
    write(&d, &p).unwrap();
    fs::write(d.join("Other.build"), "{}").unwrap();
    write(&d, &p).unwrap();
    assert_eq!(fs::read_to_string(d.join(FILE)).unwrap(), p);
    remove(&d).unwrap();
    remove(&d).unwrap();
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "the other file stays");
    fs::write(d.join(FILE), r#"{"name":"mine"}"#).unwrap();
    assert!(write(&d, &p).is_err() && remove(&d).is_err());
    assert_eq!(fs::read_to_string(d.join(FILE)).unwrap(), r#"{"name":"mine"}"#);
}

#[test]
fn the_folder_is_found_in_any_steam_library() {
    let d = scratch("folder");
    let log = d.join("steamapps/common/Path of Exile 2/logs/Client.txt");
    assert_eq!(folder(&[d.join("Documents")], Some(&log)), None);
    let game = d.join("steamapps/compatdata/2315204395/pfx/drive_c/users/steamuser/Documents/My Games/Path of Exile 2");
    fs::create_dir_all(&game).unwrap();
    assert_eq!(folder(&[], Some(&log)), Some(game.join("BuildPlanner")));
    let own = d.join("Documents/My Games/Path of Exile 2");
    fs::create_dir_all(&own).unwrap();
    assert_eq!(folder(&[d.join("Documents")], None), Some(own.join("BuildPlanner")));
}

#[test]
fn only_the_games_own_folder_can_be_chosen() {
    let d = scratch("chosen");
    let (game, installed) = (d.join("My Games/Path of Exile 2"), d.join("steamapps/common/Path of Exile 2"));
    fs::create_dir_all(game.join("BuildPlanner")).unwrap();
    fs::create_dir_all(&installed).unwrap();
    for ok in [&d, &d.join("My Games"), &game, &game.join("BuildPlanner")] {
        assert_eq!(chosen(ok), Some(game.join("BuildPlanner")), "{}", ok.display());
    }
    for no in [&installed, installed.parent().unwrap(), &d.join("steamapps")] {
        assert_eq!(chosen(no), None, "{}", no.display());
    }
}

#[test]
fn the_games_file_names_the_author() {
    let by = |credit| -> serde_json::Value { serde_json::from_str(&plan(&Build { credit, ..Build::sample() }, GameData::get())).unwrap() };
    assert_eq!(by(autobuild_core::build::Credit::typed("One {Two}"))["author"], "One Two");
    assert!(by(None).get("author").is_none());
}
