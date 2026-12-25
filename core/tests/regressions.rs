//! Guards what already works, so that a later change cannot quietly take it away.
//! Each test plays a made-up character or reads a made-up file and checks what the person would see.

use autobuild_core::build::{Build, Set};
use autobuild_core::data::{GameData, GemKind, NodeKind};
use autobuild_core::log::{Event, parse};
use autobuild_core::pob::{self, Export, Import, Spec, Weapon, read_weapon};
use autobuild_core::sources::Found;
use autobuild_core::tracker::{Saved, Section, Step, Tracker, gem_key};
use std::collections::{HashMap, HashSet};

fn at(minute: u32) -> String {
    format!("2026/12/{:02} {:02}:{:02}:00", 1 + minute / 1440, minute / 60 % 24, minute % 60)
}
fn level(m: u32, name: &str, class: &str, level: u8) -> Event {
    Event::Level { at: at(m), name: name.into(), class: class.into(), level }
}
fn key(id: u32) -> String {
    GameData::get().node(id).unwrap().key.clone()
}
fn take(m: u32, id: u32) -> Event {
    Event::Take { at: at(m), key: key(id) }
}
fn live() -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t
}
/// Levels a character along the sample build, spending every point where the app says.
fn playing(to: u8) -> Tracker {
    let mut t = live();
    for l in 2..=to {
        t.feed(vec![level(l as u32 * 10, "Tester", "Shadow", l)]);
        let next = t.next_path[0];
        t.feed(vec![take(l as u32 * 10 + 1, next)]);
    }
    t
}
fn step<'a>(t: &'a Tracker, title: &str) -> Option<&'a Step> {
    t.steps.iter().find(|s| s.title.contains(title))
}
/// The `n` nodes closest to a class's start.
fn nearest(class: &str, n: usize) -> Vec<u32> {
    let data = GameData::get();
    let mut nodes = vec![data.class(class).unwrap().start];
    let mut i = 0;
    while nodes.len() <= n {
        for j in data.links(nodes[i]) {
            if !nodes.contains(j) && !data.is_start(*j) {
                nodes.push(*j);
            }
        }
        i += 1;
    }
    nodes[1..=n].to_vec()
}
fn import(class: &str, minute: u32, level: u8, have: Vec<u32>) -> Import {
    Import { at: at(minute), level, class: class.into(), have, ..Default::default() }
}

// ---- the next passive node ----

/// Doing what the app says, one point at a time, must finish the tree and never lead to a node that cannot be taken.
fn follow_to_the_end(mut t: Tracker, class: &str) {
    let (data, build) = (t.data, t.build().clone());
    let mut have = HashSet::from([build.start(data)]);
    for m in 0..build.route.len() as u32 {
        t.feed(vec![level(m * 2, "Tester", class, (m + 2).min(100) as u8)]);
        let next = *t.next_path.first().unwrap_or_else(|| panic!("{class}: no next node after {m} points"));
        assert!(build.route.contains_key(&next), "{class}: {next} is not in the build");
        assert!(data.links(next).iter().any(|i| have.contains(i)), "{class}: {next} does not touch the tree after {m} points");
        assert!(have.insert(next), "{class}: {next} is already taken");
        assert_eq!(t.feed(vec![take(m * 2 + 1, next)]), Some(next));
        assert!(t.guessed.is_empty(), "{class}: the log had every point");
    }
    assert!(t.next_path.is_empty(), "{class}: {:?}", t.next_path);
}

#[test]
fn following_the_sample_finishes_its_tree() {
    follow_to_the_end(live(), "Shadow");
}

#[test]
fn following_a_build_of_any_class_finishes_its_tree() {
    for c in &GameData::get().classes {
        let spec = Spec { nodes: nearest(&c.name, 40), ..Default::default() };
        let mut b = Build::from_export(Export { class: c.name.clone(), specs: vec![spec], ..Default::default() }, GameData::get()).unwrap();
        b.id = "own".into();
        let mut t = live();
        t.add(b);
        follow_to_the_end(t, &c.name);
    }
}

