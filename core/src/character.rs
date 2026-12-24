//! Works out whose passives, zones and rewards the log is talking about.
//!
//! Those lines carry no name, and party members' level-ups are logged next to your own. So a name counts
//! as yours only when the points that follow it fit its tree, and never when it levels alongside you. A new character
//! that you start right after playing another one is told apart by the first area and its first point.

use crate::data::GameData;
use crate::log::{Event, Log, minutes};
use std::collections::{HashMap, HashSet};

/// Where every new character begins, the Riverbank.
const FIRST_AREA: &str = "G1_1";
/// Nobody is this far in the areas where a new character gets its first level.
const PAST_THE_START: u8 = 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Character {
    pub name: String,
    pub class: String,
    pub level: u8,
    /// When it last levelled.
    pub at: String,
    pub have: HashSet<String>,
    /// Points taken (true) and refunded (false), in order.
    pub points: Vec<(String, String, bool)>,
    pub zones: Vec<String>,
    pub rewards: HashSet<String>,
    /// Passive points from quests.
    pub quest_points: i32,
    /// Weapon set points from quests.
    pub set_points: i32,
}

#[derive(Default, Debug)]
pub struct Characters {
    pub all: Vec<Character>,
    pub current: Option<String>,
    seen: Seen,
}
impl Characters {
    pub fn get(&self, name: &str) -> Option<&Character> {
        self.all.iter().find(|c| c.name == name)
    }
}

