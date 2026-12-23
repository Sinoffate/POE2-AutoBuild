//! Texts for the search box of a vendor or the stash in game, which highlights the items that have them.
//!
//! What the box takes, by guides that were current for patch 1.0 on December 23, 2026:
//! - 250 characters, and capital letters make no difference.
//! - Any part of an item's text matches: its name, its base and its modifiers.
//! - `|` between two texts means either one, and `[4-9]` and `\d` stand for digits.
//! - Quotes hold a text with spaces together. An item has to match every quoted text.
//!
//! Item levels are not used, because guides do not agree on how to write them. The texts are English, as the game's
//! item text has to be. The app only makes the text. The player pastes it.

use crate::build::Build;
use crate::data::GemKind;
use crate::items::{Base, ItemData, Origin, Rune};
use crate::kit::{is_flask, is_kit};
use crate::market::{Market, Search, kind_of, rank, shape};
use crate::pob::Item;
use crate::tracker::Tracker;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// The most characters the search box holds.
pub const LIMIT: usize = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Vendor,
    /// Also looks for what vendors do not sell: uniques and runes.
    Stash,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchText {
    /// Empty when there is nothing to look for.
    pub text: String,
    /// What it finds, the most important first.
    pub finds: Vec<String>,
    /// What the build also wants, and why it is not in the text.
    pub left_out: Vec<(String, &'static str)>,
}

const FULL: &str = "no room";
const NOT_YET: &str = "above your level";
const UNCLEAR: &str = "its words are on too many other items";

/// Something to look for.
struct Want {
    label: String,
    how: How,
}
enum How {
    /// Items with one of these lines or names, in small letters and with `#` for numbers.
    Lines(Vec<String>),
    /// This expression, which is already short.
    Expression(String),
}
impl Want {
    fn line(label: String, line: String) -> Want {
        Want { label, how: How::Lines(vec![line]) }
    }
}

/// What other lines an item can have besides its modifiers.
const OTHER: [&str; 22] = [
    "quality:",
    "physical damage:",
    "elemental damage:",
    "fire damage:",
    "cold damage:",
    "lightning damage:",
    "chaos damage:",
    "critical hit chance:",
    "attacks per second:",
    "weapon range:",
    "reload time:",
    "armour:",
    "evasion rating:",
    "energy shield:",
    "block chance:",
    "spirit:",
    "item level:",
    "requires: level #, # str, # dex, # int",
    "sockets:",
    "unidentified",
    "corrupted",
    "stack size:",
];

/// Everything that can be written on an item, in small letters, so that a short text finds only what it is meant to.
struct Words {
    /// Modifiers that drop on ordinary equipment, which is all that the name of a base has to differ from.
    ordinary: HashSet<String>,
    all: HashSet<String>,
}
static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let d = ItemData::get();
    let on_gear = |o| matches!(o, Origin::Item | Origin::Essence | Origin::Desecrated);
    let mut ordinary: HashSet<String> = d.mods.iter().filter(|m| on_gear(m.origin)).flat_map(|m| m.stats.iter().map(|s| shape(&s.0).0)).collect();
    ordinary.extend(OTHER.map(str::to_owned));
    let names = d.bases.iter().map(|b| &b.name).chain(d.runes.iter().map(|r| &r.name)).chain(Market::get().uniques.iter().map(|u| &u.name)).chain(d.mods.iter().map(|m| &m.name));
    let mut all: HashSet<String> = names.map(|n| n.to_lowercase()).collect();
    all.extend(d.mods.iter().flat_map(|m| m.stats.iter().map(|s| shape(&s.0).0)));
    all.extend(["uncut skill gem (level #)", "uncut spirit gem (level #)", "uncut support gem (level #)"].map(str::to_owned));
    all.extend(ordinary.iter().cloned());
    Words { ordinary, all }
});

