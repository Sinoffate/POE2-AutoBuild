//! Which jewel goes in which socket of the passive tree, from which level, and where that socket is.
//!
//! What the build's author has in a socket comes first. A build can also leave a socket empty, and then the app names the stats
//! that the build's own passives raise most often, and says that this is a suggestion.

use crate::build::{Build, Set};
use crate::data::{GameData, NodeKind};
use crate::items::{Base, ItemData, Modifier, Origin};
use crate::market::{base_in, shape};
use crate::pob::Item;
use crate::tracker::{Section, Step, Tracker, day};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// The area level from which jewels drop, from the pages of Ruby, Emerald, Sapphire, Diamond and the Time-Lost ones on poe2db.tw,
/// read on December 25, 2026.
pub const DROP_FROM: u8 = 20;
/// How many levels ahead a jewel is worth looking out for.
const AHEAD: u8 = 10;
/// The bases that drop often enough to look for.
const COMMON: [&str; 3] = ["Ruby", "Emerald", "Sapphire"];
/// A rare jewel has at most two prefixes and two suffixes.
const EACH: usize = 2;

/// Where the wish for a socket comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    /// The build has this jewel in this socket.
    Build,
    /// The build has nothing there, so this goes by its passives.
    Nothing,
    /// The build was added before the app read jewels, so this goes by its passives.
    Unread,
}

/// A jewel socket on the route of the followed build.
#[derive(Clone, Debug)]
pub struct Socket<'a> {
    pub node: u32,
    pub set: Set,
    /// The level at which the route takes it.
    pub level: u8,
    /// Whether the character, or the plan at this level, has the socket.
    pub taken: bool,
    /// What to put in it. None when there is nothing to go by.
    pub wish: Option<&'a Item>,
    pub says: Says,
    /// The jewel in it when the character was saved.
    pub mine: Option<&'a Item>,
    /// Whether there is a jewel in it, by the save or because the player ticked it.
    pub filled: bool,
}

/// How a filled socket is remembered when it is ticked by hand.
pub fn key(node: u32) -> String {
    format!("j:{node}")
}
/// What a jewel is called: a unique by its name, and any other by its base.
pub fn name(jewel: &Item) -> &str {
    if jewel.unique { &jewel.name } else { base(jewel).map_or(if jewel.base.is_empty() { "Jewel" } else { &jewel.base }, |b| &b.name) }
}
fn base(jewel: &Item) -> Option<&'static Base> {
    ItemData::get().base(&jewel.base).or_else(|| base_in(&jewel.name)).filter(|b| b.kind == "Jewel")
}
/// `name` with its article. A unique has none.
fn a(jewel: &Item) -> String {
    let n = name(jewel);
    match n.chars().next() {
        _ if jewel.unique => n.to_owned(),
        Some('A' | 'E' | 'I' | 'O' | 'U') => format!("an {n}"),
        _ => format!("a {n}"),
    }
}
/// Whether it changes the passives around its socket, so that it only works in that one.
pub fn by_place(jewel: &Item) -> bool {
    base(jewel).is_some_and(|b| ["Radius", "Timeless"].contains(&b.sub_kind.as_str()))
}
/// How many of the wished stats a jewel has, whatever their numbers.
pub fn matching(wish: &Item, mine: &Item) -> usize {
    let has: HashSet<String> = mine.mods.iter().map(|m| shape(m).0).collect();
    wish.mods.iter().filter(|m| has.contains(&shape(m).0)).count()
}

