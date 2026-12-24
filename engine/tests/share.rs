//! Codes that the app writes for the player's own copy of a build, opened by Path of Building itself.

use autobuild_core::build::Build;
use autobuild_core::data::GameData;
use autobuild_core::own_copy::What;
use autobuild_core::pob::{read_export, to_xml};
use autobuild_core::share::share;
use autobuild_core::tracker::{Saved, Tracker};
use engine::{Answer, Ask, Engine};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// What a player would notice about a build, one line for each thing.
fn facts(xml: &str) -> BTreeSet<String> {
    let doc = Document::parse(xml).unwrap();
    let mut out = BTreeSet::new();
    let at = |n: Node, k: &str| n.attribute(k).unwrap_or("").to_owned();
    let of = |n: Node, tag: &str| n.descendants().filter(|x| x.has_tag_name(tag)).map(|x| x.id()).collect::<Vec<_>>();
    let every = |tag: &str| of(doc.root(), tag).into_iter().map(|i| doc.get_node(i).unwrap()).collect::<Vec<_>>();
    // Where a class and an ascendancy begin is always taken, so not every program writes it down.
    let data = GameData::get();
    let begins = |i: u32| data.is_start(i) || data.ascendancy_node(i).is_some_and(|a| a.is_start());
    let ids = |s: String| s.split(',').filter_map(|i| i.parse().ok()).filter(|i| !begins(*i)).collect::<Vec<u32>>();
    let words = |n: Node| n.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    for b in every("Build") {
        let level = if at(b, "characterLevelAutoMode") == "true" { "by itself".into() } else { at(b, "level") };
        out.insert(format!("{} {} level {level}", at(b, "className"), at(b, "ascendClassName")));
    }
    for (tag, key) in [("Tree", "activeSpec"), ("Skills", "activeSkillSet"), ("Items", "activeItemSet")] {
        every(tag).into_iter().for_each(|n| _ = out.insert(format!("{key} {}", at(n, key))));
    }
    for (n, s) in every("Spec").into_iter().enumerate() {
        out.extend(ids(at(s, "nodes")).into_iter().map(|i| format!("tree {n}: {i}")));
        for c in s.children().filter(|c| c.tag_name().name().starts_with("WeaponSet")) {
            out.extend(ids(at(c, "nodes")).into_iter().map(|i| format!("tree {n}: {i} in {}", c.tag_name().name())));
        }
        for c in s.descendants().filter(|c| c.has_tag_name("AttributeOverride")) {
            for k in ["strNodes", "dexNodes", "intNodes"] {
                out.extend(ids(at(c, k)).into_iter().map(|i| format!("tree {n}: {i} for {k}")));
            }
        }
        out.extend(s.descendants().filter(|c| c.has_tag_name("Socket")).map(|c| format!("tree {n}: {} holds {}", at(c, "nodeId"), at(c, "itemId"))));
    }
    for s in every("SkillSet") {
        for g in s.children().filter(|g| g.has_tag_name("Skill")) {
            let given = if g.has_attribute("source") { "given " } else { "" };
            for gem in g.children().filter(|g| g.has_tag_name("Gem")) {
                out.insert(format!("{given}gem {} {} {}/{} {}", at(s, "id"), at(gem, "nameSpec"), at(gem, "level"), at(gem, "quality"), at(gem, "enabled")));
            }
            let names = g.children().filter(|g| g.has_tag_name("Gem")).map(|g| at(g, "nameSpec")).collect::<Vec<_>>();
            out.insert(format!("{given}group {} {}", at(s, "id"), names.join(", ")));
        }
    }
    let items: BTreeMap<String, String> = every("Item").into_iter().map(|i| (at(i, "id"), i.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect::<String>())).collect();
    let short =
        |id: &str| items.get(id).map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).take(if t.contains("NORMAL") || t.contains("MAGIC") { 2 } else { 3 }).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    for s in every("ItemSet") {
        for slot in s.children().filter(|c| c.has_tag_name("Slot") && at(*c, "itemId") != "0") {
            out.insert(format!("gear {} {}: {}", at(s, "id"), at(slot, "name"), short(&at(slot, "itemId"))));
        }
    }
    for i in every("ConfigSet").into_iter().flat_map(|c| c.children()).filter(|c| c.has_tag_name("Input")) {
        out.insert(format!("setting {} {}{}{}", at(i, "name"), at(i, "boolean"), at(i, "number"), at(i, "string")));
    }
    every("Notes").into_iter().filter(|n| n.parent() == Some(doc.root_element())).for_each(|n| _ = out.insert(format!("notes {}", words(n))));
    out
}
/// What Path of Building does not have after opening it, or has besides.
fn differs(e: &Engine, xml: &str) -> Result<BTreeSet<String>, String> {
    if let Answer::Failed(why) = e.answer(Ask::Open { xml: xml.to_owned(), worn: BTreeMap::new() }) {
        return Err(why);
    }
    let (wrote, has) = (facts(xml), facts(&e.saved()?));
    // Path of Building itself adds and removes the skills that items and passives give, and knows which of the others are such.
    // It also works out their level, which goes by the character's attributes.
    let given = |f: &str, b: &BTreeSet<String>| {
        let same = if f.starts_with("gem ") { f.rsplitn(3, ' ').last().map(|gem| format!("given {gem} ")) } else { None };
        b.contains(&format!("given {f}")) || same.is_some_and(|g| b.iter().any(|x| x.starts_with(&g)))
    };
    let missing = |a: &BTreeSet<String>, b: &BTreeSet<String>| a.iter().filter(|f| !f.starts_with("given ") && !b.contains(*f) && !given(f, b)).cloned().collect::<Vec<_>>();
    Ok(missing(&wrote, &has).into_iter().map(|f| format!("lost {f}")).chain(missing(&has, &wrote).into_iter().map(|f| format!("new {f}"))).collect())
}

