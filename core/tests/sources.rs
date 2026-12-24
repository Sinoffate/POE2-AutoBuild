//! Finds builds on made-up sites.

use autobuild_core::build::{Build, Credit};
use autobuild_core::data::GameData;
use autobuild_core::pob::Result;
use autobuild_core::sources::{Directory, Found, Item, Sources, builds, code, refresh, resolve};
use autobuild_core::tracker::{Saved, Tracker};
use base64::Engine;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An export for a class, with the first shared points of the sample route.
fn export(tree: &str) -> String {
    let xml = format!(
        r#"<PathOfBuilding2><Build className="Shadow" ascendClassName="Assassin" level="20"/><Tree activeSpec="1"><Spec nodes="{tree}"/></Tree><Skills><SkillSet id="1"><Skill><Gem nameSpec="Whirling Blades"/></Skill></SkillSet></Skills></PathOfBuilding2>"#
    );
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    z.write_all(xml.as_bytes()).unwrap();
    base64::engine::general_purpose::URL_SAFE.encode(z.finish().unwrap())
}
fn route() -> String {
    let b = autobuild_core::build::Build::sample();
    let mut r: Vec<_> = b.route.iter().filter(|x| x.1.0 == autobuild_core::build::Set::Shared).map(|(i, x)| (x.1, i.to_string())).collect();
    r.sort();
    r.into_iter().take(30).map(|x| x.1).collect::<Vec<_>>().join(",")
}
fn sources() -> Sources {
    let page = |n: u8| Directory { name: format!("Site {n}"), url: format!("https://list.example/{n}") };
    Sources { directories: vec![page(1), page(2)], builds: vec![], left_out: vec![], first: None }
}

#[test]
fn only_known_sites_become_requests() {
    assert_eq!(resolve(" https://pobb.in/Abc_-12345?x=1 ").unwrap().url, "https://pobb.in/Abc_-12345");
    assert!(resolve("https://pobb.in/u/Some-One/abcdef").is_some());
    assert!(resolve("https://pob.codes/b/_P3THh5wNnr").is_some());
    for bad in ["https://pobb.in.evil.example/abcdef", "https://evil.example/https://pobb.in/abcdef", "http://pobb.in/abcdef", "https://pobb.in/..%2f..%2fx", "https://pobb.in/абвгдежз", "file:///etc/passwd"] {
        assert!(resolve(bad).is_none(), "{bad}");
    }
    let never = |_: &str, _: u64| -> Result<String> { panic!("must not be asked") };
    assert!(code("https://poe.ninja/poe2/pob/2e7eb", &never).unwrap_err().contains("does not allow"));
    assert!(code("https://maxroll.gg/poe2/pob/abc", &never).unwrap_err().contains("does not allow"));
}

