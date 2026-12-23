//! The gems and gear an author made for a level are used at that level.

use autobuild_core::build::Build;
use autobuild_core::check::Check;
use autobuild_core::data::GameData;
use autobuild_core::log::Event;
use autobuild_core::pob;
use autobuild_core::tracker::{Saved, Tracker, gem_key};

/// A build with three gem sets and three item sets, of which the author left the last ones open.
fn build(names: [&str; 3], last_items: &str) -> Build {
    let data = GameData::get();
    let start = data.class("Witch").unwrap().start;
    let nodes = std::iter::once(&start).chain(data.links(start)).map(u32::to_string).collect::<Vec<_>>().join(",");
    let [a, b, c] = names;
    let xml = format!(
        r#"<PathOfBuilding2><Build level="90" className="Witch"/><Tree><Spec nodes="{nodes}"/></Tree>
        <Skills activeSkillSet="7"><SkillSet id="1" title="{a}"><Skill><Gem nameSpec="Contagion"/></Skill><Skill enabled="false"><Gem nameSpec="Fireball"/></Skill></SkillSet>
        <SkillSet id="4" title="{b}"><Skill><Gem nameSpec="Contagion"/></Skill><Skill><Gem nameSpec="Spark"/></Skill></SkillSet>
        <SkillSet id="7" title="{c}"><Skill><Gem nameSpec="Spark"/></Skill><Skill><Gem nameSpec="Arc"/></Skill></SkillSet></Skills>
        <Items activeItemSet="3"><Item id="1">Rarity: RARE
First Grip
Gold Ring</Item><Item id="2">Rarity: RARE
Last Grip
Gold Ring</Item>
        <ItemSet id="1" title="{a}"><Slot name="Ring 1" itemId="1"/><Slot name="Weapon 1 Swap" itemId="2"/></ItemSet>
        <ItemSet id="2" title="{b}"><Slot name="Ring 1" itemId="1"/><Slot name="Ring 2" itemId="2"/></ItemSet>
        <ItemSet id="3" title="{c}">{last_items}</ItemSet></Items></PathOfBuilding2>"#
    );
    Build { id: "own-1".into(), ..Build::from_export(pob::read_export(&xml).unwrap(), data).unwrap() }
}
const LAST: &str = r#"<Slot name="Ring 1" itemId="2"/>"#;
const NAMES: [&str; 3] = ["Act 1", "Levels 20 to 64", "Endgame"];

fn level(t: &mut Tracker, level: u8) {
    t.feed(vec![Event::Level { at: format!("2026/12/20 {:02}:{:02}:00", level / 60, level % 60), name: "Tester".into(), class: "Witch".into(), level }]);
}
fn gems(t: &Tracker) -> Vec<&str> {
    t.build().gems.iter().map(|g| g.skill.as_str()).collect()
}
fn items(t: &Tracker) -> Vec<&str> {
    t.build().items.iter().map(|i| i.name.as_str()).collect()
}
fn following(b: Build) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.add(b);
    t
}

#[test]
fn the_sets_change_with_the_level() {
    let mut t = following(build(NAMES, LAST));
    level(&mut t, 5);
    assert_eq!((gems(&t), items(&t)), (vec!["Contagion"], vec!["First Grip"]));
    level(&mut t, 20);
    // The main skill of the build comes first in every set.
    assert_eq!((gems(&t), items(&t)), (vec!["Spark", "Contagion"], vec!["First Grip", "Last Grip"]));
    level(&mut t, 66);
    assert_eq!((gems(&t), items(&t)), (vec!["Spark", "Arc"], vec!["Last Grip"]));
    // Looking at another level shows what is for that level.
    t.browse = Some(3);
    t.refresh();
    assert_eq!(gems(&t), ["Contagion"]);
    assert_eq!(t.set_in_use(0).unwrap(), "Set in use: Act 1, for your level. You can choose another on the Builds page.");
    // The file for the game's own planner does not change with the level.
    assert_eq!(t.build().open_gems()[1].skill, "Arc");
    assert_eq!(t.build().open_items()[0].name, "Last Grip");
}

