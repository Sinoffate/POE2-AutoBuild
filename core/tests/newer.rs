//! Finds newer versions of the followed build on made-up pages that are written as PoE Builds writes them.

use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::newer::{Posted, newer};
use autobuild_core::pob::Result;
use autobuild_core::sources::{Directory, Found, Sources, builds, refresh};
use autobuild_core::tracker::{Saved, Tracker};
use base64::Engine;
use std::collections::HashMap;
use std::io::Write;

const DAY: u64 = 24 * 60 * 60;
const NOW: u64 = 1_800_000_000;

/// The first `n` passives from the start, so that a larger number only adds some.
fn passives(n: usize) -> Vec<u32> {
    let d = GameData::get();
    let start = d.class("Shadow").unwrap().start;
    let mut all = vec![start];
    for at in 0.. {
        if all.len() > n {
            break;
        }
        for i in d.links(all[at]) {
            if !all.contains(i) && !d.is_start(*i) {
                all.push(*i);
            }
        }
    }
    all[1..=n].to_vec()
}
/// Some skills of the game, from the `from`th on.
fn skills(from: usize, n: usize) -> Vec<&'static str> {
    const ALL: [&str; 13] = ["Whirling Blades", "Spark", "Comet", "Ice Nova", "Flameblast", "Lightning Arrow", "Ice Shot", "Rend", "Eviscerate", "Sunder", "Earthquake", "Firestorm", "Lightning Spear"];
    assert!(ALL.iter().all(|s| GameData::get().gem(s).is_some()));
    ALL[from..from + n].to_vec()
}
fn export(ascendancy: &str, tree: &[u32], gems: &[&str]) -> String {
    let tree = tree.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let gems: String = gems.iter().map(|g| format!(r#"<Skill><Gem nameSpec="{g}"/></Skill>"#)).collect();
    let xml = format!(
        r#"<PathOfBuilding2><Build className="Shadow" ascendClassName="{ascendancy}" level="90"/><Tree activeSpec="1"><Spec nodes="{tree}"/></Tree><Skills><SkillSet id="1">{gems}</SkillSet></Skills></PathOfBuilding2>"#
    );
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    z.write_all(xml.as_bytes()).unwrap();
    base64::engine::general_purpose::URL_SAFE.encode(z.finish().unwrap())
}

/// The build that is followed in these tests, and what a small update of it looks like.
fn first() -> String {
    export("Assassin", &passives(80), &skills(0, 8))
}
fn update() -> String {
    export("Assassin", &passives(88), &skills(1, 8))
}

/// What a page says about one shared build.
struct Card {
    id: &'static str,
    /// The author's page, and the name on it.
    author: (&'static str, &'static str),
    age: &'static str,
    code: String,
}
fn by_one(id: &'static str, age: &'static str, code: String) -> Card {
    Card { id, author: ("one", "One"), age, code }
}
fn page(cards: &[Card]) -> String {
    let card = |c: &Card| {
        let age = if c.age.is_empty() { String::new() } else { format!("<span class=\"build-card-tag--date build-card-date-slot\">{}\nago</span>", c.age) };
        format!(
            r#"<div class="build-group-wrap">{age}<div class="build-card" data-class-slug="shadow"><a href="https://www.youtube.com/watch?v={0}" class="build-card-title">A guide</a><a href="/poe2/author/{1}" class="build-card-tag build-card-tag--author">{2}</a><a href="https://pobb.in/{0}">pobb.in</a></div></div>"#,
            c.id, c.author.0, c.author.1
        )
    };
    cards.iter().map(card).collect()
}
fn sources() -> Sources {
    Sources { directories: vec![Directory { name: "PoE Builds".into(), url: "https://list.example/1".into() }], builds: vec![], left_out: vec![], first: None }
}
fn look(from: &Sources, old: &Found, now: u64, cards: &[Card]) -> Found {
    let codes: HashMap<String, &String> = cards.iter().map(|c| (format!("https://pobb.in/{}/raw", c.id), &c.code)).collect();
    let page = page(cards);
    refresh(from, old, now, &|u: &str, _: u64| -> Result<String> { Ok(if u == "https://list.example/1" { page.clone() } else { codes[u].to_string() }) }).0.unwrap()
}
fn listed(cards: &[Card]) -> Vec<Build> {
    let (b, skipped) = builds(&look(&sources(), &Found::default(), NOW, cards), GameData::get());
    assert_eq!(skipped, 0);
    b
}
fn url(id: &str) -> String {
    format!("https://pobb.in/{id}")
}
/// What is suggested to somebody who follows the first build of the page.
fn suggested(cards: &[Card], known: &[&str]) -> Option<String> {
    let all = listed(cards);
    let mine = all.iter().find(|b| b.id == url(cards[0].id)).unwrap();
    newer(mine, &all, |id| known.iter().any(|k| url(k) == id)).map(|b| b.id.trim_start_matches("https://pobb.in/").to_owned())
}

#[test]
fn a_newer_version_is_found() {
    assert_eq!(suggested(&[by_one("first1", "9d", first()), by_one("later1", "2d", update())], &[]).as_deref(), Some("later1"));
    assert_eq!(suggested(&[by_one("first1", "1d", first()), by_one("later1", "5h", update())], &[]).as_deref(), Some("later1"));
    assert_eq!(suggested(&[by_one("first1", "1h", first()), by_one("later1", "36m", update())], &[]).as_deref(), Some("later1"));
}

#[test]
fn the_newest_of_several_is_the_one() {
    let cards = [by_one("first1", "1mo", first()), by_one("later1", "9d", update()), by_one("later2", "3d", first()), by_one("later3", "6d", update())];
    assert_eq!(suggested(&cards, &[]).as_deref(), Some("later2"));
}

#[test]
fn an_older_one_or_one_without_an_age_is_not_newer() {
    for (mine, other) in [("2d", "9d"), ("9d", "9d"), ("", "2d"), ("9d", ""), ("9d", "soon"), ("9d", "1y")] {
        assert_eq!(suggested(&[by_one("first1", mine, first()), by_one("later1", other, update())], &[]), None, "{mine:?} and {other:?}");
    }
}

#[test]
fn a_different_build_by_the_same_author_is_not_a_version() {
    let old = || by_one("first1", "9d", first());
    let other = |code: String| suggested(&[old(), by_one("later1", "2d", code)], &[]);
    // The same tree with other skills, the same skills on another tree, and another ascendancy.
    assert_eq!(other(export("Assassin", &passives(80), &skills(5, 8))), None);
    assert_eq!(other(export("Assassin", &passives(50), &skills(0, 8))), None);
    let second = GameData::get().class("Shadow").unwrap().ascendancies.iter().find(|n| *n != "Assassin").unwrap();
    assert_eq!(other(export(second, &passives(80), &skills(0, 8))), None);
}

#[test]
fn too_few_skills_say_nothing() {
    let few = || export("Assassin", &passives(80), &skills(0, 4));
    assert_eq!(suggested(&[by_one("first1", "9d", few()), by_one("later1", "2d", few())], &[]), None);
}

#[test]
fn the_same_name_with_another_page_is_another_author() {
    let other = Card { id: "later1", author: ("one-2", "One"), age: "2d", code: update() };
    assert_eq!(suggested(&[by_one("first1", "9d", first()), other], &[]), None);
}

#[test]
fn a_declined_version_stays_away_until_a_newer_one() {
    let cards = || vec![by_one("first1", "19d", first()), by_one("later1", "9d", update()), by_one("later2", "5d", update())];
    assert_eq!(suggested(&cards(), &["later2"]), None, "nor an older one in its place");
    let mut more = cards();
    more.push(by_one("later3", "1d", update()));
    assert_eq!(suggested(&more, &["later2"]).as_deref(), Some("later3"));
}

#[test]
fn a_build_the_player_added_is_left_alone() {
    let all = listed(&[by_one("first1", "9d", first()), by_one("later1", "2d", update())]);
    let added = Build { id: "own-1".into(), ..all[0].clone() };
    assert!(newer(&added, &all, |_| false).is_none());
    let unlisted = Build { found_on: String::new(), ..all[0].clone() };
    assert!(newer(&unlisted, &all, |_| false).is_none());
    assert!(newer(&Build::sample(), &all, |_| false).is_none());
}

#[test]
fn a_version_that_takes_the_place_of_the_followed_one_is_found() {
    let old = look(&sources(), &Found::default(), NOW, &[by_one("first1", "3d", first())]);
    let mut t = Tracker::new(Saved::default());
    t.add(builds(&old, GameData::get()).0.remove(0));
    // Saved and opened again, days later, when the list only has the new one.
    let t = Tracker::new(serde_json::from_str(&serde_json::to_string(&t.saved).unwrap()).unwrap());
    let now = look(&sources(), &Found::default(), NOW + 5 * DAY, &[by_one("later1", "1d", update())]);
    let all = builds(&now, GameData::get()).0;
    assert_eq!(newer(t.build(), &all, |_| false).map(|b| &b.id), Some(&url("later1")));
}

#[test]
fn a_build_followed_before_ages_were_read_gets_its_age() {
    let all = listed(&[by_one("first1", "9d", first()), by_one("later1", "2d", update())]);
    let mut t = Tracker::new(Saved::default());
    t.add(Build { posted: None, ..all[0].clone() });
    assert!(newer(t.build(), &all, |_| false).is_none());
    assert!(t.credit(&all));
    assert!(newer(t.build(), &all, |_| false).is_some());
    assert!(!t.credit(&all), "nothing new the second time");
}

#[test]
fn an_age_stays_when_the_list_no_longer_has_it() {
    let old = look(&sources(), &Found::default(), NOW, &[by_one("first1", "3d", first())]);
    let then = Some(Posted { after: NOW - 4 * DAY, by: NOW - 3 * DAY });
    assert_eq!(old.items[0].posted, then);
    let again = look(&sources(), &old, NOW + DAY, &[by_one("first1", "", first())]);
    assert_eq!(again.items[0].posted, then);
    // Two cards that say different things.
    let twice = [by_one("first1", "3d", first()), by_one("first1", "8d", first())];
    assert_eq!(look(&sources(), &Found::default(), NOW, &twice).items[0].posted, None);
}

#[test]
fn builds_by_the_followed_author_are_loaded_first() {
    let ids: Vec<&'static str> = (0..80).map(|i| &*Box::leak(format!("other{i:02}").into_boxed_str())).collect();
    let mut cards: Vec<Card> = ids.iter().map(|id| Card { id, author: ("two", "Two"), age: "2d", code: update() }).collect();
    cards.push(by_one("later1", "2d", update()));
    let has = |from: &Sources| look(from, &Found::default(), NOW, &cards).items.iter().any(|i| i.url == url("later1"));
    assert!(!has(&sources()), "the list is longer than what is loaded");
    assert!(has(&Sources { first: Some("https://list.example/poe2/author/one".into()), ..sources() }));
}
