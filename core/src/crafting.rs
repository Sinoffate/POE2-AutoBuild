//! How to make an item for a slot: the base to start from, the modifiers to aim for and the steps to get there.
//!
//! The steps are in `data/crafting.json`, with the patch they were checked for. The item data says which modifiers are possible
//! and not how likely each one is, so nothing here speaks of odds.

use crate::items::{Base, Essence, ItemData, Modifier, Origin};
use crate::market::{base_of, kind_of, matched, rank};
use crate::pob::Item;
use serde::Deserialize;
use std::cmp::Reverse;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Currency {
    pub name: String,
    pub does: String,
    /// It adds no modifier below this level.
    #[serde(default)]
    pub least: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// A flask or charm, which can only be magic.
    Magic,
    Rare,
    Jewel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum When {
    #[serde(rename = "essence")]
    Essence,
    #[serde(rename = "no essence")]
    NoEssence,
}
#[derive(Debug, Deserialize)]
pub struct MethodStep {
    /// What to use, the main thing first. `{essence}` and `{bone}` stand for the one that fits the item.
    #[serde(rename = "use")]
    pub uses: Vec<String>,
    #[serde(rename = "do")]
    pub text: String,
    #[serde(rename = "if", default)]
    pub when: Option<When>,
}
#[derive(Debug, Deserialize)]
pub struct Method {
    pub name: String,
    #[serde(rename = "for")]
    pub what: What,
    /// Character levels.
    pub from: u8,
    pub to: u8,
    pub steps: Vec<MethodStep>,
    /// When to give up and buy one.
    pub stop: String,
}
#[derive(Debug, Deserialize)]
pub struct Crafting {
    pub patch: String,
    /// The day the methods were last checked.
    pub checked: String,
    pub sources: Vec<String>,
    pub unverified: Vec<String>,
    pub currency: Vec<Currency>,
    pub methods: Vec<Method>,
}
impl Crafting {
    /// Read when it is first needed.
    pub fn get() -> &'static Crafting {
        static DATA: LazyLock<Crafting> = LazyLock::new(|| serde_json::from_str(include_str!("../data/crafting.json")).expect("crafting data"));
        &DATA
    }
    pub fn currency(&self, name: &str) -> Option<&Currency> {
        self.currency.iter().find(|c| c.name == name)
    }
}

/// A modifier to aim for.
#[derive(Debug)]
pub struct Want {
    /// The best one that the item level allows.
    pub modifier: &'static Modifier,
    /// Tier 1 is the best of `of`.
    pub tier: usize,
    pub of: usize,
    /// The item level that the best tier needs.
    pub best: u8,
}
impl Want {
    pub fn text(&self) -> String {
        words(self.modifier)
    }
    pub fn desecrated(&self) -> bool {
        self.modifier.origin == Origin::Desecrated
    }
}

fn words(m: &Modifier) -> String {
    m.stats.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(" and ")
}

#[derive(Debug, PartialEq)]
pub struct Step {
    pub uses: Vec<String>,
    pub text: String,
}

#[derive(Debug)]
pub struct Plan {
    pub method: &'static Method,
    pub base: &'static Base,
    /// Any base of its kind does as well.
    pub any: bool,
    /// The lowest item level at which all of `wants` are possible.
    pub item_level: u8,
    /// The most important one first.
    pub wants: Vec<Want>,
    /// What the build asks for that this cannot give, and why.
    pub left_out: Vec<(String, String)>,
    pub steps: Vec<Step>,
}

/// The highest item level with modifiers of its own.
const TOP: u8 = 82;

