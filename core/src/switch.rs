//! Two builds side by side, and the order to refund and take passives in to get from one to the other.
//!
//! The game only refunds a passive when everything else stays joined to the start, and a new one costs a point. So a
//! passive that both trees have can still be in the way: what joins it to the start may have to be replaced first.

use crate::build::{Build, Set, weapon_points};
use crate::data::{GameData, NodeKind};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// Passives, and which weapon sets each is for.
pub type Tree = BTreeMap<u32, Set>;

/// What the switch starts from.
#[derive(Clone, Debug, Default)]
pub struct From {
    /// The character's own passives. None to start from the finished tree of the first build.
    pub have: Option<HashSet<u32>>,
    pub free: usize,
    pub level: Option<u8>,
    /// Some of the character's passives were worked out or are missing.
    pub unsure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Refund,
    Take,
}
/// Passives to refund or to take, in an order that the game allows.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub what: Do,
    pub nodes: Vec<(u32, Set)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switch {
    pub parts: Vec<Part>,
    /// Refunds of passives that the new tree does not have. No order needs fewer.
    pub needed: usize,
    /// Refunds of passives that the new tree does have, because there were not enough points to keep them joined.
    pub extra: usize,
    /// What is left to take with later levels.
    pub later: usize,
}
impl Switch {
    pub fn refunds(&self) -> usize {
        self.needed + self.extra
    }
}

/// How many points a tree costs. Both weapon sets are paid for with the same ones.
pub(crate) fn cost(t: &Tree) -> usize {
    let of = |set| t.values().filter(|s| **s == set).count();
    of(Set::Shared) + of(Set::One).max(of(Set::Two))
}
/// Whether a passive can hang on another. Ones for both sets cannot depend on ones for a single set.
pub(crate) fn holds(under: Set, set: Set) -> bool {
    under == Set::Shared || under == set
}
/// The passives of a tree that are joined to the start.
pub(crate) fn joined(t: &Tree, start: u32, data: &GameData) -> HashSet<u32> {
    let mut on = HashSet::new();
    let mut queue = VecDeque::from([(start, Set::Shared)]);
    while let Some((i, under)) = queue.pop_front() {
        for j in data.links(i) {
            if let Some(set) = t.get(j).filter(|s| holds(under, **s))
                && on.insert(*j)
            {
                queue.push_back((*j, *set));
            }
        }
    }
    on
}

/// The switch with the fewest refunds this can find. `want` also has the level at which the new build takes each passive.
pub fn plan(have: &Tree, want: &BTreeMap<u32, (Set, u8)>, start: u32, free: usize, level: u8, data: &GameData) -> Switch {
    let points = cost(have) + free;
    let most = |t: &Tree| [Set::One, Set::Two].map(|set| t.values().filter(|s| **s == set).count()).into_iter().max().unwrap_or(0);
    let in_set = most(have).max(weapon_points(level) as usize);
    let affords = |t: &Tree| cost(t) <= points && most(t) <= in_set;
    let wanted = |i: &u32, set: &Set| want.get(i).is_some_and(|w| w.0 == *set);

    let mut t = have.clone();
    let mut out = Switch { needed: have.iter().filter(|(i, s)| !wanted(i, s)).count(), ..Default::default() };
    let act = |out: &mut Switch, what: Do, i: u32, set: Set| match out.parts.last_mut().filter(|p| p.what == what) {
        Some(p) => p.nodes.push((i, set)),
        None => out.parts.push(Part { what, nodes: vec![(i, set)] }),
    };
    let loose = |t: &Tree, i: u32| {
        let mut rest = t.clone();
        rest.remove(&i);
        joined(&rest, start, data).len() == rest.len()
    };
    loop {
        // Everything that the new tree does not have, from the outer ends inwards.
        loop {
            let ends: Vec<u32> = t.iter().filter(|(i, s)| !wanted(i, s)).map(|(i, _)| *i).collect();
            let before = t.len();
            for i in ends {
                if loose(&t, i) {
                    let set = t.remove(&i).unwrap();
                    act(&mut out, Do::Refund, i, set);
                }
            }
            if t.len() == before {
                break;
            }
        }
        if t.iter().all(|(i, s)| wanted(i, s)) {
            break;
        }
        // What is left holds passives to keep. Join those to the start the new way, the shortest one first.
        let keep: Tree = t.iter().filter(|(i, s)| wanted(i, s)).map(|(i, s)| (*i, *s)).collect();
        let safe = joined(&keep, start, data);
        if let Some(way) = way(&t, &safe, want, start, data) {
            let mut then = t.clone();
            then.extend(way.iter().copied());
            if affords(&then) {
                way.into_iter().for_each(|(i, set)| act(&mut out, Do::Take, i, set));
                t = then;
                continue;
            }
        }
        // There are too few points for that, so one of them has to go for now. The one that is needed last goes first.
        let mut ends: Vec<u32> = keep.keys().copied().filter(|i| loose(&t, *i)).collect();
        ends.sort_by_key(|i| (safe.contains(i), std::cmp::Reverse(want[i].1), *i));
        // Every tree has an outer end, unless it was never joined to the start.
        let Some(i) = ends.first() else { break };
        let set = t.remove(i).unwrap();
        out.extra += 1;
        act(&mut out, Do::Refund, *i, set);
    }
    // The rest of the points go in as the new build would spend them.
    let mut left: Vec<(u8, u32, Set)> = want.iter().filter(|(i, _)| !t.contains_key(i)).map(|(i, (s, l))| (*l, *i, *s)).collect();
    left.sort_by_key(|(l, i, _)| (*l, *i));
    let next = |t: &Tree, (_, i, set): &(u8, u32, Set)| {
        let near = data.links(*i).iter().any(|j| *j == start || t.get(j).is_some_and(|under| holds(*under, *set)));
        near && affords(&t.iter().map(|(i, s)| (*i, *s)).chain([(*i, *set)]).collect())
    };
    while let Some(k) = left.iter().position(|n| next(&t, n)) {
        let (_, i, set) = left.remove(k);
        t.insert(i, set);
        act(&mut out, Do::Take, i, set);
    }
    out.later = left.len();
    out
}

