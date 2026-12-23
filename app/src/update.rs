//! Keeps the app up to date from this project's GitHub releases.
//!
//! While the repository is private, GitHub needs a read-only key. The person pastes it in once. It is kept in the
//! system's own password store and is only ever sent to GitHub.

use crate::net::{self, Failed};
use crate::state::{Msg, Post};
use autobuild_core::update::{self, LATEST, SYSTEM};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{fs, thread};

/// Set by the release pipeline. A build made by hand has none and does not update itself.
const RELEASED: Option<&str> = option_env!("AUTOBUILD_VERSION");
pub fn version() -> &'static str {
    RELEASED.unwrap_or(env!("CARGO_PKG_VERSION"))
}
const EVERY: Duration = Duration::from_secs(4 * 60 * 60);
const MAX_APP: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Not a released build, or no releases for this system.
    Off(&'static str),
    Checking,
    Current,
    NeedsKey,
    Downloading(String),
    /// Installed, and used from the next start.
    Ready(String),
    Failed(String),
}

pub enum Ask {
    Check,
    /// Save this key, or remove the saved one when empty.
    Key(String),
}

pub struct Updates {
    pub status: Status,
    pub has_key: bool,
    ask: Option<Sender<Ask>>,
}
impl Updates {
    pub fn start(dir: PathBuf, post: Post) -> Self {
        let off = match (RELEASED, SYSTEM, std::env::current_exe()) {
            (None, ..) => "This copy was built by hand, so it does not update itself.",
            (_, None, _) => "There are no releases for this system, so build new versions yourself.",
            (_, _, Err(_)) => "The app cannot find its own file, so it cannot update itself.",
            (Some(_), Some(system), Ok(exe)) => {
                let (ask, asked) = channel();
                thread::spawn(move || Worker { dir, exe, system, post, done: None }.run(asked));
                return Updates { status: Status::Checking, has_key: false, ask: Some(ask) };
            }
        };
        Updates { status: Status::Off(off), has_key: false, ask: None }
    }
    pub fn ask(&self, a: Ask) {
        if let Some(s) = &self.ask {
            let _ = s.send(a);
        }
    }
}

struct Worker {
    dir: PathBuf,
    exe: PathBuf,
    system: &'static str,
    post: Post,
    /// The version that is already in place for the next start.
    done: Option<String>,
}
impl Worker {
    fn run(mut self, asked: Receiver<Ask>) {
        let mut next = Ask::Check;
        loop {
            let saved = match next {
                Ask::Key(k) => save_key(k.trim()),
                Ask::Check => Ok(()),
            };
            let status = saved.map_err(Status::Failed).and_then(|()| self.check()).unwrap_or_else(|e| e);
            self.say(status);
            next = match asked.recv_timeout(EVERY) {
                Ok(a) => a,
                Err(RecvTimeoutError::Timeout) => Ask::Check,
                Err(RecvTimeoutError::Disconnected) => return,
            };
        }
    }
    fn say(&self, s: Status) {
        self.post.send(Msg::Update(s, key().is_some()));
    }
    fn check(&mut self) -> Result<Status, Status> {
        if let Some(v) = &self.done {
            return Ok(Status::Ready(v.clone())); // the running file can only be replaced once
        }
        self.say(Status::Checking);
        let key = key();
        let explain = |e: Failed| match e {
            Failed::Status(401 | 403) if key.is_some() => Status::Failed("GitHub did not accept the update key. It may have expired.".into()),
            Failed::Status(404) if key.is_none() => Status::NeedsKey,
            Failed::Status(404) => Status::Failed("No release was found. Check that the key can read this repository.".into()),
            e => Status::Failed(e.say("GitHub")),
        };
        let json = net::github(LATEST, key.as_deref(), "application/vnd.github+json", 4 << 20).map_err(explain)?;
        let Some(u) = update::newer(&String::from_utf8_lossy(&json), version(), self.system).map_err(Status::Failed)? else {
            return Ok(Status::Current);
        };
        self.say(Status::Downloading(u.version.clone()));
        let bytes = net::github(&u.url, key.as_deref(), "application/octet-stream", MAX_APP).map_err(explain)?;
        if !update::intact(&u, &bytes) {
            return Err(Status::Failed("The download was damaged. It will be tried again later.".into()));
        }
        let app = update::unpack(&bytes, MAX_APP).ok_or(Status::Failed(format!("The download of version {} does not hold the app.", u.version)))?;
        install(&self.dir, &self.exe, &app).map_err(|e| Status::Failed(format!("Version {} could not be installed: {e}", u.version)))?;
        self.done = Some(u.version.clone());
        Ok(Status::Ready(u.version))
    }
}

/// Puts a new version in place of the running one, once it has shown that it starts on this system.
fn install(dir: &Path, exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let new = dir.join(if cfg!(windows) { "update.exe" } else { "update" });
    let put = || -> std::io::Result<()> {
        fs::write(&new, bytes)?;
        #[cfg(unix)]
        fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        if !Command::new(&new).arg("--version").status()?.success() {
            return Err(std::io::Error::other("it does not start on this system"));
        }
        self_replace::self_replace(&new)
    };
    let done = put().map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!("the app cannot write to {}. Move it to a folder of your own", exe.parent().unwrap_or(exe).display()),
        _ => e.to_string(),
    });
    let _ = fs::remove_file(&new);
    done
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new("POE2 AutoBuild", "GitHub update key").map_err(|e| e.to_string())
}
fn key() -> Option<String> {
    entry().ok()?.get_password().ok().filter(|k| !k.is_empty())
}
fn save_key(k: &str) -> Result<(), String> {
    if k.is_empty() {
        return entry()?.delete_credential().map_err(|e| format!("The key could not be removed: {e}"));
    }
    if !k.starts_with("github_pat_") || k.len() < 40 || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("That does not look like a fine-grained GitHub key. It starts with github_pat_.".into());
    }
    entry()?.set_password(k).map_err(|e| format!("This system's password store did not accept the key, so it was not saved: {e}"))
}