/// Short texts that together find every one of `lines` and nothing in `others`. A line that has none gives `None`.
/// The first character of one can be `#`, for the last digit of a number.
fn shortest(lines: &[String], others: &str, least: usize) -> Vec<(Option<String>, Vec<usize>)> {
    let mut left: Vec<usize> = (0..lines.len()).collect();
    let mut out = vec![];
    while let Some(&first) = left.first() {
        let line = &lines[first];
        let mut before = ' ';
        let texts = line.char_indices().filter_map(|(from, c)| {
            // A text that begins inside a word says less, so a very short one could be in something we do not know of.
            let least = if before.is_alphabetic() || before == '\'' { least.max(INSIDE) } else { least };
            before = c;
            if !(c.is_alphabetic() || c == '#') {
                return None;
            }
            let ends = line[from..].char_indices().skip(1).map(|(i, c)| (from + i + c.len_utf8(), c)).take_while(|(_, c)| c.is_alphabetic() || " '-%".contains(*c));
            ends.filter(|(_, c)| *c != ' ').map(|(to, _)| &line[from..to]).find(|f| f.chars().count() >= least && !others.contains(*f))
        });
        let best = texts.map(|f| (f, left.iter().copied().filter(|i| lines[*i].contains(f)).collect::<Vec<_>>())).min_by_key(|(f, c)| (f.len() + 1) * 1000 / c.len());
        let found = best.map_or((None, vec![first]), |(f, c)| (Some(f.replace('#', r"\d")), c));
        left.retain(|i| !found.1.contains(i));
        out.push(found);
    }
    out
}
const INSIDE: usize = 6;
/// The lines of `all` that a text for `wanted` must not find. One that holds a whole wanted line cannot be told apart from it.
fn others<'a>(all: impl Iterator<Item = &'a String>, wanted: &[&String]) -> String {
    all.filter(|l| !wanted.iter().any(|w| l.contains(w.as_str()))).map(String::as_str).collect::<Vec<_>>().join("\n")
}