/// The shortest way in the new tree from what is safely joined to a passive to keep that is not. It holds only what is still to take.
fn way(t: &Tree, safe: &HashSet<u32>, want: &BTreeMap<u32, (Set, u8)>, start: u32, data: &GameData) -> Option<Vec<(u32, Set)>> {
    let mut from: HashMap<u32, u32> = HashMap::new();
    let mut queue: VecDeque<(u32, Set)> = [(start, Set::Shared)].into_iter().chain(t.iter().filter(|(i, _)| safe.contains(i)).map(|(i, s)| (*i, *s))).collect();
    while let Some((i, under)) = queue.pop_front() {
        for &j in data.links(i) {
            let Some((set, _)) = want.get(&j).filter(|w| holds(under, w.0)) else { continue };
            if j == start || safe.contains(&j) || from.contains_key(&j) {
                continue;
            }
            match t.get(&j) {
                // It is taken for the other weapon set, and that has to be refunded first.
                Some(now) if now != set => continue,
                Some(_) => {
                    let (mut way, mut at) = (vec![], i);
                    while let Some(before) = from.get(&at) {
                        way.push((at, want[&at].0));
                        at = *before;
                    }
                    way.reverse();
                    return Some(way);
                }
                None => {
                    from.insert(j, i);
                    queue.push_back((j, *set));
                }
            }
        }
    }
    None
}

/// The character's passives with their weapon sets. The log does not name the set, so it is the one the followed build uses,
/// and for others the first one with which they join up. Gives back how many do not join at all.
fn sets(have: &HashSet<u32>, b: &Build, start: u32, data: &GameData) -> (Tree, usize) {
    let own: Vec<u32> = have.iter().copied().filter(|i| data.node(*i).is_some_and(|n| n.kind != NodeKind::Start)).collect();
    let mut t: Tree = own.iter().filter_map(|i| Some((*i, b.route.get(i)?.0))).collect();
    let mut left: Vec<u32> = own.iter().copied().filter(|i| !t.contains_key(i)).collect();
    left.sort_unstable();
    for set in [Set::Shared, Set::One, Set::Two] {
        let mut all = t.clone();
        all.extend(left.iter().map(|i| (*i, set)));
        let on = joined(&all, start, data);
        t.extend(left.iter().filter(|i| on.contains(i)).map(|i| (*i, set)));
        left.retain(|i| !on.contains(i));
    }
    let on = joined(&t, start, data);
    t.retain(|i, _| on.contains(i));
    let lost = own.len() - t.len();
    (t, lost)
}

/// The passives of a build that are joined to the start. A patch can take one away that others hang on, and then no order exists for those.
fn whole(b: &Build, start: u32, data: &GameData) -> Tree {
    let mut t: Tree = b.route.iter().map(|(i, r)| (*i, r.0)).collect();
    let on = joined(&t, start, data);
    t.retain(|i, _| on.contains(i));
    t
}

/// Two builds side by side, in words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compared {
    /// What it is about, and what each build has.
    pub rows: Vec<(&'static str, [String; 2])>,
    /// In one line: how many refunds, or why it cannot be switched.
    pub switch: String,
    /// Whether it can be switched.
    pub can: bool,
    /// The steps, in order.
    pub steps: Vec<String>,
    /// What the numbers leave out or are based on.
    pub notes: Vec<String>,
}

