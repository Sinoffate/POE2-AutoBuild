//! Guards the parts around the step logic: the files that are followed, the build sites, the overlay's box, and the
//! rules that keep the player's account safe.

use autobuild_core::data::GameData;
use autobuild_core::follow::{LogUpdate, follow_log, follow_saves};
use autobuild_core::log::Event;
use autobuild_core::notes::{FORUM, NEWS, RELEASES};
use autobuild_core::overlay::Placement;
use autobuild_core::pob::Result;
use autobuild_core::sources::{Directory, Found, Item, Sources, code, refresh};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("autobuild-edges-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

// ---- account safety ----

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for f in fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
        if f.is_dir() {
            rust_files(&f, out);
        } else if f.extension().is_some_and(|x| x == "rs") {
            out.push(f);
        }
    }
}

/// The forum's terms do not allow reading it with a program, so its address only goes to the browser.
#[test]
fn the_forum_is_never_loaded_by_the_app() {
    assert!(FORUM.starts_with("https://www.pathofexile.com/"));
    assert!(NEWS.starts_with("https://api.steampowered.com/") && RELEASES.starts_with("https://api.github.com/"));
    let mut files = vec![];
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src"), &mut files);
    for f in files {
        for l in fs::read_to_string(&f).unwrap().lines().filter(|l| l.contains("net::") || l.contains("AGENT")) {
            assert!(!l.contains("FORUM") && !l.contains("pathofexile.com"), "{}: {l}", f.display());
        }
    }
}

/// The app may look at the clipboard once, after the player copies an item in the game. So one place reads it.
#[test]
fn the_clipboard_is_read_in_one_place() {
    let mut files = vec![];
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src"), &mut files);
    let code: String = files.iter().map(|f| fs::read_to_string(f).unwrap()).collect();
    assert_eq!((code.matches("arboard::").count(), code.matches("platform::clipboard()").count()), (1, 1));
}

/// Grinding Gear Games forbids reading the game's memory, plugging into it and sending it input, and using the trade
/// site's hidden addresses. This only finds the usual ways, so a review still has to look for others.
#[test]
fn nothing_reaches_into_the_game() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = vec![];
    rust_files(&root.join("app/src"), &mut files);
    rust_files(&root.join("core/src"), &mut files);
    rust_files(&root.join("engine/src"), &mut files);
    assert!(files.len() > 15, "the code has moved, so this looks in the wrong place");
    let calls = [
        // memory and code in another process
        "OpenProcess",
        "ReadProcessMemory",
        "WriteProcessMemory",
        "VirtualAllocEx",
        "CreateRemoteThread",
        "SetWindowsHook",
        "process_vm_readv",
        "ptrace",
        "/proc",
        "Module32",
        "Heap32",
        "TH32CS_SNAPMODULE",
        "TH32CS_SNAPHEAPLIST",
        "TH32CS_SNAPALL",
        "task_for_pid",
        "mach_vm_read",
        // input
        "SendInput",
        "keybd_event",
        "mouse_event",
        "SetCursorPos",
        "PostMessage",
        "SendMessage",
        "xtest",
        "uinput",
        "CGEventPost",
        "warp_pointer",
        // the trade site's own interface
        "api/trade",
    ];
    for f in files {
        let mut text = fs::read_to_string(&f).unwrap().to_lowercase();
        // Noticing that the game starts or closes needs the names of the running programs. The list and these two files have them, and nothing else is read there.
        if f.ends_with("app/src/programs.rs") {
            for names in ["read_dir(\"/proc\")", "\"/proc/{p}/comm\"", "\"/proc/{p}/cmdline\""] {
                assert_eq!(text.matches(names).count(), 1, "{names}");
                text = text.replace(names, "");
            }
        }
        for c in calls {
            assert!(!text.contains(&c.to_lowercase()), "{} uses {c}", f.display());
        }
    }
    let manifest = fs::read_to_string(root.join("app/Cargo.toml")).unwrap() + &fs::read_to_string(root.join("core/Cargo.toml")).unwrap();
    for part in ["Diagnostics_Debug", "Memory", "Threading", "xtest"] {
        assert!(!manifest.contains(part), "a Cargo.toml turns on {part}");
    }
}

#[test]
fn no_crate_brings_input_memory_or_a_web_view() {
    let lock = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.lock")).unwrap();
    let names: Vec<&str> = lock.lines().filter_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"')).collect();
    assert!(names.contains(&"eframe"));
    for bad in ["enigo", "rdev", "autopilot", "inputbot", "device_query", "process-memory", "read-process-memory", "proc_mem", "dll-syringe", "retour", "tauri", "wry", "cef", "web-view", "webview2-com", "electron"] {
        assert!(!names.contains(&bad), "{bad}");
    }
}

