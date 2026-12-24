//! Whether the game is among the running programs, going by their names. Nothing here opens the game's process.

use std::time::Duration;

/// How often to look. Windows can only list every program at once, which takes it longer.
pub const EVERY: Duration = Duration::from_secs(if cfg!(windows) { 10 } else { 5 });

/// Whether a program with this name is the game. Path of Exile 1 has the same names. An installer is not the game.
pub fn is_game(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("pathofexile") && !name.contains("_se")
}

/// The names of the running programs.
pub use os::Programs;

#[cfg(target_os = "linux")]
mod os {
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
mod os {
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
mod os {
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
}
