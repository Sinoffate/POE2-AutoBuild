//! Game data for the current patch: the passive tree, ascendancies, classes, gems and campaign rewards.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Small,
    Notable,
    Key,
    Jewel,
    /// Where one or two classes begin.
    #[serde(rename = "cstart")]
    Start,
}

#[derive(Debug, Deserialize)]
pub struct Node {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    #[serde(rename = "t")]
    pub kind: NodeKind,
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "s")]
    pub stats: Vec<String>,
    /// The name the game's log uses.
    #[serde(rename = "k")]
    pub key: String,
}

#[derive(Debug, Deserialize)]
pub struct AscendancyNode {
    pub id: u32,
    #[serde(rename = "k")]
    pub key: String,
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "s")]
    pub stats: Vec<String>,
    #[serde(rename = "a")]
    pub ascendancy: String,
    #[serde(rename = "b")]
    notable: u8,
    #[serde(rename = "z")]
    start: u8,
    /// Set when it costs no point.
    #[serde(rename = "f", default)]
    free: u8,
    /// Each connection is only at one of its ends. [`GameData::ascendancy_links`] has both.
    #[serde(rename = "c")]
    links: Vec<u32>,
}
impl AscendancyNode {
    pub fn is_notable(&self) -> bool {
        self.notable != 0
    }
    pub fn is_start(&self) -> bool {
        self.start != 0
    }
    pub fn is_free(&self) -> bool {
        self.free != 0
    }
}

#[derive(Debug, Deserialize)]
pub struct Class {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "s")]
    pub start: u32,
    #[serde(rename = "a")]
    pub ascendancies: Vec<String>,
    /// The game's own ids for the ascendancies, in the same order.
    #[serde(rename = "i")]
    ascendancy_ids: Vec<String>,
}

pub(crate) fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(u8::deserialize(d)? != 0)
}

/// A connection between two nodes. `radius` is set when it is drawn as an arc.
#[derive(Debug, Clone, Copy)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    pub radius: Option<f32>,
    pub sweep: bool,
}

#[derive(Debug, Deserialize)]
pub struct Gem {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "k")]
    pub kind: GemKind,
    /// The level of uncut gem it needs. 0 when it is not cut from one.
    #[serde(rename = "t")]
    pub tier: u8,
    #[serde(rename = "c", default)]
    pub colour: String,
    #[serde(rename = "g", default)]
    pub family: String,
    /// Every weapon it works with, as Path of Building lists them, such as `Buckler, Targe`. See [`Gem::needs`].
    #[serde(rename = "w", default)]
    pub weapon: String,
    #[serde(rename = "d", default)]
    pub text: String,
    #[serde(rename = "sp", default)]
    pub spirit: u32,
    /// How much of a full strength, dexterity and intelligence requirement it has, in percent. Supports have none of their own.
    #[serde(rename = "a", default)]
    pub attributes: [u8; 3],
    /// The game's own id for the gem.
    #[serde(rename = "i", default)]
    pub item: Option<String>,
    /// Holds or triggers other skills. The game's Build Planner does not support these.
    #[serde(rename = "m", default, deserialize_with = "flag")]
    pub meta: bool,
}

