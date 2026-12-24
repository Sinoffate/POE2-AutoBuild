//! Keeps the app up to date from this project's GitHub releases.

use crate::net::{self, Failed};
use crate::notes::{self, Got};
use crate::prices;
use crate::state::{Msg, Post};
use crate::way_back::{self, WayBack};
use autobuild_core::update::{self, LATEST, SYSTEM};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

/// Set by the release pipeline. A build made by hand has none and does not update itself.
const RELEASED: Option<&str> = option_env!("AUTOBUILD_VERSION");
pub fn version() -> &'static str {
    RELEASED.unwrap_or(env!("CARGO_PKG_VERSION"))
}
pub const EVERY: Duration = Duration::from_secs(4 * 60 * 60);
pub const MAX_APP: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Not a released build, or no releases for this system.
    Off(&'static str),
    Checking,
    Current,
    Downloading(String),
    /// Installed, and used from the next start.
    Ready(String),
    /// The version from before is in place, and the app should open again to use it.
    Back(String),
    /// There is nothing newer than the version that the person left, or that did not start.
    Left(String),
    /// Did not work this time, and may the next.
    Later(String),
    /// Will not work until the person does something.
    Failed(String),
}

#[derive(PartialEq)]
pub enum Ask {
    Check,
    /// Only load the prices again.
    Prices,
    /// Load the older prices, to compare with.
    Before,
    /// Put the version from before in place.
    Back,
    /// Install the version that was left after all.
    Again,
}

pub struct Updates {
    pub status: Status,
    pub way_back: WayBack,
    ask: Option<Sender<Ask>>,
}
impl Updates {
    pub fn start(dir: PathBuf, post: Post) -> Self {
        let way_back = WayBack::new(&dir);
        let off = match (RELEASED, SYSTEM, std::env::current_exe()) {
            (None, ..) => "This copy was built by hand, so it does not update itself.",
            (_, None, _) => "There are no releases for this system, so build new versions yourself.",
            (_, _, Err(_)) => "The app cannot find its own file, so it cannot update itself.",
            (Some(_), Some(system), Ok(exe)) => {
                let (ask, asked) = channel();
                thread::spawn(move || Worker { dir, exe, system, post, ready: None }.run(asked));
                return Updates { status: Status::Checking, way_back, ask: Some(ask) };
            }
        };
        // The notes of each version are still shown.
        let (ask, asked) = channel();
        thread::spawn(move || {
            prices::saved(&dir, &post);
            loop {
                post.send(Msg::Notes(Got::App(notes::releases())));
                prices::check(&dir, false, &post);
                if next(&asked, &dir, &post).is_none() {
                    return;
                }
            }
        });
        Updates { status: Status::Off(off), way_back, ask: Some(ask) }
    }
    pub fn ask(&self, a: Ask) {
        if let Some(s) = &self.ask {
            let _ = s.send(a);
        }
    }
}

