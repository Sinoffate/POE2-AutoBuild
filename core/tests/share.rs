//! The player's own copy as a Path of Building code: only the changes differ from the author's export, and the author is named.

use autobuild_core::build::{Build, Credit, GemRow, Set};
use autobuild_core::data::GameData;
use autobuild_core::market::Hit;
use autobuild_core::own_copy::What;
use autobuild_core::pob::{decode, encode, read_export, to_xml};
use autobuild_core::share::{Shared, share};
use autobuild_core::sources::{Found, builds};
use autobuild_core::tracker::{Saved, Tracker};
use std::collections::BTreeMap;

fn follow(b: &Build) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    if !b.is_sample() {
        t.add(b.clone());
    }
    t
}
fn shared(t: &Tracker, export: Option<&str>) -> Shared {
    share(t.build(), t.own_copy().expect("a copy"), export, t.data)
}
fn read(xml: &str) -> Build {
    Build::from_export(read_export(xml).unwrap(), GameData::get()).unwrap()
}
fn tree(b: &Build) -> BTreeMap<u32, Set> {
    b.route.iter().map(|(i, r)| (*i, r.0)).collect()
}
fn gems(rows: &[GemRow]) -> Vec<(&str, &[String])> {
    rows.iter().map(|r| (r.skill.as_str(), &r.supports[..])).collect()
}
fn gem(skill: &str, support: Option<&str>, new: &str) -> What {
    What::Gem { skill: skill.into(), support: support.map(Into::into), new: new.into() }
}
fn item(slot: &str, name: &str, base: &str) -> What {
    What::Item { slot: slot.into(), name: name.into(), base: base.into() }
}

/// An author's export, with the sample's tree and what else a real one has.
fn export() -> String {
    let b = Build::sample();
    let list = |set: Option<Set>| b.route.iter().filter(|(_, r)| set.is_none_or(|s| s == r.0)).map(|(i, _)| i.to_string()).collect::<Vec<_>>().join(",");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
	<Build ascendClassName="Infiltrator" className="Shadow" level="92" mainSocketGroup="1" targetVersion="0_1"><PlayerStat stat="Life" value="1234"/><FullDPSSkill stat="Spark" value="5"/><Spectre id="Metadata/Monsters/Some"/></Build>
	<Config activeConfigSet="1"><ConfigSet id="1" title="Default"><Input boolean="true" name="conditionEnemyShocked"/></ConfigSet></Config>
	<Import lastAccountHash="aaaa" lastCharacterHash="bbbb" lastLeague="Standard"/>
	<Items activeItemSet="2">
		<Item id="3">
			Rarity: RARE
Doom Veil
Hewn Mask
Quality: 20
Implicits: 0
+90 to maximum Life
80% increased Evasion Rating
		</Item>
		<Item id="7">Rarity: UNIQUE
Headhunter
Heavy Belt
Implicits: 0
+50 to maximum Life</Item>
		<ItemSet id="1" title="Early"><Slot itemId="3" itemPbURL="" name="Helmet"/></ItemSet>
		<ItemSet id="2" title="Late"><Slot name="Helmet" itemId="3"/><Slot itemId="7" itemPbURL="https://example.com" name="Belt"/></ItemSet>
	</Items>
	<Notes>
		Thanks for &lt;reading&gt;.
	</Notes>
	<Party destination="All"><ImportedText name="EditAuras">A friend&apos;s name</ImportedText></Party>
	<Skills activeSkillSet="1">
		<SkillSet id="1" title="Late">
			<Skill enabled="true" label="Main" mainActiveSkill="1"><Gem enabled="true" level="19" quality="13" gemId="Metadata/Items/Gems/SkillGemSpark" variantId="Spark" skillId="SparkPlayer" skillPart="2" nameSpec="Spark"><StatSetIndex grantedEffect="SparkPlayer" index="1"/></Gem><Gem enabled="true" level="1" quality="0" nameSpec="Chain II"/><Gem enabled="true" level="1" quality="0" nameSpec="Heft"/></Skill>
			<Skill enabled="true" slot="Weapon 1" source="Item:1:Bow"><Gem enabled="true" level="11" nameSpec="Arc"/></Skill>
			<Skill enabled="false"><Gem enabled="true" level="4" nameSpec="Spark"/></Skill>
		</SkillSet>
		<SkillSet id="2" title="Early"><Skill enabled="true"><Gem enabled="true" level="3" nameSpec="Spark"/><Gem enabled="true" level="1" nameSpec="Heft"/></Skill></SkillSet>
	</Skills>
	<Tree activeSpec="2">
		<Spec title="Early" treeVersion="1_0" classInternalId="4" ascendancyInternalId="Shadow1" nodes="1,2,3"><URL>https://www.pathofexile.com/early</URL></Spec>
		<Spec title="Late" treeVersion="1_0" classInternalId="4" ascendancyInternalId="Shadow1" nodes="{},999999"><URL>https://www.pathofexile.com/late</URL><WeaponSet1 nodes="{}"/><WeaponSet2 nodes="{}"/><Sockets/><Overrides><AttributeOverride strNodes="{}" dexNodes="" intNodes=""/></Overrides></Spec>
	</Tree>
</PathOfBuilding2>"#,
        list(None),
        list(Some(Set::One)),
        list(Some(Set::Two)),
        b.attributes.keys().map(u32::to_string).collect::<Vec<_>>().join(","),
    )
}
fn theirs() -> Build {
    Build { id: "own-1".into(), name: "Spark <3 Infiltrator".into(), credit: Credit::typed("Some & Body"), url: Some("https://pobb.in/abcde".into()), ..read(&export()) }
}

