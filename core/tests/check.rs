//! What the app says about a build before the player follows it, from a whole shared build.

use autobuild_core::build::Build;
use autobuild_core::check::report;
use autobuild_core::data::GameData;
use autobuild_core::pob;
use autobuild_core::prices::{self, Prices};

/// A build with one tree of the nodes next to a start, a free socket, and two item sets.
fn build(level: &str, items: &str) -> Build {
    let data = GameData::get();
    let start = data.class("Witch").unwrap().start;
    let mut nodes = vec![start];
    for i in 0.. {
        for j in data.links(nodes[i]) {
            if !nodes.contains(j) {
                nodes.push(*j);
            }
        }
        if nodes.len() > 25 {
            break;
        }
    }
    let list = |n: &[u32]| n.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let xml = format!(
        r#"<PathOfBuilding2><Build {level} className="Witch"/>
        <Tree activeSpec="2"><Spec title="^7Level 12" nodes="{}"/>
        <Spec title="Endgame" nodes="{}"><Sockets><Socket nodeId="{}" itemId="4"/><Socket nodeId="999999" itemId="5"/></Sockets></Spec></Tree>
        <Skills><SkillSet id="1" title="Default"><Skill><Gem nameSpec="Spark"/></Skill></SkillSet></Skills>{items}</PathOfBuilding2>"#,
        list(&nodes[..9]),
        list(&nodes),
        nodes[5]
    );
    Build::from_export(pob::read_export(&xml).unwrap(), data).unwrap()
}
const ITEMS: &str = r#"<Items activeItemSet="2">
    <Item id="1">Rarity: UNIQUE
Ring of Tests
Gold Ring
Implicits: 0</Item><Item id="2">Rarity: RARE
Some Grip
Gold Ring</Item><Item id="3">
        Rarity: UNIQUE
Big Belt
Chain Belt</Item><Item id="4">Rarity: UNIQUE
Heart
Diamond</Item><Item id="5">Rarity: UNIQUE
Unused
Diamond</Item><Item id="6">Rarity: UNIQUE
Ring of Tests
Gold Ring</Item>
    <ItemSet id="1" title="Level 12"><Slot name="Ring 1" itemId="2"/></ItemSet>
    <ItemSet id="2" title="Endgame"><Slot name="Ring 1" itemId="1"/><Slot name="Ring 2" itemId="6"/><Slot name="Belt" itemId="3"/>
    <Slot name="Weapon 1" itemId="3"/><Slot name="Amulet" itemId="2"/><Slot name="Helmet" itemId="77"/></ItemSet></Items>"#;

fn some_prices() -> Prices {
    prices::read(br#"{"league":"Now","at":1000,"divine":100,"uniques":[["Ring of Tests","Gold Ring",150,2],["Heart","Diamond",20,900]],"other":[]}"#).unwrap()
}

#[test]
fn a_build_says_its_stages_its_uniques_and_what_they_cost() {
    let r = report(&build(r#"level="90""#, ITEMS), Some(&some_prices()), "");
    assert_eq!((r.range.as_str(), &r.late), ("Level 12 to 90", &None));
    let stages: Vec<_> = r.stages.iter().map(|(k, s)| format!("{k}: {s}")).collect();
    assert_eq!(stages, ["Level 12: 8 passives, gear", "Endgame: 28 passives, gear", "No name: gems"]);
    // Two rings, the belt that is in two slots once, and the jewel in the socket the tree takes.
    let [set] = &r.sets[..] else { panic!("{:?}", r.sets) };
    assert_eq!((set.name.as_str(), set.shown, set.cost.as_str()), ("Endgame", true, "4 uniques, at least 3.2 divine and 1 without a price"));
    let uniques: Vec<_> = set.uniques.iter().map(|(n, p)| (n.as_str(), p.as_deref())).collect();
    assert_eq!(uniques, [("2 × Ring of Tests", Some("1.5 divine each, only 2 for sale")), ("Big Belt", None), ("Heart", Some("20 exalted"))]);
    assert_eq!(r.cost, format!("Up to {}", set.cost));
    assert!(r.priced && r.missing.contains("Rare items"));
}

#[test]
fn what_is_not_known_is_said() {
    let b = build("", ITEMS);
    // The tree of level 12 is known, but not how far the build goes.
    assert_eq!(report(&b, Some(&some_prices()), "").range, "Level 12");
    for (prices, league, why) in [(Prices::default(), "", "Prices are not loaded."), (some_prices(), "Old", "There are no prices for Old, the league you search in.")] {
        let r = report(&b, Some(&prices), league);
        assert_eq!((r.cost.as_str(), r.missing.as_str(), r.priced), ("Up to 4 uniques, price not known", why, false));
    }
    let r = report(&build("", ""), Some(&some_prices()), "");
    assert_eq!((r.cost.as_str(), r.sets.len(), r.priced), ("No uniques", 0, false));

    // A build that an older version of the app saved. Which slots hold the same belt was not kept, so it counts twice.
    let mut old = serde_json::to_value(&b).unwrap();
    old.as_object_mut().unwrap().remove("check");
    let r = report(&serde_json::from_value(old).unwrap(), Some(&some_prices()), "");
    assert!(r.range.starts_with("Level not known") && r.stages.is_empty());
    assert!(r.cost.starts_with("4 uniques, at least 3 divine"), "{}", r.cost);
    // And what this version saves is read again.
    let kept: Build = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(kept.check, b.check);
}

#[test]
fn without_a_market_uniques_are_only_counted() {
    let r = report(&build(r#"level="90""#, ITEMS), None, "");
    assert_eq!((r.cost.as_str(), r.missing.as_str(), r.priced), ("Up to 4 uniques", "", false));
    assert!(r.sets[0].uniques.iter().all(|u| u.1.is_none()));
}

#[test]
fn a_build_with_far_too_much_in_it_is_cut() {
    let sets: String = (0..500).map(|i| format!(r#"<ItemSet id="{i}" title="{}"><Slot name="Ring 1" itemId="1"/></ItemSet>"#, "\u{202e}long ".repeat(50))).collect();
    let b = build("level=\"300\"", &format!(r#"<Items activeItemSet="499"><Item id="1">Rarity: UNIQUE{}A{}Ring</Item>{sets}</Items>"#, '\n', '\n'));
    let c = b.check.as_ref().unwrap();
    assert_eq!((c.level, c.items.len()), (None, 40));
    assert!(c.items.iter().all(|s| s.name.chars().count() <= 60 && !s.name.contains('\u{202e}')));
    report(&b, Some(&some_prices()), "");
}
