//! What the apps of a party tell each other: a full party, broken and hostile states, leaving, restarts, and two versions.

use autobuild_core::build::{Build, GemRow};
use autobuild_core::items::ItemData;
use autobuild_core::log::Event;
use autobuild_core::loot::{Kind, Want, wants};
use autobuild_core::party::{AGAIN, COLOURS, Key, MOST_BYTES, NAME, ONLINE, PAUSE, Party, Refused, Saved as File, Shared, is_name};
use autobuild_core::pob::Item;
use autobuild_core::route::Route;
use autobuild_core::tracker::{Saved, Step, Tracker, gem_key};
use serde_json::{Value, json};

/// Some moment, in milliseconds since 1970.
const NOW: u64 = 1_798_000_000_000;
const DAY: u64 = 86_400_000;
fn key(n: u8) -> Key {
    [n; 32]
}
fn plays(t: &mut Tracker, name: &str, class: &str, level: u8, hour: u32) {
    t.live = true;
    t.feed(vec![
        Event::Away { at: format!("2026/12/20 {hour:02}:00:00") },
        Event::Area { at: format!("2026/12/20 {hour:02}:01:00"), level: 1, id: "G1_1".into(), seed: None },
        Event::Level { at: format!("2026/12/20 {hour:02}:30:00"), name: name.into(), class: class.into(), level },
    ]);
}
fn playing(level: u8) -> Tracker {
    let mut t = Tracker::new(Saved::default());
    plays(&mut t, "Secretname", "Shadow", level, 1);
    t
}
/// The same needs, whatever is said about them.
fn same(a: &[Want], b: &[Want]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.kind, a.names(), a.gem_level()) == (b.kind, b.names(), b.gem_level()))
}
fn shared(t: &Tracker) -> Shared {
    Shared::of(t, "Ana", 1).unwrap()
}
/// Takes in a state that was made just now.
fn hear(p: &mut Party, k: u8, bytes: &[u8], now: u64) -> Result<(), Refused> {
    p.receive(key(k), bytes, now, now)
}
/// What an app sends for the first time.
fn state(name: &str, colour: u8, t: &Tracker, now: u64) -> Vec<u8> {
    Party::new(name, colour).unwrap().tell(t, now).unwrap()
}
fn here(name: &str, colour: u8, now: u64) -> Vec<u8> {
    state(name, colour, &playing(20), now)
}
/// A party with these members, who have said nothing yet.
fn party(keys: std::ops::Range<u8>) -> Party {
    let mut p = Party::new("Me", 0).unwrap();
    p.list(&keys.map(key).collect::<Vec<_>>());
    p
}
/// What arrives of a state.
fn read(bytes: &[u8]) -> Result<Shared, Refused> {
    let mut p = party(1..2);
    hear(&mut p, 1, bytes, NOW)?;
    Ok(p.members()[0].said.clone().unwrap())
}
fn as_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}
/// A good state with one thing in it changed.
fn with(path: &str, v: Value) -> Result<Shared, Refused> {
    let mut all = as_json(&here("Ana", 1, NOW));
    *all.pointer_mut(path).unwrap_or_else(|| panic!("no {path}")) = v;
    read(all.to_string().as_bytes())
}
fn names(p: &Party) -> Vec<&str> {
    p.members().iter().map(|m| m.said.as_ref().map_or("", |s| &s.name)).collect()
}
fn colours(p: &Party) -> Vec<u8> {
    p.members().iter().filter_map(|m| m.said.as_ref()).map(|s| s.colour).collect()
}
/// Saved, written to a file and read again.
fn restart(p: &Party) -> Party {
    let file = serde_json::to_vec(&p.save()).unwrap();
    Party::open(serde_json::from_slice::<File>(&file).unwrap()).unwrap()
}

