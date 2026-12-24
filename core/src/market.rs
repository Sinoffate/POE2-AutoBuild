//! Searches on the game's trade site.
//!
//! The app never asks the site anything. It only makes a link that opens there with the search filled in. The format of
//! that link is not documented: it ends in the search as JSON, packed with gzip and base64, the way the site itself does.

use crate::gear::Gear;
use crate::items::{Base, ItemData, Origin};
use crate::pob::Item;
use base64::Engine;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::LazyLock;

/// The league to search when the person has not chosen one.
pub const LEAGUE: &str = "Conquerors of Wraeclast";
pub const LEAGUES: [&str; 4] = [LEAGUE, "HC Conquerors of Wraeclast", "Standard", "Hardcore"];

/// Kinds of item: the name in the item data, and the site's name.
pub const KINDS: [(&str, &str); 37] = [
    ("Weapon", "weapon"),
    ("Bow", "weapon.bow"),
    ("Claw", "weapon.claw"),
    ("Crossbow", "weapon.crossbow"),
    ("Dagger", "weapon.dagger"),
    ("Fishing Rod", "weapon.rod"),
    ("Flail", "weapon.flail"),
    ("One Hand Axe", "weapon.oneaxe"),
    ("One Hand Mace", "weapon.onemace"),
    ("One Hand Sword", "weapon.onesword"),
    ("Quarterstaff", "weapon.warstaff"),
    ("Sceptre", "weapon.sceptre"),
    ("Spear", "weapon.spear"),
    ("Staff", "weapon.staff"),
    ("Talisman", "weapon.talisman"),
    ("Trap", "weapon.trap"),
    ("Two Hand Axe", "weapon.twoaxe"),
    ("Two Hand Mace", "weapon.twomace"),
    ("Two Hand Sword", "weapon.twosword"),
    ("Wand", "weapon.wand"),
    ("Armour", "armour"),
    ("Body Armour", "armour.chest"),
    ("Boots", "armour.boots"),
    ("Buckler", "armour.buckler"),
    ("Focus", "armour.focus"),
    ("Gloves", "armour.gloves"),
    ("Helmet", "armour.helmet"),
    ("Quiver", "armour.quiver"),
    ("Shield", "armour.shield"),
    ("Amulet", "accessory.amulet"),
    ("Belt", "accessory.belt"),
    ("Ring", "accessory.ring"),
    ("Jewel", "jewel"),
    ("Flask", "flask"),
    ("Life Flask", "flask.life"),
    ("Mana Flask", "flask.mana"),
    ("Charm", "flask"),
];

#[derive(Debug, Deserialize)]
pub struct Unique {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "b")]
    pub base: String,
}
#[derive(Debug, Deserialize)]
pub struct TradeStat {
    #[serde(rename = "i")]
    pub id: u32,
    /// As the site writes it, with `#` for a number.
    #[serde(rename = "n")]
    pub text: String,
}
#[derive(Debug, Deserialize)]
pub struct Market {
    pub uniques: Vec<Unique>,
    pub stats: Vec<TradeStat>,
}
impl Market {
    /// Read when it is first needed.
    pub fn get() -> &'static Market {
        static DATA: LazyLock<Market> = LazyLock::new(|| serde_json::from_str(include_str!("../data/market.json")).expect("market data"));
        &DATA
    }
}

/// One stat to search for. Any of `ids` will do, because the site has a few stats twice under the same name.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub text: String,
    pub ids: Vec<u32>,
    pub min: Option<f32>,
    /// Searched for, and not only offered.
    pub on: bool,
}

