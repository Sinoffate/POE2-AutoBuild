//! Reads Path of Building exports, and items copied in game.

use crate::build;
use crate::check::Unique;
use crate::data::{GameData, GemKind};
use crate::gear::Gear;
use crate::kit::is_kit;
use crate::log::Stamp;
use crate::over_time::Damage;
use crate::rotation::{Fight, Setting};
use base64::Engine;
use regex::Regex;
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::LazyLock;

pub type Result<T> = std::result::Result<T, String>;
const MAX_XML: u64 = 20 << 20;

#[derive(Clone, Debug, Default)]
pub struct Spec {
    /// The author's name for it. Empty when it has none.
    pub name: String,
    pub nodes: Vec<u32>,
    pub set1: Vec<u32>,
    pub set2: Vec<u32>,
    pub attributes: BTreeMap<u32, String>,
    /// The unique jewels in the sockets it takes.
    pub jewels: Vec<Unique>,
    /// Every jewel in the sockets it takes, by the socket.
    pub sockets: BTreeMap<u32, Item>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Where it is worn. Empty for a suggestion that is not tied to a slot.
    pub slot: String,
    pub name: String,
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub unique: bool,
    pub mods: Vec<String>,
    /// How many of `mods`, from the first, come with the base or from runes.
    #[serde(default)]
    pub implicits: usize,
    #[serde(default)]
    pub why: String,
    /// What to look for on the market, for an item whose `mods` are not written as in game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<Wanted>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Wanted {
    /// The kind of item, as in the item data.
    pub kind: String,
    /// The most important one first.
    pub stats: Vec<String>,
}

/// Everything in an export that a build guide needs.
#[derive(Clone, Debug, Default)]
pub struct Export {
    pub class: String,
    pub ascendancy: String,
    /// None when the export does not say.
    pub level: Option<u8>,
    pub main: usize,
    pub specs: Vec<Spec>,
    pub active: usize,
    pub groups: Vec<Vec<String>>,
    pub items: Vec<Item>,
    /// The author's names for all gem and item sets. Empty for one without a name.
    pub gem_sets: Vec<String>,
    pub item_sets: Vec<String>,
    /// The gem set and the item set in use.
    pub gem_set: usize,
    pub item_set: usize,
    /// The gem groups and the items of every set, when there are several.
    pub groups_by_set: Vec<Vec<Vec<String>>>,
    pub items_by_set: Vec<Vec<Item>>,
    /// The uniques of each item set, with those of its second weapon set.
    pub uniques: Vec<Vec<Unique>>,
    pub notes: String,
    pub stats: HashMap<String, f64>,
    pub fight: Fight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Origin {
    File(PathBuf),
    /// Pasted by the player.
    Code(String),
}

/// A character saved in Path of Building.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Import {
    pub at: Stamp,
    #[serde(default)]
    pub file: Option<String>,
    /// Where all of it can be read again.
    #[serde(default)]
    pub origin: Option<Origin>,
    pub level: u8,
    pub class: String,
    pub ascendancy: String,
    pub have: Vec<u32>,
    pub gems: Vec<Vec<String>>,
    /// The same gems with their numbers.
    #[serde(default)]
    pub owned: Vec<Owned>,
    pub stats: HashMap<String, f64>,
    /// What the character wears, by slot.
    #[serde(default)]
    pub gear: BTreeMap<String, Gear>,
    /// None when a version of the app before this one read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_maps: Option<ForMaps>,
    /// Its damage, as Path of Building worked it out. None when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<Damage>,
    /// The jewels in its passive tree, by the socket. None when a version of the app before this one read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jewels: Option<BTreeMap<u32, Item>>,
}
/// What only the list before maps needs of a saved character.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForMaps {
    /// What it took from the resistances to fire, cold and lightning, such as -50 in Act 6.
    pub penalty: f32,
    /// Its flasks and charms.
    pub kit: Vec<Item>,
    /// How many charms its belt holds.
    pub charm_slots: Option<u8>,
}