/// The jewel whose stats these passives raise most often. None when they raise nothing that a jewel can have.
fn suggest<'a>(nodes: impl Iterator<Item = &'a u32>, data: &GameData) -> Option<Item> {
    let mut raised: HashMap<String, usize> = HashMap::new();
    for line in nodes.filter_map(|i| data.node(*i)).flat_map(|n| &n.stats).flat_map(|s| s.lines()) {
        *raised.entry(shape(line).0).or_default() += 1;
    }
    let items = ItemData::get();
    // One passive alone is no direction. A modifier with two lines is rare, and only half of it could be wanted.
    let often = |m: &Modifier| if let [s] = &m.stats[..] { raised.get(&shape(&s.0).0).copied().filter(|n| *n > 1) } else { None };
    let mods: Vec<(usize, &Modifier)> = items.mods.iter().filter(|m| m.origin == Origin::Jewel).filter_map(|m| Some((often(m)?, m))).collect();
    let mut best: Option<(usize, Item)> = None;
    for base in items.bases.iter().filter(|b| COMMON.contains(&b.name.as_str())) {
        let mut fit: Vec<_> = mods.iter().filter(|(_, m)| m.fits(base)).collect();
        fit.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| x.1.id.cmp(&y.1.id)));
        let mut picked: Vec<&(usize, &Modifier)> = vec![];
        for x in fit {
            let side = picked.iter().filter(|p| p.1.suffix == x.1.suffix).count();
            if side < EACH && picked.iter().all(|p| p.1.group != x.1.group) {
                picked.push(x);
            }
        }
        let worth = picked.iter().map(|p| p.0).sum();
        if worth > best.as_ref().map_or(0, |b| b.0) {
            let mods = picked.iter().map(|p| p.1.stats[0].0.clone()).collect();
            best = Some((worth, Item { slot: "Jewel".into(), name: base.name.clone(), base: base.name.clone(), mods, ..Default::default() }));
        }
    }
    best.map(|b| b.1)
}

/// The jewel that a hand-written guide asks for: the base that can have most of its stats, and those as the game writes them.
fn written(advice: &Item) -> Option<Item> {
    let (items, stats) = (ItemData::get(), &advice.search.as_ref()?.stats);
    let on = |b: &Base| {
        let line = |s: &String| {
            let want = shape(s).0;
            items.mods.iter().filter(|m| m.origin == Origin::Jewel && m.fits(b)).flat_map(|m| &m.stats).find(|x| shape(&x.0).0 == want).map(|x| x.0.clone())
        };
        stats.iter().filter_map(line).collect::<Vec<_>>()
    };
    // Of two that can have as many, the first one stays.
    let best = COMMON.iter().rev().filter_map(|n| items.base(n)).map(|b| (on(b), b)).max_by_key(|b| b.0.len())?;
    (!best.0.is_empty()).then(|| Item { slot: "Jewel".into(), name: best.1.name.clone(), base: best.1.name.clone(), mods: best.0, why: advice.why.clone(), ..Default::default() })
}

impl Build {
    /// The advice on jewels of a guide that someone wrote by hand, which only the sample has.
    fn advice(&self) -> Option<&Item> {
        self.guide.as_ref()?;
        self.items.iter().find(|i| i.slot == "Jewels")
    }
    /// What to look for in a socket that the build leaves empty. Worked out once, when it is first needed.
    fn suggested(&self, data: &GameData) -> Option<&Item> {
        self.suggested.get_or_init(|| self.advice().and_then(written).or_else(|| suggest(self.route.keys(), data))).as_ref()
    }
    /// What goes in a socket, and who says so.
    fn wish(&self, node: u32, data: &GameData) -> (Option<&Item>, Says) {
        match self.jewels.as_ref().map(|j| j.get(&node)) {
            Some(Some(j)) => (Some(j), Says::Build),
            Some(None) => (self.suggested(data), Says::Nothing),
            None if self.advice().is_some() => (self.suggested(data), Says::Build),
            None => (self.suggested(data), Says::Unread),
        }
    }
}

