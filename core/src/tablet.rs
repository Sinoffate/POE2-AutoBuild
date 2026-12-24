//! Reads a tablet copied in game, and says what it adds, what makes the map harder, and what does less than it seems to.
//!
//! The modifiers are in `data/tablets.json`, with the patch they were checked for.

use crate::gear::{MAX_LINES, MAX_TEXT, plain};
use regex::Regex;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Kind {
    /// Such as "Ritual Tablet".
    pub name: String,
    pub adds: String,
    /// What it does not say itself.
    pub note: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct Mod {
    /// With `#` for every number.
    pub text: String,
    /// It makes the map harder, and does not only add rewards or more to fight.
    #[serde(default)]
    pub harder: bool,
    /// Why it does less than it seems to.
    pub note: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct Tablets {
    pub patch: String,
    /// The day the modifiers were last checked.
    pub checked: String,
    pub sources: Vec<String>,
    pub unverified: Vec<String>,
    pub kinds: Vec<Kind>,
    pub mods: Vec<Mod>,
}
impl Tablets {
    /// Read when the first tablet is copied.
    pub fn get() -> &'static Tablets {
        static DATA: LazyLock<Tablets> = LazyLock::new(|| serde_json::from_str(include_str!("../data/tablets.json")).expect("tablet data"));
        &DATA
    }
    fn find(&self, line: &str) -> Option<&'static Mod> {
        static BY_KEY: LazyLock<HashMap<String, &'static Mod>> = LazyLock::new(|| Tablets::get().mods.iter().map(|m| (key(&m.text), m)).collect());
        BY_KEY.get(&key(line)).copied()
    }
}

/// The same for every number in a line, and for one or more of something.
fn key(line: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?(?:\d+(?:\.\d+)?|#)").unwrap());
    let line = NUMBER.replace_all(line, "#").to_lowercase();
    let words: Vec<&str> = line.split_whitespace().collect();
    let one = |(i, w): (usize, &&str)| match *w {
        // The game writes "an additional Shrine" for one.
        "a" | "an" if words.get(i + 1).is_some_and(|n| ["additional", "extra"].contains(n)) => "#".to_owned(),
        w => match w.strip_suffix("es").filter(|w| ["x", "ss", "ch"].iter().any(|end| w.ends_with(end))) {
            Some(w) => w.into(),
            None if w.ends_with("ss") => w.into(),
            None => w.strip_suffix('s').unwrap_or(w).into(),
        },
    };
    words.iter().enumerate().map(one).collect::<Vec<_>>().join(" ")
}

/// What the app says about a copied tablet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tablet {
    /// As the game wrote it.
    pub name: String,
    /// Such as "Adds Ritual Altars to a Map".
    pub adds: Option<String>,
    /// What its kind does not say itself.
    pub about: Option<String>,
    /// How many maps it is still good for.
    pub uses: Option<u32>,
    pub unidentified: bool,
    /// The modifiers that do less than they seem to, with the reason.
    pub less: Vec<(String, String)>,
    /// Those that make the map harder.
    pub harder: Vec<String>,
    pub unknown: Vec<String>,
    /// How many modifiers it has.
    pub mods: usize,
}
impl Tablet {
    /// Whether a copied text is a tablet, in English.
    pub fn is(text: &str) -> bool {
        text.trim_start().lines().next().is_some_and(|l| ["Item Class: Tablet", "Item Class: Tablets"].contains(&l.trim_end()))
    }
    /// Reads what the game copies with Ctrl+C or Ctrl+Alt+C. Gives None for any other text.
    pub fn check(text: &str) -> Option<Tablet> {
        if text.len() > MAX_TEXT || !Tablet::is(text) {
            return None;
        }
        let sections: Vec<Vec<&str>> = text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect()).collect();
        let name = sections[0].iter().skip(1).rev().find(|l| l.contains("Tablet"))?;
        let data = Tablets::get();
        // It was called "Ritual Precursor Tablet" once, and a magic one has more words around it.
        let kind = data.kinds.iter().find(|k| name.replace("Precursor ", "").contains(&k.name));
        let mut t = Tablet { name: (*name).into(), adds: kind.map(|k| k.adds.clone()), about: kind.and_then(|k| k.note.clone()), ..Default::default() };
        static USES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,4}) uses? remaining$").unwrap());
        let mut lines = vec![];
        for s in &sections[1..] {
            // How to use it.
            if s.first().is_some_and(|l| l.starts_with("Can be used in")) {
                continue;
            }
            for l in s {
                let line = plain(l);
                if *l == "Unidentified" {
                    t.unidentified = true;
                } else if let Some(n) = USES.captures(&line) {
                    t.uses = n[1].parse().ok();
                } else if !(l.starts_with(['{', '(']) || l.contains(": ") || ["Corrupted", "Twice Corrupted", "Mirrored", "Sanctified", "Split"].contains(l)) && t.adds.as_deref() != Some(&line) {
                    lines.push(line);
                }
            }
        }
        lines.truncate(MAX_LINES);
        let mut left = lines.into_iter().peekable();
        while let Some(mut line) = left.next() {
            let mut known = data.find(&line);
            // The game writes a long one on two lines.
            if known.is_none()
                && let Some(both) = left.peek().map(|next| format!("{line} {next}"))
                && let Some(m) = data.find(&both)
            {
                left.next();
                (line, known) = (both, Some(m));
            }
            t.mods += 1;
            match known {
                None => t.unknown.push(line),
                Some(Mod { note: Some(why), .. }) => t.less.push((line, why.clone())),
                Some(m) if m.harder => t.harder.push(line),
                Some(_) => {}
            }
        }
        Some(t)
    }
    pub fn title(&self) -> String {
        match &self.adds {
            _ if self.unidentified => "Identify it first".into(),
            Some(a) => a.strip_suffix(" to a Map").or(a.strip_suffix(" of a Map")).unwrap_or(a).into(),
            None => "The app does not know this kind".into(),
        }
    }
    /// How long it lasts, and whether there is anything to look out for.
    pub fn line(&self) -> String {
        let uses = self.uses.map(|n| format!("Good for {n} more map{}", if n == 1 { "" } else { "s" }));
        let rest = if self.unidentified || !(self.less.is_empty() && self.harder.is_empty() && self.unknown.is_empty()) {
            None
        } else if self.mods == 0 {
            Some("It has no modifiers")
        } else {
            Some("Nothing the app knows of makes the map harder or does less than it says")
        };
        let all: Vec<String> = uses.into_iter().chain(rest.map(Into::into)).collect();
        if all.is_empty() { String::new() } else { format!("{}.", all.join(". ")) }
    }
}
