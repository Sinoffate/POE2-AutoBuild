//! One search over everything the app knows by name: gems, passives, uniques, zones, builds and the app's own pages.
//!
//! The list is made when the search is opened and can be dropped with it. Nothing leaves the computer.

use crate::bosses::Bosses;
use crate::build::Build;
use crate::data::{GemKind, NodeKind, act_of, family};
use crate::tips;
use crate::tracker::Tracker;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Where a result leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// A page of the app, by its name.
    Page(&'static str),
    Node(u32),
    Ascendancy(u32),
    /// For a support with several versions, the highest one.
    Gem(String),
    Unique {
        name: String,
        base: String,
    },
    /// By the game's own id.
    Zone(String),
    Build(String),
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    /// What it is, such as `Support gem`.
    pub kind: String,
    pub goal: Goal,
    /// Whether the followed build uses it. The app's pages and the player's own builds count too.
    pub mine: bool,
    /// How many places on the passive tree have this name. 1 for everything else.
    pub places: usize,
    /// The name as it is compared, and other words that mean this.
    words: String,
    also: String,
}

#[derive(Deserialize)]
struct Zone {
    id: &'static str,
    zone: &'static str,
    level: u8,
}
/// The zones of the campaign. The maps of the acts are in the data too, but nobody is ever in one.
fn zones() -> Vec<Zone> {
    let mut all: Vec<Zone> = serde_json::from_str(include_str!("../data/areas.json")).expect("areas");
    all.retain(|z| act_of(z.id).is_some() && !z.id.ends_with("WorldMap"));
    all
}
/// The level of the monsters in a zone of the campaign.
pub fn zone_level(id: &str) -> Option<u8> {
    zones().into_iter().find(|z| z.id == id).map(|z| z.level)
}

pub struct Index(Vec<Entry>);

/// How well a text fits a name. The best one is first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// Each typed word begins one of the name's.
    Words,
    /// Some are inside a word, or among the other words for it.
    Inside,
    Mistyped,
}

/// No text that is worth searching for is longer.
const LONGEST: usize = 80;

/// Lower case, without accents and apostrophes, and with a space for every other mark.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '\'' | '’' | '‘' | '`' => {}
            'à'..='å' => out.push('a'),
            'è'..='ë' => out.push('e'),
            'ì'..='ï' => out.push('i'),
            'ò'..='ö' | 'ø' => out.push('o'),
            'ù'..='ü' => out.push('u'),
            c if c.is_alphanumeric() => out.push(c),
            _ if !out.is_empty() && !out.ends_with(' ') => out.push(' '),
            _ => {}
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Whether a typed word begins `word` when a few mistakes are allowed: a letter too many, too few or wrong, or two swapped.
fn nearly(typed: &[char], word: &str) -> bool {
    let most = match typed.len() {
        ..4 => return false,
        4..8 => 1,
        _ => 2,
    };
    // Row by row: how many mistakes turn the first letters of what was typed into the first letters of the word.
    let word: Vec<char> = word.chars().take(typed.len() + most).collect();
    if word.len() + most < typed.len() {
        return false;
    }
    let mut before = vec![];
    let mut last: Vec<usize> = (0..=word.len()).collect();
    for (i, t) in typed.iter().enumerate() {
        let mut now = vec![i + 1];
        for (j, w) in word.iter().enumerate() {
            let mut n = (last[j] + usize::from(t != w)).min(last[j + 1] + 1).min(now[j] + 1);
            if i > 0 && j > 0 && typed[i - 1] == *w && word[j - 1] == *t {
                let two: &Vec<usize> = &before;
                n = n.min(two[j - 1] + 1);
            }
            now.push(n);
        }
        if now.iter().all(|n| *n > most) {
            return false;
        }
        before = std::mem::replace(&mut last, now);
    }
    last.iter().any(|n| *n <= most)
}

impl Entry {
    fn new(name: &str, kind: impl Into<String>, goal: Goal, mine: bool) -> Self {
        Entry { name: name.to_owned(), kind: kind.into(), goal, mine, places: 1, words: plain(name), also: String::new() }
    }
    fn also(mut self, words: &str) -> Self {
        self.also = plain(words);
        self
    }
    fn fit(&self, typed: &[(&str, Vec<char>)], together: &str) -> Option<Fit> {
        let begins = |text: &str, w: &str| text.split(' ').any(|x| x.starts_with(w));
        if typed.iter().all(|(w, _)| begins(&self.words, w)) {
            return Some(Fit::Words);
        }
        let inside = |w: &str| begins(&self.words, w) || begins(&self.also, w) || w.len() > 2 && self.words.contains(w);
        // A space can be missing, or be one too many.
        if typed.iter().all(|(w, _)| inside(w)) || together.len() > 3 && self.words.replace(' ', "").starts_with(together) {
            return Some(Fit::Inside);
        }
        typed.iter().all(|(w, letters)| inside(w) || self.words.split(' ').any(|x| nearly(letters, x))).then_some(Fit::Mistyped)
    }
}

