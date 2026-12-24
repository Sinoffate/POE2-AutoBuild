//! Follows files the game and Path of Building already write. Read-only, and on a thread of its own.

use crate::log::{Event, Mark, PARSER, Read, opening, parse, stamp};
use crate::pob::{Import, Origin, read_import};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read as _, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

#[derive(Debug)]
pub enum LogUpdate {
    Read(Read),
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

/// Goes on from `mark` if the file is still the one that was read, and from its start if not.
pub fn follow_log(path: PathBuf, mut mark: Option<Mark>, every: Duration, mut send: impl FnMut(LogUpdate) + Send + 'static) -> Follower {
    let stop = Arc::new(AtomicBool::new(false));
    let halt = stop.clone();
    thread::spawn(move || {
        let (mut lost, mut live) = (false, false);
        while !halt.load(Ordering::Relaxed) {
            match read_new(&path, mark.as_ref().filter(|_| live && !lost), mark.as_ref(), &halt) {
                Ok(read) => {
                    if halt.load(Ordering::Relaxed) {
                        break; // this may not be all of it
                    }
                    if let Some(r) = read {
                        live &= !r.whole;
                        mark = Some(r.mark.clone());
                        // Chat and the like are no reason to wake anyone.
                        if !live || !r.events.is_empty() {
                            send(LogUpdate::Read(r));
                        }
                    }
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

/// The time of the last line before a place in the file.
fn last_stamp(file: &mut File, pos: u64) -> std::io::Result<Option<String>> {
    let mut b = vec![0; pos.min(4096) as usize];
    file.seek(SeekFrom::Start(pos - b.len() as u64))?;
    file.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).lines().rev().find_map(stamp).map(Into::into))
}

/// Reads what was written after `mark`. `sure` is the same mark, if the file was in use a moment ago.
fn read_new(path: &Path, sure: Option<&Mark>, mark: Option<&Mark>, halt: &AtomicBool) -> std::io::Result<Option<Read>> {
    // Almost every look ends here. Windows only knows the size of a file that is being written once it is opened.
    if cfg!(not(windows)) && sure.is_some_and(|m| fs::metadata(path).is_ok_and(|f| f.len() == m.pos)) {
        return Ok(None);
    }
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if sure.is_some_and(|m| m.pos == size) {
        return Ok(None);
    }
    let from = match mark {
        Some(m) if m.parser == PARSER && m.fits(&mut file)? => Some(m.pos),
        _ => None,
    };
    if from == Some(size) {
        return Ok(None);
    }
    let mut pos = from.unwrap_or(0);
    let mut last = last_stamp(&mut file, pos)?;
    file.seek(SeekFrom::Start(pos))?;
    let mut r = BufReader::with_capacity(1 << 20, file);
    let (mut line, mut events) = (vec![], vec![]);
    while !halt.load(Ordering::Relaxed) {
        line.clear();
        let n = r.read_until(b'\n', &mut line)?;
        if n == 0 || line.last() != Some(&b'\n') {
            break; // a half-written line is read again next time
        }
        pos += n as u64;
        let text = String::from_utf8_lossy(&line);
        let mut event = parse(&text);
        // The game was closed at some time after its last line, and nothing says when.
        if let (Some(Event::Away { at }), Some(last)) = (&mut event, &last)
            && opening(&text)
        {
            at.clone_from(last);
        }
        if let Some(at) = stamp(&text) {
            last.get_or_insert_default().replace_range(.., at);
        }
        events.extend(event);
    }
    if from == Some(pos) {
        return Ok(None);
    }
    Ok(Some(Read { events, mark: Mark::new(path, &mut r.into_inner(), pos)?, whole: from.is_none() }))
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
        direct.extend(wine_drives(home).into_iter().map(|c| c.join("Program Files (x86)/Grinding Gear Games/Path of Exile 2")));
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

/// The `drive_c` of each copy of Windows' folders that Wine keeps, for people who run the game without Steam.
/// These are where Wine itself, Lutris and Bottles put them.
fn wine_drives(home: &Path) -> Vec<PathBuf> {
    let many = ["Games", ".local/share/bottles/bottles", ".var/app/com.usebottles.bottles/data/bottles/bottles"];
    let inside = many.iter().filter_map(|d| fs::read_dir(home.join(d)).ok()).flatten().flatten().map(|d| d.path());
    [home.join(".wine")].into_iter().chain(inside).map(|p| p.join("drive_c")).filter(|c| c.is_dir()).collect()
}
/// The `Documents` of each person in a `drive_c`. Wine often makes it a link to the real one, which is left out.
pub(crate) fn wine_documents(drive_c: &Path) -> Vec<PathBuf> {
    let people = fs::read_dir(drive_c.join("users")).into_iter().flatten().flatten();
    people.map(|u| u.path().join("Documents")).filter(|d| d.is_dir() && !d.is_symlink()).collect()
}

/// `Documents` folders Path of Building may use, including the ones inside Steam's Windows layer on Linux.
pub fn documents(home: &Path, documents: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = documents.into_iter().chain([home.join("Documents"), home.join("OneDrive/Documents")]).collect();
    if cfg!(target_os = "linux") {
        out.push(home.join(format!(".local/share/Steam/steamapps/compatdata/{STEAM_ID}/pfx/drive_c/users/steamuser/Documents")));
        out.push(home.join(".local/share"));
        out.extend(wine_drives(home).iter().flat_map(|c| wine_documents(c)));
    }
    out.dedup();
    out
}

/// Where Path of Building keeps its builds, below `Documents`.
const SAVED: [&str; 2] = ["Path of Building (PoE2)/Builds", "Path of Building (PoE2)"];
/// The first of Path of Building's own folders that is there.
pub fn saved_builds(documents: &[PathBuf]) -> Option<PathBuf> {
    documents.iter().flat_map(|d| SAVED.map(|s| d.join(s))).find(|d| d.is_dir())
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
                for name in SAVED {
                    collect_xml(&d.join(name), 2, &mut files);
                }
            }
            files.sort_by(|a, b| b.cmp(a));
            files.dedup();
            files.truncate(8);
            if files != seen {
                let found: Vec<Import> = files
                    .iter()
                    .filter_map(|(t, p)| {
                        let i = read_import(&fs::read_to_string(p).ok()?, stamp(*t), p.file_name().map(|f| f.to_string_lossy().into_owned())).ok()?;
                        Some(Import { origin: Some(Origin::File(p.clone())), ..i })
                    })
                    .collect();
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
