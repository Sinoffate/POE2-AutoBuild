//! What to try on a saved character, and in which order the answers come.

use autobuild_core::build::{Build, GemRow};
use autobuild_core::damage::Totals;
use autobuild_core::data::GameData;
use autobuild_core::improve::{Area, Change, Found, Idea, Ideas, Subject, insert};
use autobuild_core::pob::{Item, read_import};
use autobuild_core::rotation::{Choice, Plan, Uses};
use autobuild_core::tracker::{Saved, Tracker};

const RING: &str = "Rarity: RARE\nOld Loop\nSapphire Ring\nQuality: 12\nImplicits: 0\n+10 to maximum Life\n+20% to Fire Resistance\n";

/// The nodes of the sample build in the order they are taken.
fn route() -> Vec<u32> {
    let b = Build::sample();
    let mut all: Vec<_> = b.route.iter().filter(|r| r.1.0 == autobuild_core::build::Set::Shared).map(|(i, r)| (r.1, *i)).collect();
    all.sort_unstable();
    all.into_iter().map(|r| r.1).collect()
}
/// A level 50 character with the first nodes of the build, a ring and one skill with two supports.
fn save() -> String {
    let nodes: Vec<_> = route().iter().take(30).map(u32::to_string).collect();
    format!(
        r#"<PathOfBuilding2><Build level="50" className="Shadow" ascendClassName="None">
<PlayerStat stat="FireResist" value="40"/><PlayerStat stat="ColdResist" value="75"/><PlayerStat stat="ColdResistOverCap" value="20"/><PlayerStat stat="LightningResist" value="75"/></Build>
<Skills activeSkillSet="1"><SkillSet id="1"><Skill enabled="true"><Gem nameSpec="Whirling Blades" level="8" quality="0" enabled="true"/><Gem nameSpec="Brutality I" level="1" enabled="true"/><Gem nameSpec="Momentum" level="1" enabled="true"/></Skill></SkillSet></Skills>
<Tree activeSpec="2"><Spec nodes="1"/><Spec nodes="{}"><URL>x</URL><WeaponSet1 nodes=""/><WeaponSet2 nodes=""/></Spec></Tree>
<Items activeItemSet="1"><Item id="1">{RING}</Item><ItemSet id="1"><Slot name="Ring 1" itemId="1"/></ItemSet></Items></PathOfBuilding2>"#,
        nodes.join(",")
    )
}
fn item(slot: &str, name: &str, base: &str, unique: bool, mods: &[&str]) -> Item {
    Item { slot: slot.into(), name: name.into(), base: base.into(), unique, mods: mods.iter().map(|m| m.to_string()).collect(), ..Default::default() }
}
fn build() -> Build {
    let mut b = Build::sample();
    b.id = "own-1".into();
    b.items = vec![
        item("Ring 1", "New Loop", "Sapphire Ring", false, &["+30% to Fire Resistance", "+60 to maximum Life"]),
        item("Gloves", "Nowhere", "Stocky Mitts", true, &["+1 to Strength"]),
        item("Flask 1", "Lesser Life Flask", "Lesser Life Flask", false, &[]),
    ];
    let row = |skill: &str, supports: &[&str]| GemRow { skill: skill.into(), supports: supports.iter().map(|s| s.to_string()).collect(), note: String::new(), boss_supports: None, boss_note: None };
    b.gems = vec![row("Whirling Blades", &["Brutality II", "Ricochet II"]), row("Spark", &[])];
    b
}
fn subject(b: Build, xml: &str) -> Subject {
    let mut t = Tracker::new(Saved::default());
    t.add(b);
    assert!(t.import(read_import(xml, "2026/12/24 10:00:00".into(), None).unwrap()));
    let worn = t.saved.imports["Shadow"].gear.clone();
    Subject::new(&t, worn, Plan::new(t.build(), t.level(), &Choice::default())).unwrap()
}
fn ideas(b: Build, xml: &str) -> Ideas {
    subject(b, xml).ideas(xml, GameData::get()).unwrap()
}
fn of(all: &Ideas, area: Area) -> Vec<&Idea> {
    all.ideas.iter().filter(|i| i.area == area).collect()
}
fn new_save(i: &Idea) -> &str {
    let Change::Save(xml) = &i.change else { panic!("{i:?}") };
    xml
}

