//! Checks the flasks and charms of a build, with items as Path of Building writes them.

use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::kit::{is_kit, kit};
use autobuild_core::market::Search;
use autobuild_core::pob::{self, Item};
use autobuild_core::tracker::{Saved, Tracker};
use serde_json::json;

const ITEMS: [(&str, &str); 7] = [
    ("Charm 2", "Rarity: UNIQUE\nBeira's Anguish\nDousing Charm\nItem Level: 81\nImplicits: 1\nUsed when you become Ignited\n24% Chance to gain a charge when you kill an enemy"),
    ("Charm 1", "Rarity: MAGIC\nClinician's Thawing Charm of the Brewer\nItem Level: 80\nImplicits: 1\nUsed when you become Frozen\n34% increased Duration\n28% reduced Charges per use\nCorrupted"),
    ("Flask 2", "Rarity: NORMAL\nGargantuan Mana Flask\nItem Level: 43\nImplicits: 0"),
    ("Flask 1", "Rarity: MAGIC\nEffervescent Ultimate Life Flask of the Abundant\nItem Level: 81\nImplicits: 0\n26% of Recovery applied Instantly\n61% increased maximum Charges"),
    ("Belt", "Rarity: RARE\nCarrion Lock\nHeavy Belt\nCharm Slots: 2\nImplicits: 1\nHas 2 Charm Slots\n+100 to maximum Life"),
    ("Weapon 1 Swap", "Rarity: NORMAL\nIron Crown\nImplicits: 0"),
    ("Charm 3", "Rarity: MAGIC\nStone Charm of the Verdant\nItem Level: 39\nImplicits: 1\nUsed when you become Stunned\nGains 0.20 Charges per Second"),
];

fn build(items: &[(&str, &str)]) -> Build {
    let data = GameData::get();
    let start = data.class("Witch").unwrap().start;
    let mut nodes = vec![start];
    for i in 0..30 {
        let more: Vec<u32> = data.links(nodes[i % nodes.len()]).iter().copied().filter(|n| !nodes.contains(n) && data.node(*n).is_some()).collect();
        nodes.extend(more);
    }
    let nodes = nodes.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let list: String = items.iter().enumerate().map(|(i, (_, text))| format!("<Item id=\"{i}\">{text}</Item>")).collect();
    let slots: String = items.iter().enumerate().map(|(i, (slot, _))| format!("<Slot name=\"{slot}\" itemId=\"{i}\"/>")).collect();
    let xml = format!(
        r#"<PathOfBuilding2><Build level="80" className="Witch" ascendClassName="Lich"/><Tree activeSpec="1"><Spec nodes="{nodes}"/></Tree><Items activeItemSet="1">{list}<ItemSet id="1">{slots}</ItemSet></Items></PathOfBuilding2>"#
    );
    Build::from_export(pob::read_export(&xml).unwrap(), data).unwrap()
}
fn like(i: usize) -> Search {
    Search::like(&kit(&build(&ITEMS).items)[i])
}
fn asked(s: &Search) -> Vec<(&str, Option<f32>)> {
    s.filters.iter().filter(|f| f.on).map(|f| (f.text.as_str(), f.min)).collect()
}

#[test]
fn flasks_come_first_and_every_one_names_its_base() {
    let b = build(&ITEMS);
    let kit = kit(&b.items);
    let shown: Vec<_> = kit.iter().map(|i| (i.slot.as_str(), i.base.as_str(), i.unique)).collect();
    assert_eq!(
        shown,
        [
            ("Life flask", "Ultimate Life Flask", false),
            ("Mana flask", "Gargantuan Mana Flask", false),
            ("Charm 1", "Thawing Charm", false),
            ("Charm 2", "Dousing Charm", true),
            ("Charm 3", "Stone Charm", false)
        ]
    );
    // The belt is still gear, and what is only for a weapon swap is still left out.
    assert_eq!(b.items.iter().filter(|i| !is_kit(&i.slot)).map(|i| i.slot.as_str()).collect::<Vec<_>>(), ["Belt"]);
}