/// A gem that a character has.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Owned {
    pub name: String,
    /// With what corruption changed.
    pub level: u8,
    pub quality: u8,
    /// How many supports are with it.
    pub supports: u8,
}

/// Path of Building's marks for the colour of text.
static COLOUR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\^(x[0-9a-fA-F]{6}|\d)").unwrap());

/// Turns an export code into its XML.
pub fn decode(code: &str) -> Result<String> {
    let code: String = code
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD.decode(code.trim_end_matches('=')).map_err(|_| "That does not look like a Path of Building code.")?;
    let mut xml = String::new();
    flate2::read::ZlibDecoder::new(&bytes[..]).take(MAX_XML).read_to_string(&mut xml).map_err(|_| "The code is incomplete. Copy all of it and try again.")?;
    Ok(xml)
}
/// Turns XML into an export code, written as Path of Building does.
pub fn encode(xml: &str) -> String {
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
    // Nothing can go wrong while writing to memory.
    let bytes = z.write_all(xml.as_bytes()).and_then(|()| z.finish()).unwrap_or_default();
    base64::engine::general_purpose::URL_SAFE.encode(bytes)
}
/// Accepts either an export code or the XML of a saved build.
pub fn to_xml(text: &str) -> Result<String> {
    let text = text.trim();
    if text.starts_with('<') { Ok(text.to_owned()) } else { decode(text) }
}

pub(crate) fn ids(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}
pub(crate) fn find<'a, 'b>(n: Node<'a, 'b>, tag: &'static str) -> Option<Node<'a, 'b>> {
    n.descendants().find(|x| x.has_tag_name(tag))
}
pub(crate) fn all<'a, 'b: 'a>(n: Node<'a, 'b>, tag: &'static str) -> impl Iterator<Item = Node<'a, 'b>> + 'a {
    n.descendants().filter(move |x| x.has_tag_name(tag))
}
pub(crate) fn at<'a>(n: Node<'a, '_>, key: &str) -> &'a str {
    n.attribute(key).unwrap_or("")
}
fn number(n: Node, key: &str, other: usize) -> usize {
    at(n, key).parse().ok().filter(|x| *x > 0).unwrap_or(other)
}

pub(crate) fn open(xml: &str) -> Result<Document<'_>> {
    let doc = Document::parse(xml).map_err(|_| "The build could not be read.")?;
    if find(doc.root(), "PathOfBuilding2").is_none() || find(doc.root(), "Build").is_none() {
        return Err("That is not a Path of Exile 2 build.".into());
    }
    Ok(doc)
}
/// The gem groups of the skill set in use, enabled ones only when asked.
fn gem_groups(doc: &Document, enabled_only: bool) -> Vec<Vec<String>> {
    let Some(skills) = find(doc.root(), "Skills") else { return vec![] };
    groups_in(gem_set(doc).unwrap_or(skills), enabled_only)
}
/// The gem set in use. None when the build has no sets.
pub(crate) fn gem_set<'a>(doc: &'a Document) -> Option<Node<'a, 'a>> {
    let skills = find(doc.root(), "Skills")?;
    let sets: Vec<_> = all(skills, "SkillSet").collect();
    sets.iter().find(|s| at(**s, "id") == at(skills, "activeSkillSet")).or(sets.first()).copied()
}
fn groups_in(set: Node, enabled_only: bool) -> Vec<Vec<String>> {
    let on = |n: &Node| !enabled_only || at(*n, "enabled") != "false";
    all(set, "Skill").filter(on).map(|s| all(s, "Gem").filter(on).map(|g| at(g, "nameSpec").to_owned()).filter(|n| !n.is_empty()).collect::<Vec<_>>()).filter(|g| !g.is_empty()).collect()
}
/// Every gem of the skill set in use. One without a level is left out, because nothing can be said about it.
fn owned(doc: &Document) -> Vec<Owned> {
    let Some(set) = gem_set(doc).or_else(|| find(doc.root(), "Skills")) else { return vec![] };
    let is_support = |g: &Node| GameData::get().gem(at(*g, "nameSpec")).is_some_and(|g| g.kind == GemKind::Support);
    // Path of Building keeps the level that corruption added or took apart.
    let level = |g: Node| Some((at(g, "level").parse::<u8>().ok()? as i32 + at(g, "corruptLevel").parse::<i8>().unwrap_or(0) as i32).clamp(1, u8::MAX.into()) as u8);
    let one = |g: Node, supports| Some(Owned { name: at(g, "nameSpec").to_owned(), level: level(g)?, quality: at(g, "quality").parse().unwrap_or(0), supports });
    let group = |s: Node| {
        let supports = all(s, "Gem").filter(is_support).count().min(u8::MAX.into()) as u8;
        all(s, "Gem").filter_map(|g| one(g, if is_support(&g) { 0 } else { supports })).filter(|o| !o.name.is_empty()).collect::<Vec<_>>()
    };
    all(set, "Skill").flat_map(group).collect()
}
pub(crate) fn specs<'a>(doc: &'a Document) -> (Vec<Node<'a, 'a>>, usize) {
    let tree = find(doc.root(), "Tree");
    (tree.map(|t| all(t, "Spec").collect()).unwrap_or_default(), tree.map_or(1, |t| number(t, "activeSpec", 1)) - 1)
}
fn weapon_set(spec: Node, n: u8) -> Vec<u32> {
    let tag = format!("WeaponSet{n}");
    spec.children().find(|c| c.tag_name().name() == tag).map(|c| ids(at(c, "nodes"))).unwrap_or_default()
}

