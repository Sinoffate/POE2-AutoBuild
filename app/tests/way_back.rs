//! An update that does not start: the app itself is the new version, and without a screen it stops or waits at its
//! message. A small program that only says its version is the one from before.
#![cfg(any(windows, target_os = "linux"))]

use autobuild_core::update::sha256;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use std::{env, fs};

/// Says that it is 0.0.1. Opened as an app, it writes down that it was, and what it was opened with.
const BEFORE: &str = r#"fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--version"] { return println!("0.0.1"); }
    std::fs::write(std::env::current_exe().unwrap().with_file_name("opened.txt"), args.join(" ")).unwrap();
}"#;

struct Tidy(PathBuf);
impl Drop for Tidy {
    fn drop(&mut self) {
        // Windows keeps a program that is just ending.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            sleep(Duration::from_millis(250));
        }
    }
}

fn version(app: &Path) -> String {
    String::from_utf8(Command::new(app).arg("--version").output().unwrap().stdout).unwrap().trim().to_owned()
}
/// Opens the app and ends it like a person would who sees nothing happen. Gives back whether it ended by itself, and well.
fn open(app: &Path, home: &Path) -> bool {
    let mut c = Command::new(app).arg("--with-game").env("AUTOBUILD_HOME", home).env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").stderr(Stdio::null()).spawn().unwrap();
    let from = Instant::now();
    // Less than the time after which it counts as started.
    while from.elapsed() < Duration::from_secs(6) {
        if let Some(s) = c.try_wait().unwrap() {
            return s.success();
        }
        sleep(Duration::from_millis(50));
    }
    c.kill().unwrap();
    c.wait().unwrap();
    false
}

#[test]
fn an_update_that_twice_does_not_start_makes_way_for_the_version_before_it() {
    let dir = env::temp_dir().join(format!("autobuild-way-back-{}", std::process::id()));
    let (own, home) = (dir.join("poe2-autobuild"), dir.clone());
    fs::create_dir_all(own.join("before-update")).unwrap();
    let _tidy = Tidy(dir.clone());
    let app = dir.join(format!("app{}", env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_poe2-autobuild"), &app).unwrap();
    let new = version(&app);

    let source = dir.join("before.rs");
    fs::write(&source, BEFORE).unwrap();
    let kept = own.join("before-update/0.0.1.kept");
    assert!(Command::new(env::var_os("RUSTC").unwrap_or("rustc".into())).arg(&source).arg("-o").arg(&kept).status().unwrap().success());
    let before = fs::read(&kept).unwrap();

    // As an update leaves it.
    let record = own.join("update.json");
    let read = || serde_json::from_slice::<Value>(&fs::read(&record).unwrap()).unwrap();
    fs::write(&record, json!({ "ran": "0.0.1", "kept": { "version": "0.0.1", "sha256": sha256(&before) }, "new": { "version": new, "starts": 0 } }).to_string()).unwrap();
    let state = own.join("state.json");
    let had = json!({ "settings": { "card_place": 2 } }).to_string();
    fs::write(&state, &had).unwrap();

    let opened = dir.join("opened.txt");
    for starts in 1..=2 {
        assert!(!open(&app, &home), "start {starts} did not fail");
        assert_eq!((version(&app), &read()["new"]["starts"]), (new.clone(), &json!(starts)));
        assert!(!opened.exists());
        fs::write(&state, "what the bad version saved").unwrap();
    }
    assert!(open(&app, &home), "the third time ends well, because the version before is opened instead");
    let from = Instant::now();
    while !opened.exists() && from.elapsed() < Duration::from_secs(10) {
        sleep(Duration::from_millis(50));
    }
    sleep(Duration::from_millis(500));
    assert_eq!(fs::read_to_string(&opened).unwrap(), "--with-game");
    assert_eq!(fs::read(&app).unwrap(), before);
    assert_eq!(fs::read_to_string(&state).unwrap(), had);
    assert_eq!(fs::read_to_string(own.join("before-update/left-state.json")).unwrap(), "what the bad version saved");
    let r = read();
    assert_eq!((&r["left"]["version"], &r["left"]["failed"], &r["kept"], &r["new"]), (&json!(new), &json!(true), &Value::Null, &Value::Null));
    assert!(!kept.exists());
}
