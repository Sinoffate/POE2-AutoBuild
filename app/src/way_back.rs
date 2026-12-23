//! The way back from a bad release. An update keeps the version it replaces, and only that one. The person can go back to
//! it, and it comes back by itself when the new version twice does not get as far as showing its window.
//!
//! The kept app is in the app's own folder, with its checksum in [`RECORD`]. It is never started from there: it is read,
//! compared with the checksum, and only then put in place the way an update is.

use crate::state::folders;
use crate::update;
use autobuild_core::{store, update as release};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// How long a new version has to stay open before it counts as started.
pub const PROVEN: Duration = Duration::from_secs(10);
/// How often a new version can fail to start in a row.
const TRIES: u8 = 2;

const RECORD: &str = "update.json";
const FOLDER: &str = "before-update";
/// No name that a system would start.
const APP: &str = "app.kept";
/// The saved data that is kept with it.
const DATA: [&str; 2] = ["state.json", "log.json"];

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Record {
    /// The version that was opened last.
    ran: String,
    /// The update that was installed last, as it was when it was checked.
    installed: Option<App>,
    kept: Option<App>,
    /// An update that has not shown yet that it starts.
    new: Option<New>,
    /// The version that was left, which is not installed again by itself.
    left: Option<Left>,
}
#[derive(Clone, Deserialize, Serialize)]
struct App {
    version: String,
    sha256: String,
}
#[derive(Clone, Deserialize, Serialize)]
struct New {
    version: String,
    starts: u8,
}
#[derive(Clone, Deserialize, Serialize)]
pub struct Left {
    pub version: String,
    /// It did not start, so the person did not ask for this.
    pub failed: bool,
    /// The person has seen that.
    #[serde(default)]
    pub seen: bool,
}

fn read(dir: &Path) -> Record {
    store::load(&dir.join(RECORD)).0.unwrap_or_default()
}
fn save(dir: &Path, r: &Record) -> io::Result<()> {
    store::save(&dir.join(RECORD), r)
}

/// What the Updates page shows about it.
#[derive(Default)]
pub struct WayBack {
    dir: PathBuf,
    /// The version to go back to.
    pub to: Option<String>,
    pub left: Option<Left>,
}
impl WayBack {
    pub fn new(dir: &Path) -> Self {
        let r = read(dir);
        let mine = update::version();
        let to = r.kept.map(|k| k.version).filter(|v| v != mine && dir.join(FOLDER).join(APP).is_file());
        WayBack { dir: dir.to_owned(), to, left: r.left.filter(|l| l.version != mine) }
    }
    /// The version that did not start, until the person has seen that.
    pub fn news(&self) -> Option<&str> {
        self.left.as_ref().filter(|l| l.failed && !l.seen).map(|l| l.version.as_str())
    }
    /// Deletes the saved data from before the update, which has names of characters in it.
    pub fn forget_data(&self) {
        for name in DATA {
            let _ = fs::remove_file(data(&self.dir, name));
        }
    }
    pub fn seen(&mut self) {
        if self.news().is_some() {
            let mut r = read(&self.dir);
            for l in [&mut self.left, &mut r.left].into_iter().flatten() {
                l.seen = true;
            }
            let _ = save(&self.dir, &r);
        }
    }
}

/// Writes a file so that it is there whole or not at all.
fn put(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let part = file.with_extension("part");
    let mut f = File::create(&part)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(part, file)
}

/// Call just before an update takes the place of the app at `exe`. An update without a way back is better than none, so
/// this goes on when the app cannot be kept. `sha256` is of the new app.
pub fn keep(dir: &Path, exe: &Path, mine: &str, new: &str, sha256: String) {
    let mut r = read(dir);
    // When another open copy already installed something newer, that has not shown that it works. What is kept stays.
    if update::says(exe).is_ok_and(|v| v == mine) {
        // If an update put this app here, it has to be that very file. One that the person downloaded was never checked,
        // but it is the one that they are using.
        let checked = r.installed.take().filter(|i| i.version == mine).map(|i| i.sha256);
        r.kept = keep_app(dir, exe, checked).ok().map(|sha256| App { version: mine.into(), sha256 });
    }
    r.installed = Some(App { version: new.into(), sha256 });
    r.new = Some(New { version: new.into(), starts: 0 });
    r.left = None;
    let _ = save(dir, &r);
}
fn keep_app(dir: &Path, exe: &Path, checked: Option<String>) -> io::Result<String> {
    let app = fs::read(exe)?;
    let sha256 = release::sha256(&app);
    if checked.is_some_and(|c| c != sha256) {
        return Err(io::Error::other("it is not the file that was installed"));
    }
    fs::create_dir_all(dir.join(FOLDER))?;
    put(&dir.join(FOLDER).join(APP), &app)?;
    Ok(sha256)
}