impl Filter {
    /// Such as "108 to maximum Life".
    fn words(&self) -> String {
        let text = self.text.replace(" (Local)", "").replace(" (Global)", "");
        let Some(min) = self.min else { return text };
        text.replacen("Adds # to #", "#", 1).replacen('#', &min.to_string(), 1)
    }
}
/// How good the value of a stat is, from 0 to 1, next to the best modifier this base can have.
fn roll(f: &Filter, base: &Base) -> Option<f32> {
    let mods = ItemData::get().mods.iter().filter(|m| m.origin == Origin::Item && m.fits(base));
    let best = mods.flat_map(|m| &m.stats).filter(|s| f.ids.contains(&s.1)).filter_map(|s| stat(&s.0, &[base])?.min).max_by(f32::total_cmp)?;
    Some((f.min? / best).min(1.0))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    /// Only for a unique.
    pub name: Option<String>,
    pub base: Option<String>,
    /// Look for this base only, and not for every item of the kind. A unique is always searched with its base.
    pub only_base: bool,
    /// A kind from `KINDS`, or empty for any.
    pub kind: String,
    pub filters: Vec<Filter>,
    /// Only what a character of this level can wear.
    pub level: Option<u8>,
    /// Lines that are not searched, and why.
    pub left_out: Vec<(String, &'static str)>,
}

/// What a typed text can mean.
#[derive(Clone, Debug)]
pub enum Hit {
    Unique(&'static Unique),
    Base(&'static Base),
    Stat(Filter),
}

/// The text of a line with `#` for every number, and the numbers. A range counts as its lowest number.
pub(crate) fn shape(line: &str) -> (String, Vec<Option<f32>>) {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([+-]?)(?:\(([+-]?\d+(?:\.\d+)?)\s*[-–]\s*([+-]?\d+(?:\.\d+)?)\)|(\d+(?:\.\d+)?)|#)").unwrap());
    let mut numbers = vec![];
    let line = [" (Local)", " (Global)", " (Charm)", " (Flask)"].iter().fold(line.to_owned(), |l, mark| l.replace(mark, ""));
    let text = NUMBER.replace_all(&line, |c: &regex::Captures| {
        let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<f32>().ok());
        let low = n(4).or_else(|| Some(n(2)?.min(n(3)?)));
        numbers.push(low.map(|v| if &c[1] == "-" { -v } else { v }));
        "#"
    });
    (text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(), numbers)
}

struct Index {
    text: HashMap<u32, &'static str>,
    /// Stats by the shape of their text, on the site and on items.
    by_shape: HashMap<String, Vec<u32>>,
    /// Those that ordinary items can have.
    common: HashSet<u32>,
}
static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let text: HashMap<u32, &str> = Market::get().stats.iter().map(|s| (s.id, s.text.as_str())).collect();
    let mut by_shape: HashMap<String, Vec<u32>> = HashMap::new();
    let on_items = ItemData::get().mods.iter().flat_map(|m| &m.stats).map(|s| (s.0.as_str(), s.1));
    for (line, id) in Market::get().stats.iter().map(|s| (s.text.as_str(), s.id)).chain(on_items).filter(|(_, id)| text.contains_key(id)) {
        let ids = by_shape.entry(shape(line).0).or_default();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let common = ItemData::get().mods.iter().filter(|m| m.origin == Origin::Item).flat_map(|m| m.stats.iter().map(|s| s.1)).collect();
    Index { text, by_shape, common }
});

/// A line of an item, matched to one of the site's stats.
pub struct Match {
    /// As the site writes it.
    pub text: &'static str,
    pub ids: Vec<u32>,
    /// Below zero when the line says the opposite of the site, such as reduced for increased. None if it has no number.
    pub value: Option<f32>,
}

/// Finds a line of an item among the site's stats. The bases it can be on tell apart two that read the same, such as the attack speed
/// of a weapon and of its owner.
pub fn matched(line: &str, bases: &[&Base]) -> Option<Match> {
    let (key, numbers) = shape(line);
    let opposite = || INDEX.by_shape.get(&key.replace("reduced", "increased").replace(" less ", " more "));
    // A number that the site writes out has to be the same one.
    let same = |id: &&u32| {
        let (k, n) = shape(INDEX.text[*id]);
        k != key || n.iter().zip(&numbers).all(|(site, line)| site.is_none() || site == line)
    };
    let mut ids: Vec<u32> = INDEX.by_shape.get(&key).or_else(opposite)?.iter().filter(same).copied().collect();
    if ids.len() > 1 {
        // The site marks a few by the kind of item, such as the duration of a charm and of a flask.
        let marked = |id: &u32| bases.iter().any(|b| INDEX.text[id].ends_with(&format!("({})", b.kind)));
        let fitting: Vec<u32> = ids.iter().copied().filter(|id| marked(id) || ItemData::get().mods.iter().any(|m| m.stats.iter().any(|s| s.1 == *id) && bases.iter().any(|b| m.fits(b)))).collect();
        if !fitting.is_empty() {
            ids = fitting;
        }
    }
    // The site can also write the same thing a little differently, such as "increased Duration (Charm)".
    let lowers = |text: &str| ["reduced", " less ", "slower"].iter().any(|w| text.contains(w));
    let text = INDEX.text[ids.first()?];
    let (site, open) = shape(text);
    let mut values = numbers.iter().zip(&open).filter(|(_, site)| site.is_none()).filter_map(|(n, _)| *n);
    let value = if site.contains("# to #") { values.next().and_then(|a| Some((a + values.next()?) / 2.0)) } else { values.next() };
    Some(Match { text, ids, value: value.filter(|v| v.is_finite()).map(|v| if lowers(&site) == lowers(&key) { v } else { -v }) })
}

/// The stat to search for to find an item with this line.
pub fn stat(line: &str, bases: &[&Base]) -> Option<Filter> {
    let m = matched(line, bases)?;
    // "25% reduced" is searched as "increased" with a number below zero, so a minimum would find the wrong ones.
    let min = m.value.filter(|v| *v > 0.0).map(|v| if line.contains(['–', '(']) { trim(v) } else { below(v) });
    Some(Filter { text: m.text.to_owned(), ids: m.ids, min, on: false })
}

/// A minimum somewhat below a value, so that the search also finds items that are nearly as good.
fn below(v: f32) -> f32 {
    if v < 5.0 { v } else { trim(v * 0.8) }
}
fn trim(v: f32) -> f32 {
    if v < 10.0 { (v * 10.0).floor() / 10.0 } else { v.floor() }
}

/// How much a stat matters, the lowest number first. None is for those that only refine a search.
pub fn rank(text: &str) -> Option<usize> {
    const MAIN: [&[&str]; 5] = [
        &["movement speed"],
        &["to level of", "to spirit"],
        &["increased physical damage", "increased spell damage", "to maximum life", "extra"],
        &["critical", "attack speed", "cast speed", "physical damage", "elemental damage", "fire damage", "cold damage", "lightning damage", "chaos damage", "magnitude", "energy shield", "evasion", "armour"],
        &["resistance"],
    ];
    let text = text.to_lowercase();
    MAIN.iter().position(|w| w.iter().any(|w| text.contains(w)))
}
/// Why a line is left out of a search.
pub const NOT_KNOWN: &str = "the trade site has no such stat that we know of";
/// Searching for every stat of an item finds nothing, so only this many are asked for at first.
const ASKED: usize = 3;

/// The kind of item that a base is, by its name in `KINDS`.
pub fn kind_of(base: &Base) -> &str {
    let buckler = base.tags.iter().any(|t| t == "buckler");
    match (base.kind.as_str(), base.sub_kind.as_str()) {
        ("Staff", "Warstaff") => "Quarterstaff",
        ("Shield", _) if buckler => "Buckler",
        ("Flask", "Life") => "Life Flask",
        ("Flask", "Mana") => "Mana Flask",
        (k, _) => k,
    }
}
/// The base of an item that is not unique.
pub(crate) fn base_of(item: &Item) -> Option<&'static Base> {
    // The name of a magic item has its base in the middle.
    ItemData::get().base(&item.base).or_else(|| if item.base.is_empty() { base_in(&item.name) } else { None })
}
fn known_kind(kind: &str) -> String {
    KINDS.iter().find(|k| k.0 == kind).map_or("", |k| k.0).to_owned()
}

/// The base of a magic item, which is in the middle of its name.
pub fn base_in(name: &str) -> Option<&'static Base> {
    ItemData::get().bases.iter().filter(|b| name.contains(&b.name)).max_by_key(|b| b.name.len())
}