/// What was worked out from the events so far, so that a new one does not need all of them again.
#[derive(Default, Debug)]
struct Seen {
    /// How many events this covers, and the last of them.
    events: usize,
    last: Option<Event>,
    /// Everyone who levelled up, in the order of the first time.
    names: Vec<Name>,
    index: HashMap<String, usize>,
    /// Every level-up: whose, the minute, and the level.
    levels: Vec<(usize, f64, u8)>,
    /// The first area of the game was entered, and nobody has levelled up since.
    beginning: bool,
    /// The events since one of your characters last levelled that go to the next one if that is another: before
    /// the first level-up all of them, and after it the points.
    open: Vec<usize>,
}
#[derive(Debug)]
struct Name {
    name: String,
    class: String,
    /// Where the class starts on the tree.
    start: Option<u32>,
    /// The event of the first level-up.
    first: usize,
    /// Places in `Seen::levels`.
    levels: Vec<usize>,
    /// The level-up to 2 right after the first area of the game was entered. A place in `Seen::levels`.
    began: Option<usize>,
    /// The same, once a point next to the start of its class was taken after it. Only your own points are logged, so it is
    /// your new character and not a friend's that you help.
    started: Option<usize>,
    /// Whose trees some of the points fitted by then, without the ones of this character. A friend of the same class would fit those too.
    yours: Vec<usize>,
    /// How many of the logged points fit this name's tree, and that tree. None before the first level-up.
    fit: usize,
    on: Option<HashSet<u32>>,
    wanted: bool,
    own: bool,
}
impl Name {
    fn fit(&mut self, e: &Event, data: &GameData) {
        let Some(start) = self.start else { return };
        match (e, &mut self.on) {
            (Event::Level { name, level, .. }, on) if *name == self.name => {
                if on.is_none() || *level <= 2 {
                    *on = Some(HashSet::new());
                }
            }
            (Event::Take { key, .. }, Some(on)) => {
                let Some(id) = data.by_key(key) else { return };
                if data.links(start).contains(&id) || (!on.is_empty() && data.links(id).iter().any(|i| on.contains(i))) {
                    on.insert(id);
                    self.fit += 1;
                }
            }
            (Event::Drop { key, .. }, Some(on)) => {
                data.by_key(key).map(|id| on.remove(&id));
            }
            _ => {}
        }
    }
}
impl Seen {
    /// Counts new events, up to `end`. Returns whether they can change who is who.
    fn count(&mut self, events: &[Event], end: usize, data: &GameData) -> bool {
        let mut news = false;
        let mut moved = HashSet::new();
        for (i, e) in events.iter().enumerate().take(end).skip(self.events) {
            match e {
                Event::Level { at, name, class, level } => {
                    let start = data.class(class).map(|c| c.start);
                    let x = *self.index.entry(name.clone()).or_insert_with(|| {
                        self.names.push(Name { name: name.clone(), class: class.clone(), start, first: i, levels: vec![], began: None, started: None, yours: vec![], fit: 0, on: None, wanted: false, own: false });
                        self.names.len() - 1
                    });
                    // The next point can be of whoever levels up now.
                    self.names.iter_mut().for_each(|n| n.began = None);
                    let n = &mut self.names[x];
                    n.levels.push(self.levels.len());
                    if *level == 2 && self.beginning {
                        n.began = Some(self.levels.len());
                    }
                    self.beginning = false;
                    self.levels.push((x, minutes(at), *level));
                    if n.class != *class {
                        n.class.clone_from(class);
                    }
                    if n.start != start {
                        // A new character with an old name. The last class counts for all of it.
                        n.start = start;
                        moved.insert(x);
                    }
                    n.fit(e, data);
                }
                Event::Take { .. } | Event::Drop { .. } => {
                    let began = self.names.iter().position(|n| n.began.is_some());
                    let yours = began.map(|_| (0..self.names.len()).filter(|x| self.names[*x].fit > 0).collect());
                    let before = began.map(|x| self.names[x].fit);
                    self.names.iter_mut().for_each(|n| n.fit(e, data));
                    if let (Some(x), Some(yours)) = (began, yours) {
                        let n = &mut self.names[x];
                        if Some(n.fit) > before {
                            (n.started, n.yours) = (n.began.take(), yours);
                        }
                    }
                }
                Event::Area { id, .. } => {
                    self.beginning |= id == FIRST_AREA;
                    continue;
                }
                _ => continue,
            }
            news = true;
        }
        for x in moved {
            let n = &mut self.names[x];
            (n.fit, n.on) = (0, None);
            events[..end].iter().for_each(|e| n.fit(e, data));
        }
        news
    }
    /// Decides again which names are yours. Returns whether that changes anything for the events that were counted before.
    fn choose(&mut self) -> bool {
        let mut order: Vec<usize> = (0..self.names.len()).collect();
        order.sort_by_key(|x| {
            let n = &self.names[*x];
            std::cmp::Reverse((n.fit, n.started.is_some(), n.wanted, n.levels.len()))
        });
        let mut own: Vec<usize> = vec![];
        for x in order {
            if !own.iter().any(|o| self.in_party(*o, x)) {
                own.push(x);
            }
        }
        let mut changed = false;
        for (x, n) in self.names.iter_mut().enumerate() {
            let now = own.contains(&x);
            changed |= n.own != now && n.first < self.events;
            n.own = now;
        }
        changed
    }
    /// The level-up from which `x` can say something about `y`, when `y` is your new character and `x` was well past the start by then.
    /// When both are new, two players can have begun together. None when `x` is yours too, because points fitted its tree before.
    fn since(&self, x: usize, y: usize) -> Option<usize> {
        let Some(start) = self.names[y].started else { return Some(0) };
        let before = self.names[x].levels.iter().rev().find(|l| **l < start);
        if before.is_none_or(|l| self.levels[*l].2 < PAST_THE_START) {
            return Some(0);
        }
        (!self.names[y].yours.contains(&x)).then_some(start)
    }
    /// Two names that keep levelling in turn within the hour are two players, not two characters of one player.
    fn in_party(&self, x: usize, y: usize) -> bool {
        let (Some(x_on_y), Some(y_on_x)) = (self.since(x, y), self.since(y, x)) else { return false };
        // What came before a new character says nothing about who plays next to it.
        let from = x_on_y.max(y_on_x);
        let [a, b] = [x, y].map(|n| {
            let all = &self.names[n].levels;
            &all[all.partition_point(|l| *l < from)..]
        });
        let (mut i, mut j, mut turns, mut prev): (usize, usize, usize, Option<(usize, f64)>) = (0, 0, 0, None);
        while turns < 3 && (i < a.len() || j < b.len()) {
            let first = j == b.len() || (i < a.len() && a[i] < b[j]);
            let e = self.levels[if first { a[i] } else { b[j] }];
            if first {
                i += 1
            } else {
                j += 1
            }
            if prev.is_some_and(|p| p.0 != e.0 && e.1 - p.1 < 60.0) {
                turns += 1;
            }
            prev = Some((e.0, e.1));
        }
        let near = |i: usize| self.levels[i.saturating_sub(3).max(from)..(i + 4).min(self.levels.len())].iter().filter(|q| q.0 == x && (q.1 - self.levels[i].1).abs() < 60.0).count();
        turns >= 3 || (b.len() < 3 && b.iter().any(|i| near(*i) > 1))
    }
}