pub fn read_export(xml: &str) -> Result<Export> {
    let doc = open(xml)?;
    let build = find(doc.root(), "Build").unwrap();
    let (spec_nodes, active) = specs(&doc);
    let by_id = item_texts(&doc);
    let (mut read, mut left) = (HashMap::new(), MAX_IN_TREES);
    let specs = spec_nodes
        .into_iter()
        .map(|e| {
            let mut attributes = BTreeMap::new();
            if let Some(o) = find(e, "AttributeOverride") {
                for (k, n) in [("strNodes", "Strength"), ("dexNodes", "Dexterity"), ("intNodes", "Intelligence")] {
                    attributes.extend(ids(at(o, k)).into_iter().map(|i| (i, n.to_owned())));
                }
            }
            let (nodes, set1, set2) = (ids(at(e, "nodes")), weapon_set(e, 1), weapon_set(e, 2));
            // A jewel can stay in a socket that the tree does not take.
            let taken = |s: &Node| at(*s, "nodeId").parse().is_ok_and(|i| nodes.contains(&i) || set1.contains(&i) || set2.contains(&i));
            let jewels = uniques(&by_id, all(e, "Socket").take(MAX_SLOTS).filter(taken));
            let sockets = sockets(e, &by_id, &mut read, &mut left, |i| nodes.contains(&i) || set1.contains(&i) || set2.contains(&i));
            Spec { name: set_name(e), jewels, sockets, nodes, set1, set2, attributes }
        })
        .collect();
    let sets = |root, tag| find(doc.root(), root).map(|r| all(r, tag).take(MAX_STAGES).map(set_name).collect()).unwrap_or_default();
    let all_sets: Vec<_> = find(doc.root(), "Items").map(|r| all(r, "ItemSet").collect()).unwrap_or_default();
    let items = worn(&doc, &by_id).into_iter().map(|(slot, text)| Item { slot, ..read_item(&text) }).collect();
    let skill_sets: Vec<_> = find(doc.root(), "Skills").map(|r| all(r, "SkillSet").collect()).unwrap_or_default();
    let notes = find(doc.root(), "Notes").and_then(|n| n.text()).unwrap_or("");
    Ok(Export {
        class: at(build, "className").into(),
        ascendancy: at(build, "ascendClassName").into(),
        level: at(build, "level").parse::<u8>().ok().filter(|l| (1..=100).contains(l)),
        main: number(build, "mainSocketGroup", 1),
        specs,
        active,
        groups: gem_groups(&doc, true),
        items,
        gem_sets: sets("Skills", "SkillSet"),
        item_sets: sets("Items", "ItemSet"),
        gem_set: skill_sets.iter().position(|s| Some(*s) == gem_set(&doc)).unwrap_or(0),
        groups_by_set: if skill_sets.len() > 1 { skill_sets.iter().take(MAX_STAGES).map(|s| groups_in(*s, true)).collect() } else { vec![] },
        items_by_set: if all_sets.len() > 1 { items_by_set(&all_sets, &by_id) } else { vec![] },
        item_set: all_sets.iter().position(|s| Some(*s) == item_set(&doc)).unwrap_or(0),
        uniques: all_sets.iter().take(MAX_STAGES).map(|s| uniques(&by_id, all(*s, "Slot"))).collect(),
        notes: COLOUR.replace_all(notes, "").trim().chars().take(6000).collect(),
        stats: stats(build),
        fight: fight(&doc),
    })
}