#[test]
fn clear_gaps_are_named_without_working_anything_out() {
    let all = ideas(build(), &save());
    let gaps: Vec<_> = all.gaps.iter().map(|g| (g.title.as_str(), g.detail.as_str())).collect();
    assert_eq!(gaps[0], ("Raise your resistances to 75%", "When you saved: Fire 40%. Your build's items add the most in: Ring 1."));
    assert_eq!(gaps[1].0, "Wear something in: Gloves");
    assert_eq!(gaps.len(), 2);
    assert_eq!(all.unknown.last().unwrap(), "Not on your character when you saved: Spark.");
}

#[test]
fn gear_is_the_builds_own_item_or_one_for_the_level() {
    let all = ideas(build(), &save());
    let gear = of(&all, Area::Gear);
    let Change::Wear { slot, item: text } = &gear[1].change else { panic!() };
    // With the quality of the worn one, because that of the build's is not known.
    assert_eq!((slot.as_str(), text.as_str()), ("Ring 1", "Rarity: RARE\nNew Loop\nSapphire Ring\nQuality: 12\nImplicits: 0\n+30% to Fire Resistance\n+60 to maximum Life\n"));
    assert_eq!(gear[1].against, "Compared with your Old Loop");
    assert!(!gear.iter().any(|g| g.title.contains("Flask")));

    // The same item is not tried, and a unique for later is named instead.
    let mut b = build();
    b.items = vec![item("Ring 1", "Old Loop", "Sapphire Ring", false, &[]), item("Helmet", "Too High", "Ancestral Tiara", true, &[])];
    let all = ideas(b, &save());
    assert!(of(&all, Area::Gear).is_empty());
    assert!(all.unknown[0].starts_with("Helmet: your build uses Too High, which needs level "), "{:?}", all.unknown);

    // Items in words become one with the best modifiers for the level, without ranges.
    let mut b = build();
    b.items = Build::sample().items;
    let all = ideas(b, &save());
    let gear = of(&all, Area::Gear);
    assert!(gear.len() > 7, "{gear:#?}");
    for g in gear {
        let Change::Wear { item, .. } = &g.change else { panic!() };
        assert!(item.starts_with("Rarity: RARE\nExample\n") && !item.contains('('), "{item}");
    }
}

