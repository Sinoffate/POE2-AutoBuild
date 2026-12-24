//! The search over the whole app: what it finds, in which order, and what it forgives.

use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::search::{Entry, Goal, Index};
use autobuild_core::tracker::Tracker;

const PAGES: [(&str, &str); 3] = [("Gems", ""), ("Gear", "items flasks"), ("Settings", "backup overlay")];

fn popular(name: &str) -> Build {
    Build { id: format!("https://pobb.in/{name}"), name: name.into(), guide: None, ..Build::sample() }
}
fn index() -> Index {
    Index::new(&Tracker::new(Default::default()), &PAGES, &[popular("Frost Monk by Someone")])
}
fn first(i: &Index, text: &str) -> Goal {
    i.find(text, 12).first().unwrap_or_else(|| panic!("nothing for {text}")).goal.clone()
}
fn names<'a>(found: &[&'a Entry]) -> Vec<&'a str> {
    found.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn each_kind_is_found_by_its_name() {
    let i = index();
    assert_eq!(first(&i, "settings"), Goal::Page("Settings"));
    assert_eq!(first(&i, "ice nova"), Goal::Gem("Ice Nova".into()));
    assert_eq!(first(&i, "headhunter"), Goal::Unique { name: "Headhunter".into(), base: "Heavy Belt".into() });
    assert_eq!(first(&i, "the red vale"), Goal::Zone("G1_5".into()));
    assert_eq!(first(&i, "frost monk"), Goal::Build("https://pobb.in/Frost Monk by Someone".into()));
    let Goal::Node(id) = first(&i, "chaos inoculation") else { panic!() };
    assert_eq!(GameData::get().node(id).unwrap().name, "Chaos Inoculation");
    let Goal::Ascendancy(id) = first(&i, "gathering winds") else { panic!() };
    assert_eq!(GameData::get().ascendancy_node(id).unwrap().ascendancy, "Deadeye");
}

#[test]
fn small_typing_mistakes_are_forgiven() {
    let i = index();
    // A letter left out, one too many, a wrong one, two swapped, and a missing space.
    for text in ["headhuntr", "headhunnter", "haedhunter", "headhumter", "HEAD HUNTER", "headhunt"] {
        assert_eq!(names(&i.find(text, 3))[0], "Headhunter", "{text}");
    }
    assert_eq!(names(&i.find("icenova", 3))[0], "Ice Nova");
    assert_eq!(first(&i, "setings"), Goal::Page("Settings"));
    // Without the marks that few people type.
    assert_eq!(names(&i.find("xophs blood", 3))[0], "Xoph's Blood");
    assert_eq!(names(&i.find("xoph’s blood", 3))[0], "Xoph's Blood");
}

#[test]
fn a_short_word_has_to_be_right() {
    let i = index();
    assert!(i.find("arc", 50).iter().all(|e| !e.name.eq_ignore_ascii_case("ark")));
    assert!(names(&i.find("arc", 50)).contains(&"Arc"));
    assert!(i.find("xqz", 50).is_empty());
}

#[test]
fn nothing_matches_nonsense_or_no_text() {
    let i = index();
    for text in ["", "  ", "'", "!!", "qwrtzpsdfg", "ice qwrtzp"] {
        assert!(i.find(text, 12).is_empty(), "{text}: {:?}", names(&i.find(text, 12)));
    }
    assert!(i.find(&"ice nova ".repeat(5000), 12).len() <= 12);
}

#[test]
fn what_the_build_uses_comes_first() {
    let t = Tracker::new(Default::default());
    let i = Index::new(&t, &PAGES, &[]);
    // Every skill and unique of the build is above everything else that has a word like it.
    for r in t.gem_rows() {
        let word = r.skill.split(' ').next().unwrap();
        let found = i.find(word, 50);
        let mine: Vec<bool> = found.iter().filter(|e| e.name.to_lowercase().starts_with(&word.to_lowercase())).map(|e| e.mine).collect();
        assert!(mine[0] && mine.is_sorted_by(|a, b| a >= b), "{word}: {:?}", names(&found));
    }
    // A passive that is in many places leads to one on the route.
    let on_route = |id| t.build().route.contains_key(&id);
    let name = t.data.nodes.iter().find(|n| on_route(n.id) && t.data.nodes.iter().any(|m| m.name == n.name && !on_route(m.id))).unwrap().name.clone();
    let hit = i.find(&name, 50).into_iter().find(|e| e.name == name && matches!(e.goal, Goal::Node(_))).unwrap();
    let Goal::Node(id) = hit.goal else { panic!() };
    assert!(on_route(id) && hit.mine && hit.places > 1);
}

