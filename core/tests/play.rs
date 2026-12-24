//! Plays through made-up sessions and checks what the app would say.

use autobuild_core::data::GameData;
use autobuild_core::follow::{LogUpdate, follow_log};
use autobuild_core::log::{Event, parse};
use autobuild_core::overlay::{Panel, Placement, Signal};
use autobuild_core::pob;
use autobuild_core::tracker::{Saved, Section, Tracker};
use base64::Engine;
use std::io::Write;
use std::sync::mpsc;
use std::time::Duration;

fn at(minute: u32) -> String {
    format!("2026/12/20 {:02}:{:02}:00", minute / 60, minute % 60)
}
fn level(m: u32, name: &str, class: &str, level: u8) -> Event {
    Event::Level { at: at(m), name: name.into(), class: class.into(), level }
}
fn take(m: u32, id: u32) -> Event {
    Event::Take { at: at(m), key: GameData::get().node(id).unwrap().key.clone() }
}
/// The sample build, levelled along its own route.
fn playing(to: u8, points: usize) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    let mut route: Vec<_> = t.build().route.iter().filter(|r| r.1.0 == autobuild_core::build::Set::Shared).map(|(i, r)| (r.1, *i)).collect();
    route.sort();
    t.live = true;
    let mut ev = vec![];
    for l in 2..=to {
        ev.push(level(l as u32 * 5, "Tester", if l > 21 { "Infiltrator" } else { "Shadow" }, l));
        if let Some((_, id)) = route.get(l as usize - 2).filter(|_| (l as usize - 2) < points) {
            ev.push(take(l as u32 * 5 + 1, *id));
        }
    }
    t.feed(ev);
    t
}

#[test]
fn chat_is_never_kept() {
    let head = "2026/12/20 10:00:00 123 abc [INFO Client 42]";
    assert!(parse(&format!("{head} #Someone: You have received a gift")).is_none());
    assert!(parse(&format!("{head} @From Bob: is now level 3")).is_none());
    assert!(parse(&format!("{head} : Bob (Witch) is now level 3\r\n")).is_some());
}

#[test]
fn starts_by_asking_to_connect() {
    let t = Tracker::new(Saved::default());
    assert_eq!(t.steps[0].go, Some(Section::Connect));
    assert!(t.builds().next().unwrap().is_sample());
}

#[test]
fn unspent_points_come_first_and_move_on_when_spent() {
    let mut t = playing(12, 9);
    let me = t.me.clone().unwrap();
    assert_eq!((me.level, me.known, me.free), (12, 9, Some(2)));
    let first = t.steps[0].clone();
    assert!(first.title.starts_with("Take "), "{first:?}");
    assert_eq!(first.when, "", "there is a point for it");
    assert_eq!(t.next_path, first.ids);
    let took = t.feed(vec![take(100, first.ids[0])]);
    assert_eq!(took, Some(first.ids[0]));
    assert!(t.got(first.ids[0]) && !t.next_path.contains(&first.ids[0]));
    assert_eq!(t.me.unwrap().free, Some(1));
}

#[test]
fn a_full_session_never_loses_the_tree() {
    for l in [2, 10, 22, 35, 60, 90] {
        let t = playing(l, 200);
        let me = t.me.as_ref().unwrap();
        assert!(t.own() && t.guessed.is_empty(), "level {l}");
        assert_eq!(me.known, (l as usize - 1).min(t.build().route.values().filter(|r| r.0 == autobuild_core::build::Set::Shared).count()));
        assert!(!t.steps.is_empty());
    }
}

#[test]
fn rewards_show_in_their_zone_and_tick_themselves() {
    let mut t = playing(12, 11);
    let area = |m| Event::Area { at: at(m), level: 11, id: "G1_12".into(), seed: None };
    t.feed(vec![area(100)]);
    assert_eq!(t.act(), Some(1));
    let here = |t: &Tracker| t.steps.iter().any(|s| s.title.starts_with("Here in Freythorn: Kill"));
    assert!(here(&t));
    t.feed(vec![Event::Gain { at: at(101), text: "+30 to Spirit".into() }]);
    assert!(!here(&t));
}

/// Two zones give the same lightning resistance.
#[test]
fn the_blind_beast_counts_for_its_own_zone() {
    let mut t = playing(46, 45);
    let has = |t: &Tracker, area: &str| t.has_reward(GameData::get().rewards.iter().find(|r| r.area == area).unwrap());
    for (m, area, level) in [(100, "G2_9_2", 30), (110, "G4_1_1", 46)] {
        t.feed(vec![Event::Area { at: at(m), level, id: area.into(), seed: None }]);
        assert!(!has(&t, area));
        t.feed(vec![Event::Gain { at: at(m + 1), text: "+10% to Lightning Resistance".into() }]);
        assert!(has(&t, area));
        assert_eq!(has(&t, "G4_1_1"), area == "G4_1_1");
    }
}

