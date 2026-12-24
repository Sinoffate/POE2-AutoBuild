//! The shopping list: what is on it, in what order, and what the save and the player take off it.

use autobuild_core::build::Build;
use autobuild_core::check::{Check, Stage, Unique};
use autobuild_core::gear::Gear;
use autobuild_core::pob::{Item, read_import};
use autobuild_core::prices::{self, Prices};
use autobuild_core::shopping::{Kind, Line, fits, needs};
use autobuild_core::tracker::{Modes, Saved, Tracker};
use std::collections::BTreeMap;

fn item(slot: &str, name: &str, base: &str, unique: bool, implicits: usize, mods: &[&str]) -> Item {
    Item { slot: slot.into(), name: name.into(), base: base.into(), unique, implicits, mods: mods.iter().map(|m| (*m).to_owned()).collect(), ..Default::default() }
}
fn follow(items: Vec<Item>, check: Option<Check>) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    t.add(Build { id: "own-1".into(), items, check, gems: vec![], guide: None, ..Build::sample() });
    t.browse = Some(60);
    t.refresh();
    t
}
/// Two uniques, two rare rings, a rare helmet with a rune, and a charm.
fn build() -> Tracker {
    follow(
        vec![
            item("Belt", "Headhunter", "Heavy Belt", true, 0, &[]),
            item("Ring 1", "Storm Whorl", "Sapphire Ring", false, 0, &["+100 to maximum Life", "+30% to Fire Resistance"]),
            item("Ring 2", "Dire Loop", "Ruby Ring", false, 0, &["+50 to maximum Life"]),
            item("Boots", "Wanderlust", "Wrapped Sandals", true, 0, &[]),
            item("Helmet", "Doom Crown", "Iron Crown", false, 1, &["+75 to maximum Life", "+40% to Cold Resistance"]),
            item("Charm 1", "Thawing Charm", "Thawing Charm", false, 0, &[]),
        ],
        None,
    )
}
fn some_prices() -> Prices {
    prices::read(br#"{"league":"Now","at":1000,"divine":100,"uniques":[["Headhunter","Heavy Belt",9000,2],["Wanderlust","Wrapped Sandals",1,900],["Heart","Diamond",20,900]],"other":[["Perfect Body Rune","Runes",441]]}"#)
        .unwrap()
}
fn copied(class: &str, name: &str, base: &str, lines: &str) -> Gear {
    Gear::copied(&format!("Item Class: {class}\nRarity: Rare\n{name}\n{base}\n--------\nItem Level: 80\n--------\n{lines}\n")).unwrap()
}
/// The slots of a character saved in Path of Building, as it writes them.
fn saved(items: &[(&str, &str)]) -> BTreeMap<String, Gear> {
    let list: String = items.iter().enumerate().map(|(i, (_, text))| format!("<Item id=\"{i}\">\n{text}\n</Item>")).collect();
    let slots: String = items.iter().enumerate().map(|(i, (slot, _))| format!("<Slot name=\"{slot}\" itemId=\"{i}\"/>")).collect();
    let xml =
        format!(r#"<PathOfBuilding2><Build level="60" className="Shadow"/><Tree activeSpec="1"><Spec nodes="1,2,3"/></Tree><Items activeItemSet="1">{list}<ItemSet id="1">{slots}</ItemSet></Items></PathOfBuilding2>"#);
    read_import(&xml, "2026/12/20 10:00:00".into(), None).unwrap().gear
}
fn with(t: &Tracker, worn: &BTreeMap<String, Gear>) -> Vec<Line> {
    needs(t, &worn.iter().map(|(k, g)| (k.as_str(), g)).collect(), Some(&some_prices()), None)
}
fn names(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|l| l.name.as_str()).collect()
}

#[test]
fn without_a_save_everything_is_on_it_and_the_cheapest_comes_first() {
    let all = with(&build(), &BTreeMap::new());
    assert_eq!(names(&all), ["Wanderlust", "Perfect Body Rune", "Headhunter", "Sapphire Ring", "Ruby Ring", "Iron Crown", "Thawing Charm"]);
    let prices: Vec<_> = all.iter().map(|l| (l.kind, l.price, l.few)).collect();
    let none = |k| (k, None, None);
    assert_eq!(prices[..3], [(Kind::Unique, Some(1.0), None), (Kind::Rune, Some(441.0), None), (Kind::Unique, Some(9000.0), Some(2))]);
    assert_eq!(prices[3..], [none(Kind::Rare), none(Kind::Rare), none(Kind::Rare), none(Kind::Kit)], "rare items get a search and no price");
}

#[test]
fn what_has_no_price_comes_last_and_uniques_before_rares() {
    let all = needs(&build(), &BTreeMap::new(), None, None);
    assert_eq!(names(&all), ["Headhunter", "Wanderlust", "Perfect Body Rune", "Sapphire Ring", "Ruby Ring", "Iron Crown", "Thawing Charm"]);
    assert!(all.iter().all(|l| l.price.is_none()));
    // One of them has a price, and the other does not.
    let one = prices::read(br#"{"league":"Now","at":1000,"divine":100,"uniques":[["Wanderlust","",1,900]],"other":[]}"#).unwrap();
    assert_eq!(names(&needs(&build(), &BTreeMap::new(), Some(&one), None))[..2], ["Wanderlust", "Headhunter"]);
}

#[test]
fn each_line_says_what_it_is_for_and_searches_for_it() {
    let all = with(&build(), &BTreeMap::new());
    let of = |name: &str| all.iter().find(|l| l.name == name).unwrap();
    assert_eq!(of("Headhunter").about, "Belt");
    assert_eq!(of("Perfect Body Rune").about, "Rune for Helmet");
    assert_eq!(of("Sapphire Ring").about, "Ring 1. At least 80 to maximum Life, 24% to Fire Resistance");
    assert_eq!((of("Headhunter").search.name.as_deref(), of("Headhunter").search.base.as_deref()), (Some("Headhunter"), Some("Heavy Belt")));
    let rune = of("Perfect Body Rune").search.query();
    assert_eq!(rune["type"], "Perfect Body Rune");
    assert!(rune["filters"]["type_filters"].is_null(), "a rune is not of an item's rarity: {rune}");
    assert_eq!(of("Ruby Ring").search.query()["filters"]["type_filters"]["filters"]["category"]["option"], "accessory.ring");
}

#[test]
fn an_item_for_later_says_from_which_level() {
    let mut t = build();
    t.browse = Some(10);
    t.refresh();
    let all = with(&t, &BTreeMap::new());
    let belt = all.iter().find(|l| l.name == "Headhunter").unwrap();
    assert!(belt.about.starts_with("Belt, from level "), "{}", belt.about);
    // The strongest rune that can be used now.
    assert!(all.iter().any(|l| l.name == "Lesser Body Rune"), "{:?}", names(&all));
}

#[test]
fn what_the_save_shows_is_not_on_it() {
    let worn = saved(&[
        ("Belt", "Rarity: UNIQUE\nHeadhunter\nHeavy Belt\nImplicits: 0\n+50 to maximum Life"),
        ("Ring 1", "Rarity: RARE\nA\nGold Ring\nImplicits: 0\n+90 to maximum Life\n+26% to Fire Resistance"),
        ("Ring 2", "Rarity: RARE\nB\nGold Ring\nImplicits: 0\n+20 to maximum Life"),
        ("Helmet", "Rarity: RARE\nC\nIron Crown\nSockets: S\nRune: Greater Body Rune\nImplicits: 1\n+75 to maximum Life\n+40% to Cold Resistance"),
    ]);
    assert_eq!(names(&with(&build(), &worn)), ["Wanderlust", "Ruby Ring", "Thawing Charm"]);
}

#[test]
fn a_rune_goes_with_the_item_that_stays() {
    let helmet = |rune: &str, cold: u32| saved(&[("Helmet", &format!("Rarity: RARE\nC\nIron Crown\nSockets: S\nRune: {rune}\nImplicits: 0\n+75 to maximum Life\n+{cold}% to Cold Resistance"))]);
    let has = |worn, name: &str| names(&with(&build(), &worn)).contains(&name);
    assert!(!has(helmet("Body Rune", 40), "Perfect Body Rune") && !has(helmet("Body Rune", 40), "Iron Crown"));
    // Life as a modifier of the item is no rune.
    assert!(has(helmet("None", 40), "Perfect Body Rune"));
    // This helmet will be replaced, and the rune in it with it.
    assert!(has(helmet("Body Rune", 5), "Iron Crown") && has(helmet("Body Rune", 5), "Perfect Body Rune"));
    // The game marks the lines of runes in what it copies.
    let copy = copied("Helmets", "C", "Iron Crown", "+45 to maximum Life (rune)\n--------\n+40% to Cold Resistance");
    assert!(!has(BTreeMap::from([("Helmet".to_owned(), copy)]), "Perfect Body Rune"));
}

#[test]
fn two_rings_go_where_both_help() {
    // Only the first fits both, and it is worn where the other one could be.
    let good = copied("Rings", "A", "Gold Ring", "+90 to maximum Life\n+30% to Fire Resistance");
    let fair = copied("Rings", "B", "Gold Ring", "+60 to maximum Life");
    for (one, two) in [(&good, &fair), (&fair, &good)] {
        let worn = BTreeMap::from([("Ring 1".to_owned(), one.clone()), ("Ring 2".to_owned(), two.clone())]);
        let left = with(&build(), &worn);
        assert!(!left.iter().any(|l| l.name.ends_with("Ring")), "{:?}", names(&left));
    }
}

#[test]
fn a_unique_that_is_needed_twice_is_there_twice() {
    let twice = || follow(vec![item("Ring 1", "Dream Fragments", "Sapphire Ring", true, 0, &[]), item("Ring 2", "Dream Fragments", "Sapphire Ring", true, 0, &[])], None);
    let all = with(&twice(), &BTreeMap::new());
    assert_eq!(names(&all), ["Dream Fragments"; 2]);
    assert_ne!(all[0].key, all[1].key);
    // The first was ticked off by hand and is in the save later. The second stays open.
    let one = with(&twice(), &saved(&[("Ring 2", "Rarity: UNIQUE\nDream Fragments\nSapphire Ring\nImplicits: 0")]));
    assert_eq!(one.iter().map(|l| &l.key).collect::<Vec<_>>(), [&all[1].key]);
}

#[test]
fn unique_jewels_of_the_tree_in_use_are_on_it() {
    let heart = || vec![Unique { name: "Heart".into(), base: "Diamond".into() }];
    let stage = |name: &str| Stage { name: name.into(), passives: None };
    let check = Check { trees: vec![stage("Early"), stage("Late")], items: vec![stage("Late")], jewels: vec![vec![], heart()], ..Default::default() };
    let all = with(&follow(vec![], Some(check.clone())), &BTreeMap::new());
    assert_eq!(all.iter().map(|l| (l.name.as_str(), l.about.as_str(), l.price)).collect::<Vec<_>>(), [("Heart", "Jewel", Some(20.0))]);
    // Without a set of the same name, it is the tree that the app shows.
    assert!(with(&follow(vec![], Some(Check { items: vec![stage("Other")], ..check })), &BTreeMap::new()).is_empty());
}

#[test]
fn solo_self_found_has_no_list() {
    let mut t = build();
    t.set_modes(Modes { solo: true, hardcore: false });
    assert!(with(&t, &BTreeMap::new()).is_empty() && !fits(&t));
    assert!(fits(&build()) && !fits(&follow(vec![], None)), "a build without items has none either");
}

#[test]
fn every_line_has_a_key_of_its_own() {
    for t in [build(), Tracker::new(Saved::default())] {
        let all = with(&t, &BTreeMap::new());
        let mut keys: Vec<_> = all.iter().map(|l| &l.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert!(keys.len() == all.len() && !all.is_empty(), "{:?}", names(&all));
    }
}

#[test]
fn a_build_can_hold_anything() {
    let odd = ["", "Rune", "\u{202e}#%", "Ring", "Energy Blade One Handed"];
    let items = odd.iter().flat_map(|n| ["", "Ring 1", "Weapon 1 Swap", "Flask 1", "Nowhere"].map(|s| item(s, n, n, n.len() % 2 == 0, 9, &["", "9999999999999999999999% #"]))).collect();
    for l in with(&follow(items, None), &BTreeMap::new()) {
        assert!(l.search.link("").starts_with("https://www.pathofexile.com/trade2/search/poe2/"));
    }
}

#[test]
fn ideas_come_after_what_the_build_needs() {
    let mut items = build().build().items.clone();
    items.push(item("", "Heart", "Diamond", true, 0, &[]));
    let all = with(&follow(items, None), &BTreeMap::new());
    let last = all.last().unwrap();
    assert_eq!((last.name.as_str(), last.price, last.idea), ("Heart", Some(20.0), true), "cheap, and still last");
    assert!(all.iter().rev().skip(1).all(|l| !l.idea));
}

#[test]
fn the_ideas_of_the_sample_build_are_no_needs() {
    let mut t = Tracker::new(Saved::default());
    t.browse = Some(5);
    t.refresh();
    let all = with(&t, &BTreeMap::new());
    let ideas: Vec<_> = all.iter().filter(|l| l.idea).map(|l| l.name.as_str()).collect();
    assert_eq!(ideas, ["Decree of Acuity", "Belmund's Bane", "Hinekora's Sight", "The Honoured Dead"]);
    // The build says the level of this one itself.
    assert!(all.iter().any(|l| l.about == "Unique amulet · level 44"));
}

#[test]
fn a_line_says_how_much_its_price_moved() {
    let at = |at: u32, sandals: u32, rune: u32| {
        let text = format!(r#"{{"league":"Now","at":{at},"divine":100,"uniques":[["Headhunter","Heavy Belt",9000,2],["Wanderlust","Wrapped Sandals",{sandals},900]],"other":[["Perfect Body Rune","Runes",{rune}]]}}"#);
        prices::read(text.as_bytes()).unwrap()
    };
    let (now, before) = (at(700_000, 5, 300), at(1000, 10, 200));
    let moved = |before| needs(&build(), &BTreeMap::new(), Some(&now), before).into_iter().map(|l| l.moved).collect::<Vec<_>>();
    assert_eq!(moved(Some(&before))[..4], [Some(-50), Some(50), None, None], "the third has few for sale and the fourth is a rare item");
    assert!(moved(None).iter().all(Option::is_none));
    assert!(needs(&build(), &BTreeMap::new(), None, Some(&before)).iter().all(|l| l.moved.is_none()), "there are no prices for this league");
}
