//! Reads currency, a rune or something else that comes in stacks as the game copies it, and says what it is worth.
//!
//! The prices know things by their English names. `data/currency-names.json` has the names in the other languages of the
//! game. It is made by `tools/currency-names.sh`.

use crate::gear::MAX_TEXT;
use crate::prices::{Prices, age};
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

/// The names in other languages, by the English one.
#[derive(Debug, Deserialize)]
pub struct Names {
    pub patch: String,
    /// The day they were last collected.
    pub checked: String,
    pub source: String,
    pub names: BTreeMap<String, Vec<String>>,
}
impl Names {
    /// Read when something is copied from a game that is not in English.
    pub fn get() -> &'static Names {
        static DATA: LazyLock<Names> = LazyLock::new(|| serde_json::from_str(include_str!("../data/currency-names.json")).expect("currency names"));
        &DATA
    }
    /// The name in English. Orbs keep their English names in some languages.
    fn english(name: &str) -> Option<&'static str> {
        static BY_NAME: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| Names::get().names.iter().flat_map(|(english, all)| all.iter().chain([english]).map(|n| (key(n), english.as_str()))).collect());
        BY_NAME.get(&key(name)).copied()
    }
}
/// The same for each way to write a space or an apostrophe.
fn key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").replace('’', "'")
}

/// Something that was copied, and how many of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// In English when it is known, or else as the game wrote it.
    pub name: String,
    pub count: u32,
}
/// What a stack is worth, in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Worth {
    pub title: String,
    pub lines: Vec<String>,
    /// The price is too old to go by.
    pub old: bool,
}

impl Stack {
    /// Reads what the game copies with Ctrl+C, in any of its languages. Gives None for anything that is not in a stack.
    pub fn copied(text: &str) -> Option<Stack> {
        if text.len() > MAX_TEXT {
            return None;
        }
        let mut sections = text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()));
        // The class, the rarity and the name. An item with a name of its own has its base below that.
        let head: Vec<&str> = sections.next()?.collect();
        let &[class, rarity, name] = head.as_slice() else { return None };
        if ![class, rarity].iter().all(|l| l.contains(": ")) {
            return None;
        }
        // Such as `Stack Size: 3/20`, with a space, a dot or a comma in large numbers.
        static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^:\d]+: ?(\d[\d.,\s]*)/\s*\d[\d.,\s]*$").unwrap());
        let size = sections.next().and_then(|mut s| s.next()).and_then(|l| SIZE.captures(l)).map(|c| c[1].to_owned());
        let english = rarity == "Rarity: Currency";
        let known = if english { None } else { Names::english(name) };
        if !english && known.is_none() && size.is_none() {
            return None;
        }
        let count = match size {
            Some(s) => s.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok().filter(|n| *n > 0)?,
            None => 1,
        };
        Some(Stack { name: known.unwrap_or(name).into(), count })
    }

    /// What one is worth and all of them, by the prices for this league. Without any, the reason.
    pub fn worth(&self, p: &Prices, league: &str, now: i64) -> Worth {
        let none = |why: String| Worth { title: "No price".into(), lines: vec![why], old: false };
        if p.is_empty() {
            return none("The app has no prices yet. It loads them when it starts.".into());
        }
        if !p.are_for(league) {
            return none(format!("The prices are for {}, and you search in {league}.", p.league));
        }
        let Some(one) = p.other(&self.name).map(|o| o.price) else { return none("The app has no price for this.".into()) };
        let say = |n| p.say_for(&self.name, one * f64::from(n));
        let about = |n| match say(n) {
            s if s.starts_with("under") => s,
            s => format!("about {s}"),
        };
        let mut title = about(self.count);
        title[..1].make_ascii_uppercase();
        let mut lines = vec![];
        if self.count > 1 {
            lines.push(format!("For all {}, at {} each", self.count, about(1)));
        }
        lines.push(format!("From poe.ninja, {}", age(p.at, now)));
        Worth { title, lines, old: p.old(now) }
    }
}