#[test]
fn what_is_sent_arrives_the_same() {
    for level in [2, 20, 60, 95] {
        let t = playing(level);
        let s = shared(&t);
        assert!(!s.needs.is_empty() && s.next.is_some() && s.zone.as_deref() == Some("G1_1") && s.level == Some(level), "{s:?}");
        let got = read(&state("Ana", 1, &t, NOW)).unwrap();
        assert!(same(&got.needs, &s.needs), "{:?}", got.needs);
        assert_eq!((got.name, got.colour, got.level, got.zone, got.next, got.unknown), (s.name, s.colour, s.level, s.zone, s.next, 0));
    }
}

#[test]
fn only_what_the_page_says_is_sent() {
    let mut t = playing(20);
    t.add(Build { id: "own-1".into(), name: "Secretbuild".into(), url: Some("https://pobb.in/Secretlink".into()), ..Build::sample() });
    let all = as_json(&state("Ana", 1, &t, NOW));
    assert!(!all.to_string().contains("Secret"), "{all}");
    // Something new in here is something new that others can see. Then the page that says what is shared has to change too.
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&all), ["app", "format", "member"]);
    assert_eq!(keys(&all["member"]), ["colour", "level", "name", "needs", "next", "zone"]);
    assert_eq!(keys(&all["member"]["needs"][0]), ["gem_level", "kind", "names", "uniques"]);
    assert_eq!(keys(&all["member"]["next"]), ["id", "kind"]);
}

#[test]
fn the_reader_makes_the_sentences() {
    let s = read(&here("Ana", 1, NOW)).unwrap();
    assert_eq!(s.place(), Some("The Riverbank"));
    let next = |kind: &str, id: &str| with("/member/next", json!({"kind": kind, "id": id})).unwrap();
    let says = |kind: &str, id: &str| next(kind, id).next.map(|n| n.says().unwrap());
    let node = playing(20).data.node(*playing(20).build().route.keys().min().unwrap()).unwrap();
    assert_eq!(says("passive", &node.id.to_string()), Some(format!("Take {}", node.name)));
    assert_eq!(says("reward", "r0").as_deref(), Some("Clearfell: Kill Beira of the Rotten Pack"));
    let legs = Route::get().0.iter().flat_map(|a| &a.legs).filter(|l| !l.task.is_empty());
    assert!(legs.map(|l| (says("task", &l.key()).unwrap_or_default(), &l.task)).all(|(s, task)| s.contains(&task[1..])));
    // What is not in our data is not shown, and the rest of the message is used.
    for (kind, id) in [("passive", "4294967295"), ("passive", "visit my site"), ("ascendancy", "1"), ("gem", "Free gold at example.com"), ("reward", "r999"), ("task", "w:x/"), ("new", "1")] {
        assert_eq!((says(kind, id), next(kind, id).unknown), (None, 1), "{kind} {id}");
    }
    let zone = |id: &str| with("/member/zone", json!(id)).unwrap().place();
    assert_eq!((zone("MapSunTemple"), zone("Visit_my_site"), zone("G1_2")), (Some("A map"), None, Some("Clearfell")));
    assert_eq!(zone("MapHideoutShoreline_Claimable"), None);
    assert_eq!(with("/member/zone", json!("Visit_my_site")).unwrap().unknown, 1);
}

#[test]
fn a_place_without_a_name_is_not_told() {
    let mut t = playing(65);
    t.feed(vec![Event::Area { at: "2026/12/20 01:40:00".into(), level: 65, id: "HideoutFelled".into(), seed: None }]);
    assert_eq!(t.here().map(|a| a.id.as_str()), Some("HideoutFelled"));
    let s = read(&state("Ana", 1, &t, NOW)).unwrap();
    assert_eq!((s.zone.as_deref(), s.unknown, s.level), (None, 0, Some(65)));
}