#[test]
fn gems_go_up_and_supports_take_their_place() {
    let xml = save();
    let all = ideas(build(), &xml);
    let gems = of(&all, Area::Gems);
    let titles: Vec<_> = gems.iter().map(|g| g.title.as_str()).collect();
    let best = GameData::get().gem_level(50);
    assert_eq!(titles, [format!("Whirling Blades to level {best}").as_str(), "Whirling Blades with Brutality II", "Whirling Blades with Ricochet II"]);
    assert_eq!(new_save(gems[0]), xml.replace(r#"level="8""#, &format!(r#"level="{best}""#)));
    assert_eq!(gems[1].against, "Compared with Brutality I");
    assert!(new_save(gems[1]).contains(r#"nameSpec="Brutality II""#) && !new_save(gems[1]).contains(r#""Brutality I""#));
    // There is room for five at this level.
    assert_eq!(gems[2].against, "Compared with an empty socket");
    assert!(new_save(gems[2]).contains("Momentum") && new_save(gems[2]).contains("Ricochet II"));
    // Without room, one that the build does not use makes place.
    let full = xml.replace(r#"<Gem nameSpec="Momentum" level="1" enabled="true"/>"#, &["Momentum", "Heft", "Concentrated Area", "Retreat I"].map(|n| format!(r#"<Gem nameSpec="{n}" level="1"/>"#)).concat());
    let all = ideas(build(), &full);
    let last = *of(&all, Area::Gems).last().unwrap();
    assert!(last.act.contains("in the place of"), "{last:?}");
}

#[test]
fn passives_come_with_their_way_and_only_once() {
    let data = GameData::get();
    let xml = save();
    let all = ideas(build(), &xml);
    let next = of(&all, Area::Passives);
    assert!(next.len() >= 3);
    let had: Vec<u32> = route().into_iter().take(30).collect();
    let mut seen = vec![];
    for i in &next {
        // Only the tree in use changes, and what is added connects to it.
        let new = read_import(new_save(i), String::new(), None).unwrap().have;
        let mut on: Vec<u32> = had.clone();
        let mut added: Vec<u32> = new.into_iter().filter(|n| !had.contains(n)).collect();
        assert!(!added.is_empty() && i.act.contains(&format!("{} point", added.len())), "{i:?}");
        assert_eq!(data.node(*added.last().unwrap()).unwrap().name, i.title);
        seen.push(*added.last().unwrap());
        while !added.is_empty() {
            let k = added.iter().position(|n| data.links(*n).iter().any(|l| on.contains(l))).expect("connected");
            on.push(added.remove(k));
        }
        assert!(new_save(i).contains(r#"<Spec nodes="1"/>"#) && new_save(i).contains("<AttributeOverride "));
    }
    seen.dedup();
    assert_eq!(seen.len(), next.len());
}

#[test]
fn the_order_goes_by_damage_and_survival() {
    let s = subject(build(), &save());
    let all = s.ideas(&save(), GameData::get()).unwrap();
    let ring = of(&all, Area::Gear)[1];
    let totals = |dps: f64, hit: f64| Totals::from([("DPS".into(), dps), ("Life".into(), hit), ("PhysicalMaximumHitTaken".into(), hit)]);
    let none = Uses::new();
    let judge = |i: &Idea, dps, hit| s.judge(i, "Whirling Blades", (&totals(100.0, 100.0), &none), (&totals(dps, hit), &none)).unwrap();

    // Fire resistance goes from 40% to 50%, which counts although no total shows it.
    let r = judge(ring, 100.0, 100.0);
    assert!(r.helps() && r.effects.iter().any(|e| e.text == "+10% fire resistance" && e.good == Some(true)), "{r:?}");
    // The line that puts it there is shown, and nothing that stays the same.
    assert!(r.effects.iter().any(|e| e.text.ends_with("elemental hits you survive, on average")) && !r.effects.iter().any(|e| e.text.starts_with("About the same")), "{r:?}");
    let gem = of(&all, Area::Gems)[0];
    assert!(!judge(gem, 101.0, 100.0).helps() && judge(gem, 110.0, 100.0).helps() && judge(gem, 100.0, 110.0).helps() && !judge(gem, 80.0, 100.0).helps());

    // Without any damage afterwards, another skill was chosen.
    assert!(s.judge(gem, "Whirling Blades", (&totals(100.0, 100.0), &none), (&Totals::new(), &none)).is_err());

    let mut found: Vec<Found> = vec![];
    for dps in [105.0, 150.0, 90.0, 120.0] {
        insert(&mut found, judge(gem, dps, 100.0));
    }
    assert_eq!(found.iter().map(|f| f.score.round()).collect::<Vec<_>>(), [50.0, 20.0, 5.0, -10.0]);
}

#[test]
fn a_build_can_hold_anything() {
    let mut b = build();
    b.gems[0].supports = vec!["\"><x>".into(), "Brutality II".into()];
    b.items[0].mods = vec!["{range:0.5}(1-".into(), "]]></Item>".into()];
    let all = ideas(b, &save());
    for i in &all.ideas {
        if let Change::Save(xml) = &i.change {
            read_import(xml, String::new(), None).unwrap();
        }
    }
    let s = subject(build(), &save());
    for xml in ["", "<x/>", r#"<PathOfBuilding2><Build level="50" className="Shadow"/></PathOfBuilding2>"#] {
        assert!(s.ideas(xml, GameData::get()).is_ok_and(|i| of(&i, Area::Gems).is_empty() && of(&i, Area::Passives).is_empty()) || !xml.contains("Build"));
    }
}

#[test]
fn a_weapon_for_both_hands_leaves_no_gap_in_the_off_hand() {
    let mut b = build();
    b.items = Build::sample().items;
    let staff = r#"<Item id="2">Rarity: RARE
Long Stick
Long Quarterstaff
Implicits: 0</Item><ItemSet id="1"><Slot name="Weapon 1" itemId="2"/>"#;
    let names = |all: &Ideas| format!("{:?} {:?}", all.gaps, of(all, Area::Gear).iter().map(|g| g.title.clone()).collect::<Vec<_>>());
    assert!(names(&ideas(b.clone(), &save())).contains("Off hand"));
    let all = names(&ideas(b, &save().replace(r#"<ItemSet id="1">"#, staff)));
    assert!(all.contains("Main hand") && !all.contains("Off hand"), "{all}");
}