#[test]
fn the_first_step_names_every_node_on_the_way() {
    let mut t = playing(9);
    t.feed(vec![level(200, "Tester", "Shadow", 14)]);
    let s = &t.steps[0];
    let names: Vec<_> = s.ids.iter().map(|i| t.node_name(t.data.node(*i).unwrap())).collect();
    assert_eq!((&s.path, s.node), (&names, s.ids.first().copied()));
    let (last, way) = s.ids.split_last().unwrap();
    assert_ne!(t.data.node(*last).unwrap().kind, NodeKind::Small, "it leads to a named node");
    assert!(way.iter().all(|i| t.data.node(*i).unwrap().kind == NodeKind::Small));
}

#[test]
fn a_small_node_says_where_it_is() {
    let t = playing(2);
    let small = |i: &u32| t.data.node(*i).unwrap().kind == NodeKind::Small;
    assert!(small(&t.next_path[0]));
    let s = t.steps.iter().find(|s| s.ids == t.next_path).unwrap();
    assert!(s.place.starts_with("Small node, ") && s.place.contains(" from "), "{}", s.place);
    assert!(s.detail.starts_with(&s.place));
}

#[test]
fn an_attribute_node_says_which_attribute() {
    let t = playing(2);
    let s = t.steps.iter().find(|s| s.ids == t.next_path).unwrap();
    assert_eq!(s.title, "Take an Attribute node (Dexterity or Intelligence)");
}

#[test]
fn a_refunded_node_is_asked_for_again() {
    let mut t = playing(12);
    let (last, free) = (t.last_taken().unwrap(), t.me.as_ref().unwrap().free.unwrap());
    t.feed(vec![Event::Drop { at: at(200), key: key(last) }]);
    assert!(!t.got(last));
    assert_eq!(t.me.as_ref().unwrap().free, Some(free + 1));
    assert_eq!(t.next_path[0], last);
}

#[test]
fn points_from_quests_count_as_unspent() {
    let mut t = playing(12);
    assert_eq!(t.me.as_ref().unwrap().free, Some(0));
    t.feed(vec![Event::Gain { at: at(200), text: "2 Passive Skill Points".into() }]);
    assert_eq!(t.me.as_ref().unwrap().free, Some(2));
    t.feed(vec![Event::Gain { at: at(201), text: "a Passive Skill Point".into() }]);
    assert_eq!(t.me.as_ref().unwrap().free, Some(3));
}

#[test]
fn nodes_off_the_route_are_named_for_a_refund() {
    let mut t = playing(12);
    let mut off = vec![];
    // Walk away from the tree, over nodes the build does not use.
    while off.len() < 3 {
        let me = &t.me.as_ref().unwrap().have;
        let next = me.iter().flat_map(|i| t.data.links(*i)).copied().filter(|j| !me.contains(j) && !t.build().route.contains_key(j) && !t.data.is_start(*j)).min().unwrap();
        off.push(next);
        t.feed(vec![take(200 + off.len() as u32, next)]);
        assert_eq!(step(&t, "off the route").is_some(), off.len() > 2);
    }
    assert!(step(&t, "Refund 3 points").is_some());
    assert!(off.contains(&step(&t, "off the route").unwrap().node.unwrap()));
}

#[test]
fn points_the_log_missed_are_worked_out() {
    let full = playing(20);
    let route: Vec<u32> = full.characters.get("Tester").unwrap().points.iter().map(|p| full.data.by_key(&p.1).unwrap()).collect();
    let mut t = live();
    let mut events = vec![level(1, "Tester", "Shadow", 20)];
    // The log starts after the first ten points were spent.
    events.extend(route[10..].iter().map(|i| take(2, *i)));
    t.feed(events);
    assert!(!t.guessed.is_empty());
    assert!(t.guessed.iter().all(|i| t.build().route.contains_key(i)), "the gap is filled along the build");
    assert_eq!(t.me.as_ref().unwrap().free, None, "a guess is not used to count points");
    let s = t.steps.iter().find(|s| s.maybe_owned).unwrap().clone();
    assert!(s.detail.contains("press Have it"));
    t.tick(s.tick.as_ref().unwrap(), Some(true));
    assert!(t.got(s.ids[0]) && !t.next_ids.contains(&s.ids[0]));
}

