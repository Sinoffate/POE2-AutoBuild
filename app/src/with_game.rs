//! Opens the app when the game starts, for people who turn that on.
//!
//! The system then starts this program at sign-in with [`WAIT`], and that copy only waits: no window, no internet. Every few
//! seconds it looks at the names of the running programs. It never opens the game's process or anything of it.

use crate::state::{Msg, Post, folders};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime};

const WAIT: &str = "--wait-for-game";
/// The app was opened for the game, so it should not come in front of it.
const WITH_GAME: &str = "--with-game";
/// How often to look. Windows can only list every program at once, which takes it longer.
pub const EVERY: Duration = Duration::from_secs(if cfg!(windows) { 10 } else { 5 });
/// Whether this system can do it.
pub const CAN: bool = cfg!(any(windows, target_os = "linux"));

/// Whether a program with this name is the game. Path of Exile 1 has the same names. An installer is not the game.
pub fn is_game(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("pathofexile") && !name.contains("_se")
}

pub use programs::Programs;

/// Whether it is on, as the open app knows it.
#[derive(Default)]
pub struct WithGame {
    ask: Option<Sender<bool>>,
    pub on: bool,
    pub wrong: String,
}
impl WithGame {
    /// Says that the app is open for as long as it is, and sees to it that what was set up still works.
    pub fn start(dir: PathBuf, post: Post) -> Self {
        if !CAN {
            return WithGame::default();
        }
        // Asked for now, because the answer changes once an update is in place.
        let exe = std::env::current_exe();
        let (ask, asked) = channel();
        thread::spawn(move || {
            let _open = say_open(&dir);
            let Ok(exe) = exe else { return };
            let mut done = match entry::read() {
                // Another copy of the app that is still there keeps it.
                Some(e) => match entry::exe(&e).filter(|e| e.is_file()) {
                    Some(set_up) => turn_on(&dir, &set_up),
                    None => turn_on(&dir, &exe),
                },
                None => Ok(()),
            };
            loop {
                post.send(Msg::WithGame(entry::read().is_some(), done.err().unwrap_or_default()));
                let Ok(on) = asked.recv() else { return };
                done = if on { turn_on(&dir, &exe) } else { entry::remove() };
            }
        });
        WithGame { ask: Some(ask), ..Default::default() }
    }
    pub fn turn(&mut self, on: bool) {
        self.on = on;
        if let Some(a) = &self.ask {
            let _ = a.send(on);
        }
    }
}

fn turn_on(dir: &Path, exe: &Path) -> Result<(), String> {
    let want = entry::text(exe)?;
    if entry::read().as_ref() != Some(&want) {
        entry::write(&want)?;
    }
    if is_free(&dir.join(WAITING)) {
        let mut c = start(exe, WAIT).map_err(|e| e.to_string())?;
        thread::spawn(move || c.wait());
    }
    Ok(())
}

