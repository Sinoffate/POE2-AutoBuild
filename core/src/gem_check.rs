//! Reads a gem as the game copies it, and says whether the build uses it and whether it is better than the player's own.
//!
//! The game's text does not say which supports are in a gem, so they are never counted, and the answer says so. What a level
//! or quality does to the damage is not guessed either.

use crate::build::plain;
use crate::data::{GemKind, family, rank};
use crate::gear::{MAX_TEXT, ago};
use crate::tracker::Tracker;
use std::cmp::Ordering;

/// Higher ones do not exist. They only keep a broken text from saying something odd.
const MOST_LEVEL: u8 = 60;
const MOST_QUALITY: u8 = 100;
const MOST_SOCKETS: usize = 10;

/// A gem that was copied. What its text does not have is missing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopiedGem {
    pub name: String,
    /// With what corruption added, and without what gear adds, if the text tells them apart. Supports have none.
    pub level: Option<u8>,
    pub quality: u8,
    pub sockets: Option<usize>,
    /// The character level it needs.
    pub needs: Option<u8>,
}

/// How it compares with the one that the player's save has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Than {
    Better,
    Same,
    Worse,
    /// Better in one thing and worse in another.
    Both,
    /// The save does not have it, or there is no save, or it does not say.
    Unknown,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// None for a gem that this version does not know.
    pub used: Option<bool>,
    pub than: Than,
    pub title: String,
    pub lines: Vec<String>,
}

/// The first number after a label, such as in "Quality: +20% (augmented)".
fn number(line: &str, label: &str) -> Option<u32> {
    let rest = line.strip_prefix(label)?;
    let digits: String = rest.trim_start_matches([' ', '+']).chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}
/// Such as in "+1 Level" and "19 Levels".
fn levels(text: &str) -> Option<i32> {
    let n = text.strip_suffix(" Levels").or(text.strip_suffix(" Level"))?;
    n.parse().ok().filter(|n: &i32| n.abs() <= MOST_LEVEL.into())
}
fn up_to(n: u32, most: u8) -> u8 {
    n.min(most.into()) as u8
}

