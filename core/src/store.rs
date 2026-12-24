//! Keeps the app's own files, and the last good copy of each.

use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread;

fn copy_of(file: &Path) -> PathBuf {
    file.with_extension("backup.json")
}

/// What the file holds, or else its last good copy. Also says whether the file itself was damaged.
pub fn load<T: DeserializeOwned>(file: &Path) -> (Option<T>, bool) {
    let read = |f: &Path| fs::read(f).map(|b| serde_json::from_slice(&b).ok());
    match read(file) {
        Ok(Some(t)) => (Some(t), false),
        now => (read(&copy_of(file)).ok().flatten(), now.is_ok()),
    }
}

/// The same for a file that must not be taken for a lost one: an error when it is there and cannot be read now, for example
/// because another program holds it. Its copy is not used then either, because it can be older.
pub fn load_sure<T: DeserializeOwned>(file: &Path) -> Result<(Option<T>, bool)> {
    let mut damaged = false;
    for f in [file.to_owned(), copy_of(file)] {
        match fs::read(f) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(t) => return Ok((Some(t), damaged)),
                Err(_) => damaged = true,
            },
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok((None, damaged))
}

/// Writes the file, and keeps the one that was there as the copy. Move a damaged file away first.
pub fn save<T: Serialize>(file: &Path, what: &T) -> Result<()> {
    write(file, &serde_json::to_vec(what).map_err(Error::other)?, false)
}
/// The same for keys. Elsewhere than on Windows, only this user can read it. There, the folder already is for this user.
pub fn save_secret<T: Serialize>(file: &Path, what: &T) -> Result<()> {
    write(file, &serde_json::to_vec(what).map_err(Error::other)?, true)
}
fn write(file: &Path, bytes: &[u8], secret: bool) -> Result<()> {
    let tmp = file.with_extension("tmp");
    let mut how = File::options();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if secret {
        // An older one would keep who can read it.
        let _ = fs::remove_file(&tmp);
        std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    }
    #[cfg(not(unix))]
    let _ = secret;
    let mut f = how.open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?; // so that a power cut cannot leave both files empty
    drop(f);
    match fs::rename(file, copy_of(file)) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::rename(&tmp, file)
}

enum Job {
    Write(PathBuf, Result<Vec<u8>>),
    Flush(Sender<()>),
}
/// Saves files on a thread of its own, in order, so that a slow disk does not hold up the windows.
pub struct Writer(Sender<Job>);
impl Writer {
    pub fn new(failed: impl Fn(&Path, Error) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        thread::spawn(move || {
            for job in rx {
                match job {
                    Job::Write(file, bytes) => {
                        if let Err(e) = bytes.and_then(|b| write(&file, &b, false)) {
                            failed(&file, e);
                        }
                    }
                    Job::Flush(done) => _ = done.send(()),
                }
            }
        });
        Writer(tx)
    }
    pub fn save<T: Serialize>(&self, file: &Path, what: &T) {
        let _ = self.0.send(Job::Write(file.to_owned(), serde_json::to_vec(what).map_err(Error::other)));
    }
    /// Waits until everything is on disk.
    pub fn flush(&self) {
        let (tx, rx) = channel();
        let _ = self.0.send(Job::Flush(tx));
        let _ = rx.recv();
    }
}

/// Deletes the file and its copy.
pub fn remove(file: &Path) -> Result<()> {
    for f in [file.to_owned(), copy_of(file), file.with_extension("tmp")] {
        match fs::remove_file(f) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}