impl Index {
    /// Everything that can be found. `pages` are the app's own, each with other words for what is on it.
    pub fn new(t: &Tracker, pages: &[(&'static str, &'static str)], popular: &[Build]) -> Self {
        let mut all: Vec<Entry> = pages.iter().map(|(name, also)| Entry::new(name, "Page", Goal::Page(name), true).also(also)).collect();
        let own: HashSet<&str> = t.builds().map(|b| b.id.as_str()).collect();
        let build = |b: &Build, mine| Entry::new(&b.name, "Build", Goal::Build(b.id.clone()), mine).also(&format!("{} {} {}", b.class, b.title(), b.author().unwrap_or_default()));
        all.extend(t.builds().map(|b| build(b, true)));
        all.extend(popular.iter().filter(|b| !own.contains(b.id.as_str())).map(|b| build(b, false)));
        gems(t, &mut all);
        passives(t, &mut all);
        let worn: HashSet<&str> = t.build().items.iter().filter(|i| i.unique).map(|i| i.name.as_str()).collect();
        all.extend(tips::uniques().map(|(name, base)| Entry::new(&name, format!("Unique {base}"), Goal::Unique { name: name.clone(), base: base.clone() }, worn.contains(name.as_str())).also(&base)));
        campaign(&mut all);
        Index(all)
    }

    /// What a text can mean: names with every typed word first, then near misses. In each of them, what the build uses comes first.
    pub fn find(&self, text: &str, most: usize) -> Vec<&Entry> {
        let text = plain(&text.chars().take(LONGEST).collect::<String>());
        if text.is_empty() {
            return vec![];
        }
        let typed: Vec<(&str, Vec<char>)> = text.split(' ').map(|w| (w, w.chars().collect())).collect();
        let together = text.replace(' ', "");
        let mut found: Vec<_> = self.0.iter().filter_map(|e| Some(((e.fit(&typed, &together)?, !e.mine, !e.words.starts_with(&text), e.words.len(), &e.words, &e.kind), e))).collect();
        found.sort_by_key(|f| f.0);
        found.into_iter().take(most).map(|f| f.1).collect()
    }
}

fn gems(t: &Tracker, all: &mut Vec<Entry>) {
    let used: HashSet<&str> = t.build().gems.iter().flat_map(|r| [true, false].into_iter().flat_map(|boss| r.supports(boss)).chain([&r.skill])).map(|g| family(g)).collect();
    // Versions of a support are one entry.
    let mut supports: HashMap<&str, Vec<&str>> = HashMap::new();
    for g in t.data.gems() {
        let kind = match g.kind {
            GemKind::Support => {
                supports.entry(family(&g.name)).or_default().push(&g.name);
                continue;
            }
            // Without an uncut gem, an item, a passive or a monster has it.
            _ if g.tier == 0 => "Skill, not a gem",
            GemKind::Skill => "Skill gem",
            GemKind::Spirit => "Spirit gem",
        };
        // The game fills in a monster's name.
        let name = g.name.trim_end_matches(": {0}");
        all.push(Entry::new(name, kind, Goal::Gem(g.name.clone()), used.contains(g.name.as_str())));
    }
    for (name, versions) in supports {
        let highest = versions.iter().max_by_key(|v| crate::data::rank(v)).expect("one at least");
        all.push(Entry::new(name, "Support gem", Goal::Gem((*highest).to_owned()), used.contains(name)).also(&versions.join(" ")));
    }
}

fn passives(t: &Tracker, all: &mut Vec<Entry>) {
    // Many small ones share a name. The next one to take stands for all of them.
    let mut by_name: BTreeMap<&str, Vec<&crate::data::Node>> = BTreeMap::new();
    for n in t.data.nodes.iter().filter(|n| n.kind != NodeKind::Start) {
        by_name.entry(&n.name).or_default().push(n);
    }
    let route = &t.build().route;
    for (name, nodes) in by_name {
        let n = nodes.iter().min_by_key(|n| route.get(&n.id).map_or((2, 0, n.id), |r| (u8::from(t.got(n.id)), r.1, n.id))).expect("one at least");
        let kind = match n.kind {
            NodeKind::Notable => "Notable passive",
            NodeKind::Key => "Keystone",
            NodeKind::Jewel => "Jewel socket",
            _ => "Passive",
        };
        all.push(Entry { places: nodes.len(), ..Entry::new(name, kind, Goal::Node(n.id), route.contains_key(&n.id)) });
    }
    let taken = &t.build().ascendancy_nodes;
    let listed = t.data.ascendancy_nodes().filter(|a| !a.is_start() && (a.is_notable() || taken.contains(&a.id)));
    all.extend(listed.map(|a| Entry::new(&a.name, format!("{} passive", a.ascendancy), Goal::Ascendancy(a.id), taken.contains(&a.id)).also(&a.ascendancy)));
}

fn campaign(all: &mut Vec<Entry>) {
    // Some zones have two parts with the same name. The one with a boss is the more useful one.
    let bosses = Bosses::get();
    let all_zones = zones();
    let mut by_name: BTreeMap<(u8, &str), Vec<&str>> = BTreeMap::new();
    for z in &all_zones {
        by_name.entry((act_of(z.id).unwrap_or_default(), z.zone)).or_default().push(z.id);
    }
    for ((act, name), mut ids) in by_name {
        ids.sort_unstable_by_key(|id| (bosses.of(id).is_none(), *id));
        let boss = bosses.of(ids[0]).map_or("", |b| &b.name);
        all.push(Entry::new(name, format!("Zone in Act {act}"), Goal::Zone(ids[0].to_owned()), false).also(boss));
    }
}