impl Tracker {
    /// The jewel sockets of the followed build, in the order to take them.
    pub fn sockets(&self) -> Vec<Socket<'_>> {
        let b = self.build();
        let mut all: Vec<_> = b.route.iter().filter(|(i, _)| self.data.node(**i).is_some_and(|n| n.kind == NodeKind::Jewel)).map(|(i, r)| self.socket(*i, r.0, r.1)).collect();
        all.sort_by_key(|s| (s.level, s.node));
        all
    }
    fn socket(&self, node: u32, set: Set, level: u8) -> Socket<'_> {
        let (wish, says) = self.build().wish(node, self.data);
        let mine = self.saved_jewels().and_then(|j| j.get(&node));
        // A tick is about the socket as it is now, so one that was given back and taken again keeps it. The jewel stays in it too.
        let filled = self.ticked(&key(node)).unwrap_or(mine.is_some());
        Socket { node, set, level, taken: self.got(node), wish, says, mine, filled }
    }
    /// The socket at a node, when the followed build has one there.
    pub fn socket_at(&self, node: u32) -> Option<Socket<'_>> {
        let r = self.build().route.get(&node)?;
        self.data.node(node).filter(|n| n.kind == NodeKind::Jewel)?;
        Some(self.socket(node, r.0, r.1))
    }
    /// The jewels in the character's newest save. None when nobody knows, as for a save that an earlier version read.
    fn saved_jewels(&self) -> Option<&BTreeMap<u32, Item>> {
        self.save()?.jewels.as_ref()
    }
    /// Where a socket is, as seen from the closest notable or keystone, one of the build if there is one near.
    pub fn socket_place(&self, node: u32) -> String {
        const FAR: usize = 8;
        let (mut seen, mut queue) = (HashSet::from([node]), VecDeque::from([(node, 0)]));
        let mut other = None;
        while let Some((i, d)) = queue.pop_front() {
            let Some(n) = self.data.node(i) else { continue };
            if matches!(n.kind, NodeKind::Notable | NodeKind::Key) {
                let found = (d, n.name.as_str());
                if self.build().route.contains_key(&i) {
                    other = Some(found);
                    break;
                }
                other = other.or(Some(found));
            }
            if d < FAR {
                queue.extend(self.data.links(i).iter().filter(|j| seen.insert(**j)).map(|j| (*j, d + 1)));
            }
        }
        match other {
            Some((1, name)) => format!("Right next to {name}"),
            Some((d, name)) => format!("{d} nodes from {name}"),
            None => String::new(),
        }
    }

    /// The step for a socket that waits for a jewel, and else the one for the next socket when it is not far.
    pub(crate) fn jewel_steps(&self, level: u8) -> (Option<Step>, Option<Step>) {
        if level < DROP_FROM - 1 || !self.own() {
            return (None, None);
        }
        let all = self.sockets();
        let mut empty = all.iter().filter(|s| s.taken && !s.filled && s.wish.is_some());
        if let Some(s) = empty.next() {
            let known = self.save().filter(|p| p.jewels.is_some() && p.have.contains(&s.node));
            let left = empty.count();
            let mut note = vec![];
            note.extend(known.map(|p| format!("It was empty in your Path of Building save from {}.", day(&p.at))));
            if left > 0 {
                note.push(format!("{left} more {} empty.", if left == 1 { "socket is" } else { "sockets are" }));
            }
            return (Some(self.jewel_step(s, |w| format!("Put {w} in your jewel socket"), &note, Some(key(s.node)))), None);
        }
        let next = all.iter().find(|s| !s.taken && !s.filled && s.wish.is_some() && (s.level <= level.saturating_add(AHEAD) || self.next_path.contains(&s.node)));
        (None, next.map(|s| self.jewel_step(s, |w| format!("Keep {w} for a jewel socket"), &[format!("The socket is planned for level {}.", s.level)], None)))
    }
    fn jewel_step(&self, s: &Socket, title: impl Fn(&str) -> String, note: &[String], tick: Option<String>) -> Step {
        let wish = s.wish.expect("only sockets with a wish get a step");
        let place = self.socket_place(s.node);
        let from = match s.says {
            Says::Build => "",
            Says::Nothing => "Your build names no jewel here, so these stats are a suggestion from its passives.",
            Says::Unread => "These stats are a suggestion from your build's passives. Add the build again to see its own jewels.",
        };
        let special = wish.unique || by_place(wish);
        let own = by_place(wish).then_some("It changes the passives around this socket, so it goes in no other.");
        let until = (special && tick.is_some()).then_some("Until you have it, any jewel with stats you use helps.");
        let note = note.iter().map(String::as_str).chain(own).chain(until).chain([from]).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        let ends = |l: &str| if l.is_empty() { String::new() } else { format!("{}. ", l.trim_end_matches('.')) };
        let detail = format!("{}{}{note}", ends(&wish.mods.join(", ")), ends(&place));
        Step { title: title(&a(wish)), detail: detail.trim_end().to_owned(), stats: wish.mods.clone(), place, note, node: Some(s.node), tick, go: Some(Section::Jewels), special, ..Default::default() }
    }
}