#[test]
fn builds_are_not_looked_for_on_sites_that_forbid_it() {
    let s = Sources::default();
    assert!(!s.directories.is_empty());
    for u in s.directories.iter().map(|d| &d.url).chain(&s.builds) {
        let host = u.strip_prefix("https://").unwrap_or_else(|| panic!("{u} is not https")).split('/').next().unwrap();
        assert!(!["poe.ninja", "maxroll.gg", "pathofexile.com"].iter().any(|b| host.ends_with(b)), "{u}");
    }
}

// ---- build sites ----

#[test]
fn a_page_that_is_not_a_build_is_refused() {
    let get = |answer: &str| {
        let answer = answer.to_owned();
        move |_: &str, _: u64| -> Result<String> { Ok(answer.clone()) }
    };
    let good = "A".repeat(200);
    assert_eq!(code("https://pobb.in/aaaaa1", &get(&format!(" {good}\n"))).unwrap(), good);
    assert!(code("https://pobb.in/aaaaa1", &get(&"<p>Not found</p>".repeat(20))).is_err());
    assert!(code("https://pobb.in/aaaaa1", &get("too short")).is_err());
}

#[test]
fn each_site_is_asked_at_its_own_address() {
    let asked = |url: &str| {
        let e = code(url, &|u: &str, _: u64| -> Result<String> { Err(u.to_owned()) });
        e.unwrap_err()
    };
    assert_eq!(asked("https://pobb.in/u/Some-One/abcdef"), "https://pobb.in/u/Some-One/abcdef/raw");
    assert_eq!(asked("https://pob.codes/b/abc?x"), "https://api.pob.codes/abc/raw");
    assert_eq!(asked("https://poe2db.tw/us/pob/abc"), "https://poe2db.tw/pob/abc/raw");
}

#[test]
fn a_huge_list_stays_small_and_gentle() {
    let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let get = |url: &str, _: u64| -> Result<String> {
        if url.starts_with("https://list.example") {
            return Ok((0..300).map(|i| format!("https://pobb.in/build{i:03} ")).collect());
        }
        most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(1));
        now.fetch_sub(1, Ordering::SeqCst);
        Ok("A".repeat(200))
    };
    let from = Sources { directories: vec![Directory { name: "Site".into(), url: "https://list.example/1".into() }], builds: vec![], left_out: vec![], first: None };
    let old = Found { at: 1, items: vec![Item { url: "https://pobb.in/older".into(), source: String::new(), credit: None, posted: None, code: "x".into() }] };
    let found = refresh(&from, &old, 2, &get).0.unwrap();
    assert_eq!(found.items.len(), 72);
    assert_eq!(found.items[0].url, "https://pobb.in/build000");
    assert!(most.load(Ordering::SeqCst) <= 3, "at most three at once");
}

// ---- files that are followed ----

#[test]
fn a_log_that_comes_back_is_read_from_where_it_was() {
    let path = scratch("log").join("Client.txt");
    let line = |l: u8| format!("2026/12/20 10:00:00 1 a [INFO Client 1] : Bob (Witch) is now level {l}\r\n");
    let (tx, rx) = mpsc::channel();
    let f = follow_log(path.clone(), None, Duration::from_millis(5), move |u| {
        let _ = tx.send(u);
    });
    let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(next(), LogUpdate::Lost(_)));
    assert!(rx.recv_timeout(Duration::from_millis(60)).is_err(), "said once, not over and over");
    // Odd bytes in one line must not lose the next. Written whole, so that both lines arrive together.
    let part = path.with_extension("part");
    fs::write(&part, [b"\xff\xfe not text\r\n".as_slice(), line(2).as_bytes()].concat()).unwrap();
    fs::rename(&part, &path).unwrap();
    assert!(matches!(next(), LogUpdate::Read(r) if matches!(r.events[..], [Event::Level { level: 2, .. }])));
    assert!(matches!(next(), LogUpdate::Live));
    drop(f);
}

