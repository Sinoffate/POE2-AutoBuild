//! Path of Building itself, with builds that are made up for this.

use engine::{Answer, Ask, Engine, Setting, Totals, Uses};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

const RING: &str = "Item Class: Rings\nRarity: Rare\nDoom Loop\nSapphire Ring\n--------\nRequires: Level 26\n--------\nItem Level: 40\n--------\n+20% to Cold Resistance (implicit)\n--------\n+80 to maximum Life\nAdds 10 to 20 Physical Damage to Attacks\n";
const BELT: &str = "Item Class: Belts\nRarity: Rare\nHate Cord\nRawhide Belt\n--------\nItem Level: 40\n--------\n+50 to maximum Life\n";

/// A level 40 character with a dagger. `more` goes into the parts a stranger could fill.
fn build(name: &str, dagger: &str, more: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2><Build level="40" className="Shadow" ascendClassName="None" mainSocketGroup="1" targetVersion="0_1"/>
<Skills activeSkillSet="1"><SkillSet id="1"><Skill enabled="true" label="{name}" mainActiveSkill="1"><Gem nameSpec="{name}" level="10" quality="0" enabled="true" count="1"/></Skill></SkillSet></Skills>
<Tree activeSpec="1"><Spec treeVersion="1_0" classId="6" ascendClassId="0" nodes=""/></Tree>
<Items activeItemSet="1"><Item id="1">{dagger}</Item><ItemSet id="1"><Slot name="Weapon 1" itemId="1"/></ItemSet></Items>
<Notes>{more}</Notes><Config activeConfigSet="1"><ConfigSet id="1"><Input name="customMods" string="{more}"/></ConfigSet></Config></PathOfBuilding2>"#
    )
}
const DAGGER: &str = "Rarity: RARE\nDoom Bite\nGlass Shank\nImplicits: 0\nAdds 10 to 20 Physical Damage\n";