/// How to make this item at a character level. Without a level, for the endgame. None for an item that cannot be made this way,
/// such as a unique.
pub fn plan(item: &Item, level: Option<u8>) -> Option<Plan> {
    if item.unique {
        return None;
    }
    let level = level.unwrap_or(100).max(1);
    // An area drops items of about its own level, and the areas of the campaign are close to the character's.
    let reach = level.min(TOP);
    let data = ItemData::get();
    let named = base_of(item);
    let kind = match &item.search {
        Some(w) => w.kind.as_str(),
        None => kind_of(named?),
    };
    let ordinary = |b: &&Base| !b.special && !b.tags.iter().any(|t| t == "not_for_sale");
    let same_sort = |b: &&Base| named.is_none_or(|n| b.sub_kind == n.sub_kind && b.tags.iter().any(|t| t == "buckler") == n.tags.iter().any(|t| t == "buckler"));
    let pool: Vec<&'static Base> = data.bases.iter().filter(ordinary).filter(|b| kind_of(b) == kind && same_sort(b)).collect();
    let lines = item.search.as_ref().map_or(item.mods.get(item.implicits..).unwrap_or_default(), |w| &w.stats);
    // A line with a base it can be on, so that the attack speed of a weapon is not taken for its owner's.
    let mut asked: Vec<(&String, Vec<u32>)> = vec![];
    let mut left_out = vec![];
    for line in lines {
        match matched(line, &pool) {
            Some(m) => asked.push((line, m.ids)),
            None => left_out.push((line.clone(), "not a modifier that we know of".to_owned())),
        }
    }
    // `Wanted` has the most important one first already.
    if item.search.is_none() {
        asked.sort_by_key(|(line, _)| rank(line).unwrap_or(usize::MAX));
    }

    let about = |m: &Modifier, ids: &[u32]| m.stats.iter().any(|s| ids.contains(&s.1));
    let rolled = |m: &Modifier| !matches!(m.origin, Origin::Essence | Origin::Desecrated);
    // Looked through for every base, so only those that can matter.
    let useful: Vec<&'static Modifier> = data.mods.iter().filter(|m| m.origin != Origin::Essence && asked.iter().any(|(_, ids)| about(m, ids))).collect();
    let (base, any) = choose(named, &pool, level, kind, &asked, |b, ids| useful.iter().any(|m| rolled(m) && about(m, ids) && m.fits(b)))?;

    // With the most prefixes it can have, and as many suffixes.
    let (what, room) = match base.kind.as_str() {
        "Flask" | "Charm" => (What::Magic, 1),
        "Jewel" => (What::Jewel, 2),
        _ => (What::Rare, 3),
    };
    let bone = bone(base);
    let mut wants: Vec<Want> = vec![];
    for (line, ids) in &asked {
        let mut no = |why: String| left_out.push(((*line).clone(), why));
        let fitting = |rolls: bool| useful.iter().copied().filter(move |m| rolled(m) == rolls && about(m, ids) && m.fits(base));
        // One that gives only this comes before one that shares its place with something else.
        let first = |rolls: bool| fitting(rolls).min_by_key(|m| (m.stats.len(), Reverse(m.level)));
        let Some(one) = first(true).or_else(|| first(false).filter(|_| what != What::Magic)) else {
            let from = data.essences.iter().find(|e| e.mods.iter().any(|(id, kinds)| kinds.iter().any(|k| k == essence_kind(base)) && data.modifier(id).is_some_and(|m| about(m, ids))));
            no(match from {
                Some(e) => format!("only from {}, which takes away another modifier at random", e.name),
                None => format!("currency cannot add it to {}", if any { "this kind of item" } else { &base.name }),
            });
            continue;
        };
        let mut tiers: Vec<&'static Modifier> = fitting(rolled(one)).filter(|m| m.is_like(one)).collect();
        tiers.sort_by_key(|m| Reverse(m.level));
        let Some(i) = tiers.iter().position(|m| m.level <= reach) else {
            no(format!("needs item level {}", tiers.last().map_or(0, |m| m.level)));
            continue;
        };
        let m = tiers[i];
        if wants.iter().any(|w| w.modifier.id == m.id) {
            continue;
        }
        if let Some(w) = wants.iter().find(|w| w.modifier.group == m.group) {
            no(format!("cannot be on one item with {}", w.text()));
        } else if m.origin == Origin::Desecrated && wants.iter().any(Want::desecrated) {
            no("an item can be desecrated only once".to_owned());
        } else if wants.iter().filter(|w| w.modifier.suffix == m.suffix).count() == room {
            no(format!("an item has room for only {room} {}{}", if m.suffix { "suffix" } else { "prefix" }, if room == 1 { "" } else { "es" }));
        } else {
            wants.push(Want { modifier: m, tier: i + 1, of: tiers.len(), best: tiers[0].level });
        }
    }
    if wants.is_empty() {
        return None;
    }
    let method = Crafting::get().methods.iter().find(|m| m.what == what && (m.from..=m.to).contains(&level))?;
    let essence = wants.iter().filter(|w| !w.desecrated()).find_map(|w| essence(base, w, level, reach));
    let needed = wants.iter().map(|w| w.modifier.level).chain(essence.as_ref().map(|e| e.1)).max().unwrap_or(1);
    let fill = |t: &str| t.replace("{essence}", essence.as_ref().map_or("", |e| &e.0.name)).replace("{gives}", essence.as_ref().map_or("", |e| &e.2)).replace("{bone}", bone);
    let steps = method
        .steps
        .iter()
        .filter(|s| s.when.is_none_or(|w| (w == When::Essence) == essence.is_some()))
        .map(|s| {
            let mut step = Step { uses: s.uses.iter().map(|u| fill(u)).collect(), text: fill(&s.text) };
            // Currency that skips weak modifiers also skips a wanted one that has no higher tier within reach.
            let least = Crafting::get().currency(&step.uses[0]).map_or(0, |c| c.least);
            if let Some(w) = wants.iter().find(|w| w.modifier.level < least) {
                step.text += &format!(" Not a Greater one, because that cannot add {}.", w.text());
                step.uses[0] = step.uses[0].replace("Greater ", "");
            }
            step
        })
        .collect::<Vec<_>>();
    // A currency that skips weak tiers needs an item that can have better ones.
    let least = steps.iter().flat_map(|s| &s.uses).filter_map(|u| Some(Crafting::get().currency(u)?.least)).max().unwrap_or(0);
    Some(Plan { method, base, any, item_level: needed.max(least), wants, left_out, steps })
}

