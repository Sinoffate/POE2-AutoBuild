//! A build to follow: which node to take at which level, gems, gear and notes.

use crate::check::{self, Check, Stage};
use crate::data::{GameData, GemKind, NodeKind};
use crate::newer::Posted;
use crate::pob::{Export, Item, MAX_SOCKETS, MAX_STAGES, Result, Spec};
use crate::rotation::Fight;
use crate::waystone::Defences;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Set {
    /// Active with both weapon sets.
    #[serde(rename = "s")]
    Shared,
    #[serde(rename = "1")]
    One,
    #[serde(rename = "2")]
    Two,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GemRow {
    pub skill: String,
    pub supports: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_supports: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_note: Option<String>,
}
impl GemRow {
    pub fn supports(&self, boss: bool) -> &[String] {
        self.boss_supports.as_deref().filter(|_| boss).unwrap_or(&self.supports)
    }
    pub fn note(&self, boss: bool) -> &str {
        self.boss_note.as_deref().filter(|_| boss).unwrap_or(&self.note)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Build {
    pub id: String,
    pub name: String,
    pub class: String,
    pub ascendancy: String,
    /// Node, weapon set, and the level to take it at.
    pub route: BTreeMap<u32, (Set, u8)>,
    #[serde(default)]
    pub attributes: BTreeMap<u32, String>,
    /// Level from which weapon set 2 points matter.
    pub w2_from: u8,
    /// Ascendancy notables, in the order to take them.
    pub ascendancy_nodes: Vec<u32>,
    pub gems: Vec<GemRow>,
    pub items: Vec<Item>,
    #[serde(default)]
    pub notes: String,
    /// Where it was loaded from.
    #[serde(default)]
    pub url: Option<String>,
    /// Who made it, when that is known. It is never a guess.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<Credit>,
    /// The site that listed it. Empty for a build the person added.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub found_on: String,
    /// When its author shared it, as far as that site tells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posted: Option<Posted>,
    /// How many earlier trees the author included.
    #[serde(default)]
    pub stages: usize,
    /// What to know before following it. None for a build that was added before the app looked at this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// How well it is protected. None when its export does not say, and for a build that was added before the app looked at this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defences: Option<Defences>,
    /// What its export says about how it is played. None for a build that was added before the app looked at this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight: Option<Fight>,
    /// The gems and items of every set the author made, in the order of [`Check::gems`] and [`Check::items`]. Empty when there is only
    /// one. `gems` and `items` hold the ones in use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gem_sets: Vec<Vec<GemRow>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_sets: Vec<Vec<Item>>,
    /// What the author has in the jewel sockets, by the node. None for a build that was added before the app looked at this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jewels: Option<BTreeMap<u32, Item>>,
    /// The jewel that its passives call for. See [`crate::jewels`].
    #[serde(skip)]
    pub suggested: OnceLock<Option<Item>>,
    /// Nodes left out because they do not connect to the rest.
    #[serde(default)]
    pub unconnected: usize,
    /// Nodes that the tree did not have when the build was added, so they are nowhere in it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lost: usize,
    /// All nodes that the present tree does not have. Counted by [`Build::fitted`], and never saved.
    #[serde(skip)]
    pub gone: usize,
    /// Set when the tree begins at another class's start, which some builds can do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<u32>,
    /// Hand-written advice, which only the sample build has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
}

/// Who made a build, as the site that lists it says or as the person typed it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub author: String,
    /// The author's page on that site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The author's own video or guide for the build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<String>,
}
impl Credit {
    /// A name from a web page or a text field, as plain text. None when nothing readable is left of it.
    pub fn name(text: &str) -> Option<String> {
        plain(text, 40).filter(|n| n.chars().any(char::is_alphanumeric))
    }
    pub fn typed(text: &str) -> Option<Credit> {
        Credit::name(text).map(|author| Credit { author, ..Default::default() })
    }
}
/// Marks that do not show. Those that turn the direction of text around could make the words next to it read wrongly.
pub(crate) fn hidden(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}
/// Text that someone else wrote, on one line and at most this long. None when nothing is left of it.
pub(crate) fn plain(text: &str, longest: usize) -> Option<String> {
    let words: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !hidden(*c)).collect();
    let name: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(longest).collect();
    Some(name.trim_end().to_owned()).filter(|n| !n.is_empty())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub name: Option<String>,
    pub lines: Vec<String>,
    pub why: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Phase {
    pub level: u8,
    pub text: String,
    pub skills: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rotation {
    pub level: u8,
    pub steps: Vec<(String, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rotations {
    pub maps: Vec<Rotation>,
    pub bosses: Vec<Rotation>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Guide {
    pub summary: String,
    /// A title and the text under it: for the How to play page, the Gear page, and the items to buy later.
    pub play: (String, String),
    pub gear: (String, String),
    pub later: (String, String),
    pub gem_notes: HashMap<String, Note>,
    pub ascendancy_notes: HashMap<u32, Note>,
    pub node_notes: HashMap<String, String>,
    pub phases: Vec<Phase>,
    pub rotation: Rotations,
    pub damage: Vec<String>,
    pub defence: Vec<String>,
    pub fixes: Vec<(String, String)>,
    pub weapon_goals: Vec<u32>,
    pub alternatives: HashMap<String, Vec<String>>,
    pub optional_supports: Vec<String>,
    pub attribute_hint: String,
    pub sources: Vec<(String, String)>,
    pub caveat: String,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}
impl Build {
    pub fn sample() -> Build {
        serde_json::from_str(include_str!("../data/sample.json")).expect("sample build")
    }
    pub fn is_sample(&self) -> bool {
        self.id == "sample"
    }
    pub fn author(&self) -> Option<&str> {
        self.credit.as_ref().map(|c| c.author.as_str())
    }
    /// The ascendancy, or the class when there is none yet.
    pub fn title(&self) -> &str {
        if self.ascendancy.is_empty() { &self.class } else { &self.ascendancy }
    }
    pub fn start(&self, data: &GameData) -> u32 {
        self.starts_at.or(data.class(&self.class).map(|c| c.start)).unwrap_or(0)
    }
    /// The shortest way from what is `taken` to a goal, through nodes of the build for the same points. The goal comes last.
    pub(crate) fn way(&self, data: &GameData, goal: u32, set: Set, taken: impl Fn(u32) -> bool) -> Option<Vec<u32>> {
        let mut from = HashMap::from([(goal, None)]);
        let mut queue = VecDeque::from([goal]);
        while let Some(i) = queue.pop_front() {
            for &j in data.links(i) {
                if taken(j) {
                    return Some(std::iter::successors(Some(i), |k| from[k]).collect());
                }
                if !from.contains_key(&j) && self.route.get(&j).is_some_and(|r| r.0 == set) {
                    from.insert(j, Some(i));
                    queue.push_back(j);
                }
            }
        }
        None
    }
    /// The class whose start the tree begins at. Usually the build's own.
    pub fn start_class<'a>(&'a self, data: &'a GameData) -> &'a str {
        self.starts_at.and_then(|i| data.classes.iter().find(|c| c.start == i)).map_or(&self.class, |c| &c.name)
    }
    /// The build without the nodes that the present tree no longer has, for one that was saved with an older tree.
    /// The saved one stays as it is, because the next tree may have them again.
    pub fn fitted(&self, data: &GameData) -> Build {
        let mut b = Build { suggested: OnceLock::new(), ..self.clone() };
        b.route.retain(|i, _| data.node(*i).is_some());
        b.ascendancy_nodes.retain(|i| data.ascendancy_node(*i).is_some());
        b.gone = self.lost + self.route.len() - b.route.len() + self.ascendancy_nodes.len() - b.ascendancy_nodes.len();
        b.starts_at = b.starts_at.filter(|i| data.is_start(*i));
        b
    }
    /// Whether a character of this class or ascendancy could follow the build.
    pub fn fits_class(&self, name: &str, data: &GameData) -> bool {
        data.class(name).is_some_and(|c| c.name == self.class)
    }
    /// Whether it is for exactly this character: not another ascendancy of the same class. A build that names none is for all of them.
    pub fn is_for(&self, name: &str, data: &GameData) -> bool {
        name == self.class || name == self.ascendancy || (self.ascendancy.is_empty() && self.fits_class(name, data))
    }
    pub fn gem_note(&self, gem: &str) -> Option<&Note> {
        self.guide.as_ref()?.gem_notes.get(gem)
    }

    /// The gem set and the item set for a level. None where the names do not say.
    pub fn sets_for(&self, level: u8) -> [Option<usize>; 2] {
        let Some(c) = &self.check else { return [None; 2] };
        let full = |n: &[usize]| n.iter().map(|n| *n > 0).collect::<Vec<_>>();
        let gems: Vec<usize> = self.gem_sets.iter().map(Vec::len).collect();
        let items: Vec<usize> = self.item_sets.iter().map(Vec::len).collect();
        [check::for_level(&c.gems, &full(&gems), c.open_gems, level), check::for_level(&c.items, &full(&items), c.shown, level)]
    }
    /// The sets that the author left open.
    pub fn open_sets(&self) -> [usize; 2] {
        self.check.as_ref().map_or([0; 2], |c| [c.open_gems, c.shown])
    }
    /// The gems and the items of the sets that the author left open, whatever is in use.
    pub fn open_gems(&self) -> &[GemRow] {
        self.gem_sets.get(self.open_sets()[0]).unwrap_or(&self.gems)
    }
    pub fn open_items(&self) -> &[Item] {
        self.item_sets.get(self.open_sets()[1]).unwrap_or(&self.items)
    }
    /// Puts the gems of one set and the items of another in use.
    pub fn use_sets(&mut self, [gems, items]: [usize; 2]) {
        if let Some(g) = self.gem_sets.get(gems) {
            self.gems.clone_from(g);
        }
        if let Some(i) = self.item_sets.get(items) {
            self.items.clone_from(i);
        }
    }

    /// Turns a Path of Building export into a build with a levelling order.
    pub fn from_export(mut e: Export, data: &GameData) -> Result<Build> {
        let class = data.classes.iter().find(|c| c.name == e.class).ok_or_else(|| format!("This app does not know the class \"{}\".", e.class))?;
        let mut pick = e.active;
        if e.specs.get(pick).is_none_or(|s| s.nodes.len() < 15) {
            pick = (0..e.specs.len()).rev().max_by_key(|i| e.specs[*i].nodes.len()).unwrap_or(0);
        }
        let spec = e.specs.get(pick).filter(|s| s.nodes.len() >= 2).ok_or("This build has no passive tree in it.")?;
        let ok = |i: &u32| data.node(*i).is_some_and(|n| n.kind != NodeKind::Start);
        let every: Vec<u32> = spec.nodes.iter().chain(&spec.set1).chain(&spec.set2).copied().collect();
        let unknown = every.iter().filter(|i| data.node(**i).is_none() && data.ascendancy_node(**i).is_none()).collect::<HashSet<_>>().len();
        if unknown as f32 > every.len() as f32 * 0.15 {
            return Err(OLD_TREE.into());
        }
        let set1: HashSet<u32> = spec.set1.iter().copied().filter(ok).collect();
        let set2: HashSet<u32> = spec.set2.iter().copied().filter(ok).collect();
        let shared: HashSet<u32> = spec.nodes.iter().copied().filter(|i| ok(i) && !set1.contains(i) && !set2.contains(i)).collect();
        let passives = |s: &Spec| {
            let own = |set: &[u32]| set.iter().copied().filter(ok).collect::<HashSet<_>>();
            let (one, two) = (own(&s.set1), own(&s.set2));
            // Both weapon sets are paid for with the same points.
            own(&s.nodes).iter().filter(|i| !one.contains(*i) && !two.contains(*i)).count() + one.len().max(two.len())
        };
        let check = Check {
            level: e.level,
            trees: e.specs.iter().take(MAX_STAGES).map(|s| Stage { name: s.name.clone(), passives: Some(passives(s)) }).collect(),
            gems: e.gem_sets.iter().map(|n| Stage { name: n.clone(), passives: None }).collect(),
            items: e.item_sets.iter().map(|n| Stage { name: n.clone(), passives: None }).collect(),
            worn: std::mem::take(&mut e.uniques),
            jewels: e.specs.iter().take(MAX_STAGES).map(|s| s.jewels.clone()).collect(),
            tree: pick,
            shown: e.item_set,
            open_gems: e.gem_set,
        };
        let named = |s: &HashSet<u32>| s.iter().copied().filter(|i| data.node(*i).unwrap().kind != NodeKind::Small).collect::<HashSet<_>>();

        let touches = |start: u32| data.links(start).iter().any(|i| shared.contains(i));
        let starts_at = if touches(class.start) { None } else { data.classes.iter().map(|c| c.start).find(|s| touches(*s)) };
        let start = starts_at.unwrap_or(class.start);

        // Shared points: the author's earlier trees first, then always the closest named node.
        let mut stages: Vec<_> = e.specs.iter().enumerate().filter(|(i, s)| *i != pick && s.nodes.len() < spec.nodes.len()).map(|(_, s)| s).collect();
        stages.sort_by_key(|s| s.nodes.len());
        let mut on = vec![start];
        for s in &stages {
            let part: HashSet<u32> = s.nodes.iter().copied().filter(|i| shared.contains(i)).collect();
            on.extend(order(&on, &part, &named(&part), data));
            on.extend(order(&on, &part, &part, data));
        }
        on.extend(order(&on, &shared, &named(&shared), data));
        on.extend(order(&on, &shared, &shared, data));
        let mut route = BTreeMap::new();
        let mut level_of = HashMap::from([(start, 1u8)]);
        for (k, i) in on[1..].iter().enumerate() {
            let l = (k + 2).min(100) as u8;
            route.insert(*i, (Set::Shared, l));
            level_of.insert(*i, l);
        }

        // Weapon set points arrive with the campaign quests, and only next to nodes already taken.
        for (set, nodes) in [(Set::One, &set1), (Set::Two, &set2)] {
            let mut left = order(&on, nodes, &named(nodes), data);
            let so_far: Vec<u32> = on.iter().chain(&left).copied().collect();
            left.extend(order(&so_far, nodes, nodes, data));
            let mut got = HashMap::new();
            for l in 16..=100u8 {
                let cap = weapon_points(l) as usize;
                while got.len() < cap {
                    let near = |i: &u32| data.links(*i).iter().any(|j| got.contains_key(j) || level_of.get(j).is_some_and(|x| *x <= l));
                    let Some(k) = left.iter().position(near) else { break };
                    got.insert(left.remove(k), l);
                }
            }
            got.extend(left.into_iter().map(|i| (i, 100)));
            route.extend(got.into_iter().map(|(i, l)| (i, (set, l))));
        }

        // A socket that is empty in the tree in use can have its jewel in another one, the largest first.
        let mut jewels = spec.sockets.clone();
        for s in stages.iter().rev().copied().chain(e.specs.iter().enumerate().filter(|(i, s)| *i != pick && s.nodes.len() >= spec.nodes.len()).map(|(_, s)| s)) {
            for (i, j) in &s.sockets {
                jewels.entry(*i).or_insert_with(|| j.clone());
            }
        }
        jewels.retain(|i, _| route.contains_key(i));

        // Some exports only name the ascendancy through the nodes that are taken.
        if e.ascendancy.is_empty() || e.ascendancy == "None" {
            e.ascendancy = every.iter().filter_map(|i| data.ascendancy_node(*i)).find(|a| a.is_start()).map(|a| a.ascendancy.clone()).unwrap_or_default();
        }

        // Ascendancy notables, nearest to the start first.
        let asc_ids: Vec<u32> = every.iter().copied().filter(|i| data.ascendancy_node(*i).is_some()).collect();
        let mut ascendancy_nodes = vec![];
        if let Some(start) = data.ascendancy_start(&e.ascendancy) {
            let (mut seen, mut queue) = (HashSet::from([start]), VecDeque::from([start]));
            while let Some(i) = queue.pop_front() {
                for j in data.ascendancy_links(i) {
                    if asc_ids.contains(j) && seen.insert(*j) {
                        queue.push_back(*j);
                        if data.ascendancy_node(*j).unwrap().is_notable() {
                            ascendancy_nodes.push(*j);
                        }
                    }
                }
            }
        }
        for i in asc_ids {
            if data.ascendancy_node(i).unwrap().is_notable() && !ascendancy_nodes.contains(&i) {
                ascendancy_nodes.push(i);
            }
        }

        let unconnected = every.iter().filter(|i| ok(i) && !route.contains_key(i)).count();
        // Older trees often keep the same node numbers but join them differently.
        if unconnected as f32 > every.len() as f32 * 0.25 {
            return Err(OLD_TREE.into());
        }
        let attributes = spec.attributes.iter().filter(|(i, _)| route.contains_key(i)).map(|(i, a)| (*i, a.clone())).collect();
        if e.main > 1 && e.main <= e.groups.len() {
            let main = e.groups.remove(e.main - 1);
            e.groups.insert(0, main);
        }
        let gems = gem_rows(&e.groups, data);
        let mut fight = e.fight;
        fight.full.retain(|(n, _)| data.gem(n).is_some_and(|g| g.kind != GemKind::Support));
        // The other sets are for the same build, so its main skill comes first in them too.
        let gem_sets = e.groups_by_set.iter().enumerate().map(|(i, groups)| {
            if i == e.gem_set {
                return gems.clone();
            }
            let mut rows = gem_rows(groups, data);
            if let Some(k) = gems.first().and_then(|main| rows.iter().position(|r| r.skill == main.skill)) {
                rows[..=k].rotate_right(1);
            }
            rows
        });
        let gem_sets = gem_sets.collect();
        let ascendancy = e.ascendancy;
        let name = format!("{} {}", gems.first().map_or("Build", |g| g.skill.as_str()), if ascendancy.is_empty() { &e.class } else { &ascendancy });
        let items: Vec<Item> = e.items.into_iter().filter(|x| !x.slot.contains("Swap")).take(MAX_ITEMS).collect();
        let mut item_sets: Vec<Vec<Item>> = e.items_by_set.into_iter().map(|s| s.into_iter().take(MAX_ITEMS).collect()).collect();
        // It is there in full, also when the sets before it filled the space for all of them.
        if let Some(open) = item_sets.get_mut(e.item_set) {
            open.clone_from(&items);
        }
        let mut build = Build {
            id: String::new(),
            name,
            class: e.class,
            ascendancy,
            route,
            attributes,
            w2_from: 16,
            ascendancy_nodes,
            gems,
            items,
            notes: e.notes,
            url: None,
            stages: stages.len(),
            check: Some(check),
            defences: Defences::new(e.level.unwrap_or(1), &e.stats),
            fight: Some(fight),
            gem_sets,
            item_sets,
            jewels: Some(jewels),
            suggested: OnceLock::new(),
            unconnected,
            lost: unknown,
            gone: unknown,
            starts_at,
            guide: None,
            credit: None,
            found_on: String::new(),
            posted: None,
        };
        build.limit();
        Ok(build)
    }
    /// A shared build can have any number of these, and the pages show all of them.
    pub(crate) fn limit(&mut self) {
        if let Some(d) = &mut self.defences {
            d.limit();
        }
        self.items.truncate(MAX_ITEMS);
        if let Some(j) = &mut self.jewels {
            while j.len() > MAX_SOCKETS {
                j.pop_last();
            }
            j.values_mut().for_each(Item::limit);
        }
        self.items.iter_mut().for_each(Item::limit);
        self.gem_sets.truncate(MAX_STAGES);
        self.item_sets.truncate(MAX_STAGES);
        for set in &mut self.item_sets {
            set.truncate(MAX_ITEMS);
            set.iter_mut().for_each(Item::limit);
        }
        for set in &mut self.gem_sets {
            set.truncate(MAX_GEMS);
        }
        self.gems.truncate(MAX_GEMS);
        for g in self.gem_sets.iter_mut().flatten().chain(&mut self.gems) {
            g.supports.truncate(MAX_SUPPORTS);
            if let Some(s) = &mut g.boss_supports {
                s.truncate(MAX_SUPPORTS);
            }
        }
    }
}

/// More than there are slots.
const MAX_ITEMS: usize = 32;
/// More than a character can use at once.
const MAX_GEMS: usize = 100;
const MAX_SUPPORTS: usize = 20;
const OLD_TREE: &str = "This build uses an older passive tree, so its nodes no longer match. Look for a version made for the current patch.";

/// How many points per weapon set the campaign has given by a level.
pub fn weapon_points(level: u8) -> u8 {
    [(65, 24), (61, 20), (54, 16), (46, 12), (33, 8), (16, 4)].iter().find(|(l, _)| *l <= level).map_or(0, |x| x.1)
}

/// The order that always walks to the closest target next, through allowed nodes only.
fn order(have: &[u32], allowed: &HashSet<u32>, targets: &HashSet<u32>, data: &GameData) -> Vec<u32> {
    let (mut on_order, mut on) = (have.to_vec(), have.iter().copied().collect::<HashSet<_>>());
    let mut left: HashSet<u32> = targets.iter().copied().filter(|t| allowed.contains(t) && !on.contains(t)).collect();
    let mut out = vec![];
    while !left.is_empty() {
        let mut from: HashMap<u32, Option<u32>> = on_order.iter().map(|i| (*i, None)).collect();
        let mut queue: VecDeque<u32> = on_order.iter().copied().collect();
        let mut hit = None;
        'walk: while let Some(i) = queue.pop_front() {
            for &j in data.links(i) {
                if allowed.contains(&j) && !from.contains_key(&j) {
                    from.insert(j, Some(i));
                    if left.contains(&j) {
                        hit = Some(j);
                        break 'walk;
                    }
                    queue.push_back(j);
                }
            }
        }
        let Some(hit) = hit else { break };
        let (mut leg, mut at) = (vec![], Some(hit));
        while let Some(i) = at.filter(|i| !on.contains(i)) {
            leg.push(i);
            at = from[&i];
        }
        for i in leg.into_iter().rev() {
            on.insert(i);
            on_order.push(i);
            out.push(i);
            left.remove(&i);
        }
    }
    out
}

/// One row per active skill, with the supports it is socketed with.
fn gem_rows(groups: &[Vec<String>], data: &GameData) -> Vec<GemRow> {
    let is_support = |n: &str| data.gem(n).is_some_and(|g| g.kind == GemKind::Support);
    let mut rows: Vec<GemRow> = vec![];
    for g in groups {
        let mut supports: Vec<String> = vec![];
        for s in g.iter().filter(|n| is_support(n)) {
            if !supports.contains(s) {
                supports.push(s.clone());
            }
        }
        let active: Vec<_> = g.iter().filter(|n| !is_support(n)).collect();
        for (i, n) in active.iter().enumerate() {
            if let Some(r) = rows.iter_mut().find(|r| r.skill == **n) {
                if i == 0 && supports.len() > r.supports.len() {
                    r.supports = supports.clone();
                }
            } else {
                rows.push(GemRow {
                    skill: (*n).clone(),
                    supports: if i == 0 { supports.clone() } else { vec![] },
                    note: if i == 0 { String::new() } else { format!("Socketed with {}.", active[0]) },
                    boss_supports: None,
                    boss_note: None,
                });
            }
        }
    }
    rows
}
