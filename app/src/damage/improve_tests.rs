//! The real engine, as this program starts itself.
use super::*;
use autobuild_core::build::Build;
use autobuild_core::improve::Area;
use autobuild_core::pob::{read_export, read_import};
use autobuild_core::rotation::Choice;
use autobuild_core::tracker::{Saved, Tracker};
use std::sync::mpsc::channel;

/// Everything found for a build in a file, as in `AUTOBUILD_FOLLOW` (another build to follow) and `AUTOBUILD_SAVE`:
/// `AUTOBUILD_SAVE=save.xml AUTOBUILD_EXE=target/release/poe2-autobuild cargo test -p poe2-autobuild tries_a_real_build -- --ignored --nocapture`
#[test]
#[ignore = "needs a save"]
fn tries_a_real_build() {
    let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let save = path("AUTOBUILD_SAVE").expect("a save");
    let xml = fs::read_to_string(&save).unwrap();
    let build = path("AUTOBUILD_FOLLOW").map(|f| Build::from_export(read_export(&fs::read_to_string(f).unwrap()).unwrap(), GameData::get()).unwrap());
    let mut t = Tracker::new(Saved::default());
    build.into_iter().for_each(|b| t.add(b));
    assert!(t.import(read_import(&xml, "2026/12/24 10:00:00".into(), None).unwrap()));
    let plan = Plan::new(t.build(), t.level(), &Choice::default());
    let worn = t.saved.imports[&t.build().class].gear.clone();
    let subject = Subject::new(&t, worn, plan.clone()).unwrap();
    let (tx, rx) = channel();
    let job = Job { id: 1, subject, origin: Origin::File(save), worn: BTreeMap::new(), plan, stop: Default::default() };
    let began = Instant::now();
    let post = Post::to(tx);
    std::thread::spawn(move || work(job, path("AUTOBUILD_EXE"), &post));
    let mut found = vec![];
    for m in rx {
        let Msg::Improve(_, n) = m else { continue };
        let at = began.elapsed().as_secs_f32();
        match n {
            News::Start(gaps, all, unknown) => println!("{at:.1} {all} to try\n{gaps:#?}\n{unknown:#?}"),
            News::Note(l) => println!("{at:.1} not counted: {l}"),
            News::Tried(t) => match *t {
                Ok(f) => autobuild_core::improve::insert(&mut found, f),
                Err(why) => println!("{at:.1} {why}"),
            },
            News::End(end) => {
                println!("{at:.1} end {end:?}");
                break;
            }
        }
    }
    for f in found {
        let all: Vec<_> = f.effects.iter().map(|e| e.text.as_str()).collect();
        println!("{:6.1} {:?} {}: {} | {} | {}", f.score, f.area, f.title, all.join(", "), f.act, f.against);
    }
}

/// A level 40 character without any gear but a poor dagger, and with a low gem.
fn weak() -> String {
    let b = Build::sample();
    let mut route: Vec<_> = b.route.iter().filter(|r| r.1.0 == autobuild_core::build::Set::Shared).map(|(i, r)| (r.1, *i)).collect();
    route.sort_unstable();
    let nodes: Vec<_> = route.iter().take(30).map(|r| r.1.to_string()).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2><Build level="40" className="Shadow" ascendClassName="None" mainSocketGroup="1" targetVersion="0_1"><PlayerStat stat="Life" value="100"/><PlayerStat stat="TotalDPS" value="100"/></Build>
<Skills activeSkillSet="1"><SkillSet id="1"><Skill enabled="true" mainActiveSkill="1"><Gem nameSpec="Whirling Blades" level="1" quality="0" enabled="true" count="1"/></Skill></SkillSet></Skills>
<Tree activeSpec="1"><Spec treeVersion="1_0" classId="4" ascendClassId="0" nodes="{}"><Sockets/><WeaponSet1 nodes=""/><WeaponSet2 nodes=""/></Spec></Tree>
<Items activeItemSet="1"><Item id="1">Rarity: RARE
Doom Bite
Glass Shank
Implicits: 0
</Item><ItemSet id="1"><Slot name="Weapon 1" itemId="1"/></ItemSet></Items></PathOfBuilding2>"#,
        nodes.join(",")
    )
}
fn weak_subject(xml: &str) -> (Subject, Plan) {
    let mut t = Tracker::new(Saved::default());
    assert!(t.import(read_import(xml, "2026/12/24 10:00:00".into(), None).unwrap()));
    let plan = Plan::new(t.build(), t.level(), &Choice::default());
    (Subject::new(&t, t.saved.imports["Shadow"].gear.clone(), plan.clone()).unwrap(), plan)
}