#[test]
fn ticks_can_be_undone() {
    let mut t = playing(22, 21);
    let s = t.steps.iter().find(|s| s.title.starts_with("Get ")).unwrap().clone();
    let key = s.tick.clone().unwrap();
    t.tick(&key, Some(true));
    assert!(!t.steps.contains(&s));
    t.tick(&key, None);
    assert!(t.steps.contains(&s));
}

fn export() -> String {
    let data = GameData::get();
    let class = data.class("Witch").unwrap();
    let mut nodes = vec![class.start];
    let mut i = 0;
    while nodes.len() < 30 {
        for j in data.links(nodes[i]) {
            if !nodes.contains(j) && !data.is_start(*j) {
                nodes.push(*j);
            }
        }
        i += 1;
    }
    let list = nodes.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    format!(
        r#"<?xml version="1.0"?><PathOfBuilding2><Build level="92" className="Witch" ascendClassName="Lich" mainSocketGroup="1"><PlayerStat stat="FireResist" value="40"/></Build>
        <Tree activeSpec="1"><Spec nodes="{list}"/></Tree>
        <Skills activeSkillSet="1"><SkillSet id="1"><Skill enabled="true"><Gem nameSpec="Spark" enabled="true"/><Gem nameSpec="Chain II" enabled="true"/></Skill></SkillSet></Skills>
        <Items activeItemSet="1"><Item id="1">Rarity: UNIQUE
Test Crown
Iron Circlet
Unique ID: x
{{tags:life}}+50 to maximum Life
</Item><ItemSet id="1"><Slot name="Helmet" itemId="1"/></ItemSet></Items><Notes>^1Hello ^xFF0000there</Notes></PathOfBuilding2>"#
    )
}
fn encode(xml: &str) -> String {
    let mut z = flate2::write::ZlibEncoder::new(vec![], Default::default());
    z.write_all(xml.as_bytes()).unwrap();
    base64::engine::general_purpose::URL_SAFE.encode(z.finish().unwrap())
}

#[test]
fn any_class_can_be_imported_and_followed() {
    let xml = pob::to_xml(&encode(&export())).unwrap();
    let e = pob::read_export(&xml).unwrap();
    assert_eq!((e.notes.as_str(), e.items[0].name.as_str(), e.items[0].unique), ("Hello there", "Test Crown", true));
    assert_eq!(e.items[0].mods, ["+50 to maximum Life"]);
    let mut b = autobuild_core::build::Build::from_export(e, GameData::get()).unwrap();
    assert_eq!(b.name, "Spark Lich");
    b.id = "w".into();
    let mut t = playing(12, 5);
    t.add(b);
    t.pick("sample");
    // Logging in on a Witch switches to the Witch build, and back again.
    t.feed(vec![level(1000, "Hexer", "Witch", 2)]);
    assert_eq!(t.build().id, "w");
    t.feed(vec![level(1100, "Tester", "Shadow", 13)]);
    assert_eq!(t.build().id, "sample");
    // What was saved loads again.
    let saved: Saved = serde_json::from_str(&serde_json::to_string(&t.saved).unwrap()).unwrap();
    assert_eq!(Tracker::new(saved).builds().count(), 2);
}

#[test]
fn bad_codes_are_explained() {
    assert!(pob::to_xml("not a code!").is_err());
    assert!(pob::to_xml(&encode(&export())[..200]).is_err());
    assert!(pob::read_export("<PathOfBuilding><Build/></PathOfBuilding>").is_err());
}

#[test]
fn a_saved_character_is_the_baseline() {
    let mut t = playing(12, 0);
    let xml = export().replace("Witch", "Shadow").replace("Lich", "Infiltrator");
    let mut i = pob::read_import(&xml, at(130), None).unwrap();
    i.have = playing(12, 6).me.unwrap().have.into_iter().collect();
    assert!(t.import(i.clone()) && !t.import(i));
    assert_eq!(t.me.as_ref().unwrap().known, 6);
}