/// Puts the kept version in place of this one. Returns which one that is.
pub fn go_back(dir: &Path, exe: &Path, mine: &str, failed: bool) -> Result<String, String> {
    let before = read(dir);
    let k = before.kept.clone().filter(|k| k.version != mine).ok_or("There is no earlier version to go back to.")?;
    let file = dir.join(FOLDER).join(APP);
    let mut app = vec![];
    File::open(&file).and_then(|f| f.take(update::MAX_APP + 1).read_to_end(&mut app)).map_err(|e| format!("Version {} could not be read: {e}", k.version))?;
    if release::sha256(&app) != k.sha256 {
        let _ = fs::remove_file(&file);
        let _ = save(dir, &Record { kept: None, ..before });
        return Err(format!("The kept copy of version {} was changed or damaged, so it was not used and is deleted.", k.version));
    }
    // Written down first, or the app could install this version again.
    let after = Record { ran: before.ran.clone(), installed: Some(k.clone()), left: Some(Left { version: mine.into(), failed, seen: false }), ..Default::default() };
    let wrong = |e: String| format!("Version {} could not be put back: {e}", k.version);
    save(dir, &after).map_err(|e| wrong(e.to_string()))?;
    if let Err(e) = update::install(exe, &app, &k.version, || ()) {
        let _ = save(dir, &before);
        return Err(wrong(e));
    }
    let _ = fs::remove_file(file);
    Ok(k.version)
}

/// Whether this version was left, so that only the person can install it again.
pub fn was_left(dir: &Path, version: &str) -> bool {
    read(dir).left.is_some_and(|l| l.version == version)
}
/// The person wants the version that was left after all.
pub fn allow(dir: &Path) {
    let _ = save(dir, &Record { left: None, ..read(dir) });
}

/// Saved data as the version before this one left it, for when what is there now cannot be read.
pub fn data(dir: &Path, name: &str) -> PathBuf {
    dir.join(FOLDER).join(name)
}
fn copy_data(from: impl Fn(&str) -> PathBuf, to: impl Fn(&str) -> PathBuf) {
    for name in DATA {
        if let Ok(b) = fs::read(from(name)) {
            let _ = put(&to(name), &b);
        }
    }
}

/// Held by a new version until it has started, so that opening the app twice does not look like two failures.
static STARTING: Mutex<Option<File>> = Mutex::new(None);

/// Call before anything else that opening the app does. Returns whether this version did not start before, and the one
/// before it is opened instead.
pub fn begin() -> bool {
    let (dir, Ok(exe)) = (folders().0, std::env::current_exe()) else { return false };
    let mine = update::version();
    if !first(&dir, &exe, mine) {
        return false;
    }
    Command::new(&exe).args(std::env::args_os().skip(1)).spawn().is_ok()
}
/// Notes this start, and goes back when there were too many before it. Returns whether it did.
fn first(dir: &Path, exe: &Path, mine: &str) -> bool {
    let mut r = read(dir);
    if r.ran != mine {
        // After going back, what is kept is what this version wrote itself, so that stays.
        if release::version(&r.ran) < release::version(mine) && fs::create_dir_all(dir.join(FOLDER)).is_ok() {
            copy_data(|n| dir.join(n), |n| data(dir, n));
        }
        r.ran = mine.into();
        let _ = save(dir, &r);
    }
    let Some(new) = r.new.as_mut().filter(|n| n.version == mine) else { return false };
    let Ok(lock) = File::create(dir.join("starting.lock")) else { return false };
    if lock.try_lock().is_err() {
        return false; // another copy is still starting
    }
    if new.starts >= TRIES {
        // Another copy that is open may be installing something right now. Then the next start does this.
        let Ok(_mine) = update::if_free(dir) else { return false };
        match go_back(dir, exe, mine, true) {
            Ok(_) => {
                // Nobody has used this version, so nothing it saved is missed.
                copy_data(|n| data(dir, n), |n| dir.join(n));
                return true;
            }
            Err(e) => eprintln!("{e}"),
        }
        return false;
    }
    new.starts += 1;
    let _ = save(dir, &r);
    *STARTING.lock().unwrap_or_else(PoisonError::into_inner) = Some(lock);
    false
}
/// Whether this version still has to show that it starts.
pub fn starting() -> bool {
    STARTING.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}