/// The app holds the first one while it is open, and the waiting copy the second.
const OPEN: &str = "open.lock";
const WAITING: &str = "waiting.lock";
fn is_free(lock: &Path) -> bool {
    File::create(lock).is_ok_and(|f| !matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
}
/// Lasts until the file is dropped. After an update, the copy before this one may still be closing.
fn say_open(dir: &Path) -> Option<File> {
    let f = File::create(dir.join(OPEN)).ok()?;
    if let Err(TryLockError::WouldBlock) = f.try_lock() {
        thread::spawn(move || {
            let _ = f.lock();
            std::mem::forget(f);
        });
        return None;
    }
    Some(f)
}

fn start(exe: &Path, how: &str) -> std::io::Result<Child> {
    let mut c = Command::new(exe);
    c.arg(how).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // It goes on after the one that started it closes.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    c.spawn()
}

/// Whether the app was opened for the game.
pub fn opened_for_game() -> bool {
    std::env::args().nth(1).as_deref() == Some(WITH_GAME)
}
/// Waits, if that is what this copy was started for. Gives back whether it was.
pub fn waited() -> bool {
    let mine = std::env::args().nth(1).as_deref() == Some(WAIT);
    if mine
        && CAN
        && let Ok(exe) = std::env::current_exe()
    {
        wait(&folders().0, &exe);
    }
    mine
}

fn wait(dir: &Path, exe: &Path) {
    /// How many looks the app's file can be missing for. An update takes it away for a moment.
    const MISSING: u8 = 6;
    let Ok(lock) = File::create(dir.join(WAITING)) else { return };
    // The one before this may be about to end.
    for tries in 0.. {
        match lock.try_lock() {
            Ok(()) => break,
            Err(_) if tries < 10 => thread::sleep(Duration::from_millis(500)),
            Err(_) => return,
        }
    }
    let made = version_of(exe);
    let (mut programs, mut missing, mut app) = (Programs::default(), 0, None::<Child>);
    let mut was = programs.any(is_game);
    loop {
        thread::sleep(EVERY);
        // Ends when it is turned off, wherever that was done.
        if entry::read().is_none() {
            return;
        }
        match version_of(exe) {
            None if missing == MISSING => return,
            None => {
                missing += 1;
                continue;
            }
            // Updated, so the new version waits from now on.
            now if now != made => {
                drop(lock);
                let _ = start(exe, WAIT);
                return;
            }
            _ => missing = 0,
        }
        let now = programs.any(is_game);
        if now && !was && is_free(&dir.join(OPEN)) {
            app = start(exe, WITH_GAME).ok();
        } else if let Some(c) = &mut app {
            let _ = c.try_wait(); // or it would stay in the list of programs after it closes
        }
        was = now;
    }
}
fn version_of(exe: &Path) -> Option<(u64, SystemTime)> {
    let m = fs::metadata(exe).ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// The names of the running programs.
#[cfg(target_os = "linux")]
mod programs {
    use std::collections::HashMap;
    use std::fs;
    use std::io::Read;

    /// How many times each program was looked at. Names are only read while it is new, but more than once, because
    /// a program can have another name while it is still starting.
    #[derive(Default)]
    pub struct Programs(HashMap<u32, (u8, bool)>);
    impl Programs {
        const LOOKS: u8 = 6;
        pub fn any(&mut self, wanted: fn(&str) -> bool) -> bool {
            let mut now = HashMap::with_capacity(self.0.len() + 16);
            for p in fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()) {
                let (looks, mut hit) = self.0.get(&p).copied().unwrap_or_default();
                if looks < Self::LOOKS && !hit {
                    hit = names(p).iter().any(|n| wanted(n));
                }
                now.insert(p, (looks.saturating_add(1).min(Self::LOOKS), hit));
            }
            self.0 = now;
            self.0.values().any(|p| p.1)
        }
    }
    /// The name the system keeps, which is cut off after 15 letters, and the name of the file it was started from.
    fn names(p: u32) -> [String; 2] {
        // Only the start, because what follows the name can be anything, sign-in codes included.
        let read = |file: String| {
            let mut start = vec![];
            let _ = fs::File::open(file).and_then(|f| f.take(4096).read_to_end(&mut start));
            start.truncate(start.iter().position(|b| *b == 0).unwrap_or(start.len()));
            String::from_utf8_lossy(&start).into_owned()
        };
        let line = read(format!("/proc/{p}/cmdline"));
        let file = line.rsplit(['/', '\\']).next().unwrap_or_default();
        [read(format!("/proc/{p}/comm")).trim_end().to_owned(), file.to_owned()]
    }
}
#[cfg(windows)]
mod programs {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};

    #[derive(Default)]
    pub struct Programs(());
    impl Programs {
        /// The list has the names in it, so no program has to be opened for them.
        pub fn any(&mut self, wanted: fn(&str) -> bool) -> bool {
            // SAFETY: the entry says how large it is, outlives the calls, and the list is closed after the last one.
            unsafe {
                let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                if list == INVALID_HANDLE_VALUE {
                    return false;
                }
                let mut e: PROCESSENTRY32W = std::mem::zeroed();
                e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
                let (mut more, mut found) = (Process32FirstW(list, &mut e) != 0, false);
                while more && !found {
                    let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                    found = wanted(&String::from_utf16_lossy(&e.szExeFile[..end]));
                    more = Process32NextW(list, &mut e) != 0;
                }
                CloseHandle(list);
                found
            }
        }
    }
}
#[cfg(target_os = "macos")]
mod programs {
    use objc2_app_kit::NSWorkspace;

