//! How to make an item for a slot: the base to start from, the modifiers to aim for and the steps to get there.
//!
//! The steps are in `data/crafting.json`, with the patch they were checked for. The item data says which modifiers are possible
//! and not how likely each one is, so nothing here speaks of odds.

use crate::items::{Base, Essence, ItemData, Modifier, Origin, Rune};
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
    /// Something wanted comes only from an alloy, a Perfect Essence or a corrupted one.
    #[serde(rename = "special")]
    Special,
}
#[derive(Debug, Deserialize)]
pub struct MethodStep {
    /// What to use, the main thing first. `{essence}`, `{special}`, `{omen}` and `{bone}` stand for the one that fits the item.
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
/// Something to do with an item that is nearly done. The player decides whether it is worth it.
#[derive(Debug, Deserialize)]
pub struct Further {
    pub name: String,
    #[serde(rename = "for")]
    pub what: What,
    /// Only for items that can have sockets.
    #[serde(default)]
    pub sockets: bool,
    /// Character level.
    pub from: u8,
    #[serde(rename = "use")]
    pub uses: Vec<String>,
    #[serde(rename = "do")]
    pub text: String,
}
#[derive(Debug, Deserialize)]
pub struct Alloy {
    pub name: String,
    /// The level from which it drops. Its modifiers are taken to need this item level.
    pub level: u8,
    pub gives: Vec<AlloyModifier>,
}
#[derive(Debug, Deserialize)]
pub struct AlloyModifier {
    /// By the names that essences use.
    pub kinds: Vec<String>,
    pub suffix: bool,
    pub stats: Vec<String>,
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
    pub alloys: Vec<Alloy>,
    /// Runes and the like that stay in their socket for good, besides all those that start with "Legacy of".
    pub socket_bound: Vec<String>,
    pub further: Vec<Further>,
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

/// A modifier that only an alloy, a Perfect Essence or a corrupted one adds, in the place of another. It is a crafted modifier,
/// and an item can have only one of those.
#[derive(Debug)]
pub struct Special {
    /// What adds it.
    pub from: &'static str,
    pub gives: String,
    pub suffix: bool,
    /// The item level it needs.
    pub level: u8,
    /// The level from which characters find what adds it.
    found: u8,
    group: Option<&'static str>,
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
    pub special: Option<Special>,
    /// What the build asks for that this cannot give, and why.
    pub left_out: Vec<(String, String)>,
    pub steps: Vec<Step>,
    pub further: Vec<&'static Further>,
    /// Runes and the like with something the build asks for, and what each gives here.
    pub runes: Vec<(&'static str, String)>,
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
    let method = Crafting::get().methods.iter().find(|m| m.what == what && (m.from..=m.to).contains(&level))?;
    let takes_special = method.steps.iter().any(|s| s.when == Some(When::Special));
    let mut special: Option<Special> = None;
    let mut wants: Vec<Want> = vec![];
    for (line, ids) in &asked {
        let mut no = |why: String| left_out.push(((*line).clone(), why));
        let fitting = |rolls: bool| useful.iter().copied().filter(move |m| rolled(m) == rolls && about(m, ids) && m.fits(base));
        // One that gives only this comes before one that shares its place with something else.
        let first = |rolls: bool| fitting(rolls).min_by_key(|m| (m.stats.len(), Reverse(m.level)));
        let Some(one) = first(true).or_else(|| first(false).filter(|_| what != What::Magic)) else {
            let all = specials(base, ids);
            let here = all.iter().position(|s| takes_special && s.found <= level && s.level <= reach);
            let Some(new) = here.map(|i| &all[i]) else {
                no(match all.first() {
                    Some(s) => format!("only from {}, which takes away another modifier at random", s.from),
                    None => format!("currency cannot add it to {}", if any { "this kind of item" } else { &base.name }),
                });
                continue;
            };
            if let Some(s) = &special {
                if s.from != new.from {
                    no(format!("only from {}, and an item cannot have that together with {}", new.from, s.gives));
                }
            } else if let Some(w) = wants.iter().find(|w| new.group == Some(&w.modifier.group)) {
                no(format!("cannot be on one item with {}", w.text()));
            } else if wants.iter().filter(|w| w.modifier.suffix == new.suffix).count() == room {
                no(full(room, new.suffix));
            } else {
                special = here.map(|i| all.into_iter().nth(i).expect("just found"));
            }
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
        } else if let Some(s) = special.as_ref().filter(|s| s.group == Some(&m.group)) {
            no(format!("cannot be on one item with {}", s.gives));
        } else if wants.iter().filter(|w| w.modifier.suffix == m.suffix).count() + usize::from(special.as_ref().is_some_and(|s| s.suffix == m.suffix)) == room {
            no(full(room, m.suffix));
        } else {
            wants.push(Want { modifier: m, tier: i + 1, of: tiers.len(), best: tiers[0].level });
        }
    }
    if wants.is_empty() {
        return None;
    }
    // An essence would take up the only crafted modifier.
    let essence = if special.is_some() { None } else { wants.iter().filter(|w| !w.desecrated()).find_map(|w| essence(base, w, level, reach)) };
    let needed = wants.iter().map(|w| w.modifier.level).chain(essence.as_ref().map(|e| e.1)).chain(special.as_ref().map(|s| s.level)).max().unwrap_or(1);
    let words = [
        ("{essence}", essence.as_ref().map_or("", |e| &e.0.name)),
        ("{gives}", essence.as_ref().map_or("", |e| &e.2)),
        ("{special}", special.as_ref().map_or("", |s| s.from)),
        ("{adds}", special.as_ref().map_or("", |s| &s.gives)),
        ("{side}", side(special.as_ref().is_some_and(|s| s.suffix))),
        ("{omen}", if special.as_ref().is_some_and(|s| s.suffix) { "Omen of Dextral Crystallisation" } else { "Omen of Sinistral Crystallisation" }),
        ("{bone}", bone),
        ("{open}", wants.iter().find(|w| w.desecrated()).map_or("one place", |w| if w.modifier.suffix { "a suffix" } else { "a prefix" })),
    ];
    let fill = |t: &str| words.iter().fold(t.to_owned(), |t, (mark, word)| t.replace(mark, word));
    let steps = method
        .steps
        .iter()
        .filter(|s| match s.when {
            None => true,
            Some(When::Essence) => essence.is_some(),
            Some(When::NoEssence) => essence.is_none(),
            Some(When::Special) => special.is_some(),
        })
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
    let sockets = has_sockets(base);
    // This one's modifier is locked already, and an item can have only one of those.
    let locked = special.as_ref().is_some_and(|s| s.from == "Essence of the Breach");
    let further = Crafting::get().further.iter().filter(|f| f.what == what && f.from <= level && (sockets || !f.sockets) && !(locked && f.uses[0] == "Fracturing Orb")).collect();
    // What the author put in the sockets comes first, then what no currency adds.
    let given = item.mods.iter().take(item.implicits).filter_map(|l| Some(matched(l, &[base])?.ids));
    let missing = |line: &String| left_out.iter().any(|l| l.0 == *line);
    let mut others: Vec<_> = asked.iter().collect();
    others.sort_by_key(|(line, _)| !missing(line));
    let runes = if sockets { runes(base, given.chain(others.into_iter().map(|a| a.1.clone())), level) } else { vec![] };
    Some(Plan { method, base, any, item_level: needed.max(least), wants, special, left_out, steps, further, runes })
}

fn side(suffix: bool) -> &'static str {
    if suffix { "suffix" } else { "prefix" }
}
fn full(room: usize, suffix: bool) -> String {
    format!("an item has room for only {room} {}{}", side(suffix), if room == 1 { "" } else { "es" })
}

/// Whether an Artificer's Orb works on it. A sceptre can have sockets, but is not among what the orb names.
fn has_sockets(base: &Base) -> bool {
    base.sockets > 0 && base.kind != "Sceptre"
}

/// The most runes to name.
const RUNES: usize = 3;

/// For each stat, the best rune that a character of this level can use. Those that can never be replaced are left out, because the
/// item is still being made.
fn runes(base: &Base, asked: impl Iterator<Item = Vec<u32>>, level: u8) -> Vec<(&'static str, String)> {
    let mut found: Vec<(&'static str, String)> = vec![];
    for ids in asked {
        let effect = |r: &'static Rune| r.effects.iter().find(|e| e.items.iter().any(|i| rune_fits(base, i)) && e.stats.iter().any(|s| ids.contains(&s.1)));
        let usable = ItemData::get().runes.iter().filter(|r| r.level <= level && !stays(r)).filter_map(|r| Some((r, effect(r)?)));
        // An ordinary one before one that can be used only once.
        let Some((r, e)) = usable.min_by_key(|(r, _)| (r.limit.is_some(), Reverse(r.level))) else { continue };
        if found.len() < RUNES && !found.iter().any(|f| f.0 == r.name) {
            found.push((&r.name, e.stats.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(" and ")));
        }
    }
    found
}

fn stays(r: &Rune) -> bool {
    r.name.starts_with("Legacy of ") || Crafting::get().socket_bound.contains(&r.name)
}

/// Whether a rune's effect for this kind of item, such as `body armour` or `caster`, is for this base.
fn rune_fits(base: &Base, kind: &str) -> bool {
    let own = match essence_kind(base) {
        "TowerShield" => "tower shield",
        "CrestShield" => "crest shield",
        "Warstaff" => "quarterstaff",
        k => k,
    };
    kind.eq_ignore_ascii_case(own)
        || match kind {
            "armour" => matches!(base.kind.as_str(), "Body Armour" | "Boots" | "Gloves" | "Helmet" | "Shield" | "Focus"),
            "caster" => matches!(own, "Wand" | "Staff"),
            "weapon" => !matches!(own, "Wand" | "Staff" | "Sceptre") && base.tags.iter().any(|t| t == "weapon"),
            "sword" => own.ends_with("Sword"),
            _ => false,
        }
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

/// The name of an essence without its strength.
fn family(name: &str) -> &str {
    ["Lesser ", "Greater ", "Perfect "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name)
}
/// Perfect ones and those without a lesser version replace a modifier of a rare item. The others make a magic item rare.
fn on_magic(e: &Essence) -> bool {
    !e.name.starts_with("Perfect ") && ItemData::get().essences.iter().any(|x| x.name.strip_prefix("Lesser ") == Some(family(&e.name)))
}

/// Everything that puts one of these stats on a rare item in the place of another modifier.
fn specials(base: &Base, ids: &[u32]) -> Vec<Special> {
    let data = ItemData::get();
    let kind = essence_kind(base);
    let essences = data.essences.iter().filter(|e| !on_magic(e)).flat_map(|e| {
        let fitting = e.mods.iter().filter(|(_, kinds)| kinds.iter().any(|k| k == kind)).filter_map(|(id, _)| data.modifier(id));
        fitting.filter(|m| m.stats.iter().any(|s| ids.contains(&s.1))).map(|m| Special { from: &e.name, gives: words(m), suffix: m.suffix, level: m.level, found: e.level, group: Some(&m.group) })
    });
    let alloys = Crafting::get().alloys.iter().flat_map(|a| {
        let fitting = a.gives.iter().filter(|g| g.kinds.iter().any(|k| k == kind));
        let wanted = fitting.filter(|g| g.stats.iter().any(|s| matched(s, &[base]).is_some_and(|m| m.ids.iter().any(|i| ids.contains(i)))));
        wanted.map(|g| Special { from: &a.name, gives: g.stats.join(" and "), suffix: g.suffix, level: a.level, found: a.level, group: None })
    });
    essences.chain(alloys).collect()
}

/// The best essence for a modifier that a character of this level finds, the item level that needs, and what it adds. Only those that work on a magic item.
fn essence(base: &Base, want: &Want, level: u8, reach: u8) -> Option<(&'static Essence, u8, String)> {
    let wanted = want.modifier;
    let data = ItemData::get();
    let kind = essence_kind(base);
    // It gives whichever of the three defences the base has.
    let defences = wanted.group.starts_with("Local") && wanted.stats.iter().all(|s| s.0.contains("increased") && ["Armour", "Evasion", "Energy Shield"].iter().any(|d| s.0.contains(d)));
    let same = |m: &Modifier| m.stats.iter().map(|s| s.1).eq(wanted.stats.iter().map(|s| s.1)) || (defences && m.group == "EssenceDisplayDefences");
    let of = |e: &'static Essence| e.mods.iter().filter(|(_, kinds)| kinds.iter().any(|k| k == kind)).filter_map(|(id, _)| data.modifier(id)).find(|m| m.level <= reach && same(m));
    let (e, m) = data.essences.iter().filter(|e| e.level <= level).filter(|e| on_magic(e)).filter_map(|e| Some((e, of(e)?))).max_by_key(|e| e.0.level)?;
    let text = match (m.stats[0].0.split_once('%'), want.text().split_once('%')) {
        (Some((much, _)), Some((_, what))) if m.group == "EssenceDisplayDefences" => format!("{much}%{what}"),
        _ => words(m),
    };
    Some((e, m.level, text))
}