impl Gem {
    /// What to hold for it, for a sentence such as `needs a buckler or targe`. Nothing if any weapon does.
    pub fn needs(&self) -> Option<String> {
        let one = |w: &str| match w {
            "Unarmed" => "bare hands".to_owned(),
            w if w.starts_with("The ") => w.to_owned(), // a unique
            w => match w.strip_prefix("Dual ") {
                Some(both) => format!("two {}", both.to_lowercase()),
                None if w.starts_with("Any ") => w.replace("Unarmed", "bare hands").to_lowercase(),
                None => format!("{} {}", if w.starts_with('A') { "an" } else { "a" }, w.replace(" & ", " and ").to_lowercase()),
            },
        };
        // One sort of a weapon and the other are all of them.
        let all = self.weapon.replace("One Hand Sword, Two Hand Sword", "Sword").replace("One Hand Mace, Two Hand Mace", "Mace").replace(" Hand ", "-handed ");
        let mut each: Vec<String> = all.split(", ").filter(|w| !w.is_empty()).map(one).collect();
        // `a spear, bow or crossbow`
        if each.iter().all(|w| w.starts_with("a ") && !w.contains(" and ")) {
            each.iter_mut().skip(1).for_each(|w| *w = w.split_off(2));
        }
        let last = each.pop()?;
        Some(if each.is_empty() { last } else { format!("{} or {last}", each.join(", ")) })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GemKind {
    Skill,
    Support,
    Spirit,
}

/// Where the data comes from, as written by the tool that makes it.
#[derive(Debug, Deserialize)]
pub struct Source {
    /// The game patch, such as `1.0`.
    pub patch: String,
    /// Parts of that patch that Path of Building did not have yet. Typed by hand.
    #[serde(default)]
    pub missing: Vec<String>,
    /// The version of Path of Building.
    pub commit: String,
    /// The day of that version, such as `2026-12-23`.
    pub date: String,
}

/// The act of a reward that comes after the campaign.
pub const ENDGAME: u8 = 7;

/// A permanent reward, from the campaign or right after it.
#[derive(Debug, Deserialize)]
pub struct Reward {
    pub id: String,
    /// Empty when it can be earned in more than one place.
    pub area: String,
    pub zone: String,
    pub level: u8,
    pub task: String,
    pub reward: String,
    pub kind: String,
}
impl Reward {
    pub fn act(&self) -> u8 {
        act_of(&self.area).unwrap_or(ENDGAME)
    }
}

/// The act of a campaign area, such as 2 for `G2_13`.
pub fn act_of(area: &str) -> Option<u8> {
    match area.as_bytes() {
        [b'G', act @ b'0'..=b'9', b'_', _, ..] => Some(act - b'0'),
        _ => None,
    }
}

/// Character level needed for each skill gem tier.
const SKILL_LEVEL: [u8; 21] = [0, 1, 3, 6, 10, 14, 18, 22, 26, 31, 36, 41, 46, 52, 58, 64, 66, 72, 78, 84, 90];
/// Area level at which each tier of uncut support gem starts to drop.
const SUPPORT_AREA: [u8; 6] = [0, 1, 16, 33, 45, 55];
/// How many support sockets a skill gem has when it is cut.
pub const FIRST_SOCKETS: usize = 2;
/// What gives a skill gem its third, fourth and fifth support socket, and the area level at which it starts to drop.
const SOCKET_ORBS: [(&str, u8); 3] = [("Lesser Jeweller's Orb", 25), ("Greater Jeweller's Orb", 45), ("Perfect Jeweller's Orb", 65)];

/// The most support sockets that a skill gem can be expected to have at a level.
pub fn sockets_at(level: u8) -> usize {
    FIRST_SOCKETS + SOCKET_ORBS.iter().filter(|o| o.1 <= level).count()
}
/// The socket for one more support beside those that are there, such as `a 3rd support socket, from a Lesser Jeweller's Orb`. Nothing
/// if every skill gem has it.
pub fn next_socket(used: usize) -> Option<String> {
    let (orb, _) = SOCKET_ORBS.get(used.checked_sub(FIRST_SOCKETS)?)?;
    let nth = used + 1;
    Some(format!("a {nth}{} support socket, from a {orb}", if nth == 3 { "rd" } else { "th" }))
}

pub struct GameData {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub classes: Vec<Class>,
    pub rewards: Vec<Reward>,
    pub source: Source,
    /// The gold that one refund costs, by level.
    refunds: Vec<u32>,
    index: HashMap<u32, usize>,
    by_key: HashMap<String, u32>,
    links: HashMap<u32, Vec<u32>>,
    ascendancy: HashMap<u32, AscendancyNode>,
    ascendancy_order: Vec<u32>,
    ascendancy_links: HashMap<u32, Vec<u32>>,
    gems: HashMap<String, Gem>,
    /// Every version of each family of supports, lowest first, with its rank.
    supports: HashMap<String, Vec<(u8, Version)>>,
}

#[derive(Deserialize)]
#[serde(tag = "kind")]
enum Row {
    #[serde(rename = "n")]
    Node(Node),
    #[serde(rename = "e")]
    Edge { e: Vec<f64> },
    #[serde(rename = "a")]
    Ascendancy(AscendancyNode),
    #[serde(rename = "c")]
    Class(Class),
}

static DATA: LazyLock<GameData> = LazyLock::new(|| GameData::read(include_str!("../data/tree.json"), include_str!("../data/gems.json")));

impl GameData {
    pub fn get() -> &'static GameData {
        &DATA
    }

    /// Reads a passive tree and a list of gems. Only the app's own are ever given to it, so a mistake in them is a crash.
    pub fn read(tree: &str, gems: &str) -> Self {
        let rows: Vec<Row> = serde_json::from_str(tree).expect("tree data");
        let gems: Vec<Gem> = serde_json::from_str(gems).expect("gem data");
        let rewards = serde_json::from_str(include_str!("../data/rewards.json")).expect("reward data");
        #[derive(Deserialize)]
        struct Refund {
            #[serde(rename = "g")]
            gold: u32,
        }
        let refunds: Vec<Refund> = serde_json::from_str(include_str!("../data/refunds.json")).expect("refund prices");
        let source = serde_json::from_str(include_str!("../data/source.json")).expect("data source");
        let (mut nodes, mut edges, mut classes) = (vec![], vec![], vec![]);
        let (mut ascendancy, mut ascendancy_order) = (HashMap::new(), vec![]);
        for r in rows {
            match r {
                Row::Node(n) => nodes.push(n),
                Row::Edge { e } => edges.push(Edge { a: e[0] as u32, b: e[1] as u32, radius: e.get(2).map(|r| *r as f32).filter(|r| *r > 0.0), sweep: e.get(3).is_some_and(|s| *s != 0.0) }),
                Row::Ascendancy(a) => {
                    ascendancy_order.push(a.id);
                    ascendancy.insert(a.id, a);
                }
                Row::Class(c) => classes.push(c),
            }
        }
        let mut ascendancy_links: HashMap<u32, Vec<u32>> = HashMap::new();
        for (a, b) in ascendancy_order.iter().flat_map(|a| ascendancy[a].links.iter().map(move |b| (*a, *b))) {
            ascendancy_links.entry(a).or_default().push(b);
            ascendancy_links.entry(b).or_default().push(a);
        }
        let mut links: HashMap<u32, Vec<u32>> = HashMap::new();
        for e in &edges {
            links.entry(e.a).or_default().push(e.b);
            links.entry(e.b).or_default().push(e.a);
        }
        let mut supports: HashMap<String, Vec<(u8, Version)>> = HashMap::new();
        for g in gems.iter().filter(|g| g.kind == GemKind::Support) {
            let v = Version { name: g.name.clone(), tier: g.tier, area: SUPPORT_AREA[(g.tier as usize).min(5)] };
            supports.entry(family(&g.name).to_owned()).or_default().push((rank(&g.name), v));
        }
        supports.values_mut().for_each(|v| v.sort_by_key(|(rank, v)| (v.tier, *rank)));
        GameData {
            index: nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect(),
            by_key: nodes.iter().map(|n| (n.key.clone(), n.id)).collect(),
            gems: gems.into_iter().map(|g| (g.name.clone(), g)).collect(),
            supports,
            nodes,
            edges,
            classes,
            rewards,
            source,
            refunds: refunds.into_iter().map(|r| r.gold).collect(),
            links,
            ascendancy,
            ascendancy_order,
            ascendancy_links,
        }
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.index.get(&id).map(|i| &self.nodes[*i])
    }
    /// The gold it costs to refund one passive at a level.
    pub fn refund(&self, level: u8) -> Option<u32> {
        self.refunds.get(level.checked_sub(1)? as usize).copied()
    }
    pub fn is_start(&self, id: u32) -> bool {
        self.node(id).is_some_and(|n| n.kind == NodeKind::Start)
    }
    pub fn links(&self, id: u32) -> &[u32] {
        self.links.get(&id).map_or(&[], Vec::as_slice)
    }
    /// The passive or ascendancy node a log line means.
    pub fn by_key(&self, key: &str) -> Option<u32> {
        self.by_key.get(key).copied()
    }
    pub fn ascendancy_node(&self, id: u32) -> Option<&AscendancyNode> {
        self.ascendancy.get(&id)
    }
    pub fn ascendancy_nodes(&self) -> impl Iterator<Item = &AscendancyNode> {
        self.ascendancy_order.iter().map(|i| &self.ascendancy[i])
    }
    /// The nodes of an ascendancy that a node connects to, in either direction.
    pub fn ascendancy_links(&self, id: u32) -> &[u32] {
        self.ascendancy_links.get(&id).map_or(&[], Vec::as_slice)
    }
    /// The node an ascendancy begins at.
    pub fn ascendancy_start(&self, name: &str) -> Option<u32> {
        self.ascendancy_nodes().find(|a| a.is_start() && a.ascendancy == name).map(|a| a.id)
    }
    /// Looks a class up by its own name or by one of its ascendancies.
    pub fn class(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.name == name || c.ascendancies.iter().any(|a| a == name))
    }

