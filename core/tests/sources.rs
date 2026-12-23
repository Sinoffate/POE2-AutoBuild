//! Finds builds on made-up sites.

use autobuild_core::data::GameData;
use autobuild_core::pob::Result;
use autobuild_core::sources::{Directory, Found, Item, Sources, builds, code, refresh, resolve};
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
    Sources { directories: vec![page(1), page(2)], builds: vec![] }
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
    let old = Found { at: 1, items: vec![Item { url: "https://pobb.in/aaaaa1".into(), source: String::new(), code: "x".into() }] };
    let (new, wrong) = refresh(&sources(), &old, 5, &|_: &str, _: u64| Err("list.example could not be reached.".into()));
    assert!(new.is_none());
    assert_eq!(wrong.len(), 2);
}

#[test]
fn builds_for_another_patch_are_left_out() {
    // Real node numbers that do not join up, as with an older tree.
    let far: Vec<String> = GameData::get().nodes.iter().step_by(40).map(|n| n.id.to_string()).collect();
    let item = |c: String| Item { url: "https://pobb.in/aaaaa1".into(), source: String::new(), code: c };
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
    let (b, _) = builds(&Found { at: 1, items: vec![Item { url: "https://pobb.in/aaaaa1".into(), source: String::new(), code }] }, d);
    assert_eq!((b[0].class.as_str(), b[0].start(d), b[0].route.len(), b[0].unconnected), ("Shadow", witch, 20, 0));
}