/// The settings in use.
fn config<'a>(doc: &'a Document) -> Option<Node<'a, 'a>> {
    let config = find(doc.root(), "Config")?;
    let sets: Vec<_> = all(config, "ConfigSet").collect();
    Some(sets.iter().find(|s| at(**s, "id") == at(config, "activeConfigSet")).or(sets.first()).copied().unwrap_or(config))
}
fn for_maps(doc: &Document, worn: &[(String, String)]) -> ForMaps {
    // Path of Building does not write a setting down that is at its default, which is what maps take.
    const DEFAULT: f32 = -60.0;
    let penalty = config(doc).and_then(|c| all(c, "Input").find(|i| at(*i, "name") == "resistancePenalty")).and_then(|i| at(i, "number").parse().ok());
    let slots = |t: &str| t.lines().find_map(|l| l.trim().strip_prefix("Charm Slots: ")?.parse().ok()).filter(|n| *n <= 6);
    ForMaps {
        penalty: penalty.filter(|p| (DEFAULT..=0.0).contains(p)).unwrap_or(DEFAULT),
        kit: worn.iter().filter(|(slot, _)| is_kit(slot)).take(MAX_KIT).map(|(slot, text)| Item { slot: slot.clone(), ..read_item(text) }).collect(),
        charm_slots: worn.iter().find(|(slot, _)| slot == "Belt").and_then(|(_, text)| slots(text)),
    }
}

/// How the author plays it, by what is switched on.
fn fight(doc: &Document) -> Fight {
    let on = |n: &Node| at(*n, "enabled") != "false";
    let marked = gem_set(doc).or(find(doc.root(), "Skills")).into_iter().flat_map(|s| all(s, "Skill")).filter(on).filter(|s| at(*s, "includeInFullDPS") == "true");
    let full = marked.flat_map(|s| all(s, "Gem")).filter(on).map(|g| (at(g, "nameSpec").to_owned(), at(g, "count").parse().unwrap_or(1))).filter(|g| !g.0.is_empty()).collect();
    let charms = item_set(doc).is_some_and(|set| all(set, "Slot").any(|s| at(s, "name").starts_with("Charm ") && at(s, "active") == "true"));
    let settings = config(doc).into_iter().flat_map(|c| all(c, "Input")).filter_map(|i| {
        let value = match (i.attribute("boolean"), i.attribute("number")) {
            (Some(b), _) => Setting::On(b == "true"),
            (_, n) => Setting::Count(n?.parse().ok()?),
        };
        Some((at(i, "name").to_owned(), value))
    });
    Fight::new(full, charms, settings)
}