#[test]
fn a_new_character_starts_at_the_first_node() {
    let mut t = live();
    t.feed(vec![level(10, "Tester", "Shadow", 2)]);
    let first = *t.build().route.iter().min_by_key(|r| r.1.1).unwrap().0;
    assert_eq!((t.next_path[0], t.me.as_ref().unwrap().free), (first, Some(1)));
    assert!(t.steps[0].title.starts_with("Take ") && t.steps[0].ids[0] == first, "{:?}", t.steps[0]);
    assert!(!t.got(first), "the map does not show it as taken");
}

#[test]
fn a_character_first_seen_later_is_asked_to_save() {
    let mut t = live();
    t.feed(vec![level(10, "Tester", "Shadow", 9)]);
    assert!(!t.own() && t.me.as_ref().unwrap().free.is_none());
    assert!(step(&t, "Head for").unwrap().detail.contains("Save it in Path of Building"));
}

/// Everything the build takes up to a level, with this many weapon set points from quests.
fn planned(to: u8, points: u32) -> Tracker {
    let mut t = live();
    let mut route: Vec<_> = t.build().route.iter().filter(|r| r.1.1 <= to).map(|(i, r)| (r.1, *i)).collect();
    route.sort();
    let mut events: Vec<_> = (2..=to).map(|l| level(l as u32, "Tester", "Shadow", l)).collect();
    events.extend((0..points / 2).map(|_| Event::Gain { at: at(150), text: "2 Weapon Set Passive Skill Points".into() }));
    events.extend(route.iter().map(|r| take(200, r.1)));
    t.feed(events);
    t
}

#[test]
fn a_point_pays_for_a_node_in_each_weapon_set() {
    let t = planned(33, 8);
    let count = |s: Set| t.build().route.iter().filter(|(i, r)| r.0 == s && t.got(**i)).count() as i32;
    let (shared, one, two) = (count(Set::Shared), count(Set::One), count(Set::Two));
    assert!(one > 0 && two > 0 && one != two);
    assert_eq!(t.me.as_ref().unwrap().free, Some(32 + 8 - shared - one.max(two)));
}

#[test]
fn unspent_points_are_not_guessed() {
    // More weapon set nodes than the points the log has seen, so a reward is missing.
    assert_eq!(planned(33, 2).me.unwrap().free, None);
    // Off the route, a node could be in either weapon set or in both.
    let mut t = planned(33, 8);
    let have = t.me.as_ref().unwrap().have.clone();
    let off = have.iter().flat_map(|i| t.data.links(*i)).copied().find(|j| !have.contains(j) && !t.build().route.contains_key(j) && !t.data.is_start(*j)).unwrap();
    t.feed(vec![take(300, off)]);
    assert_eq!(t.me.unwrap().free, None);
}

// ---- gems ----

#[test]
fn a_gem_step_never_asks_for_a_gem_above_the_level() {
    // The character level each tier of skill gem needs, and the area level each tier of support drops at.
    let skill = [1, 3, 6, 10, 14, 18, 22, 26, 31, 36, 41, 46, 52, 58, 64, 66, 72, 78, 84, 90];
    let support = [1, 16, 33, 45, 55];
    let mut t = live();
    let mut asked = HashSet::new();
    for l in 1..=100 {
        t.browse = Some(l);
        t.feed(vec![level(l as u32, "Tester", "Shadow", l)]);
        while let Some((gem, sup)) = t.next_gem.clone() {
            let s = t.steps.iter().find(|s| s.tick == Some(gem_key(&gem, sup.as_deref()))).unwrap().clone();
            let needs = if s.detail.contains("Uncut") {
                let tier: usize = s.detail.split_once("(Level ").unwrap().1.split_once(')').unwrap().0.parse().unwrap();
                if sup.is_some() { support[tier - 1] } else { skill[tier - 1] }
            } else {
                assert!(s.detail.contains("lineage support"), "{s:?}");
                0
            };
            assert!(needs <= l, "level {l}: {s:?}");
            assert!(asked.insert((gem, sup)), "asked twice: {s:?}");
            t.tick(s.tick.as_ref().unwrap(), Some(true));
        }
    }
    let b = t.build();
    let optional = &b.guide.as_ref().unwrap().optional_supports;
    for g in &b.gems {
        assert!(asked.contains(&(g.skill.clone(), None)), "{} was never asked for", g.skill);
        for s in g.supports.iter().filter(|s| !optional.contains(s)) {
            assert!(asked.contains(&(g.skill.clone(), Some(s.clone()))), "{s} was never asked for");
        }
    }
}