#[test]
fn a_character_saved_in_path_of_building_is_found() {
    let d = scratch("saves");
    let folder = d.join("Path of Building (PoE2)/Builds/Mine");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("broken.xml"), "<oops").unwrap();
    fs::write(folder.join("Me.xml"), r#"<PathOfBuilding2><Build level="12" className="Witch" ascendClassName="None"/><Tree><Spec nodes="1,2,2"><WeaponSet1 nodes="3"/></Spec></Tree></PathOfBuilding2>"#).unwrap();
    let (tx, rx) = mpsc::channel();
    let f = follow_saves(
        vec![d.clone()],
        |_| "2026/12/20 10:00:00".into(),
        Duration::from_millis(5),
        move |i| {
            let _ = tx.send(i);
        },
    );
    let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(got.len(), 1);
    let i = &got[0];
    assert_eq!((i.file.as_deref(), i.class.as_str(), i.ascendancy.as_str(), i.level), (Some("Me.xml"), "Witch", "", 12));
    assert_eq!(i.have, [1, 2, 3]);
    assert!(rx.recv_timeout(Duration::from_millis(60)).is_err(), "nothing is sent while nothing changes");
    drop(f);
    fs::remove_dir_all(d).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn the_log_is_found_in_another_steam_library() {
    use autobuild_core::follow::find_log;
    let home = scratch("home");
    let steam = home.join(".local/share/Steam/steamapps");
    fs::create_dir_all(&steam).unwrap();
    assert_eq!(find_log(&home), None);
    let games = home.join("games");
    let log = games.join("steamapps/common/Path of Exile 2/logs/Client.txt");
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    fs::write(&log, "").unwrap();
    fs::write(steam.join("libraryfolders.vdf"), format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", games.display())).unwrap();
    assert_eq!(find_log(&home), Some(log));
    fs::remove_dir_all(home).unwrap();
}

/// Lutris, Bottles and Wine keep the game in a Windows folder of its own when it does not come from Steam.
#[cfg(target_os = "linux")]
#[test]
fn the_game_is_found_without_steam() {
    use autobuild_core::{follow, planner};
    for (n, place) in [".wine", "Games/path-of-exile-2", ".local/share/bottles/bottles/Gaming", ".var/app/com.usebottles.bottles/data/bottles/bottles/Gaming"].into_iter().enumerate() {
        let home = scratch(&format!("wine-{n}"));
        let drive = home.join(place).join("drive_c");
        let log = drive.join("Program Files (x86)/Grinding Gear Games/Path of Exile 2/logs/Client.txt");
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        fs::write(&log, "").unwrap();
        assert_eq!(follow::find_log(&home), Some(log.clone()));

        let mine = drive.join("users/me/Documents");
        fs::create_dir_all(mine.join("My Games/Path of Exile 2")).unwrap();
        fs::create_dir_all(drive.join("users/link")).unwrap();
        std::os::unix::fs::symlink(home.join("Documents"), drive.join("users/link/Documents")).unwrap();
        fs::create_dir_all(home.join("Documents")).unwrap();
        let documents = follow::documents(&home, None);
        assert_eq!(documents.iter().filter(|d| d.starts_with(&drive)).collect::<Vec<_>>(), [&mine], "a link to the real Documents is left out");
        let folder = Some(mine.join("My Games/Path of Exile 2/BuildPlanner"));
        assert_eq!(planner::folder(&documents, None), folder);
        assert_eq!(planner::folder(&[], Some(&log)), folder);
        fs::remove_dir_all(home).unwrap();
    }
}

// ---- the overlay's box ----

#[test]
fn spending_points_keeps_the_box_in_place() {
    let data = GameData::get();
    let class = data.class("Shadow").unwrap();
    // Two nodes far enough apart to measure the tree with.
    let a = data.node(class.start).unwrap();
    let far = |n: &&autobuild_core::data::Node| (300.0..3000.0).contains(&(n.x - a.x).hypot(n.y - a.y));
    let b = data.nodes.iter().find(far).unwrap();
    let c = data.nodes.iter().filter(far).nth(20).unwrap();
    let screen = |scale: f32, off: (f32, f32)| move |n: &autobuild_core::data::Node| (n.x * scale + off.0, n.y * scale + off.1);
    let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) < 1.0;

    let mut p = Placement::default();
    let on = screen(0.08, (900.0, 500.0));
    p.took(data, a.id, on(a), 0.0);
    assert!(!p.known() && p.position(data, c.id).is_none(), "one point does not give the size");
    p.took(data, b.id, on(b), 5.0);
    assert!(near(p.position(data, c.id).unwrap(), on(c)), "two do");
    // A pointer that is a little off does not move the box.
    let off = on(a);
    p.took(data, a.id, (off.0 + 10.0, off.1 - 10.0), 60.0);
    assert!(near(p.position(data, c.id).unwrap(), on(c)));
    // The tree was dragged to another place.
    let on = screen(0.08, (200.0, 100.0));
    p.took(data, b.id, on(b), 200.0);
    assert!(near(p.position(data, c.id).unwrap(), on(c)));
    // Only the size is kept for the next start.
    let p: Placement = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert!(!p.known() && (p.scale.unwrap() - 0.08).abs() < 0.001);
}