/// The text of every item, by its number.
pub(crate) fn item_texts<'a>(doc: &'a Document) -> HashMap<&'a str, String> {
    let text = |e: Node| e.descendants().filter_map(|t| if t.is_text() { t.text() } else { None }).flat_map(str::chars).take(MAX_ITEM).collect();
    find(doc.root(), "Items").map(|root| all(root, "Item").map(|e| (at(e, "id"), text(e))).collect()).unwrap_or_default()
}
/// The item set in use.
pub(crate) fn item_set<'a>(doc: &'a Document) -> Option<Node<'a, 'a>> {
    let root = find(doc.root(), "Items")?;
    let sets: Vec<_> = all(root, "ItemSet").collect();
    sets.iter().find(|s| at(**s, "id") == at(root, "activeItemSet")).or(sets.first()).copied()
}
/// The author's name for a tree, a gem set or an item set. Path of Building calls one without a name "Default".
fn set_name(set: Node) -> String {
    build::plain(&COLOUR.replace_all(at(set, "title"), ""), 60).filter(|n| n != "Default" && n.chars().any(char::is_alphanumeric)).unwrap_or_default()
}
/// The uniques in these slots or sockets. One item in two slots is still one item.
fn uniques<'a>(by_id: &HashMap<&str, String>, places: impl Iterator<Item = Node<'a, 'a>>) -> Vec<Unique> {
    let mut seen = HashSet::new();
    let new = places.map(|p| at(p, "itemId")).filter(|i| seen.insert(*i)).filter_map(|i| by_id.get(i));
    new.filter(|t| t.trim_start().get(..14).is_some_and(|r| r.eq_ignore_ascii_case("Rarity: UNIQUE"))).take(MAX_UNIQUES).map(|t| read_item(t)).map(|i| Unique { name: i.name, base: i.base }).collect()
}

/// The jewels of a tree, by the socket. One can stay in a socket that the tree does not take. Trees share most of their jewels, so
/// `read` keeps each one after the first time, and all trees together have at most `left`.
fn sockets<'a>(spec: Node<'a, 'a>, by_id: &HashMap<&str, String>, read: &mut HashMap<&'a str, Item>, left: &mut usize, taken: impl Fn(u32) -> bool) -> BTreeMap<u32, Item> {
    let mut jewels = BTreeMap::new();
    for s in all(spec, "Socket").take(MAX_SLOTS) {
        let id = at(s, "itemId");
        let (Some(node), Some(text)) = (at(s, "nodeId").parse().ok().filter(|i| taken(*i)), by_id.get(id)) else { continue };
        if *left == 0 || jewels.len() == MAX_SOCKETS {
            break;
        }
        *left -= 1;
        jewels.insert(node, read.entry(id).or_insert_with(|| read_item(text)).clone());
    }
    jewels
}

/// The items of every set. Sets share most of their items, so each one is read once.
fn items_by_set(sets: &[Node], by_id: &HashMap<&str, String>) -> Vec<Vec<Item>> {
    let (mut read, mut left) = (HashMap::new(), MAX_IN_SETS);
    let mut one = |s: &Node| {
        let mut items = vec![];
        for e in all(*s, "Slot").filter(|e| !at(*e, "name").contains("Swap")).take(MAX_SLOTS) {
            let Some(text) = by_id.get(at(e, "itemId")).filter(|_| left > 0) else { continue };
            left -= 1;
            let item: &Item = read.entry(at(e, "itemId").to_owned()).or_insert_with(|| read_item(text));
            items.push(Item { slot: at(e, "name").to_owned(), ..item.clone() });
        }
        items
    };
    sets.iter().take(MAX_STAGES).map(&mut one).collect()
}

/// The slots of the item set in use, with the text of what is in them.
pub(crate) fn worn(doc: &Document, by_id: &HashMap<&str, String>) -> Vec<(String, String)> {
    let Some(set) = item_set(doc) else { return vec![] };
    all(set, "Slot").filter_map(|e| Some((at(e, "name").to_owned(), by_id.get(at(e, "itemId"))?.clone()))).take(MAX_SLOTS).collect()
}