    /// The game's own id for an ascendancy, such as `Warrior1` for Titan.
    pub fn ascendancy_id(&self, name: &str) -> Option<&str> {
        self.classes.iter().flat_map(|c| c.ascendancies.iter().zip(&c.ascendancy_ids)).find(|(a, _)| *a == name).map(|(_, id)| id.as_str())
    }

    pub fn gems(&self) -> impl Iterator<Item = &Gem> {
        self.gems.values()
    }
    /// The highest version of a support that the game has.
    pub fn highest<'a>(&'a self, name: &'a str) -> &'a str {
        self.supports.get(family(name)).and_then(|v| v.last()).map_or(name, |v| &v.1.name)
    }
    pub fn gem(&self, name: &str) -> Option<&Gem> {
        self.gems.get(name)
    }
    /// Character level at which a skill can first be used.
    pub fn skill_level(&self, name: &str) -> u8 {
        self.gem(name).and_then(|g| SKILL_LEVEL.get(g.tier as usize)).copied().unwrap_or(1).max(1)
    }
    /// The highest level a skill gem can have for a character of this level, from uncut gems alone.
    pub fn gem_level(&self, level: u8) -> u8 {
        SKILL_LEVEL.iter().rposition(|l| *l <= level).unwrap_or(1).max(1) as u8
    }
    /// The uncut gem a skill is cut from.
    pub fn cut_from(&self, name: &str) -> Option<String> {
        let g = self.gem(name).filter(|g| g.tier > 0)?;
        match g.kind {
            GemKind::Skill => Some(format!("Uncut Skill Gem (Level {}) or higher", g.tier)),
            GemKind::Spirit => Some(format!("Uncut Spirit Gem (Level {}) or higher", g.tier)),
            GemKind::Support => None,
        }
    }
    /// Every version of a support up to the one a build names, lowest first.
    pub fn versions(&self, name: &str) -> Vec<Version> {
        match self.gem(name) {
            Some(g) if g.kind == GemKind::Support && g.tier > 0 => {
                let most = rank(name);
                self.supports[family(name)].iter().filter(|(rank, _)| *rank <= most).map(|(_, v)| v.clone()).collect()
            }
            _ => vec![Version { name: name.to_owned(), tier: 0, area: 0 }],
        }
    }
    /// The best version that drops at a level.
    pub fn version_at(&self, name: &str, level: u8) -> Option<Version> {
        self.versions(name).into_iter().rfind(|v| v.area <= level)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub name: String,
    /// Level of the Uncut Support Gem it needs. 0 for a lineage support, which only drops or is traded.
    pub tier: u8,
    pub area: u8,
}

fn split_rank(n: &str) -> (&str, u8) {
    if let Some((f, r)) = n.rsplit_once(' ')
        && let Some(i) = ["I", "II", "III", "IV", "V"].iter().position(|x| *x == r)
    {
        return (f, i as u8 + 1);
    }
    (n, 0)
}
/// `Chain III` belongs to the family `Chain`.
pub fn family(name: &str) -> &str {
    split_rank(name).0
}
pub fn rank(name: &str) -> u8 {
    split_rank(name).1
}