#[test]
fn a_code_is_written_as_path_of_building_does() {
    let xml = export();
    let code = encode(&xml);
    assert!(code.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_=".contains(&b)) && code.len().is_multiple_of(4));
    assert_eq!((decode(&code).unwrap(), code.len() < xml.len()), (xml, true));
}

#[test]
fn only_the_changes_differ_from_the_authors_export() {
    let xml = export();
    let mut t = follow(&theirs());
    let end = *t.build().route.iter().filter(|(i, r)| r.0 == Set::Shared && t.skip(**i).is_some_and(|s| s.cut.is_empty())).max_by_key(|(_, r)| r.1).unwrap().0;
    t.change(What::Skip { node: end, around: false }, "copy");
    t.change(gem("Spark", None, "Ice Nova"), "");
    t.change(gem("Ice Nova", Some("Heft"), "Brutality II"), "");
    t.change(item("Belt", "", "Rawhide Belt"), "");
    assert_eq!(t.own_copy().unwrap().changes.len(), 4);
    let s = shared(&t, Some(&xml));
    assert!(s.whole);
    let new = to_xml(&s.code).unwrap();

    let (b, copy) = (read(&new), t.build());
    assert_eq!((tree(&b), b.ascendancy_nodes.len()), (tree(copy), copy.ascendancy_nodes.len()));
    assert_eq!(b.gem_sets.iter().map(|g| gems(g)).collect::<Vec<_>>(), copy.gem_sets.iter().map(|g| gems(g)).collect::<Vec<_>>());
    assert_eq!(b.item_sets[0], copy.item_sets[0]);
    assert_eq!((b.item_sets[1][0].clone(), b.item_sets[1][1].name.as_str()), (copy.item_sets[1][0].clone(), "Rawhide Belt"));

    for kept in [
        "Quality: 20",
        "Headhunter",
        "conditionEnemyShocked",
        "<Spectre id=",
        "nodes=\"1,2,3\"><URL>https://www.pathofexile.com/early",
        "999999", // what the app does not know stays
        "<Skill enabled=\"false\"><Gem enabled=\"true\" level=\"4\" nameSpec=\"Spark\"/></Skill>",
        "Thanks for &lt;reading&gt;.",
    ] {
        assert!(new.contains(kept), "{kept}");
    }
    let ice = new.lines().find(|l| l.contains("label=\"Main\"")).unwrap();
    assert!(ice.contains("level=\"19\"") && ice.contains("quality=\"13\"") && !ice.contains("SkillGemSpark") && !ice.contains("SparkPlayer") && !ice.contains("skillPart"), "{ice}");
    for gone in ["passive-skill-tree/late", "exile.com/late", "PlayerStat", "FullDPSSkill", "lastCharacterHash", "lastAccountHash", "friend"] {
        assert!(!new.contains(gone), "{gone}");
    }
    // Nothing else is touched: these parts are the same to the last letter.
    let part = |x: &str, from: &str, to: &str| x[x.find(from).unwrap()..x.find(to).unwrap()].to_owned();
    assert_eq!(part(&new, "<Config", "</Config>"), part(&xml, "<Config", "</Config>"));
}

#[test]
fn the_author_and_the_changes_are_in_the_notes() {
    let mut t = follow(&theirs());
    let node = *t.build().route.keys().next().unwrap();
    t.change(What::Skip { node, around: true }, "copy");
    t.change(gem("Spark", None, "Ice Nova"), "");
    t.change(item("Belt", "", "Rawhide Belt"), "");
    let name = &t.data.node(node).unwrap().name;
    // Also when the export is gone.
    for export in [Some(export()), None] {
        let notes = read_export(&to_xml(&shared(&t, export.as_deref()).code).unwrap()).unwrap().notes;
        for said in ["changed copy", "Spark <3 Infiltrator", "Some & Body", "https://pobb.in/abcde", &format!("Without {name}"), "Ice Nova instead of Spark", "Belt: Rawhide Belt", "Thanks for <reading>."] {
            assert!(notes.contains(said), "{said}: {notes}");
        }
        assert!(notes.find("Some & Body") < notes.find("Thanks for"));
    }
}

#[test]
fn the_sample_is_shared_without_an_export() {
    let mut t = follow(&Build::sample());
    let node = *t.build().route.iter().find(|(_, r)| r.1 == 20).unwrap().0;
    t.change(What::Skip { node, around: true }, "copy");
    let u = Hit::Unique(match t.items_for("Belt", "headhunter", 1)[0] {
        Hit::Unique(u) => u,
        _ => panic!(),
    });
    let Hit::Unique(u) = u else { panic!() };
    t.change(item("Belt", &u.name, &u.base), "");
    let s = shared(&t, None);
    assert!(!s.whole);
    let b = read(&to_xml(&s.code).unwrap());
    let copy = t.build();
    assert_eq!((b.class.as_str(), b.ascendancy.as_str(), tree(&b), &b.attributes), ("Shadow", "Infiltrator", tree(copy), &copy.attributes));
    assert_eq!((b.ascendancy_nodes.len(), gems(&b.gems)), (copy.ascendancy_nodes.len(), gems(&copy.gems)));
    // Its other items are only wishes, which no program can wear, so they are in words.
    assert_eq!(b.items.iter().map(|i| (i.slot.as_str(), i.name.as_str(), i.unique)).collect::<Vec<_>>(), [("Belt", "Headhunter", true)]);
    assert!(b.notes.contains("Helmet: Energy shield, Critical hit chance, Resistances"), "{}", b.notes);
    let (author, link) = &Build::sample().guide.unwrap().sources[0];
    assert!(b.notes.contains(author) && b.notes.contains(link));
}

#[test]
fn an_export_that_is_not_the_one_is_not_used() {
    let mut t = follow(&theirs());
    t.change(gem("Spark", None, "Ice Nova"), "copy");
    for other in [export().replace("nameSpec=\"Spark\"", "nameSpec=\"Arc\""), export().replace(",10944,", ","), "<a/>".into(), String::new()] {
        let s = shared(&t, Some(&other));
        assert!(!s.whole);
        let b = read(&to_xml(&s.code).unwrap());
        assert_eq!((tree(&b), gems(&b.gems)[0].0), (tree(t.build()), "Ice Nova"));
    }
}

#[test]
fn a_build_kept_without_its_sets_changes_the_ones_in_use() {
    // Builds that were added before the app knew about sets only have the author's open one.
    let xml = export().replace("activeSkillSet=\"1\"", "activeSkillSet=\"2\"");
    let mut b = theirs();
    (b.gems, b.items) = (b.gem_sets[1].clone(), b.item_sets[1].clone());
    (b.gem_sets, b.item_sets) = (vec![], vec![]);
    let (early, late) = (theirs().item_sets[0].clone(), theirs().gem_sets[0].clone());
    let mut t = follow(&b);
    t.change(gem("Spark", None, "Ice Nova"), "copy");
    t.change(item("Helmet", "", "Face Mask"), "");
    let s = shared(&t, Some(&xml));
    assert!(s.whole);
    let now = read(&to_xml(&s.code).unwrap());
    assert_eq!((&now.gem_sets[0], &now.item_sets[0]), (&late, &early));
    assert_eq!((gems(&now.gem_sets[1])[0].0, now.item_sets[1].len()), ("Ice Nova", 2));
    assert!(now.item_sets[1].iter().any(|i| i.slot == "Helmet" && i.name == "Face Mask") && now.item_sets[1].iter().any(|i| i.name == "Headhunter"));
}

#[test]
fn an_odd_export_gives_a_code_too() {
    // The same slot twice in a set, which both change. The app would wait forever if this failed on its thread.
    let twice = "<Slot name=\"Helmet\" itemId=\"3\"/>";
    let xml = export().replace(twice, &twice.repeat(2));
    let mut t = follow(&read(&xml));
    t.change(item("Helmet", "", "Face Mask"), "copy");
    let s = shared(&t, Some(&xml));
    let now = read(&to_xml(&s.code).unwrap());
    assert!(!s.whole && now.item_sets[1].iter().any(|i| i.slot == "Helmet" && i.name == "Face Mask"));
}

/// The same numbers every time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}
/// Run it with AUTOBUILD_POPULAR set to the app's popular.json, and AUTOBUILD_SHARED to a folder to keep the codes in, which the
/// engine's own test then opens. Other people's builds do not belong in this repository.
#[test]
#[ignore = "needs a list of popular builds"]
fn popular_builds_are_shared_whole_after_any_change() {
    let found: Found = serde_json::from_slice(&std::fs::read(std::env::var("AUTOBUILD_POPULAR").expect("AUTOBUILD_POPULAR")).unwrap()).unwrap();
    let keep = std::env::var("AUTOBUILD_SHARED").ok();
    let all = builds(&found, GameData::get()).0;
    let bad = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for (k, part) in all.chunks(all.len().div_ceil(4)).enumerate() {
            let (found, bad, keep) = (&found, &bad, &keep);
            s.spawn(move || {
                for (n, b) in part.iter().enumerate() {
                    let xml = to_xml(&found.items.iter().find(|i| i.url == b.id).unwrap().code).unwrap();
                    let (mut t, mut dice) = (follow(b), Dice(7 + n as u64));
                    for _ in 0..8 {
                        let t = &mut t;
                        match dice.roll(3) {
                            0 => {
                                let ids: Vec<u32> = t.build().route.keys().copied().collect();
                                t.change(What::Skip { node: ids[dice.roll(ids.len())], around: true }, "copy");
                            }
                            1 if !t.gem_rows().is_empty() => {
                                let row = t.gem_rows()[dice.roll(t.gem_rows().len())].clone();
                                let old = (!row.supports.is_empty() && dice.roll(2) == 0).then(|| row.supports[dice.roll(row.supports.len())].clone());
                                let new: Vec<String> = t.gems_for(&row.skill, old.as_deref(), ["a", "e", "r"][dice.roll(3)], 50).iter().map(|g| g.name.clone()).collect();
                                if !new.is_empty() {
                                    t.change(gem(&row.skill, old.as_deref(), &new[dice.roll(new.len())]), "copy");
                                }
                            }
                            _ if !t.build().items.is_empty() => {
                                let slot = t.build().items[dice.roll(t.build().items.len())].slot.clone();
                                let all = t.items_for(&slot, ["er", "an", "st"][dice.roll(3)], 40);
                                if !all.is_empty() {
                                    let what = match &all[dice.roll(all.len())] {
                                        Hit::Unique(u) => item(&slot, &u.name, &u.base),
                                        Hit::Base(b) => item(&slot, "", &b.name),
                                        Hit::Stat(_) => panic!("only items"),
                                    };
                                    t.change(what, "copy");
                                }
                            }
                            _ => {}
                        }
                    }
                    if t.own_copy().is_none() {
                        continue;
                    }
                    let s = shared(&t, Some(&xml));
                    // With almost no tree left, or with passives of an older one, the app would read something else from it.
                    let odd = t.build().route.len() < 15 || b.lost > 0;
                    if !s.whole && !odd {
                        bad.lock().unwrap().push(format!("{} {}", b.id, b.name));
                    }
                    if let Some(dir) = keep {
                        let at = |what| std::path::Path::new(dir).join(format!("{k}-{n:02}-{what}.txt"));
                        std::fs::write(at("author"), encode(&xml)).unwrap();
                        std::fs::write(at("copy"), &s.code).unwrap();
                        std::fs::write(at("plain"), shared(&t, None).code).unwrap();
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{} of {}: {bad:#?}", bad.len(), all.len());
}
