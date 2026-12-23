//! What to know about a build before following it: the levels it is for, the stages its author made, and the uniques it
//! depends on with what they cost. It is read when a build is loaded. What the author does not say stays unknown.

use crate::build::{Build, plain};
use crate::pob::{MAX_STAGES, MAX_UNIQUES};
use crate::prices::{self, Prices};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// A build that begins here or later leaves out the campaign.
const LATE: u8 = 60;
/// Passive points from quests, which come on top of the one from each level.
const QUEST_POINTS: usize = 24;

/// One tree, gem set or item set, in the author's words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    /// Empty when the author gave it no name.
    #[serde(default)]
    pub name: String,
    /// How many passives a tree takes, without its ascendancy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passives: Option<usize>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unique {
    pub name: String,
    pub base: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Check {
    /// The level the author saved it at.
    #[serde(default)]
    pub level: Option<u8>,
    pub trees: Vec<Stage>,
    pub gems: Vec<Stage>,
    pub items: Vec<Stage>,
    /// The uniques of each item set. The same one twice means that two are needed.
    #[serde(default)]
    pub worn: Vec<Vec<Unique>>,
    /// The unique jewels in each tree.
    #[serde(default)]
    pub jewels: Vec<Vec<Unique>>,
    /// Which tree and which item set the app shows.
    #[serde(default)]
    pub tree: usize,
    #[serde(default)]
    pub shown: usize,
}

/// Where a build begins.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    Level(u8),
    Act(u8),
}
impl Start {
    /// To put acts and levels in order. An act takes about 12 levels.
    fn order(self) -> u8 {
        match self {
            Start::Level(l) => l,
            Start::Act(a) => a.saturating_sub(1).saturating_mul(12).max(1),
        }
    }
}

/// The first and last level that a name gives. A number is only a level when the name says so.
fn levels(name: &str) -> (Option<u8>, Option<u8>) {
    const LEVEL: &str = r"(?:levels?|lvls?|lv|l)\.?\s*";
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)\b(?:until|till|up to|to|before|below|under)\s+{LEVEL}(\d{{1,3}})\b")).unwrap());
    static RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)(?:^|[^a-z]){LEVEL}(\d{{1,3}})(?:\s*(?:-|–|to)\s*(?:{LEVEL})?(\d{{1,3}})\b)?")).unwrap());
    static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((\d{1,3})\s*(?:\+|(?:-|–|to)\s*(\d{1,3}))\)").unwrap());
    let read = |m: Option<regex::Match>| m.and_then(|m| m.as_str().parse::<u8>().ok()).filter(|l| (1..=100).contains(l));
    let bare = || BARE.captures(name).filter(|_| act(name).is_none());
    let until = UNTIL.captures(name);
    match RANGE.captures(name).or_else(bare) {
        // "Up to level 40" has no first level, but "Level 12 to level 40" does.
        Some(c) if c.get(2).is_none() && until.as_ref().is_some_and(|u| u.get(1).map(|m| m.end()) == c.get(1).map(|m| m.end())) => (None, read(c.get(1))),
        Some(c) => (read(c.get(1)), read(c.get(2))),
        None => (None, None),
    }
}
/// The first act that a name gives.
fn act(name: &str) -> Option<u8> {
    static ACT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z])acts?\s*\(?(\d)").unwrap());
    ACT.captures(name)?[1].parse().ok().filter(|a| *a > 0)
}
/// The lowest level at which a character can have this many passives.
fn needs(passives: usize) -> u8 {
    (passives + 1).saturating_sub(QUEST_POINTS).clamp(1, 100) as u8
}

