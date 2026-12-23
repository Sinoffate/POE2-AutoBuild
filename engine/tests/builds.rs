//! Path of Building itself, with builds that are made up for this.

use engine::{Answer, Ask, Engine, Totals};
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
        Answer::Tried { skill, before, after } => (skill, before, after),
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
    let after = e.answer(Ask::Try { slot: "Ring 1".into(), item: RING.into(), equip: true });
    assert_eq!(after, Answer::Failed("runtime error: no build is open".into()));
    e.tidy().unwrap();
}

/// The engine as the app runs it, with a limit on how long an answer may take.
struct Process(Child, Receiver<String>);
impl Process {
    fn start() -> Self {
        Self::with(&[])
    }
    fn with(args: &[&str]) -> Self {
        // Cargo builds the example next to the tests.
        let exe = std::env::current_exe().unwrap().ancestors().nth(2).unwrap().join("examples").join(format!("serve{}", std::env::consts::EXE_SUFFIX));
        let mut child = Command::new(exe).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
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
