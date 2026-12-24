//! Problem reports: what is collected for one, the note a crash leaves behind, and saving the text.

use super::files::folders;
use super::{Msg, State};
use crate::platform;
use crate::time::{moment, now};
use crate::update;
use autobuild_core::feedback::system;
use autobuild_core::follow::{log_candidates, saved_builds};
use autobuild_core::report::{Crash, Facts, Problems, without_values, write};
use std::fs;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, TryLockError};

type Heard = Arc<Mutex<Problems>>;
/// What a crash adds to its note. Set once the app is open.
static HEARD: OnceLock<Heard> = OnceLock::new();

fn note_file(dir: &Path) -> PathBuf {
    dir.join("crash.json")
}

pub struct Reports {
    file: PathBuf,
    heard: Heard,
    /// What was last told in each place that shows problems, so that each is only taken once.
    last: [String; 4],
    /// How the app stopped the last time, until the person has seen it.
    pub crash: Option<Crash>,
    /// The report as it is on screen. The person can change it before it is saved.
    pub text: Option<String>,
    /// How saving it went: text, and whether it is a problem.
    pub said: (String, bool),
}
impl Reports {
    pub(super) fn new(dir: &Path) -> Self {
        let file = note_file(dir);
        let crash = fs::read(&file).ok().map(|b| serde_json::from_slice(&b).unwrap_or_default());
        Reports { file, heard: Heard::default(), last: Default::default(), crash, text: None, said: Default::default() }
    }
    /// Has a crash note these problems too.
    pub(super) fn go_with_crashes(&self) {
        let _ = HEARD.set(self.heard.clone());
    }
    pub(super) fn add(&self, text: &str) {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner).add(now(), text);
    }
    /// Adds what is shown as a problem now, if it was not already.
    fn hear(&mut self, shown: [&(String, bool); 4]) {
        for (i, (text, bad)) in shown.into_iter().enumerate() {
            let text = if *bad { text.as_str() } else { "" };
            if self.last[i] != text {
                self.last[i] = text.to_owned();
                if !text.is_empty() {
                    self.add(text);
                }
            }
        }
    }
    /// The person has seen that the app crashed.
    pub fn drop_crash(&mut self) {
        if self.crash.take().is_some() {
            let _ = fs::remove_file(&self.file);
        }
    }
    pub(super) fn forget(&mut self) {
        self.drop_crash();
        self.text = None;
        self.heard.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

/// From now on, leaves a note when the app stops because of a mistake in it. The next start offers a report with it.
pub fn note_crashes() {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |p| {
        usual(p);
        let text = p.payload_as_str().unwrap_or_default();
        let place = p.location().map(ToString::to_string).unwrap_or_default();
        // The windows live on the main thread. The others only do one thing each, and the app goes on without them.
        if std::thread::current().name() == Some("main") {
            note_crash(&place, text);
        } else if let Some(Ok(mut heard)) = HEARD.get().map(|h| h.try_lock()) {
            heard.add(now(), &format!("A part of the app stopped at {place}: {}", without_values(text)));
        }
    }));
}
pub fn note_crash(place: &str, text: &str) {
    leave_note(&folders().0, place, text, HEARD.get());
}
fn leave_note(dir: &Path, place: &str, text: &str, heard: Option<&Heard>) {
    // The thread that stopped may be the one that holds this, so it is not waited for.
    let before = match heard.map(|h| h.try_lock()) {
        Some(Ok(p)) => p.clone(),
        Some(Err(TryLockError::Poisoned(p))) => p.into_inner().clone(),
        _ => Problems::default(),
    };
    let _ = serde_json::to_vec(&Crash::new(update::version(), now(), place, text, before)).map(|b| fs::write(note_file(dir), b));
}
/// The app could not start and has said why, so there is nothing to report the next time.
pub fn forget_crash() {
    let _ = fs::remove_file(note_file(&folders().0));
}

/// The system, with what matters most on Linux: which one it is, and its desktop.
fn whole_system() -> String {
    let mut t = format!("{}, {}", system(), std::env::consts::ARCH);
    if cfg!(target_os = "linux") {
        let about = fs::read_to_string("/etc/os-release").unwrap_or_default();
        let name = about.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|n| n.trim_matches('"').to_owned());
        let desktop = ["XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE"].into_iter().filter_map(|v| std::env::var(v).ok());
        for more in name.into_iter().chain(desktop).filter(|m| !m.is_empty()) {
            t += &format!(", {more}");
        }
    }
    t
}