#[test]
fn versions_and_copies_are_listed_once() {
    let i = index();
    let chain: Vec<_> = i.find("chain", 200).into_iter().filter(|e| e.name == "Chain").collect();
    assert_eq!(chain.len(), 1);
    // The highest one, because its text names the others too.
    assert_eq!(chain[0].goal, Goal::Gem("Chain III".into()));
    assert!(i.find("chain iii", 200).iter().any(|e| e.name == "Chain"));
    assert_eq!(i.find("attribute", 200).iter().filter(|e| e.name == "Attribute").count(), 1);
    assert_eq!(i.find("ngakanu", 50).iter().filter(|e| e.name == "Ngakanu").count(), 1);
    // World maps are no zones.
    assert!(!names(&i.find("act 3", 50)).contains(&"Act 3"));
    // A popular build that the player already has.
    let mut t = Tracker::new(Default::default());
    t.add(popular("Frost Monk"));
    assert_eq!(Index::new(&t, &PAGES, &[popular("Frost Monk")]).find("frost monk", 50).iter().filter(|e| e.name == "Frost Monk").count(), 1);
}

#[test]
fn other_words_for_a_thing_find_it_after_names() {
    let i = index();
    assert_eq!(first(&i, "overlay"), Goal::Page("Settings"));
    let boss = &autobuild_core::bosses::Bosses::get().bosses[0];
    assert!(i.find(&boss.name, 12).iter().any(|e| e.goal == Goal::Zone(boss.area.clone())), "{}", boss.name);
}

/// A passive, an item or a monster has these, so nobody should look for a gem.
#[test]
fn a_skill_without_a_gem_says_so() {
    let i = index();
    for (find, name, kind) in [("herald of chayula", "Herald of Chayula", "Skill, not a gem"), ("spectre", "Spectre", "Skill, not a gem"), ("spark", "Spark", "Skill gem")] {
        assert!(i.find(find, 9).iter().any(|e| e.name == name && e.kind == kind), "{find}");
    }
    assert!(i.find("spectre", 9).iter().all(|e| !e.name.contains('{')));
}

#[test]
fn everything_in_the_data_can_be_found() {
    let i = index();
    let data = GameData::get();
    let has = |name: &str| i.find(name, 5).iter().any(|e| name.starts_with(&e.name));
    let step = |n: usize| (n / 60).max(1);
    // They come in another order each time. Those that the game fills in a monster's name for are all looked at.
    let (monsters, mut gems): (Vec<_>, Vec<_>) = data.gems().map(|g| g.name.as_str()).partition(|n| n.ends_with(": {0}"));
    gems.sort_unstable();
    assert!(!monsters.is_empty());
    for name in gems.iter().step_by(step(gems.len())).chain(&monsters) {
        assert!(has(name.trim_end_matches(": {0}")), "{name}");
    }
    let uniques: Vec<_> = autobuild_core::tips::uniques().collect();
    assert!(uniques.len() > 450, "{}", uniques.len());
    for (name, base) in &uniques {
        assert_eq!(autobuild_core::tips::unique(name, base).unwrap().base, *base, "{name}");
    }
    for (name, _) in uniques.iter().step_by(step(uniques.len())) {
        assert!(has(name), "{name}");
    }
}

/// For docs/SPEED.md: `cargo test --release -p autobuild-core --test search speed -- --ignored --nocapture`
#[test]
#[ignore = "only measures"]
fn speed() {
    use std::time::Instant;
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let t = Tracker::new(Default::default());
    let builds: Vec<Build> = (0..100).map(|n| popular(&format!("Build {n}"))).collect();
    for round in 0..3 {
        let at = Instant::now();
        let i = Index::new(&t, &PAGES, &builds);
        println!("Open {round}: {:.2} ms", ms(at));
        for text in ["i", "ice", "ice nova", "headhuntr", "increased lightning damage", "qwrtzpsdfg"] {
            let mut times: Vec<f64> = (0..50).map(|_| (Instant::now(), i.find(text, 12).len()).0).map(ms).collect();
            times.sort_by(f64::total_cmp);
            println!("  {text}: middle {:.2} ms, slowest {:.2} ms", times[25], times[49]);
        }
    }
}