/// Puts as much as fits into one quoted text, in order.
fn write(wants: Vec<Want>, mut left_out: Vec<(String, &'static str)>) -> SearchText {
    let targets: Vec<(usize, String)> = wants.iter().enumerate().flat_map(|(i, w)| if let How::Lines(l) = &w.how { l.iter().map(|l| (i, l.clone())).collect() } else { vec![] }).collect();
    let lines: Vec<String> = targets.iter().map(|t| t.1.clone()).collect();
    let mut texts = shortest(&lines, &others(WORDS.all.iter(), &lines.iter().collect::<Vec<_>>()), 4);

    let mut used: Vec<String> = vec![];
    let mut room = LIMIT - 2;
    let mut finds = vec![];
    for (i, w) in wants.iter().enumerate() {
        // The texts this one still needs. Those that an earlier one brought along are there already.
        let mine: Vec<usize> = (0..texts.len()).filter(|t| texts[*t].1.iter().any(|l| targets[*l].0 == i)).collect();
        let new: Vec<String> = match &w.how {
            How::Expression(e) => vec![e.clone()],
            How::Lines(_) if mine.iter().any(|t| texts[*t].0.is_none()) => {
                left_out.push((w.label.clone(), UNCLEAR));
                continue;
            }
            How::Lines(_) => mine.iter().filter_map(|t| texts[*t].0.clone()).filter(|t| !used.contains(t)).collect(),
        };
        let size: usize = new.iter().map(|t| t.chars().count() + 1).sum::<usize>().saturating_sub(used.is_empty() as usize);
        if size > room {
            left_out.push((w.label.clone(), FULL));
            // A shorter one further down may still fit, and must not count on this text.
            texts.iter_mut().for_each(|t| t.1.retain(|l| targets[*l].0 != i));
            continue;
        }
        room -= size;
        used.extend(new);
        finds.push(w.label.clone());
    }
    let text = if used.is_empty() { String::new() } else { format!("\"{}\"", used.join("|")) };
    SearchText { text, finds, left_out }
}

/// A stat as a person would say it, without the places for its numbers.
fn say(stat: &str) -> String {
    let text = stat.replace(" (Local)", "").replace(" (Global)", "").replace("# to # ", "").replace("#% ", "").replace("+# ", "").replace("# ", "");
    let text = text.strip_prefix("to ").unwrap_or(&text);
    text.chars().next().map(|c| c.to_uppercase().chain(text.chars().skip(1)).collect()).unwrap_or_default()
}

/// The stats of an item worth looking for, the main ones first: whether it is one of those, how much it matters, and its text.
fn stats(item: &Item) -> Vec<(bool, usize, String)> {
    let mut list: Vec<_> = Search::like(item).filters.into_iter().filter(|f| f.min.is_some() || !f.text.contains('#')).filter_map(|f| Some((f.on, rank(&f.text)?, f.text))).collect();
    list.sort_by_key(|s| (!s.0, s.1));
    list
}
fn stat_wants(texts: impl Iterator<Item = String>) -> Vec<Want> {
    let mut list: Vec<Want> = texts.map(|t| Want::line(say(&t), shape(&t).0)).collect();
    // An item with all three at once is worth as much as one with a single one.
    let elemental = |w: &&Want| ["Fire Resistance", "Cold Resistance", "Lightning Resistance"].contains(&w.label.as_str());
    if list.iter().filter(elemental).count() > 1 {
        let last = list.iter().rposition(|w| elemental(&w)).unwrap_or(0);
        list.insert(last + 1, Want::line("All Elemental Resistances".into(), "#% to all elemental resistances".into()));
    }
    list
}

/// Digits that are at least `n`, for a gem's level.
fn at_least(n: u8) -> String {
    match n {
        0 | 1 => r"\d".into(),
        9 => r"(9|\d\d)".into(),
        2..=8 => format!(r"([{n}-9]|\d\d)"),
        10 => r"\d\d".into(),
        19 => r"(19|2\d)".into(),
        11..=18 => format!(r"(1[{}-9]|2\d)", n - 10),
        _ => r"2\d".into(),
    }
}
/// The first gem of each kind that the character can use and does not have: its kind, the tier to cut and its name.
pub(crate) fn needed_gems(t: &Tracker) -> Vec<(GemKind, u8, String)> {
    let mut need: Vec<(GemKind, u8, String)> = vec![];
    let mut add = |kind: GemKind, tier: u8, name: &str| {
        if tier > 0 && !need.iter().any(|n| n.0 == kind) {
            need.push((kind, tier, name.to_owned()));
        }
    };
    for row in t.build().gems.iter().filter(|r| t.data.skill_level(&r.skill) <= t.level()) {
        if !t.has_gem(&row.skill, None) {
            if let Some(g) = t.data.gem(&row.skill) {
                add(g.kind, g.tier, &g.name);
            }
            continue; // its supports have nothing to go in yet
        }
        for s in row.supports(t.boss).iter().filter(|s| !t.has_gem(&row.skill, Some(s))) {
            if let Some(v) = t.data.version_at(s, t.level()) {
                add(GemKind::Support, v.tier, &v.name);
            }
        }
    }
    need
}
/// The uncut gems for them.
fn gems(t: &Tracker) -> Vec<Want> {
    needed_gems(t)
        .into_iter()
        .map(|(kind, tier, name)| {
            let (word, short) = match kind {
                GemKind::Skill => ("Skill", "sk"),
                GemKind::Spirit => ("Spirit", "sp"),
                GemKind::Support => ("Support", "su"),
            };
            Want { label: format!("Uncut {word} Gem (Level {tier}) or higher, for {name}"), how: How::Expression(format!("uncut {short}.+l {}", at_least(tier))) }
        })
        .collect()
}

/// The rune's name without its strength, which depends on the level.
pub(crate) fn rune_family(name: &str) -> &str {
    ["Lesser ", "Greater ", "Perfect "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name)
}
/// The runes that give an item of the build the lines that its base does not have.
pub(crate) fn rune_families(item: &Item, base: &Base, level: u8) -> Vec<&'static str> {
    let own: HashSet<String> = base.implicit.iter().map(|l| shape(l).0).collect();
    let kind = kind_of(base).to_lowercase();
    let armour = ["Helmet", "Body Armour", "Gloves", "Boots", "Shield", "Focus"].contains(&base.kind.as_str());
    let fits = |r: &Rune, line: &str| r.effects.iter().any(|e| e.items.iter().any(|i| *i == kind || i == if armour { "armour" } else { "weapon" }) && e.stats.iter().any(|s| shape(&s.0).0 == line));
    let mut out = vec![];
    for line in item.mods.iter().take(item.implicits).map(|l| shape(l).0).filter(|l| !own.contains(l)) {
        let Some(r) = ItemData::get().runes.iter().find(|r| r.level <= level && fits(r, &line)) else { continue };
        let family = rune_family(&r.name);
        if !out.contains(&family) {
            out.push(family);
        }
    }
    out
}

