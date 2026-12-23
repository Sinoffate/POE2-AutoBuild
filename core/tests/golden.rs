//! Checks the logic against recorded results, on made-up characters and builds.
//!
//! The recorded routes follow from the passive tree, so new game data can change them. Look at what changed, then
//! record them again with `RECORD=1 cargo test -p autobuild-core --test golden`.

use autobuild_core::build::{Build, Set};
use autobuild_core::character::{derive, fill};
use autobuild_core::data::GameData;
use autobuild_core::log::{Log, parse};
use autobuild_core::pob::{Export, Spec};
use serde_json::Value;
use std::collections::HashSet;

fn golden() -> Value {
    serde_json::from_str(include_str!("golden.json")).unwrap()
}
fn strings(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}
fn ids(v: &Value) -> Vec<u32> {
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn characters_match() {
    let data = GameData::get();
    for (n, case) in golden()["logs"].as_array().unwrap().iter().enumerate() {
        let mut log = Log::default();
        strings(&case["lines"]).iter().filter_map(|l| parse(l)).for_each(|e| log.push(e));
        let got = derive(&log, data, |c| data.class(c).is_some_and(|c| c.name == "Shadow"));
        assert_eq!(got.current.as_deref(), case["current"].as_str(), "log {n}");
        assert_eq!(got.all.len(), case["chars"].as_array().unwrap().len(), "log {n}");
        for want in case["chars"].as_array().unwrap() {
            let c = got.get(want["name"].as_str().unwrap()).unwrap();
            let sorted = |s: &HashSet<String>| {
                let mut v: Vec<_> = s.iter().cloned().collect();
                v.sort();
                v
            };
            assert_eq!(c.class, want["class"].as_str().unwrap());
            assert_eq!(c.level as u64, want["level"].as_u64().unwrap());
            assert_eq!(sorted(&c.have), strings(&want["have"]), "log {n} {}", c.name);
            assert_eq!(sorted(&c.rewards), strings(&want["rewards"]), "log {n} {}", c.name);
            assert_eq!(c.quest_points as i64, want["quest_points"].as_i64().unwrap());
            let have = c.have.iter().filter_map(|k| data.by_key(k)).collect();
            assert_eq!(fill(&have, data.class(&c.class).unwrap().start, data, |_| false).len() as u64, want["filled"].as_u64().unwrap());
        }
    }
}

#[test]
fn imported_builds_match() {
    let mut golden = golden();
    let record = std::env::var_os("RECORD").is_some();
    for (n, case) in golden["builds"].as_array_mut().unwrap().iter_mut().enumerate() {
        let i = &case["input"];
        let export = Export {
            class: i["class"].as_str().unwrap().into(),
            ascendancy: i["ascendancy"].as_str().unwrap().into(),
            main: i["main"].as_u64().unwrap() as usize,
            active: i["active"].as_u64().unwrap() as usize,
            groups: i["groups"].as_array().unwrap().iter().map(strings).collect(),
            specs: i["specs"].as_array().unwrap().iter().map(|s| Spec { nodes: ids(&s["nodes"]), set1: ids(&s["w1"]), set2: ids(&s["w2"]), ..Default::default() }).collect(),
            ..Default::default()
        };
        let b = Build::from_export(export, GameData::get()).unwrap();
        if record {
            case["route"] = serde_json::to_value(&b.route).unwrap();
        }
        let want: std::collections::BTreeMap<u32, (Set, u8)> = serde_json::from_value(case["route"].clone()).unwrap();
        assert_eq!(b.route, want, "build {n}");
        assert_eq!(b.ascendancy_nodes, ids(&case["ascn"]), "build {n}");
        assert_eq!(b.unconnected as u64, case["off"].as_u64().unwrap());
        assert_eq!(b.stages as u64, case["staged"].as_u64().unwrap());
        let gems: Vec<_> = b.gems.into_iter().map(|g| (g.skill, g.supports)).collect();
        let want: Vec<(String, Vec<String>)> = serde_json::from_value(case["gems"].clone()).unwrap();
        assert_eq!(gems, want);
    }
    if record {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.json"), golden.to_string()).unwrap();
    }
}