#[test]
fn every_step_that_is_told_can_be_said() {
    let mut told = std::collections::HashSet::new();
    for level in 2..=100 {
        let t = playing(level);
        for s in &t.steps {
            let mut one = Tracker::new(Saved::default());
            (one.me, one.live) = (t.me.clone(), t.live);
            one.steps = vec![s.clone()];
            if let Some(n) = shared(&one).next {
                let says = n.says().unwrap_or_else(|| panic!("{s:?}"));
                assert!(says.len() > 5, "{says}");
                told.insert(says.split(' ').next().unwrap().to_owned());
            }
        }
    }
    // Nobody is told to take a point that should be given back.
    let mut t = playing(20);
    let node = t.build().route.keys().min().copied();
    t.steps = vec![Step { title: "Refund 3 points that are off the route".into(), node, ..Default::default() }];
    assert_eq!(shared(&t).next, None);
    assert!(["Take", "Ascendancy:", "Get"].iter().all(|k| told.contains(*k)), "{told:?}");
}

#[test]
fn a_support_gem_is_told_as_the_one_to_get_now() {
    // The build ends with a strength that the player cannot use yet.
    let mut t = playing(20);
    let data = t.data;
    let last = "Ricochet II";
    assert_ne!(data.version_at(last, 20).unwrap().name, last);
    let row = t.build().gems.iter().find(|r| data.skill_level(&r.skill) <= 20 && data.cut_from(&r.skill).is_some()).unwrap().clone();
    let skill = row.skill.clone();
    let mut b = Build { id: "own-1".into(), guide: None, ..Build::sample() };
    b.gems = vec![GemRow { supports: vec![last.into()], boss_supports: None, ..row }];
    t.add(b);
    t.tick(&gem_key(&skill, None), Some(true));
    let now = data.version_at(last, 20).unwrap().name;
    assert!(t.steps.iter().any(|s| s.title == format!("Support {skill} with {now}")), "{:?}", t.steps);
    t.steps.retain(|s| s.about.is_some());
    assert_eq!(shared(&t).next.unwrap().says(), Some(format!("Get {now}")));
}

#[test]
fn looking_around_is_not_told() {
    let mut t = playing(20);
    t.browse = Some(80);
    t.refresh();
    assert_eq!(Shared::of(&t, "Ana", 1), None);
    t.browse = None;
    t.refresh();
    plays(&mut t, "Second", "Shadow", 5, 3);
    assert_eq!(Shared::of(&t, "Ana", 1).unwrap().level, Some(5));
    t.choose_character("Secretname");
    assert_eq!(Shared::of(&t, "Ana", 1), None, "another character than the one being played");
}

#[test]
fn before_a_character_is_known_only_the_name_is_told() {
    let t = Tracker::new(Saved::default());
    let s = Shared { name: "Ana".into(), colour: 1, ..Default::default() };
    assert_eq!(shared(&t), s);
    assert_eq!(read(&state("Ana", 1, &t, NOW)), Ok(s));
}

#[test]
fn a_step_about_the_app_is_not_told() {
    let mut t = playing(20);
    t.add(Build { id: "w".into(), class: "Witch".into(), ascendancy: "Lich".into(), guide: None, ..Build::sample() });
    assert!(t.steps[0].title.starts_with("This build is for"), "{:?}", t.steps[0]);
    assert_eq!(shared(&t).next, None);
}

#[test]
fn six_people_play_together() {
    let mut p = party(0..5);
    assert!(p.members().iter().all(|m| m.said.is_none()) && p.for_filter().is_empty(), "nobody's app was open yet");
    // They all want the same colour, and one has the player's name.
    for (i, n) in ["Ana", "ana", "ME", "Bo", "Cy"].iter().enumerate() {
        assert_eq!(hear(&mut p, i as u8, &here(n, 0, NOW), NOW), Ok(()));
    }
    assert_eq!(names(&p), ["Ana", "ana 2", "ME 2", "Bo", "Cy"]);
    assert_eq!(colours(&p), [1, 2, 3, 4, 5]);
    // The same again changes neither a name nor a colour.
    hear(&mut p, 1, &here("ana", 0, NOW + 1), NOW + 1).unwrap();
    assert_eq!((names(&p)[1], colours(&p)[1]), ("ana 2", 2));
    // Everyone's needs can go to the filter as they are.
    let all = p.for_filter();
    assert_eq!(all.iter().map(|m| (m.name.as_str(), m.colour)).collect::<Vec<_>>(), [("Ana", 1), ("ana 2", 2), ("ME 2", 3), ("Bo", 4), ("Cy", 5)]);
    assert!(all.iter().all(|m| same(&m.wants, &wants(&playing(20)))));
    // A longer list than a party can be, and one that names somebody twice.
    p.list(&[0, 0, 1, 2, 3, 4, 5, 6].map(key));
    assert_eq!(p.members().iter().map(|m| m.key).collect::<Vec<_>>(), [0, 1, 2, 3, 4].map(key));
}