#[test]
fn builds_are_loaded_once_and_shared_between_pages() {
    let (asked, good) = (AtomicUsize::new(0), export(&route()));
    let get = |url: &str, _: u64| -> Result<String> {
        asked.fetch_add(1, Ordering::Relaxed);
        match url {
            "https://list.example/1" => Ok(r#"<a href="https://pobb.in/aaaaa1">x</a> {"u":"https:\/\/pobb.in\/aaaaa2"} <a href="https://pobb.in/aaaaa1">"#.into()),
            "https://list.example/2" => Ok("<a href='https://pob.codes/b/bbbbb1'>".into()),
            "https://pobb.in/aaaaa2/raw" => Err("pobb.in answered with error 500.".into()),
            "https://pobb.in/aaaaa1/raw" | "https://api.pob.codes/bbbbb1/raw" => Ok(good.clone()),
            other => panic!("unexpected {other}"),
        }
    };
    let (found, wrong) = refresh(&sources(), &Found::default(), 5, &get);
    let found = found.unwrap();
    assert_eq!(found.items.iter().map(|i| i.url.as_str()).collect::<Vec<_>>(), ["https://pobb.in/aaaaa1", "https://pob.codes/b/bbbbb1"]);
    assert_eq!(wrong, ["1 of 3 builds could not be loaded."]);
    let (b, skipped) = builds(&found, GameData::get());
    assert_eq!((b.len(), skipped), (2, 0));
    assert_eq!((b[0].name.as_str(), b[1].name.as_str()), ("Whirling Blades Assassin", "Whirling Blades Assassin 2"));
    assert_eq!(b[0].route.len(), 30);

    // The second time, only the pages and the one that failed are asked for, that one twice.
    asked.store(0, Ordering::Relaxed);
    let (again, _) = refresh(&sources(), &found, 9, &get);
    assert_eq!((again.unwrap().at, asked.load(Ordering::Relaxed)), (9, 4));
}

#[test]
fn offline_keeps_the_old_list() {
    let old = Found { at: 1, items: vec![Item { url: "https://pobb.in/aaaaa1".into(), source: String::new(), credit: None, posted: None, code: "x".into() }] };
    let (new, wrong) = refresh(&sources(), &old, 5, &|_: &str, _: u64| Err("list.example could not be reached.".into()));
    assert!(new.is_none());
    assert_eq!(wrong.len(), 2);
}

#[test]
fn builds_for_another_patch_are_left_out() {
    // Real node numbers that do not join up, as with an older tree.
    let far: Vec<String> = GameData::get().nodes.iter().step_by(40).map(|n| n.id.to_string()).collect();
    let item = |c: String| Item { url: "https://pobb.in/aaaaa1".into(), source: String::new(), credit: None, posted: None, code: c };
    let (b, skipped) = builds(&Found { at: 1, items: vec![item(export(&far.join(","))), item("nonsense".into())] }, GameData::get());
    assert_eq!((b.len(), skipped), (0, 2));
}

#[test]
fn a_tree_can_begin_at_another_class() {
    let d = GameData::get();
    let witch = d.class("Witch").unwrap().start;
    let mut near = vec![d.links(witch)[0]];
    while near.len() < 20 {
        let next = near.iter().flat_map(|i| d.links(*i)).copied().find(|j| !near.contains(j) && !d.is_start(*j)).unwrap();
        near.push(next);
    }
    let code = export(&near.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
    let (b, _) = builds(&Found { at: 1, items: vec![Item { url: "https://pobb.in/aaaaa1".into(), source: String::new(), credit: None, posted: None, code }] }, d);
    assert_eq!((b[0].class.as_str(), b[0].start(d), b[0].route.len(), b[0].unconnected), ("Shadow", witch, 20, 0));
}

/// A card as PoE Builds writes it.
fn card(kind: &str, author: &str, links: &str) -> String {
    format!(
        r#"<div class="build-card{kind}" data-class-slug="monk"><div class="build-card-body"><a href="https://www.youtube.com/watch?v=abc&amp;t=1" target="_blank" class="build-card-title" dir="auto">A guide</a><div class="build-card-tags-line">{author}{links}</div></div></div>"#
    )
}
fn author(slug: &str, name: &str) -> String {
    format!(r#"<a href="/poe2/author/{slug}" class="build-card-tag build-card-tag--author">{name}</a>"#)
}
fn link(id: &str) -> String {
    format!(r#"<a href="https://pobb.in/{id}" class="build-card-tag">pobb.in</a>"#)
}
/// The author found for each build on two pages, the first of which can already be known.
fn credits(pages: [&str; 2], old: &Found, from: &Sources) -> Vec<(String, Option<Credit>)> {
    let get = |url: &str, _: u64| -> Result<String> {
        match url {
            "https://list.example/1" => Ok(pages[0].into()),
            "https://list.example/2" => Ok(pages[1].into()),
            _ => Ok(export("1,2")),
        }
    };
    let found = refresh(from, old, 5, &get).0.unwrap();
    found.items.into_iter().map(|i| (i.url.trim_start_matches("https://pobb.in/").to_owned(), i.credit)).collect()
}
fn names(pages: [&str; 2]) -> Vec<(String, Option<String>)> {
    credits(pages, &Found::default(), &sources()).into_iter().map(|(u, c)| (u, c.map(|c| c.author))).collect()
}
fn named(url: &str, name: &str) -> (String, Option<String>) {
    (url.into(), Some(name.into()))
}
fn unnamed(url: &str) -> (String, Option<String>) {
    (url.into(), None)
}

#[test]
fn a_build_gets_the_author_its_card_names() {
    let page = card("", &author("fastaf", "FastAF ⚡"), &link("aaaaa1")) + &card(" build-card--uncategorized", &author("d-arc", "D&#039;Arc"), &link("aaaaa2"));
    let got = credits([&page, ""], &Found::default(), &sources());
    let made = |author: &str, slug: &str| Some(Credit { author: author.into(), page: Some(format!("https://list.example/poe2/author/{slug}")), guide: Some("https://www.youtube.com/watch?v=abc&t=1".into()) });
    assert_eq!(got, [("aaaaa1".into(), made("FastAF ⚡", "fastaf")), ("aaaaa2".into(), made("D'Arc", "d-arc"))]);
}

#[test]
fn a_build_never_gets_the_author_of_the_card_next_to_it() {
    let one = author("one", "One");
    // Between two cards, after the last one, and in a card that names nobody.
    let page = card("", &one, &link("aaaaa1")) + &link("aaaaa2") + &card("", "", &link("aaaaa3")) + &card("", &author("two", "Two"), "") + &link("aaaaa4");
    let mut got = names([&page, ""]);
    got.sort();
    assert_eq!(got, [named("aaaaa1", "One"), unnamed("aaaaa2"), unnamed("aaaaa3"), unnamed("aaaaa4")]);
    // A card that names two people, and one that never closes in front of another.
    let two = card("", &(one.clone() + &author("two", "Two")), &link("aaaaa1"));
    let open = card("", &one, &link("aaaaa2")).replace("</div>", "") + &card("", &author("two", "Two"), &link("aaaaa3"));
    let mut got = names([&two, &open]);
    got.sort();
    assert_eq!(got, [unnamed("aaaaa1"), unnamed("aaaaa2"), named("aaaaa3", "Two")]);
}

#[test]
fn two_different_authors_for_a_build_make_it_unknown() {
    let by = |n: &str| card("", &author(n, n), &link("aaaaa1"));
    assert_eq!(names([&by("One"), &by("Two")]), [unnamed("aaaaa1")]);
    assert_eq!(names([&(by("One") + &by("Two")), &by("One")]), [unnamed("aaaaa1")]);
    assert_eq!(names([&by("One"), &by("One")]), [named("aaaaa1", "One")]);
    assert_eq!(names([&link("aaaaa1"), &by("One")]), [named("aaaaa1", "One")]);
}

#[test]
fn a_changed_page_still_gives_its_builds() {
    let page = card("", &author("one", "One"), &link("aaaaa1"));
    for changed in [page.replace("build-card", "tile"), page.replace("tag--author", "tag--by"), page.replace("<div", "<li").replace("</div", "</li")] {
        assert_eq!(names([&changed, ""]), [unnamed("aaaaa1")]);
    }
}

#[test]
fn text_and_links_from_a_page_are_not_trusted() {
    let page = card("", &author("../../x", "&lt;b&gt;\u{202e}\u{61c}A\u{0}  \u{200b}name&#10;that goes on for far longer than any name would"), &link("aaaaa1"));
    for bad in ["javascript:alert(1)", "http://www.youtube.com/watch", "https://www.youtube.com.evil.example/x", "https://evil.example/https://www.youtube.com/x"] {
        let got = credits([&page.replace("https://www.youtube.com/watch?v=abc&amp;t=1", bad), ""], &Found::default(), &sources());
        let c = got[0].1.clone().unwrap();
        assert_eq!((c.author.as_str(), c.page, c.guide), ("<b>A name that goes on for far longer th", None, None), "{bad}");
    }
    assert_eq!(names([&card("", &author("x", "&#8203; ⚡ "), &link("aaaaa1")), ""]), [unnamed("aaaaa1")]);
}

#[test]
fn a_list_from_before_authors_gets_them_without_loading_builds_again() {
    let old: Found = serde_json::from_str(r#"{"at":1,"items":[{"url":"https://pobb.in/aaaaa1","source":"Site 1","code":"x"}]}"#).unwrap();
    let page = card("", &author("one", "One"), &link("aaaaa1"));
    let get = |url: &str, _: u64| -> Result<String> { if url.starts_with("https://list.example/") { Ok(page.clone()) } else { panic!("{url} must not be asked") } };
    let found = refresh(&sources(), &old, 5, &get).0.unwrap();
    assert_eq!((found.items[0].code.as_str(), found.items[0].credit.as_ref().unwrap().author.as_str()), ("x", "One"));
    // The author stays when the site no longer names one.
    assert_eq!(credits([&link("aaaaa1"), ""], &found, &sources())[0].1, found.items[0].credit);
}

#[test]
fn an_author_can_have_builds_left_out() {
    let page = card("", &author("one", "One"), &link("aaaaa1")) + &card("", &author("two", "Two"), &(link("aaaaa2") + &link("aaaaa3")));
    let from = |x: &str| Sources { left_out: vec![x.into()], ..sources() };
    let old = refresh(&sources(), &Found::default(), 5, &|u: &str, _: u64| Ok(if u.ends_with("/1") { page.clone() } else { export("1,2") })).0.unwrap();
    let left = |x: &str, page: &str| credits([page, ""], &old, &from(x)).into_iter().map(|c| c.0).collect::<Vec<_>>();
    assert_eq!(left("https://pobb.in/aaaaa2", &page), ["aaaaa1", "aaaaa3"]);
    assert_eq!(left("https://list.example/poe2/author/two", &page), ["aaaaa1"]);
    // Also when only the saved list still has them.
    assert_eq!(left("https://list.example/poe2/author/two", &link("aaaaa1")), ["aaaaa1"]);
    // And before the sites are asked, or when they cannot be reached.
    let mut saved = old.clone();
    from("https://list.example/poe2/author/two").leave_out(&mut saved);
    assert_eq!(saved.items.iter().map(|i| i.url.as_str()).collect::<Vec<_>>(), ["https://pobb.in/aaaaa1"]);
}

#[test]
fn a_followed_build_keeps_or_gets_its_author() {
    let credit = |n: &str| Credit::typed(n);
    let build = |id: &str, url: &str| Build { id: id.into(), url: Some(url.into()), guide: None, ..Build::sample() };
    let listed = [Build { credit: credit("One"), found_on: "PoE Builds".into(), ..build("a", "https://pobb.in/aaaaa1") }];
    let mut t = Tracker::new(Saved::default());
    t.add(Build { credit: credit("Typed"), ..build("typed", "https://pobb.in/aaaaa1") });
    t.add(build("other", "https://pobb.in/other1"));
    t.add(build("old", "https://pobb.in/aaaaa1?x=1"));
    assert!(t.credit(&listed));
    assert!(!t.credit(&listed), "nothing new the second time");
    let who = |t: &Tracker| t.builds().map(|b| (b.id.clone(), b.author().map(str::to_owned))).collect::<Vec<_>>();
    assert_eq!(t.build().author(), Some("One"));
    let want = [unnamed("sample"), named("typed", "Typed"), unnamed("other"), named("old", "One")];
    assert_eq!(who(&t), want);
    // Not when the site stops naming it, and not after a restart without a connection.
    assert!(!t.credit(&[Build { credit: None, ..listed[0].clone() }]));
    let saved = serde_json::from_str(&serde_json::to_string(&t.saved).unwrap()).unwrap();
    assert_eq!(who(&Tracker::new(saved)), want);
}
