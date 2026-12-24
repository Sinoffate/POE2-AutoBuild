//! What the app says about a copied gem. The texts follow examples in the tests of other open source tools and in a report by
//! one of their players. None was copied from the present patch.

use autobuild_core::build::Build;
use autobuild_core::gem_check::{Answer, CopiedGem, Than};
use autobuild_core::log::Event;
use autobuild_core::pob::read_import;
use autobuild_core::tracker::{Saved, Tracker};

const HERALD: &str = "Item Class: Skill Gems\r\nRarity: Gem\r\nHerald of Ice\r\n--------\r\nBuff, Attack, Persistent, AoE, Cold, Herald, Payoff\r\nLevel: 18\r\nQuality: +20% (augmented)\r\nAttack Damage: 247%\r\n--------\r\nRequires: Level 78, 97 Dex, 97 Int\r\nRequires: Any Martial Weapon\r\n--------\r\nSockets: G G G G \r\n--------\r\nWhile active, Shattering an enemy will cause an icy explosion.\r\nLevel: 3 of something else\r\n";
/// It has no line about its class.
const META: &str = "Rarity: Gem\nCast on Critical\n--------\nLevel: 19\nQuality: +20% (augmented)\nReservation: 100 Spirit\n--------\nRequires: Level 84, 147 Int\n--------\nSockets: G G G G G\n--------\nCorrupted\n";
const CORRUPTED: &str = "Item Class: Skill Gems\nRarity: Gem\nSpark\n--------\nLevel: 20 (augmented)\n19 Levels from Gem\n+1 Level from Corruption (augmented)\n--------\nRequires: Level 84\n--------\nCorrupted\n";

fn gem(name: &str, level: u8, quality: u8, sockets: usize) -> CopiedGem {
    let text = format!("Item Class: Skill Gems\nRarity: Gem\n{name}\n--------\nAttack\nLevel: {level}\nQuality: +{quality}% (augmented)\n--------\nRequires: Level 30\n--------\nSockets: {}\n", "G ".repeat(sockets));
    CopiedGem::copied(&text).unwrap()
}
fn support(name: &str) -> CopiedGem {
    CopiedGem::copied(&format!("Item Class: Support Gems\nRarity: Gem\n{name}\n--------\nAttack\n--------\nSupports Attacks\n")).unwrap()
}
/// A character that follows the sample build, without a save.
fn playing(level: u8) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.live = true;
    t.feed(vec![Event::Level { at: "2026/12/20 10:00:00".into(), name: "Tester".into(), class: "Shadow".into(), level }]);
    t
}
/// The same with Whirling Blades at level 14 with 10% quality and two supports in the save.
fn saved(level: u8) -> Tracker {
    let mut t = playing(level);
    let nodes = Build::sample().route.keys().take(3).map(u32::to_string).collect::<Vec<_>>().join(",");
    let xml = format!(
        r#"<PathOfBuilding2><Build level="{level}" className="Shadow" ascendClassName="None"/><Tree activeSpec="1"><Spec nodes="{nodes}"/></Tree>
        <Skills activeSkillSet="1"><SkillSet id="1"><Skill><Gem nameSpec="Whirling Blades" level="14" quality="10"/><Gem nameSpec="Rage II" level="1" quality="0"/><Gem nameSpec="Heft" level="1"/></Skill>
        <Skill><Gem nameSpec="Whirling Blades" level="3" quality="0"/></Skill><Skill><Gem nameSpec="Despair"/></Skill></SkillSet></Skills></PathOfBuilding2>"#
    );
    assert!(t.import(read_import(&xml, "2026/12/20 11:00:00".into(), None).unwrap()));
    t
}
fn ask(t: &Tracker, g: &CopiedGem) -> Answer {
    g.answer(t, |_| Some(125))
}
fn says(a: &Answer, text: &str) -> bool {
    a.lines.iter().any(|l| l.contains(text))
}