pub(crate) fn read_item(text: &str) -> Item {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[^}]*\}").unwrap());
    static VARIANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{variant:([\d,]+)\}").unwrap());
    static META: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(Unique ID|Item Level|LevelReq|Implicits|Quality|Sockets|Rune|Variant|Selected|Crafted|Prefix|Suffix|League|Source|Armour|Evasion|Energy Shield|Runic Ward|Spirit|Limited|Radius|Has |Corrupted|Requires|Catalyst|Charm|Item Class|Note|Influence|ArmourData|EvasionData|EnergyShieldData|Version|Talisman|Foil)[^+%]*(:|$)").unwrap()
    });
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|x| !x.is_empty()).collect();
    // Path of Building keeps the lines of every version of a unique, marked with the versions that have them.
    let selected: Vec<&str> = lines.iter().filter(|l| l.starts_with("Selected ")).filter_map(|l| Some(l.split_once(": ")?.1)).collect();
    let in_use = |l: &str| selected.is_empty() || VARIANT.captures(l).is_none_or(|c| c[1].split(',').any(|v| selected.contains(&v.trim())));
    let clean = |l: &str| Some(TAG.replace_all(l, "").trim().chars().take(MAX_LINE).collect::<String>()).filter(|l| !l.is_empty());

    let rarity = lines.first().and_then(|x| x.strip_prefix("Rarity: ")).unwrap_or("").to_uppercase();
    // A foil unique is a relic.
    let unique = rarity == "UNIQUE" || rarity == "RELIC";
    let named = rarity == "RARE" || unique;
    let rest = &lines[lines.len().min(if named { 3 } else { 2 })..];
    // Everything after this line is a modifier. Exports without it are sorted by how the lines look.
    let count = rest.iter().enumerate().find_map(|(i, l)| Some((i + 1, l.strip_prefix("Implicits: ")?.parse::<usize>().ok()?)));
    let (mods, implicits) = match count {
        Some((from, n)) => {
            let end = |l: &&str| !matches!(*l, "Corrupted" | "Twice Corrupted" | "Mirrored" | "Sanctified" | "Split" | "Unidentified");
            let read = |l: &[&str]| l.iter().filter(|l| end(l) && in_use(l)).filter_map(|l| clean(l)).collect::<Vec<_>>();
            let (base, own) = rest[from..].split_at(n.min(rest.len() - from));
            let base = read(base);
            let n = base.len();
            (base.into_iter().chain(read(own)).collect(), n)
        }
        None => (rest.iter().filter(|l| in_use(l)).filter_map(|l| clean(l)).filter(|l| !META.is_match(l)).collect::<Vec<_>>(), 0),
    };
    let name = |i: usize| lines.get(i).and_then(|l| clean(l));
    Item { name: name(1).unwrap_or("Item".into()), base: if named { name(2).unwrap_or_default() } else { String::new() }, unique, implicits, mods: mods.into_iter().take(MAX_MODS).collect(), ..Default::default() }
}
impl Item {
    pub(crate) fn limit(&mut self) {
        self.mods.truncate(MAX_MODS);
        for t in self.mods.iter_mut().chain([&mut self.name, &mut self.base]) {
            if let Some((end, _)) = t.char_indices().nth(MAX_LINE) {
                t.truncate(end);
            }
        }
    }
}
/// Shared builds can hold anything, so the number of lines and their length have a limit.
const MAX_MODS: usize = 24;
const MAX_LINE: usize = 300;
/// Uniques in one item set or tree. There are about 20 slots.
pub(crate) const MAX_UNIQUES: usize = 30;
/// Trees, gem sets or item sets. Real builds have about ten.
pub(crate) const MAX_STAGES: usize = 40;
/// Items in all sets together. Ten full sets have about 200.
const MAX_IN_SETS: usize = 600;
/// One item can be named in any number of slots, and each gets a copy.
const MAX_SLOTS: usize = 200;
/// Jewels in all trees together, where one in two trees counts twice.
const MAX_IN_TREES: usize = 2000;
/// Jewels in one tree. The whole tree has 63 sockets.
pub(crate) const MAX_SOCKETS: usize = 80;
/// Flasks and charms. There are two and up to six.
const MAX_KIT: usize = 8;
/// Characters of one item. A real one has about a thousand.
const MAX_ITEM: usize = 20_000;

