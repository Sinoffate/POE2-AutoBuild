//! When a zone's level costs experience, and which attributes are missing.
//! Both only speak up when they are clearly right.

use crate::build::Build;
use crate::data::{GameData, Gem};
use crate::items::ItemData;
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

/// What the next gem lacks, or else the first item of the build that this level could wear. `have` is the tree as it is now.
pub fn missing(import: &Import, have: &HashSet<u32>, level: u8, next_gem: Option<&str>, build: &Build, data: &GameData) -> Option<Missing> {
    let mut own = [0; 3];
    for (n, (_, key)) in own.iter_mut().zip(NAMES) {
        *n = *import.stats.get(key)? as u16;
    }
    // Some passives change what gems and items need.
    let stats = |id: &u32| data.node(*id).map(|n| &n.stats).or_else(|| data.ascendancy_node(*id).map(|n| &n.stats));
    if have.iter().filter_map(stats).flatten().any(|s| s.to_lowercase().contains("attribute requirement")) {
        return None;
    }
    // Which attribute a node was set to is not in the log, so all of them count for each.
    let since = have.iter().filter(|i| !import.have.contains(i) && data.node(**i).is_some_and(|n| n.name == "Attribute")).count();
    let gem = next_gem.and_then(|g| data.gem(g)).map(|g| (g.name.as_str(), gem_needs(g, data.skill_level(&g.name))));
    let items = build.items.iter().filter_map(|i| ItemData::get().base(&i.base)).filter(|b| b.level <= level).map(|b| (b.name.as_str(), b.needs));
    gem.into_iter().chain(items).find_map(|(what, needs)| {
        let short: Vec<_> = NAMES.iter().zip(needs).zip(own).filter(|((_, need), own)| need > own).map(|((n, need), own)| (n.0, need, own)).collect();
        let gap: usize = short.iter().map(|s| (s.1 - s.2) as usize).sum();
        (gap > since * 5).then(|| Missing { what: what.to_owned(), short, at: import.at.clone() })
    })
}