#[test]
fn a_gem_is_read_as_the_game_copies_it() {
    let g = |name: &str, level, quality, sockets, needs| CopiedGem { name: name.into(), level, quality, sockets, needs };
    assert_eq!(CopiedGem::copied(HERALD), Some(g("Herald of Ice", Some(18), 20, Some(4), Some(78))));
    assert_eq!(CopiedGem::copied(META), Some(g("Cast on Critical", Some(19), 20, Some(5), Some(84))));
    assert_eq!(CopiedGem::copied(CORRUPTED), Some(g("Spark", Some(20), 0, None, Some(84))));
    // Worn, with levels from gear, which a save does not count. That line is our own guess.
    let worn = CORRUPTED.replace("Level: 20", "Level: 23").replace("+1 Level from Corruption", "-1 Level from Corruption (augmented)\n+3 Levels from Equipment");
    assert_eq!(CopiedGem::copied(&worn).unwrap().level, Some(18));
    assert_eq!(support("Execute"), g("Execute", None, 0, None, None));
}

#[test]
fn other_and_broken_texts_are_not_gems() {
    let uncut = "Item Class: Uncut Skill Gems\nRarity: Currency\nUncut Skill Gem (Level 19)\n--------\nCreates a Skill Gem\n";
    let ring = "Item Class: Rings\nRarity: Rare\nDoom Loop\nSapphire Ring\n--------\nItem Level: 40\n";
    let long = format!("Rarity: Gem\nSpark\n{}", "x".repeat(9000));
    for text in [uncut, ring, "", "Rarity: Gem", "Rarity: Gem\n--------\nLevel: 3", "Item Class: Skill Gems", "Gem\nRarity: Gem\nSpark", &long] {
        assert_eq!(CopiedGem::copied(text), None, "{text:.40}");
    }
    // Numbers that cannot be are cut down, or left out.
    let g = CopiedGem::copied(&format!("Rarity: Gem\nSpark\n--------\nLevel: 4000000000\nQuality: +999%\nRequires: Level x\nSockets: {}", "G ".repeat(500))).unwrap();
    assert_eq!((g.level, g.quality, g.needs, g.sockets), (Some(60), 100, None, Some(10)));
    assert_eq!(CopiedGem::copied("Rarity: Gem\nSpark\n--------\nLevel: 99999999999999\n").unwrap().level, None);
}

#[test]
fn a_gem_is_better_the_same_or_worse_than_the_one_in_the_save() {
    let t = saved(40);
    for (level, quality, sockets, than, title) in [
        (15, 10, 2, Than::Better, "Better than yours"),
        (14, 11, 5, Than::Better, "Better than yours"),
        (14, 10, 3, Than::Same, "The same as yours"),
        (13, 10, 3, Than::Worse, "Keep yours"),
        (13, 20, 3, Than::Both, "Gives and takes"),
        (15, 10, 1, Than::Both, "Gives and takes"),
    ] {
        let a = ask(&t, &gem("Whirling Blades", level, quality, sockets));
        assert_eq!((a.than, a.title.as_str(), a.used), (than, title, Some(true)), "{level} {quality} {sockets}");
        assert!(says(&a, &format!("This: level {level}, {quality}% quality. Yours, saved 2 hours ago: level 14, 10% quality.")), "{a:?}");
        assert!(says(&a, "Supports in it are not counted") && says(&a, "Your build uses it from level"), "{a:?}");
        assert_eq!(says(&a, "yours holds 2 supports"), sockets == 1);
    }
    // One that cannot be used yet says so.
    let mut g = gem("Whirling Blades", 18, 10, 3);
    g.needs = Some(78);
    assert_eq!([ask(&t, &g).title, ask(&saved(78), &g).title], ["Better than yours, from level 78 on", "Better than yours"]);
    g.level = Some(12);
    assert!(says(&ask(&t, &g), "You need level 78") && !says(&ask(&saved(78), &g), "You need level"));
}

#[test]
fn without_the_gem_in_a_save_nothing_is_compared() {
    let a = ask(&playing(40), &gem("Whirling Blades", 15, 0, 2));
    assert_eq!((a.than, a.title.as_str()), (Than::Unknown, "Your build uses it"));
    assert!(says(&a, "save your character in Path of Building") && says(&a, "It has 2 sockets."));
    // The save has Despair without a level, which says nothing.
    let t = saved(40);
    let other = t.gem_rows().iter().map(|r| r.skill.as_str()).find(|s| *s != "Whirling Blades").unwrap();
    assert!(says(&ask(&t, &gem(other, 5, 0, 2)), "does not have it"));
}

