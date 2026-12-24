//! What the build still needs and what it costs, the cheapest first.
//!
//! What the character has comes from its save in Path of Building and from items marked as worn. Neither shows flasks, charms
//! or jewels, so those stay on the list until the player ticks them off.

use crate::check::Unique;
use crate::gear::{Gear, slot_name, split};
use crate::items::{Base, ItemData, Rune};
use crate::kit::{is_kit, kit};
use crate::loot;
use crate::market::{Filter, Search, kind_of, matched};
use crate::pob::Item;
use crate::prices::Prices;
use crate::search_text::{rune_families, rune_family};
use crate::tracker::Tracker;
use std::collections::{BTreeMap, HashMap};

/// In the order they are listed in when they have no price.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Unique,
    Rune,
    /// Any item that is not a unique. It gets a search, and never a price.
    Rare,
    /// Flasks and charms.
    Kit,
}
/// Something to buy.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// How it is remembered when it is ticked off by hand.
    pub key: String,
    pub kind: Kind,
    pub name: String,
    /// An idea for later that the build does without, such as another helmet. These come after everything it needs.
    pub idea: bool,
    /// What it is for.
    pub about: String,
    /// The kind of item, or else words that tell it.
    pub item: String,
    /// In Exalted Orbs.
    pub price: Option<f64>,
    /// By how many percent it got cheaper (below 0) or dearer, when that is enough to show.
    pub moved: Option<i32>,
    /// How many are for sale, when that is so few that the price says little.
    pub few: Option<u64>,
    pub search: Search,
}

/// Whether there can be a list: not in solo self-found, where nothing is bought, or for a build without any items.
pub fn fits(t: &Tracker) -> bool {
    !t.modes.solo && (!t.build().items.is_empty() || jewels(t).next().is_some())
}
fn jewels(t: &Tracker) -> impl Iterator<Item = &Unique> {
    t.build().check.iter().flat_map(|c| c.jewels_with(t.using()[1]))
}

/// Everything the build needs that the character does not wear, the cheapest first and what has no price last, and then its ideas. `prices` is None when
/// there are none for the player's league, and `before` are older ones to compare them with. In solo self-found there is no list.
pub fn needs(t: &Tracker, worn: &BTreeMap<&str, &Gear>, prices: Option<&Prices>, before: Option<&Prices>) -> Vec<Line> {
    if !fits(t) {
        return vec![];
    }
    let b = t.build();
    let (uniques, rares): (Vec<&Item>, Vec<&Item>) = b.items.iter().filter(|i| !is_kit(&i.slot)).partition(|i| i.unique);
    let (kit_uniques, kit): (Vec<Item>, Vec<Item>) = kit(&b.items).into_iter().partition(|i| i.unique);
    let mut free: Vec<(&str, &Gear)> = worn.iter().map(|(s, g)| (*s, *g)).collect();
    let mut runes = Runes { level: t.level(), found: vec![] };
    let mut out = vec![];

    let jewels: Vec<Item> = jewels(t).map(|Unique { name, base }| Item { slot: "Jewel".into(), name: name.clone(), base: base.clone(), unique: true, ..Default::default() }).collect();
    let mut left = vec![];
    for i in uniques.into_iter().chain(&kit_uniques).chain(&jewels) {
        let mine = free.iter().position(|(_, g)| g.unique && g.name == i.name).map(|at| free.swap_remove(at).1);
        runes.look(i, mine);
        left.push((i, mine.is_some()));
    }
    // The ones that are there count first, so that a ticked one keeps its key when the save shows another.
    left.sort_by_key(|l| !l.1);
    let mut copies: HashMap<&str, usize> = HashMap::new();
    for (i, mine) in left {
        let copy = copies.entry(&i.name).or_default();
        *copy += 1;
        if mine {
            continue;
        }
        let (base, search) = (loot::base(i), Search::like(i));
        let price = prices.and_then(|p| p.unique(&i.name, search.base.as_ref().unwrap_or(&i.base)));
        let words = if i.slot.is_empty() { &i.base } else { &i.slot };
        out.push(Line {
            key: format!("buy:{}/{copy}", i.name),
            kind: Kind::Unique,
            name: i.name.clone(),
            idea: i.slot.is_empty(),
            about: later(slot_name(words), base, t.level()),
            item: base.map_or(words.as_str(), kind_of).to_owned(),
            price: price.map(|u| u.price),
            moved: price.zip(before).and_then(|(u, b)| prices?.unique_moved(u, b)),
            few: price.filter(|u| u.few()).map(|u| u.listed),
            search,
        });
    }

    // The items that suit the fewest slots go first, so that two rings end up where both help.
    let rares: Vec<(&Item, Search)> = rares.into_iter().map(|i| (i, Search::like(i))).collect();
    let good = |g: &Gear, i: &usize| suits(g, &rares[*i].1);
    let mut order: Vec<usize> = (0..rares.len()).collect();
    order.sort_by_key(|i| free.iter().filter(|(_, g)| good(g, i)).count());
    let mut have: Vec<Option<&Gear>> = vec![None; rares.len()];
    for i in order {
        let own = |s: &str| s == rares[i].0.slot;
        let at = free.iter().position(|(s, g)| own(s) && good(g, &i)).or_else(|| free.iter().position(|(_, g)| good(g, &i)));
        have[i] = at.map(|at| free.swap_remove(at).1);
    }
    let mut rare = |i: &Item, search: Search, kind| {
        let base = loot::base(i);
        // Without a base, the slot says best what it is.
        let slot = slot_name(&i.slot);
        let name = base.map(|b| b.name.clone()).or_else(|| (!slot.is_empty()).then(|| slot.clone())).unwrap_or_else(|| i.name.clone());
        let about = if name == slot { String::new() } else { later(slot, base, t.level()) };
        let about = match search.least() {
            Some(least) if about.is_empty() => format!("At least {least}"),
            Some(least) => format!("{about}. At least {least}"),
            None => about,
        };
        let item = if search.kind.is_empty() { &i.slot } else { &search.kind }.clone();
        out.push(Line { key: format!("buy:{}/{}/{}", b.id, i.slot, i.name), kind, name, idea: i.slot.is_empty(), about, item, price: None, moved: None, few: None, search });
    };
    for ((i, search), mine) in rares.into_iter().zip(have) {
        runes.look(i, mine);
        if mine.is_none() {
            rare(i, search, Kind::Rare);
        }
    }
    for i in &kit {
        rare(i, Search::like(i), Kind::Kit);
    }

    for (rune, slots) in runes.found {
        let price = prices.and_then(|p| p.other(&rune.name));
        let moved = price.zip(before).and_then(|(o, b)| prices?.other_moved(o, b));
        let search = Search { base: Some(rune.name.clone()), only_base: true, ..Default::default() };
        let about = format!("Rune for {}", slots.join(", "));
        out.push(Line {
            key: format!("buy:{}/{}", b.id, rune_family(&rune.name)),
            kind: Kind::Rune,
            name: rune.name.clone(),
            idea: false,
            about,
            item: "Rune".into(),
            price: price.map(|o| o.price),
            moved,
            few: None,
            search,
        });
    }
    // The same item can be in a slot twice in a build that someone made by hand.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for l in &mut out {
        let n = seen.entry(l.key.clone()).or_default();
        *n += 1;
        if *n > 1 {
            l.key += &format!("/{n}");
        }
    }
    out.sort_by(|a, b| a.idea.cmp(&b.idea).then(a.price.is_none().cmp(&b.price.is_none())).then_with(|| a.price.partial_cmp(&b.price).unwrap_or(std::cmp::Ordering::Equal)).then(a.kind.cmp(&b.kind)));
    out
}