impl CopiedGem {
    /// Reads what the game copies with Ctrl+C, in English. Gives None for anything else, also for an uncut gem.
    pub fn copied(text: &str) -> Option<CopiedGem> {
        if text.len() > MAX_TEXT {
            return None;
        }
        let mut sections = text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()));
        // The text of some gems begins without the line about its class.
        let mut head = sections.next()?.skip_while(|l| l.starts_with("Item Class: "));
        if head.next()? != "Rarity: Gem" {
            return None;
        }
        let mut g = CopiedGem { name: plain(head.next()?, 80)?, ..Default::default() };
        let mut own = None;
        let mut corrupted = 0;
        for line in sections.flatten() {
            // The first of each counts. The description can have the same words later.
            if let Some(n) = number(line, "Level:") {
                g.level.get_or_insert(up_to(n, MOST_LEVEL));
            } else if let Some(n) = line.strip_suffix(" from Gem").and_then(levels) {
                own.get_or_insert(n);
            } else if let Some(n) = line.trim_end_matches(" (augmented)").strip_suffix(" from Corruption").and_then(levels) {
                corrupted = n;
            } else if let Some(n) = number(line, "Quality:").filter(|_| g.quality == 0) {
                g.quality = up_to(n, MOST_QUALITY);
            } else if let Some(n) = number(line, "Requires: Level") {
                g.needs.get_or_insert(up_to(n, 100));
            } else if let Some(all) = line.strip_prefix("Sockets:") {
                g.sockets.get_or_insert(all.split_whitespace().count().min(MOST_SOCKETS));
            }
        }
        // The level at the top can also have what the character's gear adds, which the one in a save does not.
        if let Some(own) = own {
            g.level = Some((own + corrupted).clamp(1, MOST_LEVEL.into()) as u8);
        }
        Some(g)
    }

    /// `minutes` tells how long ago something was, such as the player's save.
    pub fn answer(&self, t: &Tracker, minutes: impl Fn(&str) -> Option<i64>) -> Answer {
        let Some(gem) = t.data.gem(&self.name) else {
            return Answer { used: None, than: Than::Unknown, title: "Not in the gem list".into(), lines: vec!["This version of the app does not know this gem.".into()] };
        };
        let support = gem.kind == GemKind::Support;
        let used = if support { self.supports(t) } else { self.skill(t) };
        let mut lines: Vec<String> = used.iter().cloned().collect();

        let save = t.saved.imports.get(&t.build().class);
        let own = save.and_then(|i| i.owned.iter().filter(|o| self.is_like(&o.name, support)).max_by_key(|o| (rank(&o.name), o.level, o.quality)));
        let mut than = Than::Unknown;
        match (own, save) {
            (Some(own), Some(save)) => {
                let when = minutes(&save.at).map_or(String::new(), |m| format!(", saved {}", ago(m)));
                if support {
                    than = one_way(&[rank(&self.name).cmp(&rank(&own.name))]);
                    lines.push(format!("Yours{when}: {}.", own.name));
                } else if let Some(level) = self.level {
                    let mut all = vec![level.cmp(&own.level), self.quality.cmp(&own.quality)];
                    // The save has the supports, but not how many more would fit.
                    let short = self.sockets.filter(|s| *s < own.supports.into());
                    all.extend(short.map(|_| Ordering::Less));
                    than = one_way(&all);
                    lines.push(format!("This: level {level}, {}% quality. Yours{when}: level {}, {}% quality.", self.quality, own.level, own.quality));
                    if let Some(s) = short {
                        lines.push(format!("It has {}, and yours holds {} supports.", sockets(s), own.supports));
                    }
                }
            }
            (None, Some(_)) if used.is_some() => lines.push("Your save in Path of Building does not have it.".into()),
            (None, None) if used.is_some() => lines.push("To compare it with yours, save your character in Path of Building.".into()),
            _ => {}
        }
        let later = self.needs.filter(|n| *n > t.level());
        if let Some(n) = later.filter(|_| used.is_none() || than != Than::Better) {
            lines.push(format!("You need level {n} to use it."));
        }
        if !support {
            let has = self.sockets.map_or(String::new(), |s| format!("It has {}. ", sockets(s)));
            lines.push(format!("{has}Supports in it are not counted."));
        }
        let title = match (used.is_some(), than) {
            (false, _) => "Your build does not use it",
            (true, Than::Better) => "Better than yours",
            (true, Than::Same) => "The same as yours",
            (true, Than::Worse) => "Keep yours",
            (true, Than::Both) => "Gives and takes",
            (true, Than::Unknown) => "Your build uses it",
        };
        let from = later.filter(|_| used.is_some() && than == Than::Better).map_or(String::new(), |n| format!(", from level {n} on"));
        Answer { used: Some(used.is_some()), than, title: format!("{title}{from}"), lines }
    }

    /// A stronger or weaker version of a support counts as the same gem.
    fn is_like(&self, name: &str, support: bool) -> bool {
        if support { family(name) == family(&self.name) } else { name == self.name }
    }
    /// From when the build uses this skill.
    fn skill(&self, t: &Tracker) -> Option<String> {
        let from = t.data.skill_level(&self.name);
        if t.gem_rows().iter().any(|r| r.skill == self.name) {
            return Some(format!("Your build uses it from level {from} on."));
        }
        other_set(t, |r| r.skill == self.name).map(|(name, at)| format!("Your build uses it later, {}.", place(&name, at.map(|a| a.max(from)))))
    }
    /// For which skills the build uses this support.
    fn supports(&self, t: &Tracker) -> Option<String> {
        let like = |all: &[String]| all.iter().find(|n| self.is_like(n, true)).cloned();
        let of: Vec<_> = t.gem_rows().iter().filter_map(|r| Some((r.skill.as_str(), like(&r.supports).or_else(|| like(r.supports(true)))?))).collect();
        if let Some((_, wanted)) = of.iter().max_by_key(|(_, n)| rank(n)) {
            let skills = of.iter().map(|s| s.0).collect::<Vec<_>>().join(", ");
            let best = t.data.version_at(wanted, t.level()).filter(|v| rank(&v.name) > rank(&self.name));
            let more = best.map_or(String::new(), |v| format!(" You can already use {}.", v.name));
            return Some(format!("Your build uses it with {skills}.{more}"));
        }
        other_set(t, |r| like(&r.supports).is_some()).map(|(name, at)| format!("Your build uses it later, {}.", place(&name, at)))
    }
}

/// The first set of gems after the present level that has something, with the level it is for.
fn other_set(t: &Tracker, has: impl Fn(&crate::build::GemRow) -> bool) -> Option<(String, Option<u8>)> {
    let b = t.build();
    let names = &t.set_names()[0];
    let with: Vec<usize> = (0..b.gem_sets.len()).filter(|i| b.gem_sets[*i].iter().any(&has)).collect();
    if with.is_empty() {
        return None;
    }
    let named = |i: usize| names.get(i).cloned().unwrap_or_default();
    let later = (t.level()..=100).find_map(|l| b.sets_for(l)[0].filter(|i| with.contains(i)).map(|i| (named(i), Some(l))));
    // One that is only for lower levels is over.
    later.or_else(|| with.into_iter().find(|i| (1..=100).all(|l| b.sets_for(l)[0] != Some(*i))).map(|i| (named(i), None)))
}
fn place(set: &str, from: Option<u8>) -> String {
    let set = if set.is_empty() { "in another gem set".to_owned() } else { format!("in the gem set {set}") };
    from.map_or(set.clone(), |l| format!("{set} from level {l} on"))
}
fn sockets(n: usize) -> String {
    format!("{n} socket{}", if n == 1 { "" } else { "s" })
}
/// All of them together.
fn one_way(all: &[Ordering]) -> Than {
    match (all.contains(&Ordering::Greater), all.contains(&Ordering::Less)) {
        (true, true) => Than::Both,
        (true, false) => Than::Better,
        (false, true) => Than::Worse,
        (false, false) => Than::Same,
    }
}