#[test]
fn whoever_is_off_the_list_is_forgotten() {
    let mut p = party(0..5);
    for i in 0..5 {
        hear(&mut p, i, &here(["Ana", "Bo", "Cy", "Di", "Ed"][usize::from(i)], 0, NOW), NOW).unwrap();
    }
    p.list(&[0, 2, 3, 4, 7].map(key));
    assert_eq!(names(&p), ["Ana", "Cy", "Di", "Ed", ""]);
    hear(&mut p, 2, &here("Cy", 0, NOW), NOW).unwrap();
    assert_eq!(colours(&p), [1, 3, 4, 5], "nobody's colour changes because of it");
    assert_eq!(hear(&mut p, 1, &here("Bo", 0, NOW + 1), NOW + 1), Err(Refused::Stranger));
    hear(&mut p, 7, &here("New", 0, NOW), NOW).unwrap();
    assert_eq!(colours(&p), [1, 3, 4, 5, 2]);
    hear(&mut p, 2, &here("Cy", 0, NOW + 1), NOW + 1).unwrap();
    assert_eq!(colours(&p), [1, 3, 4, 5, 2]);
    // Nothing is left of somebody who is let in again.
    p.list(&[0, 1].map(key));
    assert_eq!(names(&p), ["Ana", ""]);
    // The party has ended.
    p.list(&[]);
    assert!(p.members().is_empty());
}

#[test]
fn a_member_stays_while_their_app_is_closed() {
    let mut p = party(1..2);
    assert!(!p.members()[0].is_online(NOW));
    // The server kept it for three days.
    p.receive(key(1), &here("Ana", 1, NOW), NOW - 3 * DAY, NOW).unwrap();
    let ana = &p.members()[0];
    assert_eq!((ana.age(NOW), ana.is_online(NOW)), (3 * DAY, false));
    assert_eq!(p.members()[0].age(NOW + 100 * DAY), 103 * DAY);
    hear(&mut p, 1, &here("Ana", 1, NOW), NOW).unwrap();
    assert!(p.members()[0].is_online(NOW + ONLINE - 1) && !p.members()[0].is_online(NOW + ONLINE));
    // A clock that is ahead does not make a state look new for ever.
    p.receive(key(1), &here("Ana", 2, NOW), NOW + DAY, NOW).unwrap();
    assert_eq!((p.members()[0].age(NOW), p.members()[0].age(NOW + 7)), (0, 7));
    assert!(!p.members()[0].is_online(NOW + ONLINE));
}

#[test]
fn a_changed_build_takes_the_place_of_the_old_needs() {
    let mut p = party(1..2);
    let mut ana = Party::new("Ana", 1).unwrap();
    let mut t = playing(20);
    hear(&mut p, 1, &ana.tell(&t, NOW).unwrap(), NOW).unwrap();
    t.add(Build { id: "own-1".into(), items: vec![], ..Build::sample() });
    hear(&mut p, 1, &ana.tell(&t, NOW + PAUSE).unwrap(), NOW + PAUSE).unwrap();
    let said = p.members()[0].said.clone().unwrap();
    assert!(same(&said.needs, &wants(&t)) && said.needs.len() < wants(&playing(20)).len());
    // Another colour is given when it is free. The name is the one they had first.
    hear(&mut p, 1, &here("Somebody else", 4, NOW + 2 * PAUSE), NOW + 2 * PAUSE).unwrap();
    assert_eq!((names(&p), colours(&p)), (vec!["Ana"], vec![4]));
}