fn reward_kind(text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    if t.contains("ascendancy") {
        return None;
    }
    [("weapon set passive skill point", "pts"), ("spirit", "spirit"), ("cold res", "cold"), ("fire res", "fire"), ("lightning res", "light"), ("mana", "mana"), ("life", "life")]
        .iter()
        .find(|(k, _)| t.contains(k))
        .map(|(_, v)| *v)
}
/// How many points of a kind a reward gives, such as `passive skill point`.
fn points(text: &str, kind: &str) -> i32 {
    let (n, rest) = text.split_once(' ').unwrap_or_default();
    if !rest.to_lowercase().starts_with(kind) {
        return 0;
    }
    n.parse().unwrap_or(if n.eq_ignore_ascii_case("a") || n.eq_ignore_ascii_case("an") { 1 } else { 0 })
}

/// Works it out from the start. `wanted` says which classes the chosen build is for, and only breaks ties.
pub fn derive(log: &Log, data: &GameData, wanted: impl Fn(&str) -> bool) -> Characters {
    let mut c = Characters::default();
    c.update(log, data, wanted);
    c
}

impl Characters {
    /// Reads all events again the next time, because older ones have changed.
    pub fn start_over(&mut self) {
        self.seen = Seen::default();
    }
    /// The same as `derive`, but only looks at the events that are new since the last time, unless they change whose the older ones are.
    pub fn update(&mut self, log: &Log, data: &GameData, wanted: impl Fn(&str) -> bool) {
        // The last one can still be taken back when nobody seems to play. It says nothing about the characters.
        let end = log.events.len() - usize::from(matches!(log.events.last(), Some(Event::Away { .. })));
        if self.seen.events > end || self.seen.events.checked_sub(1).map(|i| &log.events[i]) != self.seen.last.as_ref() {
            self.start_over();
        }
        let s = &mut self.seen;
        let mut news = s.count(&log.events, end, data);
        let mut asked: HashMap<&str, bool> = HashMap::new();
        for n in &mut s.names {
            let now = *asked.entry(&n.class).or_insert_with(|| wanted(&n.class));
            news |= n.wanted != now;
            n.wanted = now;
        }
        if (news && s.choose()) || s.events == 0 {
            (s.events, self.current) = (0, None);
            s.open.clear();
            self.all.clear();
        }
        for i in s.events..end {
            self.apply(&log.events, i, data);
        }
        self.seen.events = end;
        self.seen.last = end.checked_sub(1).map(|i| log.events[i].clone());
    }
    fn slot(&mut self, name: &str) -> &mut Character {
        let i = self.all.iter().position(|c| c.name == name).unwrap_or_else(|| {
            self.all.push(Character { name: name.to_owned(), level: 1, ..Default::default() });
            self.all.len() - 1
        });
        &mut self.all[i]
    }
    fn apply(&mut self, events: &[Event], i: usize, data: &GameData) {
        let e = &events[i];
        let Event::Level { at, name, class, level } = e else {
            let points = matches!(e, Event::Take { .. } | Event::Drop { .. });
            if self.current.is_none() || points {
                self.seen.open.push(i);
            }
            if let Some(who) = self.current.take() {
                self.slot(&who).add(e, data);
                self.current = Some(who);
            }
            return;
        };
        if !self.seen.index.get(name).is_some_and(|x| self.seen.names[*x].own) {
            return;
        }
        let open = std::mem::take(&mut self.seen.open);
        match self.current.take() {
            None => open.iter().for_each(|i| self.slot(name).add(&events[*i], data)),
            Some(who) if who != *name => {
                // Between two of your characters: follow the tree.
                self.slot(&who).undo(open.len());
                for i in open {
                    let c = self.slot(&who);
                    let to = if c.can(&events[i], data) { c } else { self.slot(name) };
                    to.add(&events[i], data);
                }
            }
            _ => {}
        }
        let c = self.slot(name);
        if *level <= 2 {
            *c = Character { name: name.clone(), ..Default::default() }; // a new character with an old name
        }
        (c.class, c.level, c.at) = (class.clone(), *level, at.clone());
        self.current = Some(name.clone());
    }
}
impl Character {
    /// Whether this point fits the tree so far.
    fn can(&self, e: &Event, data: &GameData) -> bool {
        match e {
            Event::Drop { key, .. } => self.have.contains(key),
            Event::Take { key, .. } => self.have.is_empty() || data.by_key(key).is_none_or(|i| data.links(i).iter().any(|i| data.node(*i).is_some_and(|n| self.have.contains(&n.key)))),
            _ => true,
        }
    }
    /// Takes back the last points.
    fn undo(&mut self, n: usize) {
        self.points.truncate(self.points.len() - n);
        self.have.clear();
        for (_, key, on) in &self.points {
            if *on {
                self.have.insert(key.clone());
            } else {
                self.have.remove(key);
            }
        }
    }
    fn add(&mut self, e: &Event, data: &GameData) {
        match e {
            Event::Area { id, .. } => self.zones.push(id.clone()),
            Event::Take { at, key } => {
                self.have.insert(key.clone());
                self.points.push((at.clone(), key.clone(), true));
            }
            Event::Drop { at, key } => {
                self.have.remove(key);
                self.points.push((at.clone(), key.clone(), false));
            }
            Event::Gain { text, .. } => {
                self.quest_points += points(text, "passive skill point");
                let set = points(text, "weapon set passive skill point");
                self.set_points += set;
                if set == 1 {
                    // Every book gives two. The one reward of a single point can come from any map.
                    self.rewards.extend(data.rewards.iter().filter(|w| w.kind == "boon").map(|w| w.id.clone()));
                } else if let Some(kind) = reward_kind(text) {
                    // Tick the reward of that kind from the latest zone visited.
                    let hit = self.zones.iter().rev().find_map(|z| data.rewards.iter().find(|w| w.area == *z && w.kind == kind && !self.rewards.contains(&w.id)));
                    if let Some(w) = hit {
                        self.rewards.insert(w.id.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

/// Every allocated node must connect to the class start. Returns the nodes an incomplete log left out,
/// found by the shortest links, preferring the ones on the build's route.
pub fn fill(have: &HashSet<u32>, start: u32, data: &GameData, on_route: impl Fn(u32) -> bool) -> HashSet<u32> {
    let mut out = HashSet::new();
    let (mut done, mut order) = (HashSet::from([start]), vec![start]);
    fn grow(mut i: usize, have: &HashSet<u32>, out: &HashSet<u32>, done: &mut HashSet<u32>, order: &mut Vec<u32>, data: &GameData) {
        while i < order.len() {
            for &j in data.links(order[i]) {
                if (have.contains(&j) || out.contains(&j)) && done.insert(j) {
                    order.push(j);
                }
            }
            i += 1;
        }
    }
    grow(0, have, &out, &mut done, &mut order, data);
    while have.iter().any(|i| !done.contains(i) && !data.links(*i).is_empty()) {
        // Costs are 2 or 3, so a bucket per distance is enough.
        let mut dist: HashMap<u32, usize> = order.iter().map(|i| (*i, 0)).collect();
        let mut from: HashMap<u32, u32> = HashMap::new();
        let (mut buckets, mut d, mut hit) = (vec![order.clone()], 0, None);
        'search: while d < buckets.len() {
            let mut n = 0;
            while n < buckets[d].len() {
                let i = buckets[d][n];
                n += 1;
                if dist[&i] != d {
                    continue;
                }
                if d > 0 && have.contains(&i) && !done.contains(&i) {
                    hit = Some(i);
                    break 'search;
                }
                for &j in data.links(i) {
                    let x = d + if on_route(j) { 2 } else { 3 };
                    if dist.get(&j).is_none_or(|old| x < *old) {
                        dist.insert(j, x);
                        from.insert(j, i);
                        if buckets.len() <= x {
                            buckets.resize(x + 1, vec![]);
                        }
                        buckets[x].push(j);
                    }
                }
            }
            d += 1;
        }
        let Some(hit) = hit else { break };
        let (first, mut at) = (order.len(), Some(hit));
        while let Some(i) = at.filter(|i| !done.contains(i)) {
            if !have.contains(&i) {
                out.insert(i);
            }
            done.insert(i);
            order.push(i);
            at = from.get(&i).copied();
        }
        grow(first, have, &out, &mut done, &mut order, data);
    }
    out
}
