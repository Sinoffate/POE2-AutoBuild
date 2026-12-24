//! When a zone's level costs experience, and which attributes are missing.
//! Both only speak up when they are clearly right.

use crate::build::Build;
use crate::data::{GameData, Gem};
use crate::items::{Base, ItemData};
use crate::log::Stamp;
use crate::pob::Import;
use std::collections::HashSet;

/// A zone whose monsters give clearly less experience, and the level at which that ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Above(u8),
    Below(u8),
}

/// The rule is not published. Players measured full experience up to 3 levels away, and one more for every 16 levels of
/// the character. Being a level past that costs little, so this waits for the second one. Nobody has checked it above 70.
pub fn zone(level: u8, zone: u8) -> Option<Zone> {
    let safe = 3 + level / 16;
    if level > 70 || level.abs_diff(zone) <= safe + 1 {
        return None;
    }
    Some(if zone > level { Zone::Above(level + safe) } else { Zone::Below(level - safe) })
}
/// In hardcore, the level to reach before a zone that is too far above the character. The campaign's own zones are often one
/// or two levels above it, so three is the first that is not normal. That number is a judgement, not a rule of the game.
/// Like [`zone`] it stops at level 70, because maps are meant to be above the character.
pub fn risky(level: u8, zone: u8) -> Option<u8> {
    const NORMAL: u8 = 2;
    (level <= 70 && zone > level.saturating_add(NORMAL)).then(|| zone - NORMAL)
}
/// Whether there is anything to fight in a zone.
pub fn has_monsters(id: &str) -> bool {
    let id = id.to_lowercase();
    !id.contains("town") && !id.contains("hideout")
}

/// Strength, dexterity and intelligence a gem needs when its level needs this character level.
/// The formula is Path of Building's.
pub fn gem_needs(gem: &Gem, level: u8) -> [u16; 3] {
    gem.attributes.map(|share| {
        let n = ((5.0 + (level as f64 - 3.0) * 1.7) * (share as f64 / 100.0).powf(0.9)).round() + 4.0;
        if share == 0 || n < 8.0 { 0 } else { n as u16 }
    })
}

const NAMES: [(&str, &str); 3] = [("Strength", "Str"), ("Dexterity", "Dex"), ("Intelligence", "Int")];

#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    /// The gem or item.
    pub what: String,
    /// The attributes that fall short: name, how many it needs, and how many the character had.
    pub short: Vec<(&'static str, u16, u16)>,
    /// When the character was saved.
    pub at: Stamp,
}

/// How many attributes a passive's line gives in all, such as `+8 to Strength and Dexterity`. Nothing when that depends on others.
fn gives(line: &str) -> Option<usize> {
    let each = if line.contains("Attributes") { 3 } else { NAMES.iter().filter(|n| line.contains(n.0)).count() };
    match line.strip_prefix('+').and_then(|l| l.split_once(" to ")) {
        Some((n, _)) if each > 0 => Some(n.parse::<usize>().ok()? * each),
        _ => (!["increased ", "less "].iter().any(|w| line.split_once(w).is_some_and(|(_, l)| l == "Attributes" || NAMES.iter().any(|n| l == n.0)))).then_some(0),
    }
}

/// The attributes of a saved character, and how many it can have gained since from its passives. None when they cannot be known.
fn attributes(import: &Import, have: &HashSet<u32>, data: &GameData) -> Option<([u16; 3], usize)> {
    let mut own = [0; 3];
    for (n, (_, key)) in own.iter_mut().zip(NAMES) {
        *n = *import.stats.get(key)? as u16;
    }
    // Some passives and worn items change what gems and items need.
    let stats = |id: &u32| data.node(*id).map(|n| &n.stats).or_else(|| data.ascendancy_node(*id).map(|n| &n.stats));
    let changes = |s: &String| s.to_lowercase().contains("attribute requirement");
    // On an item, a line such as `20% reduced Attribute Requirements` is only about that item.
    let alone = |s: &String| s.starts_with(|c: char| c.is_ascii_digit()) || s.starts_with("Has no");
    if have.iter().filter_map(stats).flatten().any(changes) || import.gear.values().flat_map(|g| &g.mods).any(|m| changes(m) && !alone(m)) {
        return None;
    }
    let new = || have.iter().filter(|i| !import.have.contains(i));
    // Which attribute a node was set to is not in the log, so all of them count for each.
    let mut since = 5 * new().filter(|i| data.node(**i).is_some_and(|n| n.name == "Attribute")).count();
    for s in new().filter_map(stats).flatten() {
        since += gives(s)?;
    }
    Some((own, since))
}
/// Those that are certain to be too few.
fn short(needs: [u16; 3], (own, since): ([u16; 3], usize)) -> Option<Vec<(&'static str, u16, u16)>> {
    let short: Vec<_> = NAMES.iter().zip(needs).zip(own).filter(|((_, need), own)| need > own).map(|((n, need), own)| (n.0, need, own)).collect();
    let gap: usize = short.iter().map(|s| (s.1 - s.2) as usize).sum();
    (gap > since).then_some(short)
}

/// What a saved character lacks to wear this. `have` is the tree as it is now.
pub fn lacks(import: &Import, have: &HashSet<u32>, base: &Base, data: &GameData) -> Option<Missing> {
    Some(Missing { what: base.name.clone(), short: short(base.needs, attributes(import, have, data)?)?, at: import.at.clone() })
}

/// What the next gem lacks, or else the first item of the build that this level could wear. `have` is the tree as it is now.
pub fn missing(import: &Import, have: &HashSet<u32>, level: u8, next_gem: Option<&str>, build: &Build, data: &GameData) -> Option<Missing> {
    let own = attributes(import, have, data)?;
    let gem = next_gem.and_then(|g| data.gem(g)).map(|g| (g.name.as_str(), gem_needs(g, data.skill_level(&g.name))));
    let items = build.items.iter().filter(|i| !i.mods.iter().any(|m| m.contains("Requirement"))).filter_map(|i| ItemData::get().base(&i.base)).filter(|b| b.level <= level).map(|b| (b.name.as_str(), b.needs));
    gem.into_iter().chain(items).find_map(|(what, needs)| Some(Missing { what: what.to_owned(), short: short(needs, own)?, at: import.at.clone() }))
}