/// Waits for what to do next: what the person asks for, or to check again after a while. None when the app closes.
/// Loading prices is done here, because it needs nothing else to be checked.
fn next(asked: &Receiver<Ask>, dir: &Path, post: &Post) -> Option<Ask> {
    loop {
        match asked.recv_timeout(EVERY) {
            Ok(Ask::Prices) => prices::check(dir, true, post),
            Ok(Ask::Before) => prices::before(post),
            Ok(a) => return Some(a),
            Err(RecvTimeoutError::Timeout) => return Some(Ask::Check),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

struct Worker {
    dir: PathBuf,
    exe: PathBuf,
    system: &'static str,
    post: Post,
    /// The version that is in place for the next start.
    ready: Option<String>,
}
impl Worker {
    fn run(mut self, asked: Receiver<Ask>) {
        if let Ok(_mine) = one_at_a_time(&self.dir) {
            clean(&self.exe);
        }
        prices::saved(&self.dir, &self.post);
        let mut ask = Ask::Check;
        loop {
            if ask == Ask::Again {
                way_back::allow(&self.dir);
            }
            let mut status = if ask == Ask::Back { self.go_back() } else { self.check() }.unwrap_or_else(|e| e);
            match (&status, &self.ready) {
                (Status::Ready(v) | Status::Back(v), _) => self.ready = Some(v.clone()),
                // Restarting comes first, and the new version checks again.
                (_, Some(v)) => status = Status::Ready(v.clone()),
                _ => {}
            }
            self.say(status);
            self.post.send(Msg::Notes(Got::App(notes::releases())));
            prices::check(&self.dir, false, &self.post);
            let Some(next) = next(&asked, &self.dir, &self.post) else { return };
            ask = next;
        }
    }
    fn say(&self, s: Status) {
        self.post.send(Msg::Update(s));
    }
    fn go_back(&self) -> Result<Status, Status> {
        let _mine = one_at_a_time(&self.dir).map_err(|e| Status::Later(e.to_string()))?;
        way_back::go_back(&self.dir, &self.exe, version(), false).map(Status::Back).map_err(Status::Later)
    }
    fn check(&self) -> Result<Status, Status> {
        if self.ready.is_none() {
            self.say(Status::Checking);
        }
        let explain = |e: Failed| match e {
            Failed::Status(404) => Status::Later("No release was found on GitHub.".into()),
            e => Status::Later(e.say("GitHub")),
        };
        let json = net::github(LATEST, "application/vnd.github+json", 4 << 20).map_err(explain)?;
        let Some(u) = update::newer(&String::from_utf8_lossy(&json), version(), self.system).map_err(Status::Later)? else {
            return Ok(Status::Current);
        };
        if way_back::was_left(&self.dir, &u.version) {
            return Ok(Status::Left(u.version));
        }
        let wrong = |e: String| Status::Failed(format!("Version {} could not be installed: {e}", u.version));
        // Another open copy of the app may be installing it, or may already have.
        let _mine = one_at_a_time(&self.dir).map_err(|e| wrong(e.to_string()))?;
        if says(&self.exe).is_ok_and(|v| v == u.version) {
            return Ok(Status::Ready(u.version));
        }
        self.say(Status::Downloading(u.version.clone()));
        let proof = net::github(&u.proof, "application/octet-stream", 1 << 20).map_err(explain)?;
        if !update::ours(&u, &proof) {
            return Err(wrong("nothing proves that this project made it".into()));
        }
        let bytes = net::github(&u.url, "application/octet-stream", MAX_APP).map_err(explain)?;
        if !update::intact(&u, &bytes) {
            return Err(Status::Later("The download was damaged. It will be tried again later.".into()));
        }
        let app = update::unpack(&bytes, MAX_APP).ok_or_else(|| wrong("the download does not hold the app".into()))?;
        way_back::update(&self.dir, &self.exe, &app, version(), &u.version).map_err(wrong)?;
        Ok(Status::Ready(u.version))
    }
}

/// Waits until no other open copy of the app is installing. Ends when the file is dropped.
fn one_at_a_time(dir: &Path) -> io::Result<File> {
    let f = File::create(dir.join("update.lock"))?;
    f.lock()?;
    Ok(f)
}
/// The same, for when there is no time to wait.
pub fn if_free(dir: &Path) -> io::Result<File> {
    let f = File::create(dir.join("update.lock"))?;
    f.try_lock()?;
    Ok(f)
}

/// The version an app file says it is, which also shows that it starts on this system.
pub fn says(app: &Path) -> io::Result<String> {
    let o = Command::new(app).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output()?;
    if !o.status.success() {
        return Err(io::Error::other("it does not start on this system"));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// A file next to the app for an update to use, with a new name each time, because Windows keeps the one this copy was
/// started from until it closes. [`clean`] removes the ones that are left over.
fn beside(exe: &Path, what: &str) -> PathBuf {
    static USED: AtomicU32 = AtomicU32::new(0);
    exe.with_file_name(format!("{PART}{what}-{}-{}{}", std::process::id(), USED.fetch_add(1, Ordering::Relaxed), std::env::consts::EXE_SUFFIX))
}
const PART: &str = ".poe2-autobuild-";
fn clean(exe: &Path) {
    for f in exe.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with(PART) {
            let _ = fs::remove_file(f.path()); // Windows keeps one that is still running, so it goes another time
        }
    }
}

/// Puts a new version in place of the running one, once it has shown that it starts on this system.
/// Whatever goes wrong, there is a working app at `exe` afterwards. `ready` runs just before the new one takes its place.
pub fn install(exe: &Path, bytes: &[u8], version: &str, ready: impl FnOnce() -> io::Result<()>) -> Result<(), String> {
    let new = beside(exe, "new");
    let put = || -> io::Result<()> {
        let mut f = File::create(&new)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        #[cfg(unix)]
        fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        if says(&new)? != version {
            return Err(io::Error::other("it is another version"));
        }
        ready()?;
        swap(&new, exe)
    };
    let done = put().map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => format!("the app cannot write to {}. Move it to a folder of your own", exe.parent().unwrap_or(exe).display()),
        _ => e.to_string(),
    });
    let _ = fs::remove_file(&new);
    done
}

static SWAP: Mutex<()> = Mutex::new(());
fn swap(new: &Path, exe: &Path) -> io::Result<()> {
    let _busy = SWAP.lock();
    if !cfg!(windows) {
        return fs::rename(new, exe);
    }
    // Windows does not let a running app be written over, but does let it be renamed.
    let old = beside(exe, "old");
    fs::rename(exe, &old)?;
    fs::rename(new, exe).inspect_err(|_| _ = fs::rename(&old, exe))
}
/// Call before the app closes, so that it does not end halfway through putting a new version in place.
pub fn finish() {
    std::mem::forget(SWAP.lock()); // and none starts after this
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with a program in it that is running, as the app is during an update.
    fn running(name: &str) -> (PathBuf, PathBuf, std::process::Child) {
        let dir = std::env::temp_dir().join(format!("autobuild-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(format!("app{}", std::env::consts::EXE_SUFFIX));
        let (from, args) = if cfg!(windows) { ("C:/Windows/System32/ping.exe", ["-n", "60", "127.0.0.1"].as_slice()) } else { ("/bin/sh", ["-c", "read wait"].as_slice()) };
        fs::copy(from, &exe).unwrap();
        let child = Command::new(&exe).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        (dir, exe, child)
    }

    #[test]
    fn a_running_app_is_replaced_and_cleaned_up_after() {
        let (dir, exe, mut child) = running("replace");
        for v in ["one", "two"] {
            let new = beside(&exe, "new");
            fs::write(&new, v).unwrap();
            swap(&new, &exe).unwrap_or_else(|e| panic!("update {v}: {e}"));
            assert_eq!(fs::read_to_string(&exe).unwrap(), v);
            clean(&exe);
        }
        child.kill().unwrap();
        child.wait().unwrap();
        clean(&exe);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
        a_failed_update_leaves_the_app_in_place();
    }

    /// Not a test of its own, because on Linux a program cannot start while another test holds it open.
    fn a_failed_update_leaves_the_app_in_place() {
        let (dir, exe, mut child) = running("keep");
        let before = fs::read(&exe).unwrap();
        assert!(swap(&dir.join("missing"), &exe).is_err());
        assert!(install(&exe, b"not an app", "1.0.0", || panic!("it does not start")).is_err());
        assert_eq!(fs::read(&exe).unwrap(), before);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
