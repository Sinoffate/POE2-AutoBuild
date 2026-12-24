//! The files: two keys, and two files for each party.
//!
//! What must not get lost is written at once and waits until it is on the disk. Everything else is written every few minutes, which
//! spares memory cards, and may be lost: the apps send it again.

use crate::log;
use party_messages::{Key, Lists, Party, Reader, SEALED_NOTE, SEALED_STATE, from_hex, to_hex};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The format of these files.
const FORMAT: u8 = 1;
/// More than the largest file can be.
const LARGEST: u64 = 1 << 20;

/// Written at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub lists: Lists,
    pub code: Option<Code>,
    /// Members who left, with their message for the owner. They stay here until a list is without them.
    pub left: BTreeMap<Key, Vec<u8>>,
    /// The day a member was last here, counted from 1970.
    pub used: u32,
}
/// While this is there, people can ask to join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code {
    pub ticket: [u8; 32],
    /// In seconds since 1970.
    pub until: u64,
}
/// Written every few minutes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Passing {
    /// Requests to join, with the time they came in, in seconds since 1970.
    pub waiting: BTreeMap<Key, (u64, Vec<u8>)>,
    /// Those the owner turned away with this code.
    pub declined: BTreeSet<Key>,
    /// The newest state that is sealed from one member for another.
    pub states: BTreeMap<(Key, Key), Vec<u8>>,
}

impl Kept {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![FORMAT];
        out.extend(self.used.to_be_bytes());
        out.extend(self.lists.to_bytes());
        let code = self.code.unwrap_or(Code { ticket: [0; 32], until: 0 });
        out.push(self.code.is_some().into());
        out.extend(code.ticket);
        out.extend(code.until.to_be_bytes());
        out.push(self.left.len() as u8);
        for (key, sealed) in &self.left {
            out.extend(key);
            write_long(&mut out, sealed);
        }
        out
    }
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        (r.u8().ok()? == FORMAT).then_some(())?;
        let used = r.u32().ok()?;
        let lists = Lists::read(&mut r).ok()?;
        let (there, ticket, until) = (r.u8().ok()? == 1, r.array().ok()?, r.u64().ok()?);
        let left = (0..r.u8().ok()?).map(|_| Some((r.array().ok()?, read_long(&mut r, SEALED_NOTE)?))).collect::<Option<_>>()?;
        r.end().ok()?;
        Some(Self { lists, code: there.then_some(Code { ticket, until }), left, used })
    }
}
impl Passing {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![FORMAT, self.waiting.len() as u8];
        for (key, (since, sealed)) in &self.waiting {
            out.extend(key);
            out.extend(since.to_be_bytes());
            write_long(&mut out, sealed);
        }
        out.push(self.declined.len() as u8);
        self.declined.iter().for_each(|k| out.extend(k));
        out.push(self.states.len() as u8);
        for ((from, to), sealed) in &self.states {
            out.extend(from);
            out.extend(to);
            write_long(&mut out, sealed);
        }
        out
    }
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        (r.u8().ok()? == FORMAT).then_some(())?;
        let waiting = (0..r.u8().ok()?).map(|_| Some((r.array().ok()?, (r.u64().ok()?, read_long(&mut r, SEALED_NOTE)?)))).collect::<Option<_>>()?;
        let declined = (0..r.u8().ok()?).map(|_| r.array().ok()).collect::<Option<_>>()?;
        let states = (0..r.u8().ok()?).map(|_| Some(((r.array().ok()?, r.array().ok()?), read_long(&mut r, SEALED_STATE)?))).collect::<Option<_>>()?;
        r.end().ok()?;
        Some(Self { waiting, declined, states })
    }
}
fn write_long(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u16).to_be_bytes());
    out.extend(bytes);
}
fn read_long(r: &mut Reader, most: usize) -> Option<Vec<u8>> {
    let n = usize::from(r.u16().ok()?);
    (n <= most).then_some(())?;
    r.take(n).ok().map(<[u8]>::to_vec)
}

pub struct Store {
    folder: PathBuf,
}
impl Store {
    /// Only the server's own user may look into the folder. On Windows it has the rights of the folder around it, and the app's
    /// already is for this user.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let mut new = DirBuilder::new();
        new.recursive(true);
        #[cfg(unix)]
        new.mode(0o700);
        new.create(folder.join("parties"))?;
        #[cfg(unix)]
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        Ok(Self { folder: folder.into() })
    }
    pub fn folder(&self) -> &Path {
        &self.folder
    }
    fn file(&self, party: &Party, kind: &str) -> PathBuf {
        self.folder.join("parties").join(format!("{}.{kind}", to_hex(party)))
    }

    /// The bytes in this file, or new ones that are saved in it.
    pub fn key<const N: usize>(&self, name: &str, make: impl FnOnce() -> io::Result<[u8; N]>) -> io::Result<[u8; N]> {
        match fs::read(self.folder.join(name)) {
            Ok(b) => b.try_into().map_err(|_| io::Error::other(format!("{name} is damaged"))),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let key = make()?;
                self.write_key(name, &key).map(|()| key)
            }
            Err(e) => Err(e),
        }
    }
    pub fn write_key(&self, name: &str, key: &[u8]) -> io::Result<()> {
        replace(&self.folder.join(name), key, true)
    }

    /// Comes back once it is on the disk.
    pub fn save(&self, party: &Party, kept: &Kept) -> io::Result<()> {
        replace(&self.file(party, "party"), &kept.to_bytes(), true)
    }
    pub fn save_passing(&self, party: &Party, passing: &Passing) -> io::Result<()> {
        replace(&self.file(party, "states"), &passing.to_bytes(), false)
    }
    pub fn delete(&self, party: &Party) -> io::Result<()> {
        for kind in ["states", "party"] {
            match fs::remove_file(self.file(party, kind)) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// All parties. A damaged one is left out: its members' apps bring it back.
    pub fn load(&self) -> io::Result<Vec<(Party, Kept, Passing)>> {
        let (mut all, mut damaged) = (vec![], 0);
        for f in fs::read_dir(self.folder.join("parties"))? {
            let path = f?.path();
            let Some(party) = path.extension().is_some_and(|e| e == "party").then(|| path.file_stem()?.to_str().and_then(from_hex)).flatten() else { continue };
            match read(&path).ok().and_then(|b| Kept::from_bytes(&b)).filter(|k| k.lists.party() == party) {
                Some(kept) => {
                    let passing = read(&self.file(&party, "states")).ok().and_then(|b| Passing::from_bytes(&b)).unwrap_or_default();
                    all.push((party, kept, passing));
                }
                None => damaged += 1,
            }
        }
        if damaged > 0 {
            log(format_args!("{damaged} parties could not be read from the disk. They come back when a member with the start key connects."));
        }
        Ok(all)
    }
}

fn read(file: &Path) -> io::Result<Vec<u8>> {
    let mut out = vec![];
    File::open(file)?.take(LARGEST).read_to_end(&mut out)?;
    Ok(out)
}
/// Writes a file next to the old one and puts it in its place, so that there is always a whole one.
fn replace(file: &Path, bytes: &[u8], sure: bool) -> io::Result<()> {
    let mut new = file.as_os_str().to_owned();
    new.push(".new");
    let mut how = OpenOptions::new();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    how.mode(0o600);
    let mut f = how.open(&new)?;
    f.write_all(bytes)?;
    if sure {
        f.sync_all()?;
    }
    drop(f);
    fs::rename(&new, file)?;
    // Windows has no such thing for a folder.
    #[cfg(unix)]
    if sure && let Some(folder) = file.parent() {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}
