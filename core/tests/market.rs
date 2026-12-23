use autobuild_core::build::Build;
use autobuild_core::items::ItemData;
use autobuild_core::market::{Hit, KINDS, LEAGUE, Market, Search, find, stat};
use autobuild_core::pob::Item;
use base64::Engine;
use serde_json::{Value, json};
use std::io::Read;

fn base(name: &str) -> Vec<&'static autobuild_core::items::Base> {
    vec![ItemData::get().base(name).unwrap()]
}
fn rare(slot: &str, base: &str, mods: &[&str]) -> Item {
    Item { slot: slot.into(), name: "Sorrow Nail".into(), base: base.into(), mods: mods.iter().map(|m| m.to_string()).collect(), ..Default::default() }
}
/// Unpacks a link the way the site does.
fn unpack(link: &str) -> Value {
    let packed = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(link.rsplit('/').next().unwrap()).unwrap();
    let mut text = String::new();
    flate2::read::GzDecoder::new(&packed[..]).read_to_string(&mut text).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn a_link_from_the_site_itself_unpacks_the_same_way() {
    // Copied from the site's address bar. It has no stats.
    let link = "https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/H4sIAAAAAAAACqtWKi5JLCktVrKqVsovKMnMz1OyUkrMq1Sq1QHLFCtZRVcrlVQWpILFU5R0lNIyc0pSi0ASsbWxtQADy6BQQQAAAA";
    assert!(Search::default().link(LEAGUE).starts_with(link.rsplit_once('/').unwrap().0));
    let theirs = unpack(link);
    assert_eq!(theirs, json!({"status": {"option": "any"}, "stats": [{"type": "and", "filters": []}]}));
    let ours = unpack(&Search::default().link(LEAGUE));
    assert_eq!(ours["stats"], theirs["stats"]);
}

#[test]
fn lines_find_their_stat_and_a_minimum() {
    let ring = base("Sapphire Ring");
    let f = |line: &str| stat(line, &ring).map(|f| (f.ids, f.min));
    assert_eq!(f("+136 to maximum Life"), Some((vec![3299347043], Some(108.0))));
    assert_eq!(f("+(40-60) to maximum Life"), Some((vec![3299347043], Some(40.0))));
    assert_eq!(f("+(150–250) to maximum Life"), Some((vec![3299347043], Some(150.0))));
    assert_eq!(f("Adds 6 to 10 Physical Damage to Attacks"), Some((vec![3032590688], Some(6.4))));
    // Small numbers are whole levels, so there is nothing a little below them.
    assert_eq!(f("+2 to Level of all Projectile Skills"), Some((vec![1202301673], Some(2.0))));
    assert_eq!(f("-10% to Fire Resistance"), Some((vec![3372524247], None)));
    assert_eq!(f("Pressing this makes you win"), None);
    // The same words mean the weapon's own speed on a dagger, and yours on a glove.
    let dagger = stat("20% increased Attack Speed", &base("Winged Dagger")).unwrap();
    assert_eq!((dagger.ids, dagger.text.as_str()), (vec![210067635], "#% increased Attack Speed (Local)"));
}

#[test]
fn a_rare_is_searched_by_kind_and_main_stats() {
    let mut i = rare("Ring 1", "Amethyst Ring", &["+9% to Chaos Resistance", "Adds 6 to 10 Physical Damage to Attacks", "+136 to maximum Life", "+17 to Strength", "18% increased Rarity of Items found", "Something new"]);
    i.implicits = 1;
    let s = Search::like(&i);
    assert_eq!(s.kind, "Ring");
    assert_eq!(s.left_out.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["+9% to Chaos Resistance", "Something new"]);
    assert_eq!(s.filters.iter().map(|f| f.on).collect::<Vec<_>>(), [true, true, false, false]);
    assert_eq!(
        unpack(&s.link("Standard")),
        json!({
            "status": {"option": "available"},
            "filters": {"type_filters": {"filters": {"category": {"option": "accessory.ring"}, "rarity": {"option": "nonunique"}}}},
            "stats": [{"type": "and", "filters": [{"id": "explicit.stat_3032590688", "value": {"min": 6.4}}, {"id": "explicit.stat_3299347043", "value": {"min": 108.0}}]}],
        })
    );
    // A base that is not known still leaves the slot.
    assert_eq!(Search::like(&rare("Ring 2", "No Such Ring", &[])).kind, "Ring");
    assert_eq!(Search::like(&rare("Weapon 1", "", &[])).kind, "Weapon");
}

#[test]
fn a_lowered_stat_is_offered_but_not_asked_for() {
    let s = Search::like(&rare("Boots", "", &["10% reduced Movement Speed", "-10% to Fire Resistance", "+100 to maximum Life"]));
    assert_eq!(s.filters.iter().map(|f| (f.text.as_str(), f.on)).collect::<Vec<_>>(), [("# to maximum Life", true), ("#% increased Movement Speed", false), ("#% to Fire Resistance", false)]);
}

#[test]
fn a_number_too_large_to_hold_is_no_minimum() {
    assert_eq!(stat(&format!("+{} to maximum Life", "9".repeat(60)), &[]).unwrap().min, None);
}

#[test]
fn a_unique_is_searched_by_name_and_current_base() {
    let i = Item { name: "Belmund's Bane".into(), base: "Glass Shank".into(), unique: true, ..Default::default() };
    let q = unpack(&Search { level: Some(27), ..Search::like(&i) }.link(LEAGUE));
    assert_eq!((&q["name"], &q["type"]), (&json!("Belmund's Bane"), &json!("Winged Dagger")));
    assert_eq!(q["filters"], json!({"req_filters": {"disabled": false, "filters": {"lvl": {"max": 27}}}}));
}

#[test]
fn stats_the_site_has_twice_are_searched_as_either() {
    let twice = find("increased critical hit chance", 5).into_iter().find_map(|h| if let Hit::Stat(f) = h { (f.ids.len() > 1).then_some(f) } else { None }).unwrap();
    let q = Search::from_hit(Hit::Stat(twice)).query();
    assert_eq!(q["stats"][0]["filters"], json!([]));
    assert_eq!((&q["stats"][1]["type"], &q["stats"][1]["value"]["min"], q["stats"][1]["filters"].as_array().unwrap().len()), (&json!("count"), &json!(1), 2));
}

#[test]
fn the_league_is_escaped() {
    let s = Search::default();
    assert!(s.link("Owner's /?#é").contains("/poe2/Owner%27s%20%2F%3F%23%C3%A9/"));
    assert!(s.link("  ").contains("/Conquerors%20of%20Wraeclast/"));
}

#[test]
fn every_item_of_the_sample_can_be_searched() {
    for i in &Build::sample().items {
        let s = Search::like(i);
        if i.unique {
            assert!(Market::get().uniques.iter().any(|u| Some(&u.name) == s.name.as_ref()), "{}", i.name);
            continue;
        }
        assert!(!s.kind.is_empty() && s.left_out.is_empty() && s.filters.iter().filter(|f| f.on).count() >= 2, "{} {s:?}", i.slot);
        // Each one is a modifier that this kind of item can have.
        for f in &s.filters {
            assert_eq!(f.ids.len(), 1, "{} {}", i.slot, f.text);
            let fits = ItemData::get().bases.iter().filter(|b| b.kind == s.kind).any(|b| ItemData::get().mods.iter().any(|m| m.fits(b) && m.stats.iter().any(|x| x.1 == f.ids[0])));
            assert!(fits, "{} cannot have {}", i.slot, f.text);
        }
    }
}

#[test]
fn a_typed_text_finds_uniques_bases_and_stats() {
    assert!(matches!(&find("belmund's bane", 5)[..], [Hit::Unique(u)] if u.base == "Winged Dagger"));
    assert!(find("winged dagger", 5).iter().all(|h| !matches!(h, Hit::Base(b) if b.special)));
    assert!(find("sapphire ring", 5).iter().any(|h| matches!(h, Hit::Base(b) if b.name == "Sapphire Ring")));
    assert!(matches!(&find("speed movement", 5)[..], [.., Hit::Stat(_)]));
    // Stats of ordinary items come before those of a few uniques.
    assert!(matches!(&find("critical hit", 5)[0], Hit::Stat(f) if f.text == "#% increased Critical Hit Chance"));
    assert!(find("", 5).is_empty() && find("zzzz", 5).is_empty());
    assert!(find("a a", 3).len() <= 9);
}

#[test]
fn every_kind_of_item_has_a_category() {
    // These belong to one unique, or cannot be traded.
    let odd = ["Transcendent Limb", "Prospero's Coin"];
    for b in &ItemData::get().bases {
        let s = Search::from_hit(Hit::Base(b));
        assert!(odd.contains(&b.kind.as_str()) || KINDS.iter().any(|k| k.0 == s.kind), "{} {}", b.name, b.kind);
    }
}