impl Check {
    /// A build from a file can have any number of these, and any text in them.
    pub(crate) fn limit(&mut self) {
        /// More than any tree can take.
        const PASSIVES: usize = 1000;
        self.level = self.level.filter(|l| (1..=100).contains(l));
        for sets in [&mut self.trees, &mut self.gems, &mut self.items] {
            sets.truncate(MAX_STAGES);
            for s in sets {
                s.name = plain(&s.name, 60).unwrap_or_default();
                s.passives = s.passives.map(|p| p.min(PASSIVES));
            }
        }
        for sets in [&mut self.worn, &mut self.jewels] {
            sets.truncate(MAX_STAGES);
            sets.iter_mut().for_each(|s| s.truncate(MAX_UNIQUES));
        }
    }
    fn stages(&self) -> impl Iterator<Item = &Stage> {
        self.trees.iter().chain(&self.gems).chain(&self.items)
    }
    fn start(&self) -> Option<Start> {
        let of = |s: &Stage| levels(&s.name).0.map(Start::Level).or(act(&s.name).map(Start::Act));
        let first = self.stages().filter_map(of).min_by_key(|s| s.order())?;
        // A smaller tree without a level comes before the first one that has a level, so the start is not known.
        let smallest = self.trees.iter().min_by_key(|t| t.passives);
        let earlier = smallest.is_some_and(|t| of(t).is_none() && self.trees.iter().any(|o| of(o).is_some() && o.passives > t.passives));
        (!earlier || first.order() == 1).then_some(first)
    }
    /// The last level it says anything about.
    fn end(&self) -> Option<u8> {
        let named = self.stages().flat_map(|s| <[_; 2]>::from(levels(&s.name))).flatten().max();
        let big = self.trees.iter().filter_map(|t| t.passives).max().map_or(1, needs);
        // Path of Building starts at level 1, so that is what a build has when its author never set a level.
        let saved = self.level.filter(|l| *l > 1 || big <= 1);
        named.max(saved).map(|l| l.max(big))
    }
    /// Trees, gem sets and item sets with the same name are one stage.
    fn named_stages(&self) -> Vec<(String, String)> {
        let mut names: Vec<&str> = vec![];
        for s in self.stages() {
            if !names.contains(&s.name.as_str()) {
                names.push(&s.name);
            }
        }
        let of = |sets: &[Stage], name: &str, one: &str, many: &str| match sets.iter().filter(|s| s.name == name).count() {
            0 => None,
            1 => Some(one.to_owned()),
            n => Some(format!("{n} {many}")),
        };
        let about = |name: &str| {
            let mut passives: Vec<String> = self.trees.iter().filter(|t| t.name == name).filter_map(|t| t.passives).map(|p| p.to_string()).collect();
            passives.dedup();
            let tree = (!passives.is_empty()).then(|| format!("{} passives", passives.join(" or ")));
            [tree, of(&self.gems, name, "gems", "gem sets"), of(&self.items, name, "gear", "item sets")].into_iter().flatten().collect::<Vec<_>>().join(", ")
        };
        names.into_iter().map(|n| (if n.is_empty() { "No name".into() } else { n.to_owned() }, about(n))).collect()
    }
    /// The level range in words, and a warning when nothing is there for a new character.
    fn range(&self) -> (String, Option<String>) {
        let end = self.end();
        let least = self.trees.iter().filter_map(|t| t.passives).min().map_or(1, needs);
        let late = |l: u8, about: &str| (l >= LATE).then(|| format!("Starts late: its author shows nothing before {about}level {l}."));
        match (self.start(), end) {
            (Some(Start::Level(s)), Some(e)) if e > s => (format!("Level {s} to {e}"), late(s, "")),
            (Some(Start::Level(s)), _) => (format!("Level {s}"), late(s, "")),
            (Some(Start::Act(a)), Some(e)) => (format!("Act {a} to level {e}"), None),
            (Some(Start::Act(a)), None) => (format!("From act {a}"), None),
            (None, Some(e)) if self.trees.len() < 2 => (format!("Level {e} only"), late(e, "")),
            (None, Some(e)) => (format!("Up to level {e}, start not given"), late(least, "about ")),
            (None, None) => ("Level not given".into(), late(least, "about ")),
        }
    }
}