#[test]
fn the_log_is_followed_as_it_grows() {
    let path = std::env::temp_dir().join(format!("autobuild-{}.txt", std::process::id()));
    let line = |l: u8| format!("2026/12/20 10:00:00 1 a [INFO Client 1] : Bob (Witch) is now level {l}\r\n");
    std::fs::write(&path, line(2)).unwrap();
    let (tx, rx) = mpsc::channel();
    let f = follow_log(path.clone(), None, Duration::from_millis(10), move |u| {
        let _ = tx.send(u);
    });
    let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let is_level = |u, want| matches!(u, LogUpdate::Read(r) if matches!(r.events[..], [Event::Level { level, .. }] if level == want));
    assert!(is_level(next(), 2));
    assert!(matches!(next(), LogUpdate::Live));
    // Half a line waits for its other half.
    let mut h = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    let (a, b) = (line(3)[..40].to_owned(), line(3)[40..].to_owned());
    h.write_all(a.as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    h.write_all(b.as_bytes()).unwrap();
    assert!(is_level(next(), 3));
    std::fs::write(&path, "").unwrap();
    assert!(matches!(next(), LogUpdate::Read(r) if r.whole && r.events.is_empty()));
    drop(f);
    let _ = std::fs::remove_file(path);
}

#[test]
fn the_box_lands_on_the_next_node() {
    let (data, t) = (GameData::get(), playing(30, 20));
    let (scale, off) = (0.07, (900.0, 500.0));
    let on_screen = |id: u32| {
        let n = data.node(id).unwrap();
        (n.x * scale + off.0, n.y * scale + off.1)
    };
    let have: Vec<u32> = t.me.as_ref().unwrap().have.iter().copied().collect();
    let far = *have.iter().max_by(|a, b| (on_screen(**a).0 - on_screen(have[0]).0).abs().total_cmp(&(on_screen(**b).0 - on_screen(have[0]).0).abs())).unwrap();
    let mut p = Placement::default();
    assert!(p.calibrate(data, (have[0], on_screen(have[0])), (far, on_screen(far)), 0.0));
    let (got, want) = (p.position(data, t.next_path[0]).unwrap(), on_screen(t.next_path[0]));
    assert!((got.0 - want.0).hypot(got.1 - want.1) < 1.0);
    assert!(!p.calibrate(data, (have[0], on_screen(far)), (far, on_screen(have[0])), 0.0), "swapped points are refused");
}

#[test]
fn the_box_shows_only_while_the_tree_is_open() {
    let mut p = Panel::default();
    let mut go = |s: &[Signal]| {
        s.iter().for_each(|s| p.signal(*s));
        p.visible()
    };
    assert!(go(&[Signal::TreeKey]));
    assert!(!go(&[Signal::Escape]));
    assert!(!go(&[Signal::Enter, Signal::TreeKey]), "typing in chat");
    assert!(go(&[Signal::Enter, Signal::TreeKey]));
    assert!(!go(&[Signal::Front(false)]));
    assert!(go(&[Signal::Front(true)]));
    assert!(!go(&[Signal::Zone]));
    assert!(go(&[Signal::Spent]));
}

#[test]
fn an_item_keeps_only_the_lines_it_has_now() {
    let item = "Rarity: UNIQUE\nTest Crown\nIron Circlet\nVariant: Old\nVariant: Current\nSelected Variant: 2\nImplicits: 2\n{variant:1}+5 to Strength\n{rune}+7 to Strength\n{variant:1}+50 to maximum Life\n{variant:1,2}{tags:life}+60 to maximum Life\nEvasion Rating is doubled\nCorrupted\n";
    let xml = export();
    let (a, b) = (xml.find("Rarity: UNIQUE").unwrap(), xml.find("</Item>").unwrap());
    let e = pob::read_export(&format!("{}{item}{}", &xml[..a], &xml[b..])).unwrap();
    assert_eq!(e.items[0].mods, ["+7 to Strength", "+60 to maximum Life", "Evasion Rating is doubled"]);
    assert_eq!(e.items[0].implicits, 1);
}

#[test]
fn a_very_long_name_or_line_is_cut() {
    let long = "x".repeat(5_000);
    let xml = export();
    let (a, b) = (xml.find("Rarity: UNIQUE").unwrap(), xml.find("</Item>").unwrap());
    let e = pob::read_export(&format!("{}Rarity: UNIQUE\n{long}\n{long}\nImplicits: 0\n{long}\n{}", &xml[..a], &xml[b..])).unwrap();
    let i = &e.items[0];
    assert_eq!([i.name.len(), i.base.len(), i.mods[0].len()], [300; 3]);
}

#[test]
fn a_build_with_countless_slots_stays_small() {
    let slots = r#"<Slot name="Ring 1" itemId="1"/>"#.repeat(50_000);
    let xml = format!(r#"<PathOfBuilding2><Build level="1" className="Witch"/><Items><Item id="1">Rarity: NORMAL</Item><ItemSet id="1">{slots}</ItemSet></Items></PathOfBuilding2>"#);
    assert_eq!(pob::read_export(&xml).unwrap().items.len(), 200);
}

#[test]
fn a_new_text_size_keeps_the_box_on_its_node() {
    let data = GameData::get();
    let (a, b, c) = (&data.nodes[10], &data.nodes[400], &data.nodes[900]);
    let at = |n: &autobuild_core::data::Node| (600.0 + (n.x - a.x) * 0.1, 400.0 + (n.y - a.y) * 0.1);
    let mut p = Placement::default();
    assert!(p.calibrate(data, (a.id, at(a)), (b.id, at(b)), 0.0));
    let was = p.position(data, c.id).unwrap();
    p.rescale(1.5);
    let now = p.position(data, c.id).unwrap();
    assert!((now.0 * 1.5 - was.0).hypot(now.1 * 1.5 - was.1) < 0.1, "{was:?} {now:?}");
}