    #[derive(Default)]
    pub struct Programs(());
    impl Programs {
        /// Their names are the ones people see, which have spaces.
        pub fn any(&mut self, wanted: fn(&str) -> bool) -> bool {
            let apps = NSWorkspace::sharedWorkspace().runningApplications();
            apps.iter().any(|a| a.localizedName().is_some_and(|n| wanted(&n.to_string().replace(' ', ""))))
        }
    }
}

/// What makes a Linux desktop start the waiting: a file in its autostart folder.
#[cfg(target_os = "linux")]
mod entry {
    use super::WAIT;
    use std::fs;
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    fn file() -> Option<PathBuf> {
        let own = std::env::var_os("AUTOBUILD_HOME").map(PathBuf::from);
        Some(own.or_else(dirs::config_dir)?.join("autostart/poe2-autobuild.desktop"))
    }
    /// Nothing when it is off, which desktops also write into the file.
    pub fn read() -> Option<String> {
        let text = fs::read_to_string(file()?).ok()?;
        let off = text.lines().any(|l| matches!(l.replace(' ', "").to_lowercase().as_str(), "hidden=true" | "x-gnome-autostart-enabled=false"));
        (!off).then_some(text)
    }
    pub fn text(exe: &Path) -> Result<String, String> {
        let path = exe.to_str().filter(|p| !p.contains(char::is_control)).ok_or("the app's folder has a name that cannot be written down")?;
        // Quoted for the command, and then again because every text in this file is.
        let mut quoted = String::new();
        for c in path.chars() {
            match c {
                '"' | '`' | '$' => quoted.extend(["\\\\", c.encode_utf8(&mut [0; 4])]),
                '\\' => quoted += r"\\\\",
                '%' => quoted += "%%",
                c => quoted.push(c),
            }
        }
        let plain = path.replace('\\', r"\\");
        Ok(format!(
            "[Desktop Entry]\nType=Application\nName=POE2 AutoBuild, waiting for the game\nComment=Opens POE2 AutoBuild when Path of Exile 2 starts\nExec=\"{quoted}\" {WAIT}\nTryExec={plain}\nTerminal=false\nNoDisplay=true\n"
        ))
    }
    /// The app that it starts. Desktops leave the entry alone when this is gone.
    pub fn exe(text: &str) -> Option<PathBuf> {
        text.lines().find_map(|l| l.strip_prefix("TryExec=")).map(|p| p.replace(r"\\", r"\").into())
    }
    pub fn write(text: &str) -> Result<(), String> {
        let file = file().ok_or("the settings folder was not found")?;
        fs::create_dir_all(file.parent().unwrap_or(&file)).and_then(|()| fs::write(&file, text)).map_err(|e| e.to_string())
    }
    pub fn remove() -> Result<(), String> {
        match file().map(fs::remove_file) {
            Some(Err(e)) if e.kind() != ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}
/// What makes Windows start the waiting: the list of programs that start when this person signs in.
#[cfg(windows)]
mod entry {
    use super::WAIT;
    use std::io::Error;
    use std::path::{Path, PathBuf};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Task Manager notes that the person turned a program off there.
    const OFF: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    fn wide(t: &str) -> Vec<u16> {
        t.encode_utf16().chain([0]).collect()
    }
    fn name() -> Vec<u16> {
        // Tests leave the real one alone.
        wide(if std::env::var_os("AUTOBUILD_HOME").is_some() { "POE2 AutoBuild test" } else { "POE2 AutoBuild" })
    }
    fn get(key: &str, kind: u32) -> Option<Vec<u16>> {
        let (mut buf, name) = ([0u16; 1024], name());
        let mut size = size_of_val(&buf) as u32;
        // SAFETY: the texts end in zero, and the size of the buffer is passed with it.
        let done = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), name.as_ptr(), kind, null_mut(), buf.as_mut_ptr().cast(), &mut size) };
        (done == ERROR_SUCCESS).then(|| buf[..(size as usize / 2).min(buf.len())].to_vec())
    }
    fn delete(key: &str) -> Result<(), String> {
        // SAFETY: both texts end in zero.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), name().as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            e => Err(Error::from_raw_os_error(e as i32).to_string()),
        }
    }
    pub fn read() -> Option<String> {
        // Its first number is odd when it is off.
        if get(OFF, RRF_RT_REG_BINARY).and_then(|b| b.first().copied()).is_some_and(|b| b & 1 == 1) {
            return None;
        }
        get(RUN, RRF_RT_REG_SZ).map(|t| String::from_utf16_lossy(&t).trim_end_matches('\0').to_owned())
    }
    pub fn text(exe: &Path) -> Result<String, String> {
        let t = format!("\"{}\" {WAIT}", exe.to_str().ok_or("the app's folder has a name that cannot be written down")?);
        // Windows takes no longer ones here.
        if t.encode_utf16().count() > 260 { Err("the app is in a folder with too long a path. Move it to a shorter one".into()) } else { Ok(t) }
    }
    /// The app that it starts.
    pub fn exe(text: &str) -> Option<PathBuf> {
        text.strip_prefix('"')?.split('"').next().map(PathBuf::from)
    }
    pub fn write(text: &str) -> Result<(), String> {
        delete(OFF)?;
        let text = wide(text);
        // SAFETY: the texts end in zero, and the size of the last one is passed with it.
        match unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), name().as_ptr(), REG_SZ, text.as_ptr().cast(), size_of_val(&text[..]) as u32) } {
            ERROR_SUCCESS => Ok(()),
            e => Err(Error::from_raw_os_error(e as i32).to_string()),
        }
    }
    pub fn remove() -> Result<(), String> {
        delete(RUN)?;
        delete(OFF)
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod entry {
    use std::path::{Path, PathBuf};
    pub fn read() -> Option<String> {
        None
    }
    pub fn exe(_: &str) -> Option<PathBuf> {
        None
    }
    pub fn text(_: &Path) -> Result<String, String> {
        Err("this system cannot do that".into())
    }
    pub fn write(_: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn remove() -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_game_is_known_by_its_name() {
        for name in ["PathOfExileSteam.exe", "PathOfExile.exe", "PathOfExileEGS.exe", "PathOfExile_x64Steam.exe", "PathOfExile_KG.exe", "PathofExile.exe", "PathOfExileStea", "PathOfExile2.exe"] {
            assert!(is_game(name), "{name}");
        }
        for name in ["", "poe2-autobuild.exe", "poe2-autobuild", "Path of Building-PoE2.exe", "PathOfExile2_Setup.exe", "PathOfExile2_Se", "steam.exe", "NotPathOfExile.exe"] {
            assert!(!is_game(name), "{name}");
        }
    }

    /// Looking must take under 0.1% of one core. The middle of many, because another test can be in the way.
    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn looking_takes_almost_no_time() {
        let mut p = Programs::default();
        assert!(!p.any(is_game));
        let mut times: Vec<Duration> = (0..51)
            .map(|_| {
                let t = Instant::now();
                p.any(is_game);
                t.elapsed()
            })
            .collect();
        times.sort();
        // Past the test's own capture, so that the number is in the log of a run that went well.
        let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("looking for the game took {:?}\n", times[25]));
        assert!(times[25] < EVERY / 1000, "{:?}", times[25]);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_folder_with_odd_letters_is_written_as_desktops_read_it() {
        let text = entry::text(Path::new(r#"/a b/50%/$x`"\y/app"#)).unwrap();
        assert!(text.contains("Exec=\"/a b/50%%/\\\\$x\\\\`\\\\\"\\\\\\\\y/app\" --wait-for-game\n"), "{text}");
        assert!(entry::text(Path::new("/a\nExec=evil")).is_err());
    }

    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn the_entry_says_which_app_it_starts() {
        for path in if cfg!(windows) { [r"C:\a b\app.exe", r"D:\100%\é.exe"] } else { ["/a b/50%/$x\"", r"/x\y\\z/app"] } {
            assert_eq!(entry::exe(&entry::text(Path::new(path)).unwrap()).unwrap(), Path::new(path));
        }
        assert!(entry::exe("x").is_none());
    }
}