impl Search {
    /// A search for something like this item.
    pub fn like(item: &Item) -> Search {
        if item.unique {
            // An older export can name a base that the unique no longer has.
            let known: Vec<_> = Market::get().uniques.iter().filter(|u| u.name == item.name).collect();
            let base = known.iter().find(|u| u.base == item.base).or(known.first()).map_or(&item.base, |u| &u.base);
            let mut s = Search { name: Some(item.name.clone()), base: Some(base.clone()).filter(|b| !b.is_empty()), only_base: true, ..Default::default() };
            s.read(&item.mods, item.implicits, ItemData::get().base(base).as_slice());
            return s;
        }
        let data = ItemData::get();
        let base = base_of(item);
        let mut s = Search { base: base.map(|b| b.name.clone()), ..Default::default() };
        if let Some(w) = &item.search {
            s.kind = known_kind(&w.kind);
            s.read(&w.stats, 0, &data.bases.iter().filter(|b| !b.special && kind_of(b) == w.kind).collect::<Vec<_>>());
        } else {
            let slot = item.slot.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
            s.kind = known_kind(base.map_or(slot, kind_of));
            s.read(&item.mods, item.implicits, base.as_slice());
        }
        // Flasks and charms have two modifiers at most, and none of those that matter on gear.
        let kit = base.is_some_and(|b| matches!(b.kind.as_str(), "Flask" | "Charm"));
        s.ask_for(|f| if kit { Some(0) } else { rank(&f.text) });
        // What a charm does comes from its base. A flask with nothing to look for would find every flask.
        s.only_base = kit && (base.is_some_and(|b| b.kind == "Charm") || !s.filters.iter().any(|f| f.on));
        s
    }