#[test]
fn a_build_without_them_has_none() {
    assert!(kit(&build(&ITEMS[4..5]).items).is_empty());
    assert!(kit(&Build::sample().items).is_empty());
}

#[test]
fn a_build_saved_without_flasks_gets_them_from_the_list() {
    let url = |b: Build, url: &str| Build { id: url.into(), url: Some(url.into()), ..b };
    let listed = [url(build(&ITEMS), "https://pobb.in/aaaaa1"), url(build(&ITEMS[4..5]), "https://pobb.in/bbbbb1")];
    let old = |b: &Build| Build { items: b.items.iter().filter(|i| !i.slot.starts_with("Flask")).cloned().collect(), ..b.clone() };
    let mut t = Tracker::new(Saved::default());
    t.add(old(&listed[1]));
    t.add(old(&listed[0]));
    assert_eq!(kit(&t.build().items).len(), 3);
    assert!(t.add_flasks(&listed));
    assert_eq!(kit(&t.build().items), kit(&listed[0].items));
    assert!(!t.add_flasks(&listed), "nothing new the second time");
}

#[test]
fn six_charms_and_everything_else_fit() {
    let mut items: Vec<(String, &str)> = ["Weapon 1", "Weapon 2", "Helmet", "Body Armour", "Gloves", "Boots", "Amulet", "Ring 1", "Ring 2", "Ring 3", "Belt", "Arm 1", "Arm 2", "Leg 1", "Leg 2"].map(|s| (s.to_owned(), ITEMS[4].1)).into();
    items.extend((1..=6).map(|i| (format!("Charm {i}"), ITEMS[1].1)));
    items.extend([("Flask 1".into(), ITEMS[3].1), ("Flask 2".into(), ITEMS[2].1)]);
    let items: Vec<(&str, &str)> = items.iter().map(|(s, t)| (s.as_str(), *t)).collect();
    assert_eq!(kit(&build(&items).items).len(), 8);
}

#[test]
fn an_unknown_flask_keeps_its_slot_and_name() {
    let odd = Item { slot: "Flask 1".into(), name: "Flask of Tomorrow".into(), ..Default::default() };
    assert_eq!(kit(std::slice::from_ref(&odd)), [odd]);
}

#[test]
fn a_flask_is_searched_by_its_modifiers() {
    let s = like(0);
    assert_eq!((s.kind.as_str(), s.only_base), ("Life Flask", false));
    assert_eq!(asked(&s), [("#% of Recovery applied Instantly", Some(20.0)), ("#% increased maximum Charges", Some(48.0))]);
    assert_eq!(s.query()["filters"]["type_filters"]["filters"]["category"], json!({"option": "flask.life"}));
}

#[test]
fn a_plain_flask_is_searched_by_its_base() {
    let s = like(1);
    assert_eq!((s.kind.as_str(), s.only_base, asked(&s).len()), ("Mana Flask", true, 0));
    assert_eq!(s.query()["type"], json!("Gargantuan Mana Flask"));
}

#[test]
fn a_charm_is_searched_by_its_base_too() {
    let s = like(2);
    assert!(s.only_base);
    assert_eq!(s.query()["type"], json!("Thawing Charm"));
    // A minimum cannot ask for fewer charges, so that one is only offered.
    assert_eq!(asked(&s), [("#% increased Duration (Charm)", Some(27.0))]);
    assert_eq!(s.filters.len(), 2);
    assert_eq!(asked(&like(4)), [("Gains # Charges per Second", Some(0.2))]);
}

#[test]
fn the_duration_of_a_flask_is_not_that_of_a_charm() {
    let flask = Item { slot: "Flask 2".into(), name: "Melting Maelstrom".into(), base: "Ultimate Mana Flask".into(), unique: true, mods: vec!["246% increased Duration".into()], ..Default::default() };
    assert_eq!(Search::like(&flask).filters[0].text, "#% increased Duration (Flask)");
}

#[test]
fn a_unique_charm_is_searched_by_name() {
    let q = like(3).query();
    assert_eq!((&q["name"], &q["type"]), (&json!("Beira's Anguish"), &json!("Dousing Charm")));
}