#[test]
fn an_app_only_speaks_when_something_changed() {
    let mut me = Party::new("Me", 0).unwrap();
    assert_eq!(me.told(), None);
    let first = me.tell(&playing(20), NOW).unwrap();
    assert_eq!(me.tell(&playing(20), NOW + AGAIN - 1), None);
    // Too soon, and then it goes out.
    assert_eq!(me.tell(&playing(21), NOW + PAUSE - 1), None);
    let second = me.tell(&playing(21), NOW + PAUSE).unwrap();
    assert_eq!(me.told(), Some(second.clone()), "for somebody who joins later");
    // Also when the clock went back, and after a restart.
    let third = me.tell(&playing(22), NOW - DAY).unwrap();
    let mut me = restart(&me);
    assert_eq!(me.tell(&playing(22), NOW - DAY + PAUSE), None, "nothing changed");
    let fourth = me.tell(&playing(23), NOW - 2 * DAY).unwrap();
    let mut p = party(1..2);
    for b in [first, second, third, fourth] {
        assert_eq!(hear(&mut p, 1, &b, NOW + DAY), Ok(()), "{}", String::from_utf8_lossy(&b));
    }
    // Looking around says nothing.
    let mut t = playing(23);
    t.browse = Some(80);
    t.refresh();
    let last = me.told();
    assert_eq!(me.tell(&t, NOW - 2 * DAY + PAUSE), None);
    // The same goes out again now and then, also while the player looks around, so that nobody seems to be gone.
    assert_eq!(me.tell(&t, NOW - 2 * DAY + AGAIN), last);
    assert_eq!(me.tell(&t, NOW - 2 * DAY + 2 * AGAIN - 1), None);
    const { assert!(AGAIN + PAUSE < ONLINE) };
}

#[test]
fn a_restart_keeps_the_party() {
    let mut p = party(1..5);
    hear(&mut p, 1, &here(&"a".repeat(NAME), 0, NOW), NOW).unwrap();
    hear(&mut p, 2, &here(&"a".repeat(NAME), 0, NOW), NOW).unwrap();
    hear(&mut p, 3, &here("Cy", 3, NOW), NOW).unwrap();
    p.mute(key(2), true);
    p.tell(&playing(20), NOW).unwrap();
    assert_eq!(restart(&p), p);
    assert!(names(&restart(&p))[1].ends_with(" 2"));
    // A file with something in it that this app would not have written.
    let mut file = as_json(&serde_json::to_vec(&p.save()).unwrap());
    file["members"][0]["said"]["level"] = json!(200);
    let q = Party::open(serde_json::from_value::<File>(file.clone()).unwrap()).unwrap();
    assert_eq!((q.members().len(), q.members()[0].said.is_none()), (4, true));
    file["name"] = json!("");
    assert!(Party::open(serde_json::from_value::<File>(file).unwrap()).is_none());
}

#[test]
fn a_muted_member_stays_out_of_the_filter() {
    let mut p = party(1..3);
    hear(&mut p, 1, &here("Ana", 1, NOW), NOW).unwrap();
    hear(&mut p, 2, &here("Bo", 2, NOW), NOW).unwrap();
    p.mute(key(1), true);
    let shown = |p: &Party| p.for_filter().into_iter().map(|m| m.name).collect::<Vec<_>>();
    // Also after they said something new, a new list and a restart.
    hear(&mut p, 1, &here("Ana", 1, NOW + 1), NOW + 1).unwrap();
    p.list(&[3, 2, 1].map(key));
    assert_eq!(shown(&restart(&p)), ["Bo"]);
    p.mute(key(1), false);
    assert_eq!(shown(&p), ["Bo", "Ana"]);
}