    /// A search that shows what an item copied in game sells for: others of its kind with its best modifiers.
    /// Gives nothing for an item that is not identified yet, or of a kind the site does not have.
    pub fn similar(gear: &Gear) -> Option<Search> {
        if gear.unidentified || (known_kind(&gear.kind).is_empty() && !gear.unique) {
            return None;
        }
        // What the base and runes give comes first in an item, and is not searched.
        let given = gear.given();
        let mods = given.iter().chain(gear.own_mods(&given)).cloned().collect();
        let item = Item { name: gear.name.clone(), base: gear.base.clone(), mods, implicits: given.len(), unique: gear.unique, ..Default::default() };
        let mut s = Search::like(&item);
        if gear.unique {
            return Some(s);
        }
        s.kind = known_kind(&gear.kind);
        let base = ItemData::get().base(&gear.base);
        // A poor roll of a good modifier is worth less than a good roll of a lesser one.
        s.ask_for(|f| {
            let worth = rank(&f.text).map_or(1.0, |r| 6.0 - r as f32) * base.and_then(|b| roll(f, b)).unwrap_or(0.5);
            Some((-worth * 1000.0) as i32)
        });
        // What a charm does comes from its base. Without modifiers, only the base itself can be worth something.
        s.only_base = s.base.is_some() && (s.kind == "Charm" || !s.filters.iter().any(|f| f.on));
        Some(s)
    }

    /// What it searches for, in words.
    pub fn words(&self) -> String {
        let what = self.name.as_ref().or(self.base.as_ref().filter(|_| self.only_base)).unwrap_or(&self.kind);
        self.least().map_or_else(|| what.clone(), |least| format!("{what} with at least {least}"))
    }
    /// The stats it asks for, with their lowest numbers.
    pub fn least(&self) -> Option<String> {
        let on: Vec<String> = self.filters.iter().filter(|f| f.on).map(Filter::words).collect();
        (!on.is_empty()).then(|| on.join(", "))
    }

    /// Asks for only a few of the stats, the ones for which `order` gives the lowest numbers, and puts them first.
    fn ask_for<T: Ord>(&mut self, order: impl Fn(&Filter) -> Option<T>) {
        // Without a minimum, a line such as "10% reduced Movement Speed" would ask for any movement speed.
        let clear = |f: &Filter| f.min.is_some() || !f.text.contains('#');
        let mut main: Vec<(T, usize)> = self.filters.iter().enumerate().filter(|(_, f)| clear(f)).filter_map(|(i, f)| Some((order(f)?, i))).collect();
        main.sort_unstable();
        self.filters.iter_mut().for_each(|f| f.on = false);
        for (_, i) in main.into_iter().take(ASKED) {
            self.filters[i].on = true;
        }
        self.filters.sort_by_key(|f| !f.on);
    }

    fn read(&mut self, lines: &[String], implicits: usize, bases: &[&Base]) {
        for (i, line) in lines.iter().enumerate() {
            if i < implicits {
                self.left_out.push((line.clone(), "comes with the base or from a rune"));
            } else if let Some(f) = stat(line, bases) {
                self.add(f);
            } else {
                self.left_out.push((line.clone(), NOT_KNOWN));
            }
        }
    }

    /// Adds a stat, unless it is there already.
    pub fn add(&mut self, f: Filter) {
        match self.filters.iter_mut().find(|x| x.ids == f.ids) {
            Some(x) => x.on |= f.on,
            None => self.filters.push(f),
        }
    }

    pub fn from_hit(hit: Hit) -> Search {
        match hit {
            Hit::Unique(u) => Search { name: Some(u.name.clone()), base: Some(u.base.clone()), only_base: true, ..Default::default() },
            Hit::Base(b) => Search { base: Some(b.name.clone()), only_base: true, kind: known_kind(kind_of(b)), ..Default::default() },
            Hit::Stat(f) => Search { filters: vec![f], ..Default::default() },
        }
    }

