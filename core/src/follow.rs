//! Follows files the game and Path of Building already write. Read-only, and on a thread of its own.

use crate::log::{Event, parse};
use crate::pob::{Import, read_import};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

#[derive(Debug)]
pub enum LogUpdate {
    /// Forget earlier lines: this is a new file, or the game started it over.
    Reset,
    Events(Vec<Event>),
    /// Everything written so far has been read.
    Live,
    Lost(String),
}

/// Stops its thread when dropped.
pub struct Follower(Arc<AtomicBool>);
impl Drop for Follower {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn follow_log(path: PathBuf, every: Duration, mut send: impl FnMut(LogUpdate) + Send + 'static) -> Follower {
    let stop = Arc::new(AtomicBool::new(false));
    let halt = stop.clone();
    thread::spawn(move || {
        let (mut pos, mut lost, mut live) = (0u64, false, false);
        send(LogUpdate::Reset);
        while !halt.load(Ordering::Relaxed) {
            match read_new(&path, &mut pos, &mut live, &halt, &mut send) {
                Ok(()) => {
                    if !live || lost {
                        send(LogUpdate::Live);
                    }
                    (live, lost) = (true, false);
                }
                Err(e) if !lost => {
                    lost = true;
                    send(LogUpdate::Lost(e.to_string()));
                }
                Err(_) => {}
            }
            thread::sleep(every);
        }
    });
    Follower(stop)
}

fn read_new(path: &Path, pos: &mut u64, live: &mut bool, halt: &AtomicBool, send: &mut impl FnMut(LogUpdate)) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size < *pos {
        (*pos, *live) = (0, false);
        send(LogUpdate::Reset);
    }
    if size == *pos {
        return Ok(());
    }
    file.seek(SeekFrom::Start(*pos))?;
    let mut r = BufReader::with_capacity(1 << 20, file);
    let (mut line, mut events) = (vec![], vec![]);
    while !halt.load(Ordering::Relaxed) {
        line.clear();
        let n = r.read_until(b'\n', &mut line)?;
        if n == 0 || line.last() != Some(&b'\n') {
            break; // a half-written line is read again next time
        }
        *pos += n as u64;
        events.extend(parse(&String::from_utf8_lossy(&line)));
    }
    if !events.is_empty() {
        send(LogUpdate::Events(events));
    }
    Ok(())
}

/// Steam's folder name for the game, and its number for the compatibility files on Linux.
const STEAM_GAME: &str = "steamapps/common/Path of Exile 2";
const STEAM_ID: &str = "2694490";

/// Places the game is usually installed, for this operating system.
pub fn log_candidates(home: &Path) -> Vec<PathBuf> {
    let mut steam: Vec<PathBuf> = vec![];
    let mut direct: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for d in 'C'..='G' {
            steam.extend(["Program Files (x86)/Steam", "Steam", "SteamLibrary", "Games/Steam", "Games/SteamLibrary"].map(|s| PathBuf::from(format!("{d}:/{s}"))));
            direct.extend(["Program Files (x86)/Grinding Gear Games", "Program Files/Grinding Gear Games", "Grinding Gear Games", "Games"].map(|s| PathBuf::from(format!("{d}:/{s}/Path of Exile 2"))));
            direct.push(format!("{d}:/Program Files/Epic Games/PathOfExile2").into());
        }
    } else if cfg!(target_os = "macos") {
        steam.push(home.join("Library/Application Support/Steam"));
        direct.push(home.join("Library/Caches/com.GGG.PathOfExile2"));
    } else {
        steam.extend([".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"].map(|s| home.join(s)));
    }
    // Steam lists its other library folders itself.
    let extra: Vec<PathBuf> = steam
        .iter()
        .filter_map(|s| fs::read_to_string(s.join("steamapps/libraryfolders.vdf")).ok())
        .flat_map(|t| t.lines().filter_map(|l| Some(PathBuf::from(l.trim().strip_prefix("\"path\"")?.trim().trim_matches('"').replace("\\\\", "/")))).collect::<Vec<_>>())
        .collect();
    extra.into_iter().chain(steam).map(|s| s.join(STEAM_GAME)).chain(direct).map(|g| g.join("logs/Client.txt")).collect()
}
pub fn find_log(home: &Path) -> Option<PathBuf> {
    log_candidates(home).into_iter().find(|p| p.is_file())
}

/// `Documents` folders the game or Path of Building may use, including the ones inside Steam's Windows layer on Linux.
pub fn documents(home: &Path, documents: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = documents.into_iter().chain([home.join("Documents"), home.join("OneDrive/Documents")]).collect();
    if cfg!(target_os = "linux") {
        out.push(home.join(format!(".local/share/Steam/steamapps/compatdata/{STEAM_ID}/pfx/drive_c/users/steamuser/Documents")));
        out.push(home.join(".local/share"));
    }
    out.dedup();
    out
}

/// The game's own key for opening the passive tree, as a Windows key code.
pub fn passive_key(documents: &[PathBuf]) -> Option<u8> {
    for d in documents {
        for f in ["poe2_production_Config.ini", "production_Config.ini"] {
            let Ok(t) = fs::read(d.join("My Games/Path of Exile 2").join(f)) else { continue };
            let t = String::from_utf8_lossy(&t);
            let key = t.lines().filter(|l| l.starts_with("open_passive")).find_map(|l| l.split_once('=')?.1.split_whitespace().next()?.parse().ok());
            if key.is_some_and(|k| k > 7) {
                return key;
            }
        }
    }
    None
}

/// Sends characters saved in Path of Building's own folder, newest first, whenever one changes.
pub fn follow_saves(documents: Vec<PathBuf>, stamp: fn(SystemTime) -> String, every: Duration, mut send: impl FnMut(Vec<Import>) + Send + 'static) -> Follower {
    let stop = Arc::new(AtomicBool::new(false));
    let halt = stop.clone();
    thread::spawn(move || {
        let mut seen = vec![];
        while !halt.load(Ordering::Relaxed) {
            let mut files = vec![];
            for d in &documents {
                for name in ["Path of Building (PoE2)/Builds", "Path of Building (PoE2)"] {
                    collect_xml(&d.join(name), 2, &mut files);
                }
            }
            files.sort_by(|a, b| b.cmp(a));
            files.dedup();
            files.truncate(8);
            if files != seen {
                let found: Vec<Import> = files.iter().filter_map(|(t, p)| read_import(&fs::read_to_string(p).ok()?, stamp(*t), p.file_name().map(|f| f.to_string_lossy().into_owned())).ok()).collect();
                seen = files;
                if !found.is_empty() {
                    send(found);
                }
            }
            thread::sleep(every);
        }
    });
    Follower(stop)
}
fn collect_xml(dir: &Path, depth: u8, out: &mut Vec<(SystemTime, PathBuf)>) {
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, Ok(m)) = (f.path(), f.metadata()) else { continue };
        if m.is_dir() && depth > 0 {
            collect_xml(&p, depth - 1, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml"))
            && m.len() < 5_000_000
            && let Ok(t) = m.modified()
        {
            out.push((t, p));
        }
    }
}