/// The numbers that Path of Building worked out when it was saved.
fn stats(build: Node) -> HashMap<String, f64> {
    stats_of(build, "PlayerStat")
}
fn stats_of(build: Node, tag: &'static str) -> HashMap<String, f64> {
    all(build, tag).filter_map(|p| Some((at(p, "stat").to_owned(), at(p, "value").parse().ok()?))).collect()
}

/// Reads your own character. `at` is when it was saved.
pub fn read_import(xml: &str, at_time: Stamp, file: Option<String>) -> Result<Import> {
    let doc = open(xml)?;
    let build = find(doc.root(), "Build").unwrap();
    let (specs, active) = specs(&doc);
    let mut have = vec![];
    if let Some(s) = specs.get(active).or(specs.first()) {
        have = ids(at(*s, "nodes"));
        have.extend(weapon_set(*s, 1));
        have.extend(weapon_set(*s, 2));
    }
    let mut seen = HashSet::new();
    have.retain(|i| seen.insert(*i));
    let by_id = item_texts(&doc);
    let worn = worn(&doc, &by_id);
    let jewels = specs.get(active).or(specs.first()).map(|s| sockets(*s, &by_id, &mut HashMap::new(), &mut MAX_SOCKETS.clone(), |i| have.contains(&i))).unwrap_or_default();
    Ok(Import {
        at: at_time,
        file,
        origin: None,
        level: number(build, "level", 1).min(100) as u8,
        jewels: Some(jewels),
        class: at(build, "className").into(),
        ascendancy: Some(at(build, "ascendClassName")).filter(|a| *a != "None").unwrap_or("").into(),
        have,
        gems: gem_groups(&doc, false),
        owned: owned(&doc),
        for_maps: Some(for_maps(&doc, &worn)),
        gear: worn.into_iter().filter_map(|(slot, text)| Some((slot, Gear::from_pob(&text)?))).collect(),
        damage: Damage::read(&stats(build), &stats_of(build, "MinionStat"), main_skill(&doc, build)),
        stats: stats(build),
    })
}
/// The skill that the damage is for, which the player chose. Empty when it is not from a gem.
fn main_skill(doc: &Document, build: Node) -> String {
    let set = gem_set(doc).or_else(|| find(doc.root(), "Skills"));
    let Some(group) = set.and_then(|s| all(s, "Skill").nth(number(build, "mainSocketGroup", 1) - 1)) else { return String::new() };
    let is_support = |g: &Node| GameData::get().gem(at(*g, "nameSpec")).is_some_and(|g| g.kind == GemKind::Support);
    let skills: Vec<_> = all(group, "Gem").filter(|g| at(*g, "enabled") != "false" && !is_support(g)).map(|g| at(g, "nameSpec")).collect();
    skills.get(number(group, "mainActiveSkill", 1) - 1).or(skills.first()).and_then(|n| crate::build::plain(n, 60)).unwrap_or_default()
}

/// A weapon copied in game with Ctrl+C.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub class: String,
    pub name: String,
    pub physical_dps: u32,
}
pub fn read_weapon(text: &str) -> Option<Weapon> {
    static CLASS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Item Class: (.+?)\r?$").unwrap());
    static PHYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Physical Damage: (\d+)-(\d+)").unwrap());
    static SPEED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^Attacks per Second: ([\d.]+)").unwrap());
    let class = CLASS.captures(text)?[1].to_owned();
    let speed: f64 = SPEED.captures(text)?[1].parse().ok()?;
    let avg = PHYS.captures(text).map_or(0.0, |d| (d[1].parse::<f64>().unwrap_or(0.0) + d[2].parse::<f64>().unwrap_or(0.0)) / 2.0);
    let head = text.split("----").next()?.trim();
    Some(Weapon { class, name: head.lines().skip(2).map(str::trim).collect::<Vec<_>>().join(" "), physical_dps: (avg * speed).round() as u32 })
}