#[test]
fn a_gem_the_build_does_not_use_says_so() {
    for t in [playing(40), saved(40)] {
        let a = ask(&t, &gem("Fireball", 15, 0, 2));
        assert_eq!((a.used, a.title.as_str()), (Some(false), "Your build does not use it"));
        assert!(!says(&a, "Path of Building"), "{a:?}");
    }
    let a = ask(&playing(40), &gem("A Gem of Tomorrow", 15, 0, 2));
    assert_eq!((a.used, a.than), (None, Than::Unknown));
}

#[test]
fn a_support_goes_by_its_version() {
    let mut b = Build::sample();
    (b.id, b.guide) = ("own-1".into(), None);
    b.gems.truncate(1);
    b.gems[0].supports = vec!["Rage III".into()];
    b.gems[0].boss_supports = None;
    let mut t = saved(70);
    t.restore(vec![b], "own-1", Default::default(), Default::default());
    let t = t;
    let of = |name: &str| ask(&t, &support(name));
    assert_eq!([of("Rage I").than, of("Rage II").than, of("Rage III").than], [Than::Worse, Than::Same, Than::Better]);
    assert!(says(&of("Rage II"), "Yours, saved 2 hours ago: Rage II.") && says(&of("Rage II"), "with Whirling Blades"));
    assert!(!says(&of("Rage III"), "You can already") && !says(&of("Rage II"), "Supports in it") && says(&of("Rage I"), "You can already use Rage"), "{:?}", of("Rage I"));
    assert_eq!(of("Execute I").used, Some(false));
}

#[test]
fn a_gem_of_a_later_set_names_the_set() {
    use autobuild_core::check::{Check, Stage};
    let mut b = Build::sample();
    (b.id, b.guide) = ("own-1".into(), None);
    let named = |n: &str| Stage { name: n.into(), passives: None };
    let mut late = b.gems[0].clone();
    (late.skill, late.supports, late.boss_supports) = ("Fireball".into(), vec!["Rage II".into()], None);
    b.gems.truncate(1);
    b.gems[0].supports.clear();
    b.gems[0].boss_supports = None;
    b.gem_sets = vec![b.gems.clone(), vec![late]];
    b.check = Some(Check { gems: vec![named("Level 1-64"), named("Level 65+")], ..Default::default() });
    let mut t = playing(40);
    t.restore(vec![b], "own-1", Default::default(), Default::default());
    let a = ask(&t, &gem("Fireball", 15, 0, 2));
    assert!(a.used == Some(true) && says(&a, "later, in the gem set Level 65+ from level 65 on"), "{a:?}");
    assert!(says(&ask(&t, &support("Rage I")), "in the gem set Level 65+"));
}

/// A save that was read before the app kept these numbers has none, and the same file brings them.
#[test]
fn a_save_from_an_older_version_gets_its_numbers() {
    let mut t = saved(40);
    let whole = t.saved.imports["Shadow"].clone();
    t.saved.imports.get_mut("Shadow").unwrap().owned.clear();
    assert!(t.import(whole.clone()) && !t.import(whole));
    assert_eq!(t.saved.imports["Shadow"].owned.len(), 4);
}

/// Path of Building writes a level from corruption next to the gem's own.
#[test]
fn a_corrupted_gem_in_the_save_counts_with_its_real_level() {
    let nodes = Build::sample().route.keys().take(3).map(u32::to_string).collect::<Vec<_>>().join(",");
    for (corrupt, level) in [("1", 20), ("-1", 18), ("0", 19), ("x", 19)] {
        let xml = format!(
            r#"<PathOfBuilding2><Build level="90" className="Shadow"/><Tree activeSpec="1"><Spec nodes="{nodes}"/></Tree>
            <Skills activeSkillSet="1"><SkillSet id="1"><Skill><Gem nameSpec="Whirling Blades" level="19" quality="20" corrupted="true" corruptLevel="{corrupt}"/></Skill></SkillSet></Skills></PathOfBuilding2>"#
        );
        let mut t = playing(90);
        assert!(t.import(read_import(&xml, "2026/12/20 11:00:00".into(), None).unwrap()));
        assert_eq!(ask(&t, &gem("Whirling Blades", level, 20, 2)).than, Than::Same, "{corrupt}");
    }
}