/// The check of a build in words, with prices. It is made when a build or the prices change, not while drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub range: String,
    /// A plain warning for a build that has nothing for a new character.
    pub late: Option<String>,
    /// The author's name for each stage, and what there is for it. Empty when there is only one of everything, without names.
    pub stages: Vec<(String, String)>,
    /// The item sets that have uniques.
    pub sets: Vec<Needs>,
    /// The dearest set in a few words, for a list.
    pub cost: String,
    /// What the prices leave out.
    pub missing: String,
    /// Whether any price was used, so that its age matters.
    pub priced: bool,
}
/// The uniques of one item set, with the jewels of the tree that goes with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Needs {
    /// Empty when the author gave the set no name.
    pub name: String,
    /// Whether the app shows this set as the build's gear.
    pub shown: bool,
    pub cost: String,
    /// Each unique, and its price when there is one.
    pub uniques: Vec<(String, Option<String>)>,
    total: f64,
}

/// What these uniques cost. `prices` is None when there are none for the player's league.
fn needs_of(name: &str, shown: bool, uniques: &[&Unique], prices: Option<&Prices>) -> Needs {
    let mut n = Needs { name: name.into(), shown, ..Default::default() };
    let mut without = 0;
    for (i, u) in uniques.iter().enumerate() {
        if uniques[..i].contains(u) {
            continue;
        }
        let many = uniques.iter().filter(|o| *o == u).count();
        let name = if many > 1 { format!("{many} × {}", u.name) } else { u.name.clone() };
        let price = prices.and_then(|p| Some((p, p.unique(&u.name, &u.base)?)));
        match price {
            Some((_, u)) => n.total += u.price * many as f64,
            None => without += many,
        }
        let few = |u: &prices::Unique| if u.few() { format!(", only {} for sale", u.listed) } else { String::new() };
        n.uniques.push((name, price.map(|(p, u)| format!("{}{}{}", p.say(u.price), if many > 1 { " each" } else { "" }, few(u)))));
    }
    let all = format!("{} unique{}", uniques.len(), if uniques.len() == 1 { "" } else { "s" });
    n.cost = match prices.filter(|_| without < uniques.len()) {
        None => format!("{all}, price not known"),
        Some(p) if without == 0 => format!("{all}, at least {}", p.say(n.total)),
        Some(p) => format!("{all}, at least {} and {without} without a price", p.say(n.total)),
    };
    n
}

