//! Checks that a problem report says what helps, and nothing about who the person is.

use autobuild_core::graphics::Graphics;
use autobuild_core::report::{Crash, Facts, Problems, without_values, write};
use std::path::{Path, PathBuf};

fn problems(list: &[&str]) -> Problems {
    let mut p = Problems::default();
    list.iter().for_each(|t| p.add(5, t));
    p
}
fn report(home: &str, names: &[&str], paths: &[(&str, Result<PathBuf, Vec<PathBuf>>)], problems: &Problems, crash: Option<&Crash>) -> String {
    let graphics = Graphics::new("NVIDIA GeForce RTX 4070/PCIe/SSE2");
    let monitors = ["2560 by 1440 at 100%".to_owned()];
    let state = [("Overlay", "on".to_owned())];
    write(&Facts { version: "0.19.0", system: "Linux, x86_64", graphics: &graphics, monitors: &monitors, paths, state: &state, problems, crash, time: |at| Some(format!("at {at}")), home: Path::new(home), names })
}

#[test]
fn a_report_says_how_the_app_is_doing() {
    let paths = [("Game log", Ok("/home/jo/Steam/logs/Client.txt".into())), ("Build Planner", Err(vec![])), ("Other log", Err(vec!["/home/jo/a.txt".into(), "/mnt/b.txt".into()]))];
    let crash = Crash::new("0.18.0", 3, "app/src/map.rs:12:5", "index out of bounds: the len is 3 but the index is 7", problems(&["The disk is full"]));
    let text = report("/home/jo", &[], &paths, &problems(&["One", "Two\nlines"]), Some(&crash));
    let want = "POE2 AutoBuild problem report

Version: 0.19.0
System: Linux, x86_64
Drawn by: NVIDIA GeForce RTX 4070/PCIe/SSE2
Monitor: 2560 by 1440 at 100%
Overlay: on

Files and folders
Game log: ~/Steam/logs/Client.txt
Build Planner: not found
Other log: not found. Looked for:
  ~/a.txt
  /mnt/b.txt

The app stopped by itself
When: at 3, version 0.18.0
Where: app/src/map.rs:12:5
Why: index out of bounds: the len is 3 but the index is 7
Problems before that:
  at 5: The disk is full

Problems since the app was opened
  at 5: One
  at 5: Two lines
";
    assert_eq!(text, want);
    assert!(report("/home/jo", &[], &[], &Problems::default(), None).ends_with("opened\n  None\n"));
}

#[test]
fn nobody_is_named_in_a_report() {
    let key = "github_pat_11ABCDEFG0abcdefghij_KLMNOP";
    let said = problems(&[
        "/home/jo/x/state.json could not be saved: full",
        "Zoë and Bow_Zoë met Bow.",
        r"C:\Users\Jo Smith\Documents\a.txt is gone",
        r"D:\SteamLibrary\users\Other One\b",
        "/run/media/jo/games/Client.txt and /home/jo2/c",
        "/x/pfx/drive_c/users/steamuser/Documents and /y/drive_c/users/jo/Documents",
        &format!("The key {key} was refused"),
    ]);
    let text = report("/home/jo", &["Bow", "Zoë", "Bow_Zoë"], &[("Game log", Ok("/mnt/jo/Zoë/Client.txt".into()))], &said, Some(&Crash::new("1", 1, "x", "Zoë was here", said.clone())));
    for name in ["Zoë", "Bow", "Smith", "Other", "jo/", "jo2", key, "github_pat"] {
        assert!(!text.contains(name), "{name}: {text}");
    }
    for kept in [
        "~/x/state.json could not be saved: full",
        "(name) and (name) met (name).",
        r"C:\Users\(name)\Documents\a.txt is gone",
        "/run/media/(name)/games/Client.txt and /home/(name)/c",
        "users/steamuser/Documents and /y/drive_c/users/(name)/Documents",
        "The key (key) was refused",
        "Game log: /mnt/(name)/(name)/Client.txt",
    ] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    // A name that is part of a longer word is not that name, and a home folder at the top of the disk is not everything.
    let text = report("/", &["Log"], &[("Game log", Ok("/games/Logs/Client.txt".into()))], &Problems::default(), None);
    assert!(text.contains("Game log: /games/Logs/Client.txt"), "{text}");
}

#[test]
fn a_crash_does_not_quote_what_the_app_was_reading() {
    for (said, kept) in [
        ("called `Option::unwrap()` on a `None` value", "called `Option::unwrap()` on a `None` value"),
        ("byte index 1 is not a char boundary; it is inside 'é' (bytes 0..2) of `@From Zoë: hi `there` you`", "byte index 1 is not a char boundary; it is inside 'é' (bytes 0..2) of `…`"),
        (r#"called `Result::unwrap()` on an `Err` value: Custom { kind: Other, error: "Zoë \"x\" said" }"#, r#"called `Result::unwrap()` on an `Err` value: Custom { kind: Other, error: "…" }"#),
        ("assertion `left == right` failed\n  left: \"Zoë\"\n right: \"Bow\"", "assertion `left == right` failed\n  left: \"…\""),
        ("cut off in `the middle of Zoë", "cut off in `…"),
        ("nothing quoted", "nothing quoted"),
    ] {
        assert_eq!(without_values(said), kept);
    }
    let c = Crash::new("1", 1, "/home/runner/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/egui-0.38.1/src/ui.rs:5:1", "", Problems::default());
    assert_eq!(c.place, "egui-0.38.1/src/ui.rs:5:1");
    assert_eq!(Crash::new("1", 1, r"app\src\map.rs:1:1", "", Problems::default()).place, "app/src/map.rs:1:1");
}

#[test]
fn only_the_newest_problems_are_kept() {
    let mut p = Problems::default();
    (0..50).for_each(|i| p.add(i, &"é".repeat(1000)));
    let text = report("/home/jo", &[], &[], &p, None);
    let kept: Vec<_> = text.lines().filter(|l| l.contains('é')).collect();
    assert_eq!((kept.len(), kept[0].starts_with("  at 30: "), kept[0].chars().count()), (20, true, 409));
}