fn open(e: &Engine, xml: String, worn: &[(&str, &str)]) -> Answer {
    e.answer(Ask::Open { xml, worn: worn.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() })
}
fn try_on(e: &Engine, slot: &str, item: &str, equip: bool) -> (String, Totals, Totals) {
    match e.answer(Ask::Try { slot: slot.into(), item: item.into(), equip }) {
        Answer::Tried { skill, before, after, .. } => (skill, before, after),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_item_changes_what_it_should() {
    let e = Engine::new().unwrap();
    assert_eq!(e.answer(Ask::Try { slot: "Ring 1".into(), item: RING.into(), equip: false }), Answer::Failed("runtime error: no build is open".into()));
    let Answer::Opened { totals } = open(&e, build("Whirling Blades", DAGGER, ""), &[]) else { panic!() };
    assert!(totals["Life"] > 100.0 && totals["DPS"] > 0.0, "{totals:?}");

    let (skill, before, after) = try_on(&e, "Ring 1", RING, false);
    assert_eq!((skill.as_str(), &before), ("Whirling Blades", &totals));
    assert_eq!(after["Life"], before["Life"] + 80.0);
    assert!(after["DPS"] > before["DPS"]);
    // Really wearing it gives the same.
    assert_eq!(try_on(&e, "Ring 1", RING, true).2, after);
    e.tidy().unwrap();
    // And it is off again.
    assert_eq!(try_on(&e, "Belt", BELT, true).1, totals);

    // A newer item than the save counts from the start.
    open(&e, build("Whirling Blades", DAGGER, ""), &[("Ring 1", RING), ("Ring 2", "nonsense")]);
    assert_eq!(try_on(&e, "Belt", BELT, false).1, after);

    for (slot, item, why) in [("Helmet", RING, "does not fit"), ("No such slot", RING, "does not fit"), ("Ring 1", "Rarity: RARE\nX\nNo Such Base\n", "not known"), ("Ring 1", "", "")] {
        let Answer::Failed(e) = e.answer(Ask::Try { slot: slot.into(), item: item.into(), equip: false }) else { panic!("{item} was taken") };
        assert!(e.contains(why), "{e}");
    }
    let Answer::Failed(why) = open(&e, build("Whirling Blades", DAGGER, "").replace("1_0", "0_1"), &[]) else { panic!() };
    assert!(why.contains("older passive tree"), "{why}");
    // Passives it knows are fine. One that a later patch added would be left out without a word.
    assert!(matches!(open(&e, build("Whirling Blades", DAGGER, "").replace("nodes=\"\"", "nodes=\"27417,33964\""), &[]), Answer::Opened { .. }));
    let Answer::Failed(why) = open(&e, build("Whirling Blades", DAGGER, "").replace("nodes=\"\"", "nodes=\"27417,999999\""), &[]) else { panic!() };
    assert!(why.contains("newer passive tree"), "{why}");
    // Another tree in the same save does not matter, wherever it is.
    let two = |active: u8| {
        let spec = |nodes| format!("<Spec treeVersion=\"1_0\" classId=\"6\" ascendClassId=\"0\" nodes=\"{nodes}\"/>");
        let xml = build("Whirling Blades", DAGGER, "").replace("activeSpec=\"1\"", &format!("activeSpec=\"{active}\""));
        let xml = xml.replace("<Spec treeVersion=\"1_0\" classId=\"6\" ascendClassId=\"0\" nodes=\"\"/>", &(spec("27417") + &spec("999999") + &spec("33964")));
        open(&e, xml, &[])
    };
    assert!(matches!((two(1), two(3)), (Answer::Opened { .. }, Answer::Opened { .. })));
    assert!(matches!(two(2), Answer::Failed(why) if why.contains("newer passive tree")));
    let after = e.answer(Ask::Try { slot: "Ring 1".into(), item: RING.into(), equip: true });
    assert_eq!(after, Answer::Failed("runtime error: no build is open".into()));
    e.tidy().unwrap();
}

const CLEAVE: &str = r#"<Skill enabled="true" label="Two" mainActiveSkill="1"><Gem nameSpec="Viper Strike" level="10" quality="0" enabled="true" count="1"/></Skill>"#;
fn play(e: &Engine, skills: &[&str], flasks: bool, conditions: &[(&str, Setting)]) -> Uses {
    let conditions = conditions.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    match e.answer(Ask::Play { skills: skills.iter().map(|s| s.to_string()).collect(), flasks, charms: false, conditions }) {
        Answer::Playing { uses } => uses,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_skill_of_the_rotation_has_its_own_numbers() {
    let e = Engine::new().unwrap();
    let nobody = e.answer(Ask::Play { skills: vec![], flasks: true, charms: false, conditions: BTreeMap::new() });
    assert_eq!(nobody, Answer::Failed("runtime error: no build is open".into()));
    let xml = build("Whirling Blades", DAGGER, "").replace("</SkillSet>", &format!("{CLEAVE}</SkillSet>"));
    let Answer::Opened { totals } = open(&e, xml, &[]) else { panic!() };
    let base = play(&e, &["Viper Strike", "No Such Skill", "Whirling Blades"], true, &[]);
    assert_eq!(base.keys().copied().collect::<Vec<_>>(), [1, 3]);
    assert!(base[&1]["TotalDPS"] > 0.0 && base[&1]["Rate"] > 0.0);
    // By itself, the chosen skill does what the save's totals say.
    assert!((base[&3]["TotalDPS"] - totals["TotalDPS"]).abs() < 1e-6);

    // The quick way and really wearing the ring give the same for both, and the next answer starts from the same again.
    let ring = |equip| match e.answer(Ask::Try { slot: "Ring 1".into(), item: RING.into(), equip }) {
        Answer::Tried { uses, .. } => uses,
        other => panic!("{other:?}"),
    };
    let quick = ring(false);
    assert!(quick[&1]["TotalDPS"] > base[&1]["TotalDPS"] && quick[&3]["TotalDPS"] > base[&3]["TotalDPS"]);
    assert_eq!(ring(true), quick);
    e.tidy().unwrap();
    assert_eq!(ring(false), quick);

    // What is true in the fight counts, and goes again. What could change the character or the enemy is refused.
    let shocked = [("conditionEnemyShocked", Setting::On(true))];
    assert!(play(&e, &["Viper Strike"], true, &shocked)[&1]["TotalDPS"] > base[&1]["TotalDPS"]);
    let odd =
        [("customMods", Setting::On(true)), ("enemyFireResist", Setting::Count(-60.0)), ("enemyPhysicalDamage", Setting::Count(1.0)), ("no such thing", Setting::On(true)), ("conditionEnemyShocked", Setting::Count(3.0))];
    assert_eq!(play(&e, &["Viper Strike"], true, &odd)[&1], base[&1]);
}

/// Trying a weapon or a belt leaves out what nobody asked for. A build that is opened with it has everything.
#[test]
fn trying_an_item_on_gives_what_wearing_it_gives() {
    let e = Engine::new().unwrap();
    let (skills, dagger) = (["Whirling Blades"], DAGGER.replace("10 to 20", "30 to 50") + "15% increased Attack Speed\n");
    for (slot, item) in [("Weapon 1", dagger.as_str()), ("Belt", BELT)] {
        open(&e, build("Whirling Blades", DAGGER, ""), &[]);
        play(&e, &skills, false, &[]);
        let Answer::Tried { before, after, uses, .. } = e.answer(Ask::Try { slot: slot.into(), item: item.into(), equip: true }) else { panic!("{slot}") };
        assert_ne!(before, after, "{slot}");
        e.tidy().unwrap();
        // It is off again, and another item can be tried the other way.
        assert_eq!(try_on(&e, "Ring 1", RING, false).1, before);

        open(&e, build("Whirling Blades", DAGGER, ""), &[(slot, item)]);
        assert_eq!(play(&e, &skills, false, &[]), uses, "{slot}");
        assert_eq!(try_on(&e, "Ring 1", RING, false).1, after, "{slot}");
    }
}

/// Path of Building draws the page that was open when the build was saved, and that one may need what is left out.
#[test]
fn it_does_not_matter_on_which_page_a_build_was_saved() {
    let e = Engine::new().unwrap();
    let answers = |page: &str| {
        let xml = build("Whirling Blades", DAGGER, "").replacen("<Build ", &format!("<Build viewMode=\"{page}\" "), 1);
        let Answer::Opened { totals } = open(&e, xml, &[("Ring 1", RING)]) else { panic!("{page}") };
        let uses = play(&e, &["Whirling Blades"], true, &[]);
        let tried = try_on(&e, "Belt", BELT, true);
        e.tidy().unwrap();
        (totals, uses, tried)
    };
    let tree = answers("TREE");
    for page in ["CALCS", "CONFIG", "ITEMS", "SKILLS"] {
        assert_eq!(answers(page), tree, "{page}");
    }
}

#[test]
fn flasks_and_attack_speed_count_for_the_rotation() {
    let e = Engine::new().unwrap();
    let flask = "Rarity: MAGIC\nLesser Life Flask\nImplicits: 0\n";
    let ring = "Rarity: RARE\nDoom Loop\nSapphire Ring\nImplicits: 0\n50% increased Attack Damage while using a Flask\n";
    open(&e, build("Whirling Blades", DAGGER, "").replace("</SkillSet>", &format!("{CLEAVE}</SkillSet>")), &[("Flask 1", flask), ("Ring 1", ring)]);
    let names = ["Viper Strike", "Whirling Blades"];
    let (on, off) = (play(&e, &names, true, &[]), play(&e, &names, false, &[]));
    for i in [1, 2] {
        assert!(on[&i]["TotalDPS"] > off[&i]["TotalDPS"], "{on:?} {off:?}");
    }
    assert_eq!(play(&e, &names, true, &[]), on, "switched on again");

    let fast = "Rarity: RARE\nDoom Loop\nSapphire Ring\nImplicits: 0\n20% increased Attack Speed\n";
    let Answer::Tried { uses, .. } = e.answer(Ask::Try { slot: "Ring 2".into(), item: fast.into(), equip: false }) else { panic!() };
    assert!(uses[&1]["Rate"] > on[&1]["Rate"]);
}

/// The engine as the app runs it, with a limit on how long an answer may take.
struct Process(Child, Receiver<String>);
impl Process {
    fn start() -> Self {
        Self::with(&[])
    }
    fn with(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_serve")).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (out, (tx, rx)) = (child.stdout.take().unwrap(), channel());
        std::thread::spawn(move || BufReader::new(out).lines().map_while(Result::ok).try_for_each(|l| tx.send(l)));
        Process(child, rx)
    }
    /// Nothing if it takes too long. Then the process is gone too.
    fn ask(&mut self, ask: &Ask) -> Option<Answer> {
        writeln!(self.0.stdin.as_mut()?, "{}", serde_json::to_string(ask).unwrap()).ok()?;
        match self.1.recv_timeout(Duration::from_secs(30)) {
            Ok(l) => Some(serde_json::from_str(&l).unwrap()),
            Err(RecvTimeoutError::Timeout) => {
                let _ = self.0.kill();
                None
            }
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The app may be gone by the time a build turns out to be endless.
#[test]
fn it_stops_by_itself() {
    let mut e = Process::with(&["5"]);
    // Path of Building does not get through this in any useful time.
    let ask = Ask::Open { xml: build("Whirling Blades", DAGGER, &"x".repeat(100_000)), worn: BTreeMap::new() };
    writeln!(e.0.stdin.as_mut().unwrap(), "{}", serde_json::to_string(&ask).unwrap()).unwrap();
    drop(e.0.stdin.take());
    assert_eq!(e.1.recv_timeout(Duration::from_secs(20)), Err(RecvTimeoutError::Disconnected), "it still runs");
    assert_eq!(e.0.wait().unwrap().code(), Some(1));
}

/// Text that would leave a file behind or stop the program if any part of it were run as code.
#[test]
fn a_hostile_build_cannot_do_anything() {
    attack(false);
}
/// Takes about 5 minutes. Run it when the engine or its stand-ins change:
/// `cargo test --release -p engine -- --ignored`
#[test]
#[ignore = "slow"]
fn no_hostile_build_can_do_anything() {
    attack(true);
}
fn attack(all: bool) {
    let mark = std::env::temp_dir().join(format!("autobuild-engine-{}", std::process::id()));
    let at = mark.display().to_string().replace('\\', "/");
    let mut codes = vec![
        format!("io.open('{at}','w'):close()"),
        format!("]] .. io.open('{at}','w') .. [["),
        format!("' .. os.execute('touch {at}') .. '"),
        format!("\\\" .. io.popen('touch {at}') .. \\\""),
        format!("return (function() io.open('{at}','w') end)()"),
        "os.exit(1)".into(),
        "../../../../etc/passwd".into(),
        "%s%s%s%n%99999d".into(),
        "\u{1b}LJ\u{2}".into(),
        "{variant:1}{range:0.5}{tags:x}+1 to maximum Life".into(),
        "x".repeat(100_000),
        "(".repeat(10_000),
    ];
    if !all {
        codes = vec![codes[..9].join("\n")];
    }
    let plain = || build("Whirling Blades", DAGGER, "");
    let normal = Ask::Open { xml: plain(), worn: BTreeMap::new() };
    let mut e = Process::start();
    let start = e.ask(&normal);
    assert!(matches!(start, Some(Answer::Opened { .. })), "{start:?}");
    let mut stuck = 0;
    for code in &codes {
        let text = code.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;").replace(['\u{1b}', '\u{2}'], "");
        let item = format!("{DAGGER}{text}\n");
        for xml in [
            build("Whirling Blades", DAGGER, &text),
            build("Whirling Blades", &item, ""),
            build(&text, DAGGER, ""),
            plain().replace("\"Shadow\"", &format!("\"{text}\"")),
            plain().replace("1_0", &text),
            plain().replace("Weapon 1", &text),
        ] {
            // It may refuse all of this, or never finish, as long as that is all.
            let open = Ask::Open { xml, worn: BTreeMap::from([("Ring 1".into(), code.clone())]) };
            let first = e.ask(&open);
            let then = e.ask(&Ask::Try { slot: "Ring 1".into(), item: format!("{RING}{code}\n"), equip: false });
            assert!(!mark.exists(), "{code} ran");
            // The app also starts over after a failure, because parts of the build can stay behind.
            if !matches!((&first, then), (Some(Answer::Opened { .. }), Some(Answer::Tried { .. }))) {
                stuck += usize::from(first.is_none());
                e = Process::start();
            }
        }
    }
    println!("{stuck} took too long");
    // It still works, and still gives the same numbers.
    assert_eq!(e.ask(&normal), start);
}

/// What a passive is tried with. The Shadow's tree starts with 10364 and 52980, each `10%` damage or defence.
fn passive(e: &Engine, id: u32, set: u8, nodes: &[u32]) -> Answer {
    e.answer(Ask::Passive { id, set, attributes: BTreeMap::from([(55342, "Intelligence".to_owned())]), other: "Strength".into(), nodes: nodes.to_vec() })
}
/// Whether it is already taken, the points that were counted, and the totals before and after.
fn told(a: Answer) -> (bool, Vec<u32>, Totals, Totals) {
    let Answer::Passive { taken, mut way, before, after, .. } = a else { panic!("{a:?}") };
    way.sort();
    (taken, way, before, after)
}
fn with_tree(nodes: &str) -> String {
    // The other tests do without a tree, so their number for the class does not have to be right.
    build("Whirling Blades", DAGGER, "").replace("classId=\"6\"", "classId=\"4\"").replace("nodes=\"\"", &format!("nodes=\"{nodes}\""))
}

#[test]
fn a_passive_is_tried_with_the_way_to_it() {
    let e = Engine::new().unwrap();
    assert_eq!(passive(&e, 10364, 0, &[]), Answer::Failed("runtime error: no build is open".into()));
    open(&e, with_tree(""), &[]);
    let (taken, way, plain, one) = told(passive(&e, 10364, 0, &[]));
    assert_eq!((taken, way), (false, vec![10364]));
    assert!(one["DPS"] > plain["DPS"]);
    // Two nodes away, and the first one counts too.
    let (taken, way, before, two) = told(passive(&e, 42857, 0, &[]));
    assert_eq!((taken, way, &before), (false, vec![10364, 42857], &plain));
    assert!(two["DPS"] > one["DPS"]);
    // It is the same as having them, and nothing stays behind.
    assert_eq!(told(passive(&e, 10364, 0, &[])).3, one);
    let Answer::Opened { totals } = open(&e, with_tree("10364,42857"), &[]) else { panic!() };
    assert_eq!(totals, two);
    // And taking them out again gives what was there before.
    assert_eq!(told(passive(&e, 10364, 0, &[])), (true, vec![10364, 42857], two.clone(), plain));
    assert_eq!(told(passive(&e, 42857, 0, &[])), (true, vec![42857], two, one));
}

#[test]
fn a_keystone_far_away_counts() {
    let e = Engine::new().unwrap();
    open(&e, with_tree(""), &[]);
    let (taken, way, before, after) = told(passive(&e, CHAOS_INOCULATION, 0, &[]));
    assert!(!taken && way.len() > 10 && way.contains(&CHAOS_INOCULATION), "{way:?}");
    assert!(before["Life"] > 100.0);
    assert_eq!(after["Life"], 1.0);
}
const CHAOS_INOCULATION: u32 = 56349;

#[test]
fn everything_that_hangs_on_a_passive_goes_with_it() {
    let e = Engine::new().unwrap();
    // A circle that is only joined to the start by its first node. Path of Building's own list leaves parts of these out.
    open(&e, with_tree("10364,42857,7576,20024,33866,44223,49220"), &[]);
    assert_eq!(told(passive(&e, 42857, 0, &[])).1, [7576, 20024, 33866, 42857, 44223, 49220]);
    assert_eq!(told(passive(&e, 7576, 0, &[])).1, [7576], "the other way round still leads there");
}

#[test]
fn the_caller_can_choose_the_way_and_the_attributes() {
    let e = Engine::new().unwrap();
    open(&e, with_tree(""), &[]);
    let (_, way, before, after) = told(passive(&e, 55342, 0, &[]));
    assert_eq!(way, [10364, 55342]);
    assert!(after["Mana"] > before["Mana"], "intelligence, as the build picks");
    let (_, way, _, after) = told(passive(&e, 44343, 0, &[]));
    assert_eq!(way, [44343, 52980]);
    assert!(after["Life"] > before["Life"], "strength, for one that the build does not name");
    let (_, way, _, after) = told(passive(&e, 20024, 0, &[10364, 42857, 7576, 20024, 999999]));
    assert_eq!(way, [7576, 10364, 20024, 42857]);
    assert!(after["DPS"] > told(passive(&e, 20024, 0, &[])).3["DPS"]);
}

#[test]
fn a_passive_for_a_weapon_set_counts_only_with_it() {
    let e = Engine::new().unwrap();
    open(&e, with_tree(""), &[]);
    let (_, _, before, one) = told(passive(&e, 10364, 1, &[]));
    let two = told(passive(&e, 10364, 2, &[])).3;
    assert!(one["DPS"] > before["DPS"]);
    assert_eq!(two, before);
    // Asking for one set does not change what the next question sees.
    assert_eq!(told(passive(&e, 10364, 0, &[])).3, one);
}

/// The way to a passive for both sets then counts for both, too. What was picked on it stays.
#[test]
fn passives_of_a_weapon_set_can_be_on_the_way() {
    let e = Engine::new().unwrap();
    let more = r#"<WeaponSet1 nodes="10364,55342"/><AttributeOverride strNodes="" dexNodes="55342" intNodes=""/></Spec>"#;
    open(&e, with_tree("10364,55342").replacen("/></Tree>", &format!(">{more}</Tree>"), 1), &[]);
    let (_, way, before, after) = told(passive(&e, 17248, 0, &[]));
    assert_eq!(way, [10364, 17248, 55342]);
    assert_eq!(after["Mana"], before["Mana"]);
    assert!(after["Life"] > before["Life"]);
    // For the same set, only the last one is new.
    assert_eq!(told(passive(&e, 17248, 1, &[])).1, [17248]);
}

#[test]
fn a_passive_counts_for_the_rotation() {
    let e = Engine::new().unwrap();
    open(&e, with_tree(""), &[]);
    let base = play(&e, &["Whirling Blades"], false, &[]);
    let Answer::Passive { uses, .. } = passive(&e, 10364, 0, &[]) else { panic!() };
    assert!(uses[&1]["TotalDPS"] > base[&1]["TotalDPS"]);
    // An item can still be tried after it.
    assert_eq!(play(&e, &["Whirling Blades"], false, &[]), base);
}

#[test]
fn a_passive_that_cannot_be_tried_says_why() {
    let e = Engine::new().unwrap();
    open(&e, with_tree(""), &[]);
    for (id, why) in [(999_999, "not known"), (44683, "begins here"), (47175, "begins here")] {
        let Answer::Failed(e) = passive(&e, id, 0, &[]) else { panic!("{id}") };
        assert!(e.contains(why), "{e}");
    }
    open(&e, with_tree(""), &[("Amulet", "Rarity: RARE\nDoom Locket\nGold Amulet\nImplicits: 0\n{enchant}Allocates Flow Like Water\n")]);
    let Answer::Failed(why) = passive(&e, 49220, 0, &[]) else { panic!() };
    assert!(why.contains("an item gives"), "{why}");
}