impl State {
    pub(super) fn hear(&mut self) {
        self.report.hear([&self.say, &self.builds.adding, &self.builds.planning, &self.loot.said]);
    }
    /// Writes a report and shows it.
    pub fn open_report(&mut self) {
        self.report.said = Default::default();
        self.report.text = Some(self.write_report());
    }
    fn write_report(&self) -> String {
        let on = |b| if b { "on" } else { "off" }.to_owned();
        let size = self.log.path.as_ref().and_then(|p| fs::metadata(p).ok()).map_or(String::new(), |m| format!(", {} MB", m.len().div_ceil(1_000_000)));
        let overlay = match (self.settings.overlay, self.overlay.keys_watched) {
            (false, _) => on(false),
            (true, _) if self.waits_for_game() => "on, waiting for the game".into(),
            (true, true) => format!("on, watching {} for the passive tree", platform::key_name(self.tree_key())),
            (true, false) => "on, but keys are not watched".into(),
        };
        let state = [
            ("Game log", format!("{}{size}", if self.tracker.live { "read to its end" } else { "not read to its end" })),
            ("Character", if self.tracker.me.is_some() { "known" } else { "not known" }.into()),
            ("Build", if self.tracker.build().is_sample() { "the sample" } else { "one that was added" }.into()),
            ("Overlay", overlay),
            ("Box around the next node", if self.settings.placement.scale.is_some() { "set up" } else { "not set up" }.into()),
            ("Item comparison", on(!self.settings.no_compare)),
            ("Text size", format!("{:.0}%", self.settings.zoom.unwrap_or(1.0) * 100.0)),
        ];
        let monitors: Vec<String> = self.monitors.iter().map(|m| format!("{} by {} at {:.0}%, from {}, {}", m.size.0, m.size.1, m.scale * 100.0, m.origin.0, m.origin.1)).collect();
        let paths = [
            ("Game log", self.log.path.clone().ok_or_else(|| log_candidates(&self.home))),
            ("Build Planner", self.planner_folder().ok_or_else(Vec::new)),
            ("Path of Building", saved_builds(&self.builds.documents).ok_or_else(Vec::new)),
            ("The app's own folder", self.files.state.parent().map(Path::to_owned).ok_or_else(Vec::new)),
        ];
        write(&Facts {
            version: update::version(),
            system: &whole_system(),
            graphics: &self.graphics,
            monitors: &monitors,
            paths: &paths,
            state: &state,
            problems: &self.report.heard.lock().unwrap_or_else(PoisonError::into_inner),
            crash: self.report.crash.as_ref(),
            time: moment,
            home: &self.home,
            names: &self.tracker.names(),
        })
    }
    /// Asks where the report should go.
    pub fn save_report(&mut self) {
        self.report.said = Default::default();
        self.answer(rfd::AsyncFileDialog::new().set_title("Save the report").set_file_name("poe2-autobuild-report.txt").set_directory(&self.home).save_file(), Msg::ReportFile);
    }
    pub(super) fn report_file(&mut self, file: &Path) {
        // The dialog stays open when the report behind it is closed.
        let Some(text) = &self.report.text else {
            self.say = ("The report was not saved, because it was closed first.".into(), true);
            return;
        };
        self.report.said = match fs::write(file, text) {
            Ok(()) => {
                self.report.drop_crash();
                (format!("Saved as {}.", file.display()), false)
            }
            Err(e) => (format!("The report could not be saved: {e}"), true),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_leaves_a_note_for_the_next_start() {
        let dir = std::env::temp_dir().join(format!("autobuild-crash-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Reports::new(&dir).crash, None);
        let heard = Heard::default();
        heard.lock().unwrap().add(1, "The disk is full");
        // It must not wait for the problems when the crash happened while they were in use.
        let busy = heard.lock().unwrap();
        leave_note(&dir, "a.rs:1:1", "first", Some(&heard));
        drop(busy);
        assert_eq!(Reports::new(&dir).crash.unwrap().before, Problems::default());
        leave_note(&dir, "a.rs:2:2", "of `Zoë`", Some(&heard));
        let mut r = Reports::new(&dir);
        let c = r.crash.clone().unwrap();
        assert_eq!((c.place.as_str(), c.text.as_str(), c.version.as_str()), ("a.rs:2:2", "of `…`", update::version()));
        assert_eq!(c.before, *heard.lock().unwrap());
        r.drop_crash();
        assert_eq!(Reports::new(&dir).crash, None);
        // A note that was cut off still says that there was a crash.
        fs::write(note_file(&dir), "{").unwrap();
        assert!(Reports::new(&dir).crash.is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_problem_is_taken_once_however_long_it_shows() {
        let mut r = Reports::new(Path::new("/nowhere"));
        let (none, a, b) = ((String::new(), false), ("A".to_owned(), true), ("B".to_owned(), true));
        for shown in [&a, &a, &none, &b, &b, &a] {
            r.hear([shown, &none, &none, &none]);
        }
        let mut want = Problems::default();
        let heard = r.heard.lock().unwrap().clone();
        let count = |p: &Problems| serde_json::to_value(p).unwrap().as_array().unwrap().iter().map(|x| x[1].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        ["A", "B", "A"].iter().for_each(|t| want.add(0, t));
        assert_eq!(count(&heard), count(&want));
    }
}