pub fn compare(a: &Build, b: &Build, from: &From, data: &GameData) -> Compared {
    // Either can be saved with an older tree. The followed one comes without what is gone.
    let b = &b.fitted(data);
    let text = |f: fn(&Build) -> String| [f(a), f(b)];
    let given = |t: &str| if t.is_empty() { "Not given".to_owned() } else { t.to_owned() };
    let mut out = Compared {
        rows: vec![
            ("Class", text(|b| b.class.clone())),
            ("Ascendancy", [given(&a.ascendancy), given(&b.ascendancy)]),
            ("Main skill", text(|b| b.open_gems().first().map_or("Not listed".into(), |g| g.skill.clone()))),
            ("Passives", text(|b| b.route.len().to_string())),
        ],
        ..Default::default()
    };
    let common = a.route.keys().filter(|i| b.route.contains_key(i)).count();
    out.notes.push(format!("{common} passives are in both trees."));
    if a.class != b.class {
        out.switch = format!("You cannot switch, because a {} cannot become a {}. It needs a new character.", a.class, b.class);
        return out;
    }
    let start = a.start(data);
    if start != b.start(data) {
        out.switch = "The two trees begin at different places, so the app cannot work out a switch.".into();
        return out;
    }
    let (have, lost) = match &from.have {
        Some(h) => sets(h, a, start, data),
        None => (whole(a, start, data), 0),
    };
    let goal = whole(b, start, data);
    let want: BTreeMap<u32, (Set, u8)> = b.route.iter().filter(|(i, _)| goal.contains_key(i)).map(|(i, r)| (*i, *r)).collect();
    let s = plan(&have, &want, start, from.free, from.level.unwrap_or(100), data);
    out.can = true;
    let who = if from.have.is_some() { "from your character's tree" } else { "from the finished tree of the build you follow" };
    let n = s.refunds();
    out.switch = match n {
        0 => format!("Switching takes no refunds, counted {who}."),
        n => format!("Switching takes {}, counted {who}.", count(n, "refund")),
    };
    if let Some(l) = from.level.filter(|_| n > 0)
        && let Some(gold) = data.refund(l)
    {
        out.notes.push(format!("That costs about {} gold at level {l}.", thousands(gold as usize * n)));
    }
    if s.extra > 0 {
        out.notes.push(format!("{} of them you take again later. Without spare points, the tree cannot stay joined otherwise.", s.extra));
    }
    let moved = have.iter().filter(|(i, set)| b.route.get(i).is_some_and(|r| r.0 != **set)).count();
    if moved > 0 {
        out.notes.push(format!("{moved} of them are in both trees, but for another weapon set."));
    }
    let attributes = b.attributes.iter().filter(|(i, x)| have.contains_key(i) && a.attributes.get(i).is_some_and(|y| y != *x)).count();
    if attributes > 0 && from.have.is_none() {
        out.notes.push(format!("{} to another attribute, for half the price of a refund each.", if attributes == 1 { "1 passive changes".into() } else { format!("{attributes} passives change") }));
    }
    if a.ascendancy != b.ascendancy && !a.ascendancy.is_empty() && !b.ascendancy.is_empty() {
        out.notes.push(format!("The ascendancy is another one. Its points are refunded in an ascendancy trial, cost five times as much each and are not counted here. You then choose {} there.", b.ascendancy));
    } else if a.ascendancy_nodes.iter().any(|i| !b.ascendancy_nodes.contains(i)) && a.ascendancy == b.ascendancy {
        out.notes.push("Some ascendancy passives differ. They are refunded in an ascendancy trial, cost five times as much each and are not counted here.".into());
    }
    let cut = b.route.len() - want.len();
    if b.gone > 0 || cut > 0 {
        out.notes.push(format!("{} of {} cannot be taken in the present passive tree and are not counted.", count(b.gone + cut, "passive"), b.name));
    }
    if from.unsure || lost > 0 {
        out.notes.push("The game's log is missing some of your passives, so check the count in the game.".into());
    }
    out.steps = s.parts.iter().map(|p| step(p, data)).collect();
    if s.later > 0 {
        out.steps.push(format!("Take {} as you level up.", count(s.later, "more passive")));
    }
    out
}

/// One step in words, with the names that stand out.
fn step(p: &Part, data: &GameData) -> String {
    const NAMES: usize = 6;
    let named: Vec<&str> = p.nodes.iter().filter_map(|(i, _)| data.node(*i)).filter(|n| matches!(n.kind, NodeKind::Notable | NodeKind::Key)).map(|n| n.name.as_str()).collect();
    let mut t = format!("{} {}", if p.what == Do::Refund { "Refund" } else { "Take" }, count(p.nodes.len(), "passive"));
    if !named.is_empty() {
        t += &format!(", with {}", named.iter().take(NAMES).copied().collect::<Vec<_>>().join(", "));
        if named.len() > NAMES {
            t += &format!(" and {} more notables", named.len() - NAMES);
        }
    } else if let Some(name) = p.nodes.first().and_then(|(i, _)| near(*i, data)) {
        t += &format!(", near {name}");
    }
    t + "."
}
/// The closest passive with a name of its own.
fn near(id: u32, data: &GameData) -> Option<&str> {
    let (mut seen, mut queue) = (HashSet::from([id]), VecDeque::from([id]));
    while let Some(i) = queue.pop_front() {
        match data.node(i) {
            Some(n) if matches!(n.kind, NodeKind::Notable | NodeKind::Key) => return Some(&n.name),
            _ => queue.extend(data.links(i).iter().copied().filter(|j| seen.insert(*j))),
        }
    }
    None
}
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    digits.char_indices().flat_map(|(i, c)| (i > 0 && (digits.len() - i).is_multiple_of(3)).then_some(',').into_iter().chain([c])).collect()
}