#[test]
fn names_without_a_level_keep_what_the_author_left_open() {
    let mut t = following(build(["", "Budget", "Best"], LAST));
    level(&mut t, 5);
    assert_eq!((gems(&t), items(&t), t.using()), (vec!["Spark", "Arc"], vec!["Last Grip"], [2, 2]));
    assert!(t.set_in_use(1).unwrap().contains("Best, the one its author left open"));
    assert_eq!(t.set_names()[0], ["Set 1 (no name)", "Budget", "Best"]);
}

#[test]
fn a_choice_by_hand_wins_and_is_remembered() {
    let mut t = following(build(NAMES, LAST));
    level(&mut t, 5);
    t.choose_sets([Some(2), None]);
    level(&mut t, 30);
    assert_eq!((gems(&t), t.using()), (vec!["Spark", "Arc"], [2, 1]));
    assert!(t.set_in_use(0).unwrap().contains("Endgame, chosen by you"));

    let saved: Saved = serde_json::from_str(&serde_json::to_string(&t.saved).unwrap()).unwrap();
    let mut t = Tracker::new(saved);
    assert_eq!((t.using()[0], t.chosen_sets()), (2, [Some(2), None]));
    // Following another build in between does not lose it.
    t.pick("sample");
    assert_eq!((t.using(), t.chosen_sets()), ([0, 0], [None, None]));
    t.pick("own-1");
    assert_eq!(t.using()[0], 2);
    // The author changed the sets, so the number no longer means what was chosen.
    t.add(build(["Act 1", "Act 2", "Act 3"], LAST));
    assert_eq!(t.chosen_sets(), [None, None]);
    t.choose_sets([Some(1), Some(1)]);
    t.choose_sets([None, None]);
    assert!(t.saved.sets.is_empty());
    t.choose_sets([Some(1), None]);
    t.remove("own-1");
    assert!(t.saved.sets.is_empty());
}

#[test]
fn ticked_steps_stay_when_the_set_changes() {
    let mut t = following(build(NAMES, LAST));
    level(&mut t, 5);
    t.tick(&gem_key("Contagion", None), Some(true));
    let before = t.saved.ticks.clone();
    for set in [2, 1, 0] {
        t.choose_sets([Some(set), Some(set)]);
        assert_eq!(t.saved.ticks, before);
    }
    assert!(t.has_gem("Contagion", None));
}

#[test]
fn a_build_saved_by_an_older_version_gets_its_sets_from_the_list() {
    let url = Some("https://pobb.in/abcdef".to_owned());
    let listed = Build { url: url.clone(), ..build(NAMES, LAST) };
    let old = Build { check: None, gem_sets: vec![], item_sets: vec![], ..listed.clone() };
    let mut t = following(old);
    level(&mut t, 5);
    assert_eq!((gems(&t), t.set_names()), (vec!["Spark", "Arc"], Default::default()));
    assert!(t.add_sets(std::slice::from_ref(&listed)));
    assert_eq!((gems(&t), items(&t)), (vec!["Contagion"], vec!["First Grip"]));
    assert!(!t.add_sets(&[listed]), "once is enough");
}

#[test]
fn odd_builds_are_no_problem() {
    // The open item set is empty, so the last one with something in it is used.
    let mut t = following(build(NAMES, ""));
    level(&mut t, 80);
    assert_eq!(items(&t), ["First Grip", "Last Grip"]);
    // More items than there is room for: the open set is still whole.
    let many = r#"<Slot name="Ring 1" itemId="1"/>"#.repeat(5000);
    let b = build(NAMES, &many);
    assert!(b.item_sets.iter().map(Vec::len).sum::<usize>() < 1000);
    assert_eq!(b.item_sets[2], b.items);
    // A file that was changed by hand.
    let mut b = build(NAMES, LAST);
    b.check = Some(Check { open_gems: 99, shown: 99, ..b.check.unwrap() });
    b.gem_sets.truncate(1);
    let mut t = following(b);
    level(&mut t, 50);
    t.choose_sets([Some(50), Some(2)]);
    assert!(t.set_in_use(0).is_some() || t.using()[0] > 0);
}