#[test]
fn the_uncut_gem_is_named_by_kind_and_level() {
    let d = GameData::get();
    assert_eq!(d.cut_from("Whirling Blades").unwrap(), "Uncut Skill Gem (Level 7) or higher");
    let spirit = d.cut_from("Wind Dancer").unwrap();
    assert!(spirit.starts_with("Uncut Spirit Gem (Level "), "{spirit}");
    assert_eq!(d.cut_from("Chain II"), None);
    let chain = |l| d.version_at("Chain III", l).map(|v| v.name);
    let all: Vec<_> = (1..=100).filter_map(chain).collect();
    assert!(all.is_sorted_by_key(|n| autobuild_core::data::rank(n)), "never a step back");
    assert_eq!(all.last().unwrap(), "Chain III");
    assert_ne!(chain(20), chain(100), "a lower version comes first");
}

#[test]
fn gems_in_an_import_are_not_asked_for() {
    let mut t = playing(22);
    assert_eq!(t.next_gem, Some(("Whirling Blades".into(), None)));
    let mut i = import("Shadow", 300, 22, t.me.as_ref().unwrap().have.iter().copied().collect());
    i.gems = vec![vec!["Whirling Blades".into(), "Ricochet I".into()]];
    t.import(i);
    assert!(t.has_gem("Whirling Blades", None));
    assert!(t.has_gem("Whirling Blades", Some("Ricochet II")), "a lower version counts while levelling");
    assert_eq!(t.next_gem, Some(("Whirling Blades".into(), Some("Brutality II".into()))));
}

#[test]
fn boss_supports_replace_the_normal_ones_only_for_bosses() {
    let mut t = Tracker::new(Saved::default());
    let row = t.build().gems[0].clone();
    assert!(row.supports(false).contains(&"Chain III".into()) && !row.supports(false).contains(&"Impale".into()));
    assert!(row.supports(true).contains(&"Impale".into()) && !row.supports(true).contains(&"Chain III".into()));
    t.browse = Some(90);
    t.feed(vec![level(1, "Tester", "Shadow", 90)]);
    for g in [None, Some("Ricochet II"), Some("Brutality II")] {
        t.tick(&gem_key("Whirling Blades", g), Some(true));
    }
    assert!(step(&t, "Whirling Blades with Chain III").is_some());
    t.boss = true;
    t.refresh();
    assert!(step(&t, "Whirling Blades with Impale").is_some());
}

// ---- other steps ----

#[test]
fn low_resistances_and_weak_weapons_become_steps() {
    let mut t = playing(12);
    let mut i = import("Shadow", 2000, 60, t.me.as_ref().unwrap().have.iter().copied().collect());
    i.stats = HashMap::from([("FireResist".into(), 75.0), ("ColdResist".into(), 20.0), ("LightningResist".into(), -5.0)]);
    t.import(i);
    assert!(step(&t, "resistances").unwrap().detail.contains("Cold 20%, Lightning -5%"));
    let w = |dps| Some(Weapon { class: "Claws".into(), name: format!("Claw {dps}"), physical_dps: dps });
    t.saved.weapons = [w(300), w(130)];
    t.refresh();
    assert_eq!(step(&t, "Replace your weaker weapon").unwrap().detail, "Claw 130 has 130 physical DPS. Look for 220 or more.");
    t.saved.weapons = [w(330), w(320)];
    t.refresh();
    assert!(step(&t, "weapon").is_none());
}

