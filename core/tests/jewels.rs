//! Which jewel goes in which socket, when a step says so, and where the socket is.

use autobuild_core::build::Build;
use autobuild_core::data::{GameData, NodeKind};
use autobuild_core::jewels::{Says, key, matching};
use autobuild_core::log::Event;
use autobuild_core::pob::{read_export, read_import};
use autobuild_core::tracker::{Saved, Section, Step, Tracker};
use std::collections::{HashMap, HashSet, VecDeque};

/// The way from the Witch's start to the nearest jewel socket, which comes last, and another socket that is not on it.
fn way() -> (Vec<u32>, u32) {
    let data = GameData::get();
    let start = data.class("Witch").unwrap().start;
    let (mut from, mut queue, mut found) = (HashMap::from([(start, start)]), VecDeque::from([start]), vec![]);
    while let Some(i) = queue.pop_front() {
        if data.node(i).unwrap().kind == NodeKind::Jewel {
            found.push(i);
        }
        for &j in data.links(i).iter().filter(|j| !data.is_start(**j)) {
            from.entry(j).or_insert_with(|| {
                queue.push_back(j);
                i
            });
        }
    }
    let mut way = vec![found[0]];
    while *way.last().unwrap() != start {
        way.push(from[way.last().unwrap()]);
    }
    way.reverse();
    assert!(!way.contains(&found[1]));
    (way, found[1])
}
fn list(ids: &[u32]) -> String {
    ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}