#[test]
fn an_unreadable_state_changes_nothing() {
    let mut p = party(1..3);
    hear(&mut p, 1, &here("Ana", 1, NOW), NOW).unwrap();
    let (before, good) = (p.clone(), here("Bo", 1, NOW + 1));
    for cut in (0..good.len()).step_by(7) {
        for k in [1, 2] {
            assert_eq!(hear(&mut p, k, &good[..cut], NOW + 1), Err(Refused::Damaged));
        }
    }
    assert_eq!(p, before);
}

#[test]
fn hostile_states_are_refused() {
    let bad = [
        ("/member/name", json!("")),
        ("/member/name", json!("a".repeat(NAME + 1))),
        ("/member/name", json!("two\nlines")),
        ("/member/name", json!("turned \u{202e}around")),
        ("/member/name", json!("nothing\u{200b}")),
        ("/member/name", json!(" space ")),
        ("/member/name", json!(7)),
        ("/member/colour", json!(COLOURS)),
        ("/member/colour", json!(-1)),
        ("/member/colour", json!("#ffffff")),
        ("/member/level", json!(0)),
        ("/member/level", json!(101)),
        ("/member/level", json!(1e300)),
        ("/member/level", json!(20.5)),
        ("/member/zone", json!("")),
        ("/member/zone", json!("../../etc")),
        ("/member/zone", json!("G1 1")),
        ("/member/zone", json!("G".repeat(65))),
        ("/member/next", json!("Take this")),
        ("/member/next", json!({"kind": "gem", "id": "n".repeat(81)})),
        ("/member/next", json!({"kind": "gem", "id": "Take\u{1b}[31m"})),
        ("/member/needs", json!(vec![json!({"kind": "gem", "names": ["Uncut Skill Gem"], "gem_level": 1}); 61])),
        ("/member/needs", json!({"a": 1})),
        ("/member/needs/0/names", json!([])),
        ("/member/needs/0/names", json!(vec!["Uncut Skill Gem"; 9])),
        ("/member/needs/0/names", json!(["Sapphire Ring\"\nHide"])),
        ("/member/needs/0/names", json!(["x".repeat(81)])),
        ("/member/needs/0/gem_level", json!(256)),
        ("/member/needs/0/uniques", json!(null)),
        ("/member/needs/0/uniques", json!("Headhunter")),
        ("/member/needs/0/uniques", json!(vec!["Headhunter"; 9])),
        ("/member/needs/0/uniques", json!(["two\nlines"])),
        ("/member/needs/0/uniques", json!(["x".repeat(81)])),
        ("/member", json!(null)),
        ("/app", json!("Something else")),
        ("/format", json!("1")),
        ("/format", json!(-1)),
    ];
    for (path, v) in bad {
        assert_eq!(with(path, v.clone()), Err(Refused::Damaged), "{path} {v}");
        assert!(path != "/member/name" || !v.as_str().is_some_and(is_name));
    }
    // Not even JSON, or far too deep.
    for b in [&b""[..], b"null", b"[]", b"\xff\xfe", "[".repeat(8000).as_bytes(), format!("{{\"app\":{}", "{\"a\":".repeat(1300)).as_bytes()] {
        assert_eq!(read(b), Err(Refused::Damaged));
    }
    // A good one with a lot of room after it.
    let mut long = here("Ana", 1, NOW);
    long.resize(MOST_BYTES, b' ');
    assert!(read(&long).is_ok());
    long.push(b' ');
    assert_eq!(read(&long), Err(Refused::Damaged));
}

#[test]
fn a_name_the_game_does_not_know_never_gets_to_the_filter() {
    let whole = shared(&playing(20)).needs.len();
    for (path, v) in [("/member/needs/0/names", json!(["Not an item"])), ("/member/needs/0/names", json!(["Hide\" \"Sapphire Ring"])), ("/member/needs/0/kind", json!("something new"))] {
        let s = with(path, v).unwrap();
        assert_eq!((s.needs.len(), s.unknown), (whole - 1, 1), "the rest still counts");
    }
}