/// The base to start from, and whether another of its kind would do as well.
fn choose(named: Option<&'static Base>, pool: &[&'static Base], level: u8, kind: &str, asked: &[(&String, Vec<u32>)], can: impl Fn(&Base, &[u32]) -> bool) -> Option<(&'static Base, bool)> {
    // What a charm does comes from its base, so no other one takes its place, not even at a lower level.
    if let Some(b) = named.filter(|b| !b.special && (b.level <= level || b.kind == "Charm")) {
        return Some((b, false));
    }
    // These have nothing that grows with their level, only what comes with the base.
    let plain = matches!(kind, "Ring" | "Amulet" | "Belt" | "Charm");
    let comes_with = |b: &Base| b.implicit.iter().filter_map(|l| matched(l, &[b])).filter(|m| asked.iter().any(|(_, ids)| ids.iter().any(|i| m.ids.contains(i)))).count();
    let lowest = pool.iter().map(|b| b.level).min()?;
    let wearable = || pool.iter().filter(|b| b.level <= level.max(lowest));
    let fits = |b: &Base| asked.iter().filter(|(_, ids)| can(b, ids)).count();
    let score = |b: &Base| {
        let fits = fits(b);
        if plain { (fits, comes_with(b), Reverse(b.level)) } else { (fits, 0, Reverse(100 - b.level.min(100))) }
    };
    // The first of the best, because the strongest base for a level can have a weaker variant behind it.
    let (score, b) = wearable().map(|b| (score(b), *b)).reduce(|a, b| if b.0 > a.0 { b } else { a })?;
    // Armour of another defence does as well if nothing asked for depends on it.
    let other = || wearable().any(|x| x.sub_kind != b.sub_kind && x.kind != "Jewel" && fits(x) == score.0);
    Some((b, if plain { score.1 == 0 } else { other() }))
}

/// What desecrates an item of this kind.
fn bone(base: &Base) -> &'static str {
    match base.kind.as_str() {
        "Amulet" | "Ring" | "Belt" => "Preserved Collarbone",
        "Jewel" => "Preserved Cranium",
        "Body Armour" | "Boots" | "Gloves" | "Helmet" | "Shield" | "Focus" => "Preserved Rib",
        _ => "Preserved Jawbone",
    }
}

/// The essences call a few kinds of item by other names.
fn essence_kind(base: &Base) -> &str {
    match (base.kind.as_str(), base.sub_kind.as_str()) {
        ("Shield", _) if base.tags.iter().any(|t| t == "buckler") => "Buckler",
        ("Shield", "Armour/Evasion") => "Targe",
        ("Shield", "Armour/Energy Shield") => "CrestShield",
        ("Shield", _) => "TowerShield",
        ("Staff", "Warstaff") => "Warstaff",
        ("Trap", _) => "TrapTool",
        (k, _) => k,
    }
}

/// The best essence for a modifier that a character of this level finds, the item level that needs, and what it adds. Only those that work on a magic item.
fn essence(base: &Base, want: &Want, level: u8, reach: u8) -> Option<(&'static Essence, u8, String)> {
    let wanted = want.modifier;
    let data = ItemData::get();
    let kind = essence_kind(base);
    // Perfect ones and those without a lesser version replace a modifier of a rare item instead.
    let family = |name: &str| ["Lesser ", "Greater ", "Perfect "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name).to_owned();
    let on_magic = |e: &&Essence| !e.name.starts_with("Perfect ") && data.essences.iter().any(|x| x.name == format!("Lesser {}", family(&e.name)));
    // It gives whichever of the three defences the base has.
    let defences = wanted.group.starts_with("Local") && wanted.stats.iter().all(|s| s.0.contains("increased") && ["Armour", "Evasion", "Energy Shield"].iter().any(|d| s.0.contains(d)));
    let same = |m: &Modifier| m.stats.iter().map(|s| s.1).eq(wanted.stats.iter().map(|s| s.1)) || (defences && m.group == "EssenceDisplayDefences");
    let of = |e: &'static Essence| e.mods.iter().filter(|(_, kinds)| kinds.iter().any(|k| k == kind)).filter_map(|(id, _)| data.modifier(id)).find(|m| m.level <= reach && same(m));
    let (e, m) = data.essences.iter().filter(|e| e.level <= level).filter(on_magic).filter_map(|e| Some((e, of(e)?))).max_by_key(|e| e.0.level)?;
    let text = match (m.stats[0].0.split_once('%'), want.text().split_once('%')) {
        (Some((much, _)), Some((_, what))) if m.group == "EssenceDisplayDefences" => format!("{much}%{what}"),
        _ => words(m),
    };
    Some((e, m.level, text))
}