const RUBY: &str = "Rarity: RARE\nGhoul Eye\nRuby\nItem Level: 34\nImplicits: 0\n12% increased Armour\n{range:0.5}(8-12)% increased Fire Damage";
const HEART: &str = "Rarity: UNIQUE\nHeart of the Well\nDiamond\nLimited to: 1\nImplicits: 0\n12% increased Cold Damage";
/// A Witch with these trees and sockets, of which the last is in use.
fn xml(level: u8, trees: &[(&[u32], &str)]) -> String {
    let specs: String = trees.iter().map(|(n, s)| format!(r#"<Spec nodes="{}"><Sockets>{s}</Sockets></Spec>"#, list(n))).collect();
    format!(
        r#"<PathOfBuilding2><Build level="{level}" className="Witch"/><Tree activeSpec="{}">{specs}</Tree><Skills><SkillSet id="1"><Skill><Gem nameSpec="Spark"/></Skill></SkillSet></Skills>
        <Items activeItemSet="1"><Item id="1">{RUBY}</Item><Item id="2">{HEART}</Item><ItemSet id="1"/></Items></PathOfBuilding2>"#,
        trees.len()
    )
}
fn socket(node: u32, item: u8) -> String {
    format!(r#"<Socket nodeId="{node}" itemId="{item}"/>"#)
}
fn build(xml: &str) -> Build {
    Build { id: "own-1".into(), ..Build::from_export(read_export(xml).unwrap(), GameData::get()).unwrap() }
}
/// A tracker that follows the build with a character of this level, saved with these passives and sockets.
fn playing(b: Build, level: u8, have: &[u32], sockets: &str) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.add(b);
    t.feed(vec![Event::Level { at: "2026/12/20 10:00:00".into(), name: "Tester".into(), class: "Witch".into(), level }]);
    assert!(t.import(read_import(&xml(level, &[(have, sockets)]), "2026/12/20 11:00:00".into(), None).unwrap()));
    t
}
fn step(t: &Tracker) -> Option<&Step> {
    t.steps.iter().find(|s| s.go == Some(Section::Jewels))
}

#[test]
fn a_build_keeps_the_jewels_of_the_sockets_it_takes() {
    let (way, other) = way();
    let (at, before) = (*way.last().unwrap(), &way[..way.len() - 1]);
    let one = |b: &Build| b.jewels.clone().unwrap().into_iter().map(|(i, j)| (i, j.name, j.base, j.mods)).collect::<Vec<_>>();
    let ruby = (at, "Ghoul Eye".to_owned(), "Ruby".to_owned(), vec!["12% increased Armour".to_owned(), "(8-12)% increased Fire Damage".to_owned()]);
    // The jewel in the socket that the tree does not take is left out.
    assert_eq!(one(&build(&xml(60, &[(&way, &(socket(at, 1) + &socket(other, 2)))]))), std::slice::from_ref(&ruby));
    // An empty socket is filled from another tree of the build.
    let longer: Vec<u32> = way.iter().copied().chain(GameData::get().links(way[0]).iter().copied().filter(|i| !way.contains(i))).collect();
    assert_eq!(one(&build(&xml(60, &[(&way, &socket(at, 1)), (before, ""), (&longer, "")]))), [ruby]);
    assert!(one(&build(&xml(60, &[(&way, "")]))).is_empty());
    // An item number that is not in the file, and one that is no number.
    assert!(one(&build(&xml(60, &[(&way, &format!(r#"{}<Socket nodeId="x" itemId="1"/>"#, socket(at, 9)))]))).is_empty());
}

/// A build can be from anyone. A megabyte of trees that all hold the same long jewel took half a minute to read.
#[test]
fn a_build_with_countless_jewels_is_read_only_so_far() {
    let ids: Vec<u32> = (1..=60).collect();
    let sockets: String = ids.iter().map(|i| socket(*i, 1)).collect();
    let e = read_export(&xml(60, &vec![(&ids[..], &sockets[..]); 100])).unwrap();
    assert_eq!(e.specs.iter().map(|s| s.sockets.len()).sum::<usize>(), 2000);
    assert_eq!((e.specs.len(), e.specs[0].sockets.len(), e.specs[99].sockets.len()), (100, 60, 0));
}

#[test]
fn a_step_names_the_jewel_its_stats_and_the_place() {
    let (way, _) = way();
    let (at, before) = (*way.last().unwrap(), &way[..way.len() - 1]);
    let b = || build(&xml(60, &[(&way, &socket(at, 1))]));

    let t = playing(b(), 25, &way, "");
    let s = step(&t).expect("a step");
    assert_eq!((s.title.as_str(), s.node, s.tick.clone()), ("Put a Ruby in your jewel socket", Some(at), Some(key(at))));
    assert_eq!(s.stats, ["12% increased Armour", "(8-12)% increased Fire Damage"]);
    assert_eq!(s.note, "It was empty in your Path of Building save from December 20.");
    assert_eq!(s.detail, format!("12% increased Armour, (8-12)% increased Fire Damage. {}. {}", s.place, s.note));
    assert!(s.place.contains(" nodes from ") || s.place.starts_with("Right next to "), "{}", s.place);
    assert!(t.next_ids.contains(&at), "it is marked on the map");

    // Ticked, or filled in the save.
    let mut t = t;
    t.tick(&key(at), Some(true));
    assert!(step(&t).is_none());
    let t = playing(b(), 25, &way, &socket(at, 2));
    assert!(step(&t).is_none());
    let s = t.socket_at(at).unwrap();
    assert!(s.filled && s.taken && s.says == Says::Build && s.mine.unwrap().name == "Heart of the Well");
    assert_eq!(matching(s.wish.unwrap(), s.mine.unwrap()), 0);

    // Before the socket is there, the jewel is one to keep.
    let t = playing(b(), 25, before, "");
    let s = step(&t).expect("a step");
    assert_eq!((s.title.as_str(), s.tick.clone(), s.node), ("Keep a Ruby for a jewel socket", None, Some(at)));
    assert!(s.note.starts_with("The socket is planned for level "), "{}", s.note);
    assert!(!t.next_ids.contains(&at) || t.next_path.contains(&at));
    // None drop this early.
    assert!(step(&playing(b(), 15, &way, "")).is_none());

    // A unique goes by its name.
    let t = playing(build(&xml(60, &[(&way, &socket(at, 2))])), 25, &way, "");
    let s = step(&t).unwrap();
    assert_eq!(s.title, "Put Heart of the Well in your jewel socket");
    assert!(s.special && s.note.contains("Until you have it, any jewel"), "{}", s.note);
}

#[test]
fn a_tree_from_the_log_alone_does_not_claim_that_the_socket_was_empty() {
    let (way, _) = way();
    let (at, data) = (*way.last().unwrap(), GameData::get());
    let mut t = Tracker::new(Saved::default());
    t.add(build(&xml(60, &[(&way, &socket(at, 1))])));
    let stamp = |m: usize| format!("2026/12/20 {:02}:{:02}:00", 10 + m / 60, m % 60);
    let mut events: Vec<_> = (2..=30u8).map(|level| Event::Level { at: stamp(level.into()), name: "Tester".into(), class: "Witch".into(), level }).collect();
    events.extend(way[1..].iter().enumerate().map(|(k, i)| Event::Take { at: stamp(40 + k), key: data.node(*i).unwrap().key.clone() }));
    t.feed(events);
    let s = step(&t).expect("a step");
    assert_eq!((s.title.as_str(), s.note.as_str()), ("Put a Ruby in your jewel socket", ""));
}

#[test]
fn the_sample_asks_for_the_jewel_its_guide_names() {
    let mut t = Tracker::new(Saved::default());
    let all = t.sockets();
    assert_eq!(all.len(), 2);
    assert!(all.windows(2).all(|w| w[0].level <= w[1].level) && all.iter().all(|s| s.says == Says::Build && !s.taken));
    let w = all[0].wish.unwrap();
    assert_eq!(w.base, "Emerald");
    assert_eq!(w.mods, ["(8-12)% increased Impale Magnitude", "(12-18)% increased Critical Damage Bonus"]);
    // Every stat of the guide's search is one that this jewel can have.
    let guide = t.build().items.iter().find(|i| i.slot == "Jewels").unwrap().search.as_ref().unwrap();
    assert_eq!(guide.stats.len(), w.mods.len());
    // Someone else's build that is made from it has no such guide.
    t.add(Build { id: "own-1".into(), guide: None, ..Build::sample() });
    assert!(t.sockets().iter().all(|s| s.says == Says::Unread));
}

#[test]
fn a_build_without_jewels_gets_a_suggestion_that_says_so() {
    let (data, start) = (GameData::get(), GameData::get().class("Shadow").unwrap().start);
    let route: Vec<u32> = std::iter::once(start).chain(Build::sample().route.into_keys()).collect();
    let xml = xml(90, &[(&route, "")]).replace("Witch", "Shadow");
    let mut t = Tracker::new(Saved::default());
    t.add(build(&xml));
    let all = t.sockets();
    assert!(!all.is_empty() && all.iter().all(|s| s.says == Says::Nothing));
    // What most of these passives raise, at most two prefixes and two suffixes.
    let w = all[0].wish.unwrap();
    assert_eq!(w.base, "Emerald");
    assert!((2..=4).contains(&w.mods.len()) && w.mods.iter().any(|m| m == "(8-12)% increased Attack Damage"), "{:?}", w.mods);
    let at = all.iter().map(|s| s.node).collect::<Vec<_>>();
    t.feed(vec![Event::Level { at: "2026/12/20 10:00:00".into(), name: "Tester".into(), class: "Shadow".into(), level: 90 }]);
    assert!(t.import(read_import(&xml, "2026/12/20 11:00:00".into(), None).unwrap()));
    let s = step(&t).expect("a step");
    assert!(s.note.contains("a suggestion from its passives") && s.note.contains(if at.len() == 2 { "1 more socket is empty" } else { "more" }), "{}", s.note);
    assert!(data.node(s.node.unwrap()).is_some());

    // A tree that raises nothing a jewel can have gets no step made up for it.
    let (way, _) = way();
    let t = playing(build(&self::xml(60, &[(&way[..2], "")])), 25, &way[..2], "");
    assert!(step(&t).is_none());
}

#[test]
fn builds_and_saves_from_before_get_their_jewels() {
    let (way, _) = way();
    let at = *way.last().unwrap();
    let url = Some("https://pobb.in/abcdefgh".to_owned());
    let new = Build { url: url.clone(), ..build(&xml(60, &[(&way, &socket(at, 1))])) };
    let old = Build { jewels: None, ..new.clone() };
    // What an earlier version wrote has no such field, and is read.
    let text = serde_json::to_string(&old).unwrap();
    assert!(!text.contains("jewels\":{") && serde_json::from_str::<Build>(&text).unwrap().jewels.is_none());

    let mut t = playing(old.clone(), 25, &way, "");
    assert_eq!(t.socket_at(at).unwrap().says, Says::Unread);
    assert_eq!(t.without_jewels(), ["own-1"]);
    assert!(t.add_sets(std::slice::from_ref(&new)) && !t.add_sets(std::slice::from_ref(&new)));
    assert_eq!(step(&t).unwrap().title, "Put a Ruby in your jewel socket");

    let mut t = playing(old, 25, &way, "");
    t.add_jewels("own-1", new.jewels.clone().unwrap());
    assert_eq!(step(&t).unwrap().title, "Put a Ruby in your jewel socket");
    assert!(t.without_jewels().is_empty());

    // The same save is read again when the earlier version left the jewels out.
    let mut t = Tracker::new(Saved::default());
    t.add(new);
    let save = read_import(&xml(25, &[(&way, &socket(at, 2))]), "2026/12/20 11:00:00".into(), None).unwrap();
    let mut before = save.clone();
    before.jewels = None;
    assert!(t.import(before) && t.import(save.clone()) && !t.import(save));
    assert!(t.socket_at(at).unwrap().filled);
}

#[test]
fn every_socket_of_the_tree_has_a_place() {
    let (data, t) = (GameData::get(), Tracker::new(Saved::default()));
    let all: Vec<u32> = data.nodes.iter().filter(|n| n.kind == NodeKind::Jewel).map(|n| n.id).collect();
    assert!(all.len() > 50);
    let without: HashSet<u32> = all.into_iter().filter(|i| t.socket_place(*i).is_empty()).collect();
    assert!(without.is_empty(), "{without:?}");
}