/// The app is open and works.
pub fn started() {
    if STARTING.lock().unwrap_or_else(PoisonError::into_inner).take().is_some() {
        let dir = folders().0;
        let _ = save(&dir, &Record { new: None, ..read(&dir) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Own(PathBuf);
    impl Own {
        /// An app's folder after an update from 0.1.0 to 0.2.0.
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("autobuild-{name}-{}", std::process::id()));
            fs::create_dir_all(dir.join(FOLDER)).unwrap();
            fs::write(dir.join("app"), "two").unwrap();
            fs::write(dir.join(FOLDER).join(APP), "one").unwrap();
            let app = |version: &str, bytes: &str| Some(App { version: version.into(), sha256: release::sha256(bytes.as_bytes()) });
            save(&dir, &Record { ran: "0.1.0".into(), kept: app("0.1.0", "one"), installed: app("0.2.0", "two"), new: Some(New { version: "0.2.0".into(), starts: 0 }), left: None }).unwrap();
            Own(dir)
        }
        fn first(&self, mine: &str) -> bool {
            let back = first(&self.0, &self.0.join("app"), mine);
            STARTING.lock().unwrap().take(); // it stopped
            back
        }
        fn starts(&self) -> Option<u8> {
            read(&self.0).new.map(|n| n.starts)
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// One test, because [`STARTING`] is one for the whole program.
    #[test]
    fn starts_of_a_new_version_are_counted() {
        let own = Own::new("starts");
        fs::write(own.0.join("state.json"), "old").unwrap();
        // Another version, such as one the person opens by hand, is not counted.
        assert!(!own.first("0.1.0") && own.starts() == Some(0));
        assert!(!own.first("0.2.0") && own.starts() == Some(1));
        assert_eq!(fs::read_to_string(data(&own.0, "state.json")).unwrap(), "old");
        // What the new version writes does not get into what is kept, even when it is opened again.
        fs::write(own.0.join("state.json"), "new").unwrap();
        // A second copy that is opened while the first is still starting is no failure.
        let busy = File::create(own.0.join("starting.lock")).unwrap();
        busy.lock().unwrap();
        assert!(!own.first("0.2.0") && own.starts() == Some(1));
        drop(busy);
        assert!(!own.first("0.2.0") && own.starts() == Some(2));
        assert_eq!(fs::read_to_string(data(&own.0, "state.json")).unwrap(), "old");
        // The earlier version is opened again, and leaves what is kept alone.
        assert!(!own.first("0.1.0") && fs::read_to_string(data(&own.0, "state.json")).unwrap() == "old");
    }

    #[test]
    fn a_kept_app_that_was_changed_is_not_used() {
        let own = Own::new("changed");
        let (exe, kept) = (own.0.join("app"), own.0.join(FOLDER).join(APP));
        fs::write(&kept, "evil").unwrap();
        assert!(go_back(&own.0, &exe, "0.2.0", false).unwrap_err().contains("changed or damaged"));
        assert!(!kept.exists() && read(&own.0).kept.is_none() && !was_left(&own.0, "0.2.0"));
        assert_eq!(fs::read_to_string(&exe).unwrap(), "two");
        assert!(go_back(&own.0, &exe, "0.2.0", false).unwrap_err().contains("no earlier version"));
    }

    #[test]
    fn when_going_back_fails_everything_stays() {
        let own = Own::new("stays");
        let exe = own.0.join("app");
        // The bytes are right, but it is not an app that starts here.
        assert!(go_back(&own.0, &exe, "0.2.0", false).unwrap_err().contains("could not be put back"));
        assert_eq!(fs::read_to_string(&exe).unwrap(), "two");
        assert!(own.0.join(FOLDER).join(APP).exists() && read(&own.0).kept.is_some() && !was_left(&own.0, "0.2.0"));
    }

    #[test]
    fn an_installed_app_that_was_changed_since_is_not_kept() {
        let own = Own::new("not-kept");
        let exe = own.0.join("app");
        assert!(keep_app(&own.0, &exe, Some(release::sha256(b"other"))).is_err());
        assert_eq!(fs::read_to_string(own.0.join(FOLDER).join(APP)).unwrap(), "one");
        assert_eq!(keep_app(&own.0, &exe, Some(release::sha256(b"two"))).unwrap(), release::sha256(b"two"));
        assert_eq!(fs::read_to_string(own.0.join(FOLDER).join(APP)).unwrap(), "two");
    }

    /// An update and the way back, with two small programs for the two versions. It runs in a process of its own, because
    /// on Linux a program cannot start while another test holds it open.
    #[test]
    fn an_update_keeps_the_version_it_replaces_and_going_back_uses_it() {
        const INSIDE: &str = "AUTOBUILD_TEST_WAY_BACK";
        const NAME: &str = "way_back::tests::an_update_keeps_the_version_it_replaces_and_going_back_uses_it";
        if std::env::var_os(INSIDE).is_none() {
            let run = Command::new(std::env::current_exe().unwrap()).args([NAME, "--exact", "--nocapture"]).env(INSIDE, "1").output().unwrap();
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&run.stderr));
            return;
        }
        let own = Own::new("whole");
        let dir = &own.0;
        fs::remove_file(dir.join(RECORD)).unwrap();
        let build = |version: &str| {
            let (source, app) = (dir.join("v.rs"), dir.join(format!("v{version}")));
            fs::write(&source, format!("fn main() {{ println!(\"{version}\"); }}")).unwrap();
            assert!(Command::new(std::env::var_os("RUSTC").unwrap_or("rustc".into())).arg(source).arg("-o").arg(&app).status().unwrap().success());
            fs::read(app).unwrap()
        };
        let [one, two, three] = ["1.0.0", "2.0.0", "3.0.0"].map(build);
        let exe = dir.join(format!("app{}", std::env::consts::EXE_SUFFIX));
        let install = |bytes: &[u8], mine: &str, new: &str| update::install(&exe, bytes, new, || keep(dir, &exe, mine, new, release::sha256(bytes)));
        let kept = || (read(dir).kept.map(|k| k.version), fs::read(dir.join(FOLDER).join(APP)).unwrap());

        fs::copy(dir.join("v1.0.0"), &exe).unwrap(); // as the person who downloaded it did
        install(&two, "1.0.0", "2.0.0").unwrap();
        assert!(kept() == (Some("1.0.0".into()), one.clone()) && fs::read(&exe).unwrap() == two);
        // Only the last one is kept.
        install(&three, "2.0.0", "3.0.0").unwrap();
        assert!(kept() == (Some("2.0.0".into()), two.clone()));
        // An open copy of 2.0.0 that updates now leaves what is kept alone, because 3.0.0 was never opened.
        install(&three, "2.0.0", "3.0.0").unwrap();
        assert!(kept() == (Some("2.0.0".into()), two.clone()));

        assert_eq!(go_back(dir, &exe, "3.0.0", false).unwrap(), "2.0.0");
        assert!(fs::read(&exe).unwrap() == two && update::says(&exe).unwrap() == "2.0.0");
        assert!(was_left(dir, "3.0.0") && !was_left(dir, "3.0.1") && !dir.join(FOLDER).join(APP).exists());
        // The next version installs, and the way back works again.
        install(&three, "2.0.0", "3.0.1").unwrap_err();
        assert!(was_left(dir, "3.0.0"));
        allow(dir);
        install(&three, "2.0.0", "3.0.0").unwrap();
        assert!(!was_left(dir, "3.0.0") && kept() == (Some("2.0.0".into()), two));
    }
}