/// With Path of Building itself, in this process.
#[test]
fn the_weak_spot_comes_first() {
    let xml = weak();
    let (subject, plan) = weak_subject(&xml);
    let e = engine::Engine::new().unwrap();
    let ask = |a: Ask| match e.answer(a) {
        Answer::Failed(why) => panic!("{why}"),
        a => a,
    };
    let try_on = |slot: &str, item: &str| {
        let Answer::Tried { skill, before, after, uses } = ask(Ask::Try { slot: slot.into(), item: item.into(), equip: super::super::equips(slot) }) else { panic!() };
        e.tidy().unwrap();
        (skill, before, after, uses)
    };
    let open = |xml: &str| {
        ask(Ask::Open { xml: xml.into(), worn: BTreeMap::new() });
        let Answer::Playing { uses } = ask(play(&plan)) else { panic!() };
        let (skill, before, ..) = try_on("Ring 1", ANYTHING);
        (skill, before, uses)
    };
    let ideas = subject.ideas(&xml, GameData::get()).unwrap();
    let (skill, before, uses) = open(&xml);
    let mut found = vec![];
    let picked = |i: &&Idea| ["Main hand", "Belt"].contains(&i.title.as_str()) || i.title.starts_with("Whirling Blades to level") || i.title.starts_with("Whirling Blades with Brutality") || i.area == Area::Passives;
    for i in ideas.ideas.iter().filter(picked) {
        let (after, then) = match &i.change {
            Change::Wear { slot, item } => {
                let (.., after, then) = try_on(slot, item);
                (after, then)
            }
            Change::Save(new) => {
                let (_, after, then) = open(new);
                (after, then)
            }
        };
        autobuild_core::improve::insert(&mut found, subject.judge(i, &skill, (&before, &uses), (&after, &then)).unwrap());
    }
    let seen: Vec<_> = found.iter().map(|f| (f.title.as_str(), f.score.round(), f.effects[0].text.as_str())).collect();
    assert_eq!(found[0].title, "Main hand", "{seen:?}");
    // What was written into the save really counts there.
    for name in ["Whirling Blades to level", "Whirling Blades with Brutality", "Belt"] {
        assert!(found.iter().any(|f| f.title.starts_with(name) && f.helps()), "{name}: {seen:?}");
    }
    assert!(found.iter().any(|f| f.area == Area::Passives && f.effects.iter().any(|e| e.good == Some(true))), "{seen:?}");
}

/// Runs the whole job with a script in the place of the engine. `body` gets each piece of news, and whether it goes on.
#[cfg(unix)]
fn with_stand_in(name: &str, script: &str, xml: Option<&str>, mut body: impl FnMut(&News, &AtomicBool)) -> (Vec<String>, Duration, String) {
    let dir = std::env::temp_dir().join(format!("autobuild-improve-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (exe, save) = (dir.join("engine"), dir.join("save.xml"));
    // Another program makes the file, because one that this one still has open for writing cannot be started.
    fs::write(dir.join("text"), script).unwrap();
    assert!(std::process::Command::new("install").args(["-m", "755"]).args([&dir.join("text"), &exe]).status().unwrap().success());
    if let Some(xml) = xml {
        fs::write(&save, xml).unwrap();
    }
    let (subject, plan) = weak_subject(&weak());
    let stop = Arc::new(AtomicBool::new(false));
    let job = Job { id: 1, subject, origin: Origin::File(save), worn: BTreeMap::new(), plan, stop: stop.clone() };
    let (tx, rx) = channel();
    let post = Post::to(tx);
    let began = Instant::now();
    let run = std::thread::spawn(move || work(job, Some(exe), &post));
    let mut all = vec![];
    for m in rx {
        let Msg::Improve(1, n) = m else { panic!() };
        body(&n, &stop);
        all.push(match n {
            News::Start(..) => "start".into(),
            News::Note(l) => format!("note {l}"),
            News::Tried(t) => match *t {
                Ok(f) => format!("found {}", f.title),
                Err(why) => format!("not {why}"),
            },
            News::End(why) => format!("end {}", why.unwrap_or_default()),
        });
    }
    run.join().unwrap();
    let asked = fs::read_to_string(dir.join("engine.asked")).unwrap_or_default();
    fs::remove_dir_all(dir).unwrap();
    (all, began.elapsed(), asked)
}
/// Knows every question but the one about the belt, and says who it is.
#[cfg(unix)]
const STAND_IN: &str = r#"#!/bin/sh
echo "pid $$" >>"$0.asked"
while read -r line; do
  echo "$line" | cut -c1-40 >>"$0.asked"
  case $line in
    '{"Open"'*) echo '{"Opened":{"totals":{"Life":100.0,"TotalDPS":100.0}}}' ;;
    '{"Play"'*) echo '{"Playing":{"uses":{}}}' ;;
    *Belt*) echo '{"Failed":"runtime error: this item is not known"}' ;;
    *) echo '{"Tried":{"skill":"Whirling Blades","before":{"DPS":100.0},"after":{"DPS":150.0},"uses":{}}}' ;;
  esac
