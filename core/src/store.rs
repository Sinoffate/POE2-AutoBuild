//! Keeps the app's own files, and the last good copy of each.

use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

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

/// Writes the file, and keeps the one that was there as the copy. Move a damaged file away first.
pub fn save<T: Serialize>(file: &Path, what: &T) -> Result<()> {
    let bytes = serde_json::to_vec(what).map_err(Error::other)?;
    let tmp = file.with_extension("tmp");
    let mut f = File::create(&tmp)?;
    f.write_all(&bytes)?;
    f.sync_all()?; // so that a power cut cannot leave both files empty
    drop(f);
    match fs::rename(file, copy_of(file)) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::rename(&tmp, file)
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