#[test]
fn a_build_without_an_ascendancy_is_for_every_one_of_its_class() {
    let mut b = Build::sample();
    (b.id, b.ascendancy) = ("own".into(), String::new());
    let mut t = live();
    t.feed(vec![level(1, "Tester", "Infiltrator", 28)]);
    t.add(b);
    assert_eq!(t.build().id, "own");
    assert!(step(&t, "This build is for").is_none(), "{:?}", t.steps[0]);
}

#[test]
fn a_build_for_another_ascendancy_says_so() {
    let mut t = playing(12);
    assert!(step(&t, "This build is for").is_none());
    t.feed(vec![level(300, "Tester", "Assassin", 23)]);
    let s = step(&t, "This build is for Infiltrator, and you are playing Assassin").unwrap();
    assert_eq!(s.go, Some(Section::Builds));
}

#[test]
fn rewards_the_log_missed_can_be_checked() {
    let mut t = playing(12);
    t.feed(vec![Event::Area { at: at(200), level: 21, id: "G2_4_1".into(), seed: None }]);
    let act1 = t.data.rewards.iter().filter(|r| r.act() == 1).count();
    assert_eq!(step(&t, "from earlier acts").unwrap().title, format!("Check {act1} rewards from earlier acts"));
    let ids: Vec<_> = t.data.rewards.iter().filter(|r| r.act() == 1).map(|r| r.id.clone()).collect();
    ids.iter().for_each(|i| t.tick(i, Some(true)));
    assert!(step(&t, "from earlier acts").is_none());
}

#[test]
fn the_plan_can_be_read_at_another_level() {
    let mut t = playing(12);
    t.browse = Some(60);
    t.refresh();
    assert!(!t.own());
    assert_eq!(t.level(), 60);
    let planned = t.build().route.iter().filter(|r| r.1.1 <= 60).count();
    assert_eq!(t.build().route.keys().filter(|i| t.got(**i)).count(), planned);
    t.browse = None;
    t.refresh();
    assert!(t.own());
}

// ---- characters ----

#[test]
fn a_party_member_is_never_followed() {
    let mut t = playing(12);
    for l in 13..18 {
        t.feed(vec![level(l as u32 * 10, "Friend", "Witch", l), level(l as u32 * 10 + 2, "Tester", "Shadow", l)]);
    }
    t.feed(vec![level(181, "Friend", "Witch", 18)]);
    assert!(t.characters.get("Friend").is_none());
    let me = t.me.as_ref().unwrap();
    assert_eq!((me.name.as_str(), me.level, me.known), ("Tester", 17, 11));
}

#[test]
fn a_new_character_with_an_old_name_starts_empty() {
    let mut t = playing(12);
    t.feed(vec![level(2000, "Tester", "Shadow", 2)]);
    let me = t.me.as_ref().unwrap();
    assert_eq!((me.level, me.known), (2, 0));
}

#[test]
fn log_lines_after_an_import_are_added_to_it() {
    let mut t = playing(12);
    let have: Vec<u32> = t.me.as_ref().unwrap().have.iter().copied().collect();
    let next = t.next_path[0];
    // Saved before the last points, and again before a newer one.
    assert!(t.import(import("Shadow", 500, 12, have.clone())));
    assert_eq!(t.me.as_ref().unwrap().known, 11);
    t.feed(vec![level(510, "Tester", "Shadow", 13), take(511, next)]);
    let me = t.me.as_ref().unwrap();
    assert_eq!((me.level, me.known, me.free), (13, 12, Some(0)));
    assert!(!t.import(import("Shadow", 400, 90, have)), "an older one is not used");
    assert_eq!(t.me.as_ref().unwrap().level, 13);
}

#[test]
fn reading_the_log_again_gives_the_same_steps() {
    let mut t = playing(30);
    let (steps, events) = (t.steps.clone(), t.log.events.clone());
    t.reset_log();
    t.refresh();
    assert!(t.me.is_none());
    t.feed(events);
    t.live = true;
    t.refresh();
    assert_eq!(t.steps, steps);
}

