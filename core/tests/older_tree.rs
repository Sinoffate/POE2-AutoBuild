//! Builds and characters that were saved with an older passive tree and gem list still work when a patch takes some of it away.

use autobuild_core::build::Build;
use autobuild_core::data::{GameData, NodeKind};
use autobuild_core::log::{Event, Log};
use autobuild_core::planner;
use autobuild_core::pob::{Export, Import, Spec};
use autobuild_core::tracker::{Saved, Tracker};
use serde_json::Value;
use std::collections::HashSet;

/// The app's own data without these nodes, everything that joins them, and these gems.
fn without(nodes: &HashSet<u32>, gems: &[&str]) -> &'static GameData {
    let read = |t: &str| serde_json::from_str::<Vec<Value>>(t).unwrap();
    let (mut tree, mut list) = (read(include_str!("../data/tree.json")), read(include_str!("../data/gems.json")));
    let gone = |v: &Value| v.as_f64().is_some_and(|i| nodes.contains(&(i as u32)));
    tree.retain(|r| match r["kind"].as_str().unwrap() {
        "n" | "a" => !gone(&r["id"]),
        "e" => !gone(&r["e"][0]) && !gone(&r["e"][1]),
        _ => true,
    });
    for r in tree.iter_mut().filter(|r| r["kind"] == "a") {
        r["c"].as_array_mut().unwrap().retain(|c| !gone(c));
    }
    list.retain(|g| !gems.contains(&g["n"].as_str().unwrap()));
    let text = |v: Vec<Value>| serde_json::to_string(&v).unwrap();
    Box::leak(Box::new(GameData::read(&text(tree), &text(list))))
}
/// Follows the sample build as if it were a person's own, with a character that has some of it.
fn saved() -> Saved {
    let b = Build { id: "own".into(), guide: None, ..Build::sample() };
    let mut route: Vec<_> = b.route.iter().map(|(i, r)| (r.1, *i)).collect();
    route.sort_unstable();
    let have = route.iter().take(20).map(|r| r.1).chain(b.ascendancy_nodes.first().copied()).collect();
    let i = Import { at: "2026/12/20 09:00:00".into(), level: 21, class: b.class.clone(), have, ..Default::default() };
    let mut s = Saved::default();
    s.build.clone_from(&b.id);
    s.imports.insert(b.class.clone(), i);
    s.builds.push(b);
    s
}
fn build() -> Build {
    Tracker::new(saved()).build().clone()
}
/// The route in the order it is taken, or only its named nodes.
fn route(named: bool) -> Vec<u32> {
    let mut r: Vec<_> = build().route.into_iter().map(|(i, (_, level))| (level, i)).filter(|(_, i)| !named || GameData::get().node(*i).unwrap().kind != NodeKind::Small).collect();
    r.sort_unstable();
    r.into_iter().map(|(_, i)| i).collect()
}

/// Follows the saved build with this data at many levels, with and without a character, and looks at everything it says.
fn follow(data: &'static GameData, gone: &HashSet<u32>) {
    let before = serde_json::to_value(saved()).unwrap();
    let class = build().class;
    let line = |level| Event::Level { at: format!("2026/12/20 10:{level:02}:00"), name: "Tester".into(), class: class.clone(), level };
    let mut log = Log::default();
    log.push(line(2));
    for (n, id) in route(false).into_iter().take(12).enumerate() {
        log.push(Event::Take { at: format!("2026/12/20 11:{n:02}:00"), key: GameData::get().node(id).unwrap().key.clone() });
    }
    let mut alone = saved();
    alone.imports.clear();
    for (saved, log) in [(saved(), Log::default()), (saved(), log.clone()), (alone.clone(), log), (alone, Log::default())] {
        let mut t = Tracker::with(data, saved, log);
        assert_eq!(t.build().gone, gone.len());
        for level in [None, Some(1), Some(20), Some(50), Some(100)] {
            t.browse = level;
            t.refresh();
            let named = t.steps.iter().flat_map(|s| s.ids.iter().chain(&s.node)).chain(&t.next_path).chain(&t.next_ids).chain(t.build().route.keys());
            assert!(named.clone().all(|i| data.node(*i).is_some()), "{level:?}: {:?}", t.steps);
            assert!(t.me.as_ref().is_none_or(|m| m.have.is_disjoint(gone)));
        }
        planner::plan(t.build(), data);
    }
    let mut t = Tracker::with(data, saved(), Log::default());
    t.pick("sample");
    t.pick(before["build"].as_str().unwrap());
    let mut after = serde_json::to_value(&t.saved).unwrap();
    after["picked_for"] = before["picked_for"].clone();
    assert_eq!(after, before, "what was saved stays as it was");
}

#[test]
fn a_build_works_without_nodes_that_left_the_tree() {
    let (all, named) = (route(false), route(true));
    let some = |n: usize| all.iter().copied().step_by(n).collect::<Vec<_>>();
    let mut with_ascendancy = named.clone();
    with_ascendancy.extend(&build().ascendancy_nodes);
    for gone in [vec![], vec![all[0]], vec![*named.last().unwrap()], some(2), some(7), with_ascendancy, all.clone()] {
        let gone: HashSet<u32> = gone.into_iter().collect();
        follow(without(&gone, &[]), &gone);
    }
}

#[test]
fn a_gem_that_is_gone_is_not_a_step() {
    let b = build();
    let gone: Vec<&str> = b.gems.iter().flat_map(|g| std::iter::once(&g.skill).chain(&g.supports)).map(String::as_str).collect();
    let data = without(&HashSet::new(), &gone);
    follow(data, &HashSet::new());
    let mut t = Tracker::with(data, saved(), Log::default());
    t.saved.imports.values_mut().for_each(|i| i.gems.clear());
    t.refresh();
    assert!(t.next_gem.is_none(), "{:?}", t.next_gem);
}

#[test]
fn the_sample_build_is_made_for_the_present_tree() {
    let b = Build::sample();
    assert_eq!(b.fitted(GameData::get()).gone, 0);
}

/// Patch 1.0.1 joined Shaper of Winter (18849) with Shaper of Storms (39640) and moved Chill Duration (29398) behind it.
#[test]
fn a_build_added_from_before_a_patch_says_what_is_missing() {
    let data = GameData::get();
    let nodes = route(false).into_iter().chain([data.ascendancy_start("Stormweaver").unwrap(), 29398, 18849, 18849]).collect();
    let spec = Spec { nodes, ..Default::default() };
    let class = Build::sample().class;
    let b = Build::from_export(Export { class: class.clone(), ascendancy: "Stormweaver".into(), specs: vec![spec], ..Default::default() }, data).unwrap();
    assert!(!b.ascendancy_nodes.contains(&18849) && (b.lost, b.gone) == (1, 1));
    // Also after a restart, when the node is nowhere in what was saved.
    let mut saved = Saved::default();
    saved.build = "own".into();
    saved.builds.push(Build { id: "own".into(), ..b });
    let again: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    let mut t = Tracker::with(data, again, Log::default());
    assert_eq!(t.build().gone, 1);
    t.browse = Some(30);
    t.refresh();
    assert!(!t.next_path.is_empty() && t.next_path.iter().all(|i| data.node(*i).is_some()), "there is still a way to go");
    assert!(!serde_json::to_string(&Build::sample()).unwrap().contains("lost"));
}