/// Says from which level an item can be worn, when that is still to come and the build does not name a level itself.
fn later(about: String, base: Option<&Base>, level: u8) -> String {
    match base.filter(|b| b.level > level && !about.contains("level")) {
        Some(b) => format!("{about}, from level {}", b.level),
        None => about,
    }
}

/// Whether an item is as good as what the search would find.
fn suits(g: &Gear, s: &Search) -> bool {
    if g.unique || g.unidentified || g.kind != s.kind || s.only_base && s.base.as_ref() != Some(&g.base) {
        return false;
    }
    let base = ItemData::get().base(&g.base);
    let (facts, _) = g.facts();
    let has = |f: &Filter| {
        let of: Vec<_> = g.mods.iter().filter_map(|l| matched(l, base.as_slice())).filter(|m| m.ids.iter().any(|id| f.ids.contains(id))).collect();
        let Some(min) = f.min else { return !of.is_empty() };
        // One line can give two of what the build asks for, such as "Fire and Cold Resistances".
        of.iter().filter_map(|m| m.value).sum::<f32>() >= min || split(&f.text).iter().all(|k| facts.get(k).is_some_and(|v| *v >= min))
    };
    s.filters.iter().filter(|f| f.on).all(has)
}

/// The runes that are missing, and the slots they are for.
struct Runes {
    level: u8,
    found: Vec<(&'static Rune, Vec<String>)>,
}
impl Runes {
    /// Adds the runes of one of the build's items. `mine` is the item that the character wears for it, and only the runes in that one
    /// count as there: those in an item that will be replaced go with it.
    fn look(&mut self, i: &Item, mine: Option<&Gear>) {
        if i.slot.is_empty() || is_kit(&i.slot) {
            return;
        }
        let Some(base) = loot::base(i) else { return };
        let there = mine.map_or(vec![], |g| {
            // The game marks the lines of runes in what it copies, but does not name the runes.
            let given = g.given();
            let copied = Item { implicits: given.len(), mods: given, ..Default::default() };
            g.runes.iter().map(|r| rune_family(r)).chain(rune_families(&copied, base, 100)).collect()
        });
        for family in rune_families(i, base, self.level).into_iter().filter(|f| !there.contains(f)) {
            let usable = ItemData::get().runes.iter().filter(|r| rune_family(&r.name) == family && r.level <= self.level);
            let Some(rune) = usable.max_by_key(|r| r.level) else { continue };
            let slot = slot_name(&i.slot);
            match self.found.iter_mut().find(|f| f.0.name == rune.name) {
                Some((_, slots)) if slots.contains(&slot) => {}
                Some((_, slots)) => slots.push(slot),
                None => self.found.push((rune, vec![slot])),
            }
        }
    }
}