/// Whether this is about a passive that only a jewel held in place, which the app does not count as part of the tree.
fn floats(xml: &str, fact: &str) -> bool {
    let data = GameData::get();
    let route = read_export(xml).and_then(|e| Build::from_export(e, data)).map(|b| b.route).unwrap_or_default();
    let id = fact.strip_prefix("lost tree ").and_then(|f| f.split_once(": ")?.1.split(' ').next()?.parse().ok());
    id.is_some_and(|i| data.node(i).is_some() && !route.contains_key(&i))
}

fn gem(skill: &str, support: Option<&str>, new: &str) -> What {
    What::Gem { skill: skill.into(), support: support.map(Into::into), new: new.into() }
}
#[test]
fn path_of_building_opens_a_shared_copy_unchanged() {
    let e = Engine::new().unwrap();
    let mut t = Tracker::new(Saved::default());
    let node = *t.build().route.iter().find(|(_, r)| r.1 == 20).unwrap().0;
    let (skill, support) = (t.gem_rows()[0].skill.clone(), t.gem_rows()[0].supports[0].clone());
    t.change(What::Skip { node, around: true }, "copy");
    t.change(gem(&skill, None, "Spark"), "");
    t.change(gem("Spark", Some(&support), "Heightened Curse"), "");
    t.change(What::Item { slot: "Belt".into(), name: "Headhunter".into(), base: "Heavy Belt".into() }, "");
    let first = to_xml(&share(t.build(), t.own_copy().unwrap(), None, t.data).code).unwrap();
    assert_eq!(differs(&e, &first).unwrap(), BTreeSet::new());

    // The same as an author's export, as Path of Building writes it, and then with changes of the player's own.
    let theirs = e.saved().unwrap();
    let b = Build::from_export(read_export(&theirs).unwrap(), GameData::get()).unwrap();
    t.add(Build { id: "own-1".into(), ..b });
    let end = *t.build().route.iter().max_by_key(|(_, r)| r.1).unwrap().0;
    t.change(What::Skip { node: end, around: true }, "copy-2");
    t.change(gem("Spark", None, "Arc"), "");
    t.change(What::Item { slot: "Belt".into(), name: String::new(), base: "Rawhide Belt".into() }, "");
    let s = share(t.build(), t.own_copy().unwrap(), Some(&theirs), t.data);
    assert!(s.whole);
    assert_eq!(differs(&e, &to_xml(&s.code).unwrap()).unwrap(), BTreeSet::new());
}

/// Run it with AUTOBUILD_SHARED set to the folder that core's test about popular builds filled. What Path of Building
/// changes about the author's own export when it opens that is not the app's doing.
#[test]
#[ignore = "needs codes of popular builds"]
fn path_of_building_opens_shared_popular_builds_unchanged() {
    let dir = PathBuf::from(std::env::var("AUTOBUILD_SHARED").expect("AUTOBUILD_SHARED"));
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.to_string_lossy().ends_with("-author.txt")).collect();
    all.sort();
    let read = |p: &Path, what: &str| to_xml(&std::fs::read_to_string(p.to_string_lossy().replace("author", what)).unwrap()).unwrap();
    let (next, bad, opened) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let e = Engine::new().unwrap();
                while let Some(p) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let known = differs(&e, &read(p, "author"));
                    // A changed gem makes another group of one that has a gem with an old name in it, so only the gems are compared.
                    // Path of Building has no fourth charm slot without the item or the passive that gives it.
                    let fine = |f: &String| f.contains(" group ") || f.contains(" Charm 4: ");
                    for what in ["copy", "plain"] {
                        let wrong: Vec<String> = match (differs(&e, &read(p, what)), &known) {
                            (Ok(now), Ok(known)) => now.into_iter().filter(|f| !known.contains(f) && !fine(f) && !floats(&read(p, what), f)).collect(),
                            (Err(e), Err(k)) if e == *k => continue,
                            (Err(e), _) => vec![e],
                            (Ok(_), Err(_)) => vec![],
                        };
                        opened.fetch_add(1, Ordering::Relaxed);
                        if !wrong.is_empty() {
                            bad.fetch_add(1, Ordering::Relaxed);
                            println!("{} {what}: {wrong:#?}", p.display());
                        }
                    }
                }
            });
        }
    });
    let (bad, opened) = (bad.into_inner(), opened.into_inner());
    println!("{opened} codes of {} builds opened", all.len());
    assert!(bad == 0 && opened > all.len(), "{bad} of {opened} are not the same");
}