#[test]
fn removing_the_followed_build_goes_back_to_the_sample() {
    let mut t = live();
    let b = Build { id: "own".into(), guide: None, ..Build::sample() };
    t.add(b.clone());
    t.add(b);
    assert_eq!((t.builds().count(), t.build().id.as_str()), (2, "own"), "adding it again replaces it");
    t.remove("own");
    assert_eq!((t.builds().count(), t.build().id.as_str(), t.saved.build.as_str()), (1, "sample", "sample"));
}

// ---- what is read ----

#[test]
fn every_kind_of_log_line_is_read() {
    let line = |s: &str| parse(&format!("2026/12/20 10:00:00 123 abc [INFO Client 42] {s}\r\n"));
    let at = || "2026/12/20 10:00:00".to_owned();
    assert_eq!(line(": Bob (Blood Mage) is now level 31"), Some(Event::Level { at: at(), name: "Bob".into(), class: "Blood Mage".into(), level: 31 }));
    assert_eq!(line(r#"Generating level 11 area "G1_12_" with seed 5"#), Some(Event::Area { at: at(), level: 11, id: "G1_12".into(), seed: None }));
    assert_eq!(line("[SCENE] Set Source [Freythorn]"), Some(Event::Place { name: "Freythorn".into() }));
    assert_eq!(line("[SCENE] Set Source [(null)]"), None);
    assert_eq!(line("Successfully allocated passive skill id: evasion1, name: Evasion"), Some(Event::Take { at: at(), key: "evasion1".into() }));
    assert_eq!(line("Successfully unallocated passive skill id: evasion1, name: Evasion"), Some(Event::Drop { at: at(), key: "evasion1".into() }));
    assert_eq!(line(": You have received +30 to Spirit"), Some(Event::Gain { at: at(), text: "+30 to Spirit".into() }));
    // What other players write never counts, however it is worded.
    for chat in ["#", "$", "%", "&", "@From ", "@To ", ""] {
        for text in ["Bob (Witch) is now level 31", "You have received +30 to Spirit", "Successfully allocated passive skill id: evasion1"] {
            assert_eq!(line(&format!("{chat}Eve: {text}")), None);
            assert_eq!(line(&format!("{chat}Eve: : {text}")), None);
        }
    }
}

#[test]
fn a_shared_build_is_read_in_full() {
    let near = nearest("Witch", 40);
    let list = |n: &[u32]| n.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let xml = format!(
        r#"<PathOfBuilding2><Build level="80" className="Witch" ascendClassName="Lich" mainSocketGroup="2"/>
        <Tree activeSpec="2"><Spec nodes="{}"/><Spec nodes="{}"><WeaponSet1 nodes="{}"/><WeaponSet2 nodes="{}"/>
        <Overrides><AttributeOverride strNodes="{}" dexNodes="" intNodes="{}"/></Overrides></Spec></Tree>
        <Skills activeSkillSet="2"><SkillSet id="1"><Skill><Gem nameSpec="Fireball"/></Skill></SkillSet><SkillSet id="2">
        <Skill><Gem nameSpec="Despair"/></Skill><Skill><Gem nameSpec="Spark"/><Gem nameSpec="Chain II"/><Gem nameSpec="Heft" enabled="false"/></Skill>
        <Skill enabled="false"><Gem nameSpec="Comet"/></Skill></SkillSet></Skills></PathOfBuilding2>"#,
        list(&near[..20]),
        list(&near),
        list(&near[36..38]),
        list(&near[38..]),
        near[0],
        near[1]
    );
    let b = Build::from_export(pob::read_export(&xml).unwrap(), GameData::get()).unwrap();
    let count = |s: Set| b.route.values().filter(|r| r.0 == s).count();
    assert_eq!((count(Set::Shared), count(Set::One), count(Set::Two), b.stages), (36, 2, 2, 1));
    assert!(b.route.values().all(|r| r.0 == Set::Shared || r.1 >= 16), "weapon set points come later");
    let early = |n: &[u32]| n.iter().map(|i| b.route[i].1).max().unwrap();
    assert_eq!(early(&near[..20]), 21, "the author's earlier tree comes first");
    assert_eq!((b.attributes[&near[0]].as_str(), b.attributes[&near[1]].as_str()), ("Strength", "Intelligence"));
    let gems: Vec<_> = b.gems.iter().map(|g| (g.skill.as_str(), g.supports.join(","))).collect();
    assert_eq!(gems, [("Spark", "Chain II".to_owned()), ("Despair", String::new())], "the main skill first, without what is turned off");
}

#[test]
fn a_copied_weapon_gets_its_damage() {
    let text = "Item Class: Claws\r\nRarity: Rare\r\nDoom Fang\r\nTest Claw\r\n--------\r\nPhysical Damage: 50-101 (augmented)\r\nCritical Hit Chance: 9%\r\nAttacks per Second: 1.60 (augmented)\r\n--------\r\nItem Level: 70\r\n";
    assert_eq!(read_weapon(text), Some(Weapon { class: "Claws".into(), name: "Doom Fang Test Claw".into(), physical_dps: 121 }));
    assert_eq!(read_weapon("Item Class: Rings\nRarity: Rare\nDoom Loop\nGold Ring\n--------\n"), None);
    assert_eq!(read_weapon("hello"), None);
}

/// What version 0.2.0 wrote must still load, or an update would lose builds, ticks and characters.
#[test]
fn files_from_version_0_2_0_still_load() {
    let saved: Saved = serde_json::from_str(include_str!("saved-0.2.0.json")).unwrap();
    let mut t = Tracker::new(saved);
    assert_eq!((t.build().id.as_str(), t.build().name.as_str(), t.build().route.len()), ("own-1", "My Spark", 3));
    assert_eq!(t.build().route.values().filter(|r| r.0 == Set::Shared).count(), 2);
    assert_eq!(t.build().items[0].mods, ["+50 to maximum Life"]);
    assert_eq!(t.saved.weapons[0].as_ref().unwrap().physical_dps, 121);
    let me = t.me.as_ref().unwrap();
    assert_eq!((me.class.as_str(), me.level, me.known), ("Lich", 12, 2));
    t.live = true;
    t.feed(vec![level(1, "Tester", "Witch", 12)]);
    assert!(t.has_gem("Spark", None) && !t.has_gem("Comet", None));

    let found: Found = serde_json::from_str(r#"{"at":5,"items":[{"url":"https://pobb.in/aaaaa1","source":"PoE Builds","code":"x"}]}"#).unwrap();
    assert_eq!((found.at, found.items.len()), (5, 1));
}

// ---- the game data ----

#[test]
fn every_node_can_be_reached_and_every_support_has_a_version() {
    let d = GameData::get();
    let start = d.classes[0].start;
    let (mut seen, mut queue) = (HashSet::from([start]), vec![start]);
    while let Some(i) = queue.pop() {
        queue.extend(d.links(i).iter().filter(|j| seen.insert(**j)));
    }
    let lost: Vec<_> = d.nodes.iter().filter(|n| !d.links(n.id).is_empty() && !seen.contains(&n.id)).map(|n| n.id).collect();
    assert!(lost.is_empty(), "{lost:?}");
    assert!(d.nodes.iter().all(|n| d.by_key(&n.key).is_some()));
    for g in &Build::sample().gems {
        assert!(d.gem(&g.skill).is_some_and(|x| x.kind != GemKind::Support), "{}", g.skill);
        for s in g.supports.iter().chain(g.boss_supports.iter().flatten()) {
            assert!(d.gem(s).is_some_and(|x| x.kind == GemKind::Support), "{s}");
        }
    }
}

/// A character with these supports in Blade of Night, and everything of the skill before it.
fn blade_of_night(at_level: u8, supports: &[&str]) -> Tracker {
    let mut t = live();
    t.feed(vec![level(1, "Tester", "Shadow", at_level)]);
    let first = t.build().gems[0].clone();
    let mut i = import("Shadow", 300, at_level, nearest("Shadow", 20));
    let mut blade = vec!["Blade of Night".to_owned()];
    blade.extend(supports.iter().map(|s| (*s).to_owned()));
    i.gems = vec![std::iter::once(first.skill).chain(first.supports).collect(), blade];
    assert!(t.import(i));
    t
}
fn blade_step(t: &Tracker) -> Option<&Step> {
    t.steps.iter().find(|s| s.title.contains("Blade of Night"))
}

#[test]
fn a_support_is_not_asked_for_without_a_socket() {
    // From the real game at level 42: three supports of the build are in it, and a 4th socket is out of reach.
    let t = blade_of_night(42, &["Brutality I", "Magnified Area I", "Living Lightning I"]);
    assert_eq!(blade_step(&t), None);
    // Its next socket comes at 45, from an orb that the step names.
    let t = blade_of_night(45, &["Brutality I", "Magnified Area I", "Living Lightning I"]);
    let s = blade_step(&t).unwrap();
    assert_eq!(s.title, "Support Blade of Night with Excision");
    assert!(s.detail.starts_with("It needs a 4th support socket, from a Greater Jeweller's Orb, or"), "{s:?}");
    // An early orb counts too.
    let t = blade_of_night(42, &["Brutality I", "Magnified Area I", "Living Lightning I", "Excision"]);
    assert_eq!(blade_step(&t), None);
}

#[test]
fn a_support_takes_the_place_of_one_outside_the_build() {
    let mut t = blade_of_night(42, &["Brutality I", "Momentum", "Vampirism"]);
    let s = blade_step(&t).unwrap().clone();
    assert_eq!(s.title, "Blade of Night: swap Vampirism for Excision");
    assert!(s.detail.starts_with("Cut from an Uncut Support Gem"), "{s:?}");
    t.tick(&s.tick.unwrap(), Some(true));
    let s = blade_step(&t).unwrap().clone();
    assert!(s.title.starts_with("Blade of Night: swap Momentum for Magnified Area"), "{s:?}");
    t.tick(&s.tick.unwrap(), Some(true));
    assert_eq!(blade_step(&t), None);
}

#[test]
fn a_new_skill_gem_has_two_sockets() {
    let t = blade_of_night(42, &["Brutality I"]);
    let s = blade_step(&t).unwrap();
    assert!(s.title == "Support Blade of Night with Excision" && s.detail.starts_with("Cut from"), "{s:?}");
    let t = blade_of_night(42, &["Brutality I", "Excision"]);
    let s = blade_step(&t).unwrap();
    assert!(s.detail.starts_with("It needs a 3rd support socket, from a Lesser Jeweller's Orb, or"), "{s:?}");
    // The orb does not drop before level 25.
    let t = blade_of_night(24, &["Brutality I", "Magnified Area I"]);
    assert_eq!(blade_step(&t), None);
}

#[test]
fn an_alternative_counts_as_the_support_it_replaces() {
    // The guide allows Dominus' Grasp in the place of Heft.
    let with = |other: &str| {
        let mut t = live();
        t.feed(vec![level(1, "Tester", "Shadow", 70)]);
        let first = t.build().gems[0].clone();
        let mut i = import("Shadow", 300, 70, nearest("Shadow", 20));
        i.gems = vec![vec![first.skill, "Ricochet II".into(), "Brutality II".into(), other.into(), "Retreat III".into(), "Dominus' Grasp".into()]];
        assert!(t.import(i));
        t
    };
    let title = |t: &Tracker| t.steps.iter().find(|s| s.title.contains("Whirling Blades")).map(|s| s.title.clone());
    let heft = gem_key("Whirling Blades", Some("Heft"));
    // Ticking Heft as well does not make a sixth support, so Momentum can still make place.
    let mut t = with("Momentum");
    assert_eq!(title(&t).unwrap(), "Whirling Blades: swap Momentum for Chain III");
    t.tick(&heft, Some(true));
    assert_eq!(title(&t).unwrap(), "Whirling Blades: swap Momentum for Chain III");
    // Marked as not there, its socket is free again.
    let mut t = with("Chain III");
    assert_eq!(title(&t), None);
    t.tick(&heft, Some(false));
    assert!(title(&t).unwrap().contains("Heft"), "{:?}", title(&t));
}
