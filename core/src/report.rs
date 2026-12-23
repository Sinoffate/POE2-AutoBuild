//! A problem report: one text that says how the app is doing, for the person to read, save and send themselves.
//!
//! It must not say who they are. So it has no names of characters, accounts or party members, no chat, no lines of the
//! game's log and no update key, and the names of home folders are taken out of paths.

use crate::graphics::Graphics;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// How many problems are kept, and how long each may be, in characters.
const KEPT: usize = 20;
const LONGEST: usize = 400;
/// What stands where a name was.
const NAME: &str = "(name)";

/// The problems the app told about, oldest first, each with its time in seconds since 1970.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Problems(VecDeque<(i64, String)>);
impl Problems {
    pub const fn new() -> Self {
        Problems(VecDeque::new())
    }
    pub fn add(&mut self, at: i64, text: &str) {
        if self.0.len() == KEPT {
            self.0.pop_front();
        }
        self.0.push_back((at, text.chars().take(LONGEST).collect()));
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// What is noted when the app stops because of a mistake in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crash {
    pub version: String,
    pub at: i64,
    /// Where in the code.
    pub place: String,
    pub text: String,
    /// The problems before it.
    pub before: Problems,
}
impl Crash {
    pub fn new(version: &str, at: i64, place: &str, text: &str, before: Problems) -> Self {
        Crash { version: version.into(), at, place: in_code(place), text: without_values(text).chars().take(LONGEST).collect(), before }
    }
}

/// Without the folder that the libraries were in on the computer that built the app.
fn in_code(place: &str) -> String {
    let place = place.replace('\\', "/");
    match place.split_once("/registry/src/").and_then(|(_, p)| p.split_once('/')) {
        Some((_, library)) => library.into(),
        None => place,
    }
}

/// Takes out what a crash quotes, because that can be a line the app was reading or a name. The words around it stay.
pub fn without_values(text: &str) -> String {
    /// Names from the programming language, which say what kind of mistake it was.
    const KNOWN: [&str; 9] = ["Option::unwrap()", "Option::expect()", "Result::unwrap()", "None", "Some", "Ok", "Err", "left == right", "left != right"];
    let mut out = text.to_owned();
    for mark in ['`', '"'] {
        let mut from = 0;
        while let Some(open) = out[from..].find(mark).map(|i| i + from) {
            let inside = open + 1;
            match out[inside..].find(mark).map(|i| i + inside) {
                Some(close) if KNOWN.contains(&&out[inside..close]) => from = close + 1,
                // The quoted text may have the same mark in it, so everything up to the last one goes.
                _ => {
                    let end = out.rfind(mark).filter(|e| *e > open).unwrap_or(out.len());
                    out.replace_range(inside..end, "…");
                    break;
                }
            }
        }
    }
    out
}

/// Everything the report is made of.
pub struct Facts<'a> {
    pub version: &'a str,
    /// Such as "Windows, x86_64".
    pub system: &'a str,
    pub graphics: &'a Graphics,
    /// Such as "2560 by 1440 at 100%".
    pub monitors: &'a [String],
    /// What was looked for and where it was found, or where it was looked for in vain.
    pub paths: &'a [(&'a str, Result<PathBuf, Vec<PathBuf>>)],
    /// How things are going, such as whether the overlay is on.
    pub state: &'a [(&'a str, String)],
    pub problems: &'a Problems,
    pub crash: Option<&'a Crash>,
    /// How to write a time.
    pub time: fn(i64) -> Option<String>,
    pub home: &'a Path,
    /// Everyone the app knows by name. None of them may be in the text.
    pub names: &'a [&'a str],
}

/// Writes the report.
pub fn write(f: &Facts) -> String {
    let clean = Cleaner::new(f.home, f.names);
    let g = if f.graphics.full.is_empty() { &f.graphics.name } else { &f.graphics.full };
    let mut t = format!("POE2 AutoBuild problem report\n\nVersion: {}\nSystem: {}\nDrawn by: {g}\n", f.version, f.system);
    for m in f.monitors {
        let _ = writeln!(t, "Monitor: {m}");
    }
    for (what, how) in f.state {
        let _ = writeln!(t, "{what}: {how}");
    }
    let path = |p: &Path| clean.text(&p.display().to_string());
    t += "\nFiles and folders\n";
    for (what, found) in f.paths {
        match found {
            Ok(p) => _ = writeln!(t, "{what}: {}", path(p)),
            Err(tried) => {
                let _ = writeln!(t, "{what}: not found{}", if tried.is_empty() { "" } else { ". Looked for:" });
                tried.iter().for_each(|p| _ = writeln!(t, "  {}", path(p)));
            }
        }
    }
    let list = |t: &mut String, p: &Problems| {
        for (at, text) in &p.0 {
            let text = clean.text(&text.split_whitespace().collect::<Vec<_>>().join(" "));
            let _ = writeln!(t, "  {}: {text}", (f.time)(*at).unwrap_or_default());
        }
    };
    if let Some(c) = f.crash {
        let _ = write!(t, "\nThe app stopped by itself\nWhen: {}, version {}\nWhere: {}\nWhy: {}\n", (f.time)(c.at).unwrap_or_default(), c.version, clean.text(&c.place), clean.text(&c.text));
        if !c.before.0.is_empty() {
            t += "Problems before that:\n";
            list(&mut t, &c.before);
        }
    }
    t += "\nProblems since the app was opened\n";
    if f.problems.0.is_empty() {
        t += "  None\n";
    }
    list(&mut t, f.problems);
    t
}

static HOMES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)([\\/](?:users|home)[\\/])([^\\/\n":]+)"#).unwrap());
static KEYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:github_pat_|gh[a-z]_)\w+").unwrap());

/// Takes everything out of a text that says who someone is.
struct Cleaner {
    home: String,
    /// The longest first, because one can be a part of another.
    names: Vec<String>,
}
impl Cleaner {
    fn new(home: &Path, names: &[&str]) -> Self {
        // The home folder has the person's name, which can also be in the path of a drive.
        let own = home.file_name().map(|n| n.to_string_lossy().into_owned());
        let mut names: Vec<String> = names.iter().map(|n| (*n).to_owned()).chain(own).filter(|n| !n.is_empty()).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        names.dedup();
        Cleaner { home: home.display().to_string(), names }
    }
    fn text(&self, text: &str) -> String {
        let mut t = if self.home.len() > 1 { swap(text, &self.home, "~") } else { text.to_owned() };
        t = HOMES
            .replace_all(&t, |c: &Captures| match &c[2] {
                // Steam and Windows make these themselves.
                n @ ("steamuser" | "Public") => format!("{}{n}", &c[1]),
                _ => format!("{}{NAME}", &c[1]),
            })
            .into_owned();
        t = KEYS.replace_all(&t, "(key)").into_owned();
        self.names.iter().fold(t, |t, n| swap(&t, n, NAME))
    }
}

/// Puts `new` where `old` is a whole word.
fn swap(text: &str, old: &str, new: &str) -> String {
    let (mut out, mut from) = (String::with_capacity(text.len()), 0);
    for (i, _) in text.match_indices(old) {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !word(text[..i].chars().next_back()) && !word(text[i + old.len()..].chars().next()) {
            out += &text[from..i];
            out += new;
            from = i + old.len();
        }
    }
    out + &text[from..]
}
