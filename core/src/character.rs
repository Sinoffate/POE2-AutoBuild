//! Works out whose passives, zones and rewards the log is talking about.
//!
//! Those lines carry no name, and party members' level-ups are logged next to your own. So a name counts
//! as yours only when the points that follow it fit its tree, and never when it levels alongside you.

use crate::data::GameData;
use crate::log::{Event, Log, minutes};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default)]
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
}
impl Characters {
    pub fn get(&self, name: &str) -> Option<&Character> {
        self.all.iter().find(|c| c.name == name)
    }
}

struct LevelUp<'a> {
    name: &'a str,
    min: f64,
}

/// Two names that keep levelling in turn within the hour are two players, not two characters of one player.
fn in_party(levels: &[LevelUp], count: &HashMap<&str, usize>, x: &str, y: &str) -> bool {
    let (mut turns, mut prev): (usize, Option<&LevelUp>) = (0, None);
    for e in levels.iter().filter(|e| e.name == x || e.name == y) {
        if prev.is_some_and(|p| p.name != e.name && e.min - p.min < 60.0) {
            turns += 1;
        }
        prev = Some(e);
    }
    turns >= 3 || (count[y] < 3 && levels.iter().enumerate().any(|(i, e)| e.name == y && levels[i.saturating_sub(3)..(i + 4).min(levels.len())].iter().filter(|q| q.name == x && (q.min - e.min).abs() < 60.0).count() > 1))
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

/// `wanted` says which classes the chosen build is for, and only breaks ties.
pub fn derive(log: &Log, data: &GameData, wanted: impl Fn(&str) -> bool) -> Characters {
    let neighbours = |k: &str| data.by_key(k).map(|i| data.links(i));
    let key_of = |i: &u32| data.node(*i).map_or("", |n| n.key.as_str());
    let mut names: Vec<&str> = vec![];
    let (mut count, mut class): (HashMap<&str, usize>, HashMap<&str, &str>) = Default::default();
    let mut levels = vec![];
    for e in &log.events {
        if let Event::Level { at, name, class: c, .. } = e {
            *count.entry(name).or_insert_with(|| {
                names.push(name);
                0
            }) += 1;
            class.insert(name, c);
            levels.push(LevelUp { name, min: minutes(at) });
        }
    }

    // How many of the logged points fit each name's tree.
    let mut fit: HashMap<&str, usize> = HashMap::new();
    for x in &names {
        let mut n = 0;
        if let Some(start) = data.class(class[x]).map(|c| c.start) {
            let first: HashSet<&str> = data.links(start).iter().map(key_of).collect();
            let mut on: Option<HashSet<&str>> = None;
            for e in &log.events {
                match (e, &mut on) {
                    (Event::Level { name, level, .. }, on) if name == x => {
                        if on.is_none() || *level <= 2 {
                            *on = Some(HashSet::new());
                        }
                    }
                    (Event::Take { key, .. }, Some(on)) => {
                        if first.contains(key.as_str()) || neighbours(key).is_some_and(|l| l.iter().any(|i| on.contains(key_of(i)))) {
                            on.insert(key);
                            n += 1;
                        }
                    }
                    (Event::Drop { key, .. }, Some(on)) => {
                        on.remove(key.as_str());
                    }
                    _ => {}
                }
            }
        }
        fit.insert(x, n);
    }
    let mut order = names.clone();
    order.sort_by_key(|x| std::cmp::Reverse((fit[x], wanted(class[x]), count[x])));
    let mut own: Vec<&str> = vec![];
    for x in order {
        if !own.iter().any(|o| in_party(&levels, &count, o, x)) {
            own.push(x);
        }
    }

    // The next of your characters to level after each line.
    let mut next: Vec<Option<&str>> = vec![None; log.events.len()];
    let mut y = None;
    for (i, e) in log.events.iter().enumerate().rev() {
        if let Event::Level { name, .. } = e
            && own.contains(&name.as_str())
        {
            y = Some(name.as_str());
        }
        next[i] = y;
    }

    let mut chars: Vec<Character> = vec![];
    let mut slot: HashMap<&str, usize> = HashMap::new();
    let mut current: Option<&str> = None;
    for (i, e) in log.events.iter().enumerate() {
        let mut find = |x| {
            *slot.entry(x).or_insert_with(|| {
                chars.push(Character { name: x.to_owned(), level: 1, ..Default::default() });
                chars.len() - 1
            })
        };
        if let Event::Level { at, name, class, level } = e {
            if !own.contains(&name.as_str()) {
                continue;
            }
            let k = find(name);
            let c = &mut chars[k];
            if *level <= 2 {
                *c = Character { name: name.clone(), ..Default::default() }; // a new character with an old name
            }
            (c.class, c.level, c.at) = (class.clone(), *level, at.clone());
            current = Some(name);
            continue;
        }
        let Some(mut who) = current.or(next[i]) else { continue };
        if let (Event::Take { key, .. } | Event::Drop { key, .. }, Some(n)) = (e, next[i])
            && n != who
        {
            // Between two of your characters: follow the tree.
            let k = find(who);
            let have = &chars[k].have;
            let ok = match e {
                Event::Drop { .. } => have.contains(key),
                _ => have.is_empty() || neighbours(key).is_none_or(|l| l.iter().any(|i| have.contains(key_of(i)))),
            };
            if !ok {
                who = n;
            }
        }
        let mut find = |x| {
            *slot.entry(x).or_insert_with(|| {
                chars.push(Character { name: x.to_owned(), level: 1, ..Default::default() });
                chars.len() - 1
            })
        };
        let k = find(who);
        let c = &mut chars[k];
        match e {
            Event::Area { id, .. } => c.zones.push(id.clone()),
            Event::Take { at, key } => {
                c.have.insert(key.clone());
                c.points.push((at.clone(), key.clone(), true));
            }
            Event::Drop { at, key } => {
                c.have.remove(key);
                c.points.push((at.clone(), key.clone(), false));
            }
            Event::Gain { text, .. } => {
                c.quest_points += points(text, "passive skill point");
                let set = points(text, "weapon set passive skill point");
                c.set_points += set;
                if set == 1 {
                    // Every book gives two. The one reward of a single point can come from any map.
                    c.rewards.extend(data.rewards.iter().filter(|w| w.kind == "boon").map(|w| w.id.clone()));
                } else if let Some(kind) = reward_kind(text) {
                    // Tick the reward of that kind from the latest zone visited.
                    let hit = c.zones.iter().rev().find_map(|z| data.rewards.iter().find(|w| w.area == *z && w.kind == kind && !c.rewards.contains(&w.id)));
                    if let Some(w) = hit {
                        c.rewards.insert(w.id.clone());
                    }
                }
            }
            _ => {}
        }
    }
    chars.retain(|c| !c.class.is_empty());
    Characters { all: chars, current: current.map(str::to_owned) }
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