    /// The search as the site stores it.
    pub fn query(&self) -> Value {
        let filter = |id: &u32, f: &Filter| {
            let mut v = json!({"id": format!("explicit.stat_{id}")});
            if let Some(min) = f.min {
                // Through text, because 5.4 as an `f32` would come out as 5.400000095367432.
                v["value"] = json!({"min": min.to_string().parse::<f64>().unwrap_or_default()});
            }
            v
        };
        let on = || self.filters.iter().filter(|f| f.on);
        let all: Vec<Value> = on().filter(|f| f.ids.len() == 1).map(|f| filter(&f.ids[0], f)).collect();
        let mut stats = vec![json!({"type": "and", "filters": all})];
        stats.extend(on().filter(|f| f.ids.len() > 1).map(|f| json!({"type": "count", "value": {"min": 1}, "filters": f.ids.iter().map(|id| filter(id, f)).collect::<Vec<_>>()})));

        let mut q = json!({"status": {"option": "available"}, "stats": stats});
        if let Some(base) = self.base.as_ref().filter(|_| self.only_base || self.name.is_some()) {
            q["type"] = json!(base);
        }
        if let Some(name) = &self.name {
            q["name"] = json!(name);
            q["filters"] = json!({});
        } else {
            // A rune or another currency is of none of the rarities that items have.
            let item = !self.only_base || self.base.as_ref().is_none_or(|b| ItemData::get().base(b).is_some());
            let mut kind = if item { json!({"rarity": {"option": "nonunique"}}) } else { json!({}) };
            if let Some(k) = KINDS.iter().find(|k| k.0 == self.kind) {
                kind["category"] = json!({"option": k.1});
            }
            q["filters"] = if item { json!({"type_filters": {"filters": kind}}) } else { json!({}) };
        }
        if let Some(level) = self.level {
            // A link without `disabled` opened with no level set. Path of Building writes it for this group too.
            q["filters"]["req_filters"] = json!({"disabled": false, "filters": {"lvl": {"max": level}}});
        }
        q
    }

    /// A link that opens the trade site with this search filled in.
    pub fn link(&self, league: &str) -> String {
        let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::best());
        let packed = z.write_all(self.query().to_string().as_bytes()).and_then(|()| z.finish()).expect("writing to memory");
        let league = Some(league.trim()).filter(|l| !l.is_empty()).unwrap_or(LEAGUE);
        format!("https://www.pathofexile.com/trade2/search/poe2/{}/{}", escape(league), base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed))
    }
}

pub(crate) fn escape(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Uniques, bases and stats that have every typed word, the closest ones first.
pub fn find(text: &str, most: usize) -> Vec<Hit> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    if text.len() < 2 {
        return vec![];
    }
    // `rare` puts the names that few people look for behind the others.
    let pick = |names: Vec<&'static str>, rare: &dyn Fn(usize) -> bool| {
        let mut hits: Vec<(bool, bool, usize, usize)> =
            (0..names.len()).map(|i| (names[i].to_lowercase(), i)).filter(|(n, _)| words.iter().all(|w| n.contains(w))).map(|(n, i)| (rare(i), !n.contains(&text), n.len(), i)).collect();
        hits.sort_unstable();
        hits.into_iter().take(most).map(|h| h.3).collect::<Vec<_>>()
    };
    let m = Market::get();
    let bases: Vec<&'static Base> = ItemData::get().bases.iter().filter(|b| !b.special).collect();
    let mut stats: Vec<Filter> = vec![];
    let mut place: HashMap<&str, usize> = HashMap::new();
    for s in &m.stats {
        let i = *place.entry(&s.text).or_insert(stats.len());
        match stats.get_mut(i) {
            Some(f) => f.ids.push(s.id),
            None => stats.push(Filter { text: s.text.clone(), ids: vec![s.id], min: None, on: true }),
        }
    }
    let uniques = pick(m.uniques.iter().map(|u| u.name.as_str()).collect(), &|_| false).into_iter().map(|i| Hit::Unique(&m.uniques[i]));
    let found = pick(bases.iter().map(|b| b.name.as_str()).collect(), &|_| false).into_iter().map(|i| Hit::Base(bases[i]));
    let mut place: Vec<(usize, &str)> = place.into_iter().map(|(t, i)| (i, t)).collect();
    place.sort_unstable();
    let by_text = pick(place.into_iter().map(|p| p.1).collect(), &|i| !stats[i].ids.iter().any(|id| INDEX.common.contains(id))).into_iter().map(|i| Hit::Stat(stats[i].clone()));
    uniques.chain(found).chain(by_text).collect()
}
