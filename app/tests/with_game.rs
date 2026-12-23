//! Starts the copy that waits for the game, as the system does at sign-in, and lets another program be the game.
#![cfg(any(windows, target_os = "linux"))]

#[cfg(windows)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};
use std::{env, fs};

/// It looks every 10 seconds on Windows.
const SOON: Duration = Duration::from_secs(25);

#[cfg(windows)]
const RUN: [&str; 3] = [r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "POE2 AutoBuild test"];
#[cfg(windows)]
fn turn(on: bool, _: &Path) {
    let how: &[&str] = if on { &["/d", "x", "/f"] } else { &["/f"] };
    assert!(Command::new("reg").arg(if on { "add" } else { "delete" }).args(RUN).args(how).status().unwrap().success());
}
#[cfg(not(windows))]
fn turn(on: bool, home: &Path) {
    let file = home.join("autostart/poe2-autobuild.desktop");
    if on {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "[Desktop Entry]\n").unwrap();
    } else {
        fs::remove_file(file).unwrap();
    }
}

/// In KB, with what it shares with other programs. Nothing if this system's list looks different.
#[cfg(windows)]
fn memory(id: u32) -> Option<u32> {
    let list = Command::new("tasklist").args(["/fi", &format!("PID eq {id}"), "/fo", "csv", "/nh"]).output().ok()?;
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    list.trim().rsplit("\",\"").next()?.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()
}

fn wait(exe: &Path, home: &Path) -> Child {
    // Without a screen, the app it opens ends by itself on Linux.
    Command::new(exe).arg("--wait-for-game").env("AUTOBUILD_HOME", home).env_remove("DISPLAY").spawn().unwrap()
}
fn within(time: Duration, mut done: impl FnMut() -> bool) -> bool {
    let from = Instant::now();
    while from.elapsed() < time {
        if done() {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

/// Kills what a failed test leaves behind.
struct Tidy(PathBuf, Vec<Child>);
impl Drop for Tidy {
    fn drop(&mut self) {
        for c in &mut self.1 {
            let _ = c.kill();
            let _ = c.wait();
        }
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill").args(["/f", "/im", &name()]).status();
            let _ = Command::new("reg").arg("delete").args(RUN).arg("/f").status();
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn name() -> String {
    format!("autobuild-wait-{}{}", std::process::id(), env::consts::EXE_SUFFIX)
}

#[test]
fn the_app_opens_with_the_game_and_the_waiting_ends_when_it_is_turned_off() {
    let dir = env::temp_dir().join(format!("autobuild-with-game-{}", std::process::id()));
    let (home, other, app, game) = (dir.join("home"), dir.join("other"), dir.join(name()), dir.join("PathOfExileSteam.exe"));
    for h in [&home, &other] {
        fs::create_dir_all(h.join("poe2-autobuild")).unwrap();
    }
    for copy in [&app, &game] {
        fs::copy(env!("CARGO_BIN_EXE_poe2-autobuild"), copy).unwrap();
    }
    let mut t = Tidy(dir, vec![]);
    turn(true, &home);
    #[cfg(not(windows))]
    turn(true, &other);
    t.1.push(wait(&app, &home));
    // A second one ends, because the first is waiting already.
    let waiting = home.join("poe2-autobuild/waiting.lock");
    assert!(within(SOON, || waiting.exists()));
    sleep(Duration::from_secs(1));
    let mut second = wait(&app, &home);
    assert!(within(SOON, || second.try_wait().unwrap().is_some()));

    // It asks whether the app is open just before it opens it.
    let asked = home.join("poe2-autobuild/open.lock");
    assert!(!asked.exists());
    // Another program that keeps running, with the game's name.
    t.1.push(wait(&game, &other));
    assert!(within(SOON, || asked.exists()), "the app was not opened");
    assert!(t.1.iter_mut().all(|c| c.try_wait().unwrap().is_none()));

    #[cfg(windows)]
    if let Some(kb) = memory(t.1[0].id()) {
        // Past the test's own capture, so that the number is in the log of a run that went well.
        let _ = writeln!(std::io::stderr(), "the waiting takes {kb} KB of memory");
        assert!(kb < 20_000, "{kb} KB");
    }
    turn(false, &home);
    assert!(within(SOON, || t.1[0].try_wait().unwrap().is_some_and(|s| s.success())), "still waiting after it was turned off");
}