done
"#;

#[cfg(unix)]
#[test]
fn every_change_is_tried_and_one_that_fails_is_named() {
    let mut all = 0;
    let (news, _, asked) = with_stand_in("all", STAND_IN, Some(&weak()), |n, _| {
        if let News::Start(_, n, _) = n {
            all = *n;
        }
    });
    let tried = |word: &str| news.iter().filter(|n| n.starts_with(word)).count();
    assert!(all > 10 && tried("found") + tried("not ") == all, "{news:?}");
    assert_eq!(news.iter().find(|n| n.starts_with("not ")).unwrap(), "not Belt: Path of Building does not know this item yet.");
    assert_eq!((news[0].as_str(), news.last().unwrap().as_str()), ("start", "end "));
    // After the failure it starts clean, and otherwise it stays.
    assert_eq!(asked.matches("pid").count(), 2);
}

#[cfg(unix)]
#[test]
fn stopping_ends_it_at_once() {
    // The engine never answers the question about the helmet.
    let slow = STAND_IN.replace("*Belt*) echo", "*Helmet*) echo helmet >>$0.asked; sleep 60; echo");
    let mut stopped = None;
    let (news, took, asked) = with_stand_in("stop", &slow, Some(&weak()), |n, stop| {
        if let News::Tried(t) = n
            && t.as_ref().as_ref().is_ok_and(|f| f.title == "Off hand")
        {
            std::thread::sleep(Duration::from_millis(500)); // until the question that gets no answer was asked
            stop.store(true, Ordering::Relaxed);
            stopped = Some(Instant::now());
        }
    });
    assert!(stopped.is_some_and(|s| s.elapsed() < Duration::from_secs(5)) && took < Duration::from_secs(20), "{took:?}");
    assert!(asked.contains("helmet\n"));
    assert!(!news.iter().any(|n| n.starts_with("end")), "{news:?}");
}

#[cfg(unix)]
#[test]
fn a_save_that_is_gone_or_has_other_numbers_says_so() {
    let nothing = |_: &News, _: &AtomicBool| {};
    assert_eq!(with_stand_in("gone", STAND_IN, None, nothing).0, ["end Your Path of Building save could not be opened."]);
    let other = weak().replace(r#"stat="Life" value="100""#, r#"stat="Life" value="300""#);
    let (news, ..) = with_stand_in("other", STAND_IN, Some(&other), nothing);
    assert!(news.len() == 2 && news[1].starts_with("end This app gets other numbers than your save"), "{news:?}");
}

/// Only the skill chosen in the save counts then, and that is said.
#[cfg(unix)]
#[test]
fn a_rotation_that_cannot_be_worked_out_is_left_out() {
    let (news, _, asked) = with_stand_in("rotation", &STAND_IN.replace(r#"'{"Play"'*) echo"#, r#"'{"Play"'*) exit 1; echo"#), Some(&weak()), |_, _| {});
    assert!(news.iter().any(|n| n.starts_with("note Your whole rotation")) && news.iter().any(|n| n.starts_with("found")), "{news:?}");
    assert_eq!(asked.matches("Play").count(), 1);
}