/// What the build wants for its next steps, in one text.
pub fn build(t: &Tracker, place: Place) -> SearchText {
    let (build, level): (&Build, u8) = (t.build(), t.level());
    let data = ItemData::get();
    // Flasks would take the room of gear that matters more. Their own pages have a text for each.
    let worn = || build.items.iter().filter(|i| !i.slot.is_empty() && !is_flask(&i.slot));

    // A stat that more slots want comes first among those that matter as much.
    let mut found: Vec<(bool, usize, usize, String)> = vec![];
    let mut place_of: HashMap<String, usize> = HashMap::new();
    for (on, rank, text) in worn().filter(|i| !i.unique).flat_map(stats) {
        let i = *place_of.entry(shape(&text).0).or_insert(found.len());
        match found.get_mut(i) {
            Some(f) => (f.0, f.2) = (f.0 | on, f.2 + 1),
            None => found.push((on, rank, 1, text)),
        }
    }
    found.sort_by_key(|f| (!f.0, f.1, std::cmp::Reverse(f.2)));
    let main = found.iter().take_while(|f| f.0).count();
    let rest = found.split_off(main);

    let mut wants = stat_wants(found.into_iter().map(|f| f.3));
    wants.extend(gems(t));
    let mut left_out = vec![];
    let mut seen = HashSet::new();
    let mut name = |name: &str, base: Option<&Base>, wants: &mut Vec<Want>| {
        if !seen.insert(name.to_owned()) {
        } else if base.is_some_and(|b| b.level > level) {
            left_out.push((name.to_owned(), NOT_YET));
        } else {
            wants.push(Want::line(name.to_owned(), name.to_lowercase()));
        }
    };
    if place == Place::Stash {
        for i in worn().filter(|i| i.unique) {
            name(&i.name, data.base(&i.base), &mut wants);
        }
        let mut have = HashSet::new();
        let families = worn().filter_map(|i| Some(rune_families(i, data.base(&i.base)?, level))).flatten();
        wants.extend(families.filter(|f| have.insert(*f)).map(|f| Want::line(f.into(), f.to_lowercase())));
    }
    for b in worn().filter(|i| !i.unique).filter_map(|i| data.base(&i.base)) {
        name(&b.name, Some(b), &mut wants);
    }
    let mut more = stat_wants(rest.into_iter().map(|f| f.3));
    more.retain(|m| !wants.iter().any(|w| w.label == m.label));
    wants.extend(more);
    write(wants, left_out)
}

/// What to look for in one slot: items of its kind that have one of its stats.
pub fn slot(item: &Item, level: u8) -> SearchText {
    if item.unique {
        return write(vec![Want::line(item.name.clone(), item.name.to_lowercase())], vec![]);
    }
    // What these do comes from their base, and the stats that are looked for are not on them.
    if is_kit(&item.slot) && !item.base.is_empty() {
        return write(vec![Want::line(item.base.clone(), item.base.to_lowercase())], vec![]);
    }
    let kind = Search::like(item).kind;
    let mut out = write(stat_wants(stats(item).into_iter().map(|s| s.2)), vec![]);
    if out.text.is_empty() {
        return out;
    }
    match kind_text(&kind, level).filter(|n| n.chars().count() + 1 + out.text.chars().count() <= LIMIT) {
        Some(names) => out.text = format!("{names} {}", out.text),
        None => out.left_out.push(("The kind of item".into(), "its names do not fit, so other items with these stats light up too")),
    }
    out
}
/// Finds the bases of one kind that a character can wear, by their names.
fn kind_text(kind: &str, level: u8) -> Option<String> {
    let (mine, other): (Vec<&Base>, Vec<&Base>) = ItemData::get().bases.iter().filter(|b| !b.special).partition(|b| kind_of(b) == kind);
    // The data has a base for uniques that is called just "Ring".
    let mut lines: Vec<String> = mine.iter().filter(|b| b.level <= level.max(1) && b.name != kind).map(|b| b.name.to_lowercase()).collect();
    lines.sort_unstable();
    lines.dedup();
    let other: Vec<String> = other.iter().map(|b| b.name.to_lowercase()).collect();
    let texts: Option<Vec<String>> = shortest(&lines, &others(WORDS.ordinary.iter().chain(&other), &[]), 3).into_iter().map(|t| t.0).collect();
    Some(format!("\"{}\"", texts.filter(|t| !t.is_empty())?.join("|")))
}

/// Reads the item data ahead of time, which is most of the work of the first text.
pub fn prepare() {
    LazyLock::force(&WORDS);
}