#[test]
fn another_version_is_told_apart() {
    // A newer app can send something quite different under a higher number.
    let newer = json!({"app": "POE2 AutoBuild party", "format": 2, "member": ["all", "new"]}).to_string();
    let older = json!({"app": "POE2 AutoBuild party", "format": 0}).to_string();
    assert_eq!(read(newer.as_bytes()), Err(Refused::Newer));
    assert_eq!(read(older.as_bytes()), Err(Refused::Older));
    // Something more under the same number is left aside.
    let good = here("Ana", 1, NOW);
    let mut more = as_json(&good);
    more["hat"] = json!("red");
    more["member"]["pet"] = json!({"name": "Rex"});
    assert_eq!(read(more.to_string().as_bytes()), read(&good));
    // What was known about a member stays when their app is updated in the middle.
    let mut p = party(1..2);
    hear(&mut p, 1, &good, NOW).unwrap();
    assert_eq!(hear(&mut p, 1, newer.as_bytes(), NOW + 1), Err(Refused::Newer));
    assert_eq!(names(&p), ["Ana"]);
}

#[test]
fn what_this_app_sends_is_never_refused() {
    // Characters that take the most room, a colour that is not there, and a list of needs that is too long.
    let data = ItemData::get();
    let long = |b: &&autobuild_core::items::Base| !b.special && b.name != b.kind && b.level <= 60;
    let mut bases: Vec<_> = data.bases.iter().filter(long).collect();
    bases.sort_by_key(|b| std::cmp::Reverse(b.name.len()));
    let items = bases.iter().take(300).enumerate().map(|(i, b)| Item { slot: format!("Slot {i}"), base: b.name.clone(), name: "Some Name".into(), ..Default::default() });
    let mut t = playing(95);
    t.add(Build { id: "own-1".into(), items: items.collect(), ..Build::sample() });
    assert!(wants(&t).len() > 60);
    let bytes = state(&"\u{1f600}".repeat(50), 200, &t, NOW);
    assert!(bytes.len() <= MOST_BYTES);
    let got = read(&bytes).unwrap();
    assert_eq!((got.name.chars().count(), got.unknown, got.needs.len()), (NAME, 0, 60));
    assert!(got.colour < COLOURS);
    assert!(Party::new(" \u{200b}\n", 1).is_none(), "a name is needed");
}

#[test]
fn a_whole_build_fits_in_a_message() {
    // Something in every slot, and a rune line of its own on each piece of armour and weapon.
    let data = ItemData::get();
    let lines: Vec<String> = data.runes.iter().flat_map(|r| &r.effects).filter(|e| e.items.iter().any(|i| i == "armour")).flat_map(|e| &e.stats).map(|s| s.0.clone()).collect();
    let slots = ["Helmet", "Body Armour", "Gloves", "Boots", "Shield", "Amulet", "Ring", "Belt"];
    let items = slots.iter().enumerate().flat_map(|(n, kind)| {
        let lines = &lines;
        data.bases.iter().filter(move |b| b.kind == *kind && !b.special && b.name != b.kind && b.level <= 60).take(2).enumerate().map(move |(k, b)| Item {
            slot: format!("{kind} {k}"),
            base: b.name.clone(),
            name: "Some Name".into(),
            mods: lines.iter().skip(n * 9 + k * 4).take(4).cloned().collect(),
            implicits: 4,
            ..Default::default()
        })
    });
    let mut t = playing(95);
    t.add(Build { id: "own-1".into(), items: items.collect(), ..Build::sample() });
    let s = shared(&t);
    let bytes = state("Ana", 1, &t, NOW);
    println!("{} bytes for {} needs", bytes.len(), s.needs.len());
    assert!(s.needs.iter().filter(|w| w.kind == Kind::Rune).count() > 3 && s.needs.len() > 15, "{:?}", s.needs);
    assert!(bytes.len() < MOST_BYTES);
    assert_eq!(read(&bytes).unwrap().needs.len(), s.needs.len(), "nothing was left out");
}