pub fn report(b: &Build, prices: &Prices, league: &str) -> Report {
    let mut r = Report::default();
    let known = Some(prices).filter(|p| p.are_for(league));
    match &b.check {
        Some(c) => {
            (r.range, r.late) = c.range();
            if [&c.trees, &c.gems, &c.items].iter().any(|s| s.len() > 1 || s.iter().any(|s| !s.name.is_empty())) {
                r.stages = c.named_stages();
            }
            // A build can have jewels and no item set at all.
            for i in 0..c.items.len().max(1) {
                let name = c.items.get(i).map_or("", |s| &s.name);
                let same = c.trees.iter().position(|t| !name.is_empty() && t.name == name).unwrap_or(c.tree);
                let uniques: Vec<&Unique> = [c.worn.get(i), c.jewels.get(same)].into_iter().flatten().flatten().collect();
                if !uniques.is_empty() {
                    r.sets.push(needs_of(name, i == c.shown, &uniques, known));
                }
            }
        }
        None => {
            r.range = match &b.guide {
                Some(g) => format!("Level {} and up", g.phases.first().map_or(1, |p| p.level)),
                None => "Level not known. This build was added before the app looked at that, so add it again to see it".into(),
            };
            let worn: Vec<Unique> = b.items.iter().filter(|i| i.unique).map(|i| Unique { name: i.name.clone(), base: i.base.clone() }).collect();
            if !worn.is_empty() {
                r.sets.push(needs_of("", true, &worn.iter().collect::<Vec<_>>(), known));
            }
        }
    }
    let Some(most) = r.sets.iter().max_by(|a, b| a.total.total_cmp(&b.total)) else {
        r.cost = "No uniques".into();
        return r;
    };
    let several = b.check.as_ref().is_some_and(|c| c.items.len() > 1);
    r.cost = format!("{}{}", if several { "Up to " } else { "" }, most.cost);
    r.priced = r.sets.iter().any(|s| s.uniques.iter().any(|u| u.1.is_some()));
    r.missing = match known {
        Some(_) => "Rare items have no list price, so the whole build costs more.".into(),
        None if prices.is_empty() => "Prices are not loaded.".into(),
        None => format!("There are no prices for {league}, the league you search in."),
    };
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_read_from_the_names_authors_use() {
        for (name, want) in [
            ("1. Levels 1 to 14", (Some(1), Some(14))),
            ("2. Levels 15 to 21 (Ice Shot begins)", (Some(15), Some(21))),
            ("5. Level 52+ Cluster Trap", (Some(52), None)),
            ("5. Level 53 to early maps", (Some(53), None)),
            ("7. Endgame: early maps (65 to 75)", (Some(65), Some(75))),
            ("8. Endgame: midgame, Flame of Hope (80+)", (Some(80), None)),
            ("Act1Lvl6+", (Some(6), None)),
            ("1. Act 1 (levels 1-15)", (Some(1), Some(15))),
            ("1. L16 - Act 1 {1}", (Some(16), None)),
            ("1. Campaign: Warrior, any skill (lvl 1-53)", (Some(1), Some(53))),
            ("Level 12 to level 40", (Some(12), Some(40))),
            ("Up to level 40", (None, Some(40))),
            ("Lvl 25", (Some(25), None)),
            ("Leveling 35 Points", (None, None)),
            ("Acts (4-6)", (None, None)),
            ("Level 250", (None, None)),
            ("Final 2", (None, None)),
            ("Act 4-6", (None, None)),
            ("End Game", (None, None)),
            ("", (None, None)),
        ] {
            assert_eq!(levels(name), want, "{name}");
        }
        assert_eq!(["Act 4-6", "Act 5 & 6", "Act1Lvl6+", "Impact 3", "Acts (4-6)"].map(act), [Some(4), Some(5), Some(1), None, Some(4)]);
    }

    #[test]
    fn the_range_says_only_what_is_known() {
        let check = |level, trees: &[(&str, usize)]| Check { level, trees: trees.iter().map(|(n, p)| Stage { name: (*n).into(), passives: Some(*p) }).collect(), ..Default::default() };
        let range = |c: Check| c.range();
        assert_eq!(range(check(Some(92), &[("", 115)])), ("Level 92 only".into(), Some("Starts late: its author shows nothing before level 92.".into())));
        assert_eq!(range(check(Some(31), &[("", 40)])), ("Level 31 only".into(), None));
        assert_eq!(range(check(None, &[("", 40)])), ("Level not given".into(), None));
        // Never set by its author.
        assert_eq!(range(check(Some(1), &[("", 40)])).0, "Level not given");
        assert_eq!(range(check(Some(90), &[("Level 12", 12), ("Endgame", 110)])).0, "Level 12 to 90");
        assert_eq!(range(check(Some(94), &[("Act 1", 20), ("Level 52+", 70)])).0, "Act 1 to level 94");
        assert_eq!(range(check(Some(94), &[("", 39), ("Level 70", 98)])), ("Up to level 94, start not given".into(), None));
        assert_eq!(range(check(Some(94), &[("Level 70", 90), ("Level 90", 110)])), ("Level 70 to 94".into(), Some("Starts late: its author shows nothing before level 70.".into())));
        assert!(range(check(Some(96), &[("Budget", 110), ("Best", 118)])).1.unwrap().contains("about level 87"));
        // Gem sets can start before the only tree.
        let c = Check { gems: vec![Stage { name: "Level 5".into(), passives: None }], ..check(Some(92), &[("", 115)]) };
        assert_eq!(range(c), ("Level 5 to 92".into(), None));
    }
}
