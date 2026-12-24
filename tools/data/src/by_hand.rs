//! `core/tests/by-hand.json`: what Path of Building says about things that are typed by hand in the app.
//! The app does not read it. The tests compare the two, and the daily check reports when it changes.

use crate::{Section, Source};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn sections(source: &Source) -> Result<Vec<Section>, String> {
    Ok(vec![Section { name: "gem_levels", rows: gem_levels(source)? }, Section { name: "leagues", rows: leagues(source)? }, Section { name: "endgame_areas", rows: endgame_areas(source)? }])
}

/// The character level that each level of a skill gem needs. Nearly all gems share one list, so this takes the most common.
fn gem_levels(source: &Source) -> Result<Vec<Value>, String> {
    let mut lists: BTreeMap<Vec<u32>, usize> = BTreeMap::new();
    for file in source.list("src/Data/Skills")? {
        for (_, skill) in source.lua(&file)? {
            let levels = skill.table("levels");
            let levels = levels.fields.iter().map(|(_, l)| l).chain(&levels.list).filter_map(|l| l.table());
            let needs: Vec<u32> = levels.take(20).map(|l| l.num("levelRequirement") as u32).collect();
            // Supports, and skills that no gem gives, need no level.
            if needs.len() == 20 && needs[19] > 0 {
                *lists.entry(needs).or_default() += 1;
            }
        }
    }
    let (needs, _) = lists.into_iter().max_by_key(|(_, n)| *n).ok_or("src/Data/Skills has no gem that needs a level")?;
    Ok(needs.iter().zip(1..).map(|(need, level)| json!({"n": format!("gem level {level}"), "level": need})).collect())
}

/// Every league that a unique item came with. A new league is here once Path of Building has its items.
fn leagues(source: &Source) -> Result<Vec<Value>, String> {
    let mut names = BTreeSet::new();
    for file in source.list("src/Data/Uniques")? {
        names.extend(source.text(&file)?.lines().filter_map(|l| l.strip_prefix("League: ")).flat_map(|l| l.split(", ")).map(|l| l.trim().to_owned()));
    }
    if names.is_empty() { Err("src/Data/Uniques names no leagues".into()) } else { Ok(names.into_iter().map(|n| json!({"n": n})).collect()) }
}

/// The endgame areas that are always there: the towers, the Fortress and the bosses. The other maps come and go.
fn endgame_areas(source: &Source) -> Result<Vec<Value>, String> {
    let fixed = ["MapUniqueReactor", "MapUniqueInitialTower", "MapPrecursorTower", "MapUberBoss", "MapMothersoul"];
    let areas = source.lua("src/Data/WorldAreas.lua")?;
    let names: BTreeMap<String, String> = areas.into_iter().filter(|(id, _)| fixed.iter().any(|f| id.starts_with(f))).map(|(id, a)| (id, a.str("baseName").to_owned())).collect();
    if names.is_empty() { Err("src/Data/WorldAreas.lua has no endgame areas".into()) } else { Ok(names.into_iter().map(|(id, n)| json!({"id": id, "n": n})).collect()) }
}

/// What to look at after a new patch, because Path of Building does not have all of it, or has it later.
pub fn after_patch(ours: &str, newest: &str) -> Option<String> {
    // Path of Building names only the patches that come with a new tree, so 1.0.1 is still its 1.0.
    let same = ours == newest || ours.strip_prefix(newest).is_some_and(|rest| rest.starts_with('.'));
    (!same).then(|| {
        format!(
            "The game is at patch {newest}, and the app at {ours}. Check what is typed by hand:
  core/src/market.rs: the name of the current league
  core/src/data.rs: the character level for each gem level, and the area level where each uncut support gem starts to drop
  core/data/rewards.json: the quest rewards
  core/data/bosses.json, the files in route/, waystones.json, tablets.json and crafting.json: each names its sources
  core/data/currency-names.json: run tools/currency-names.sh
  core/data/atlas.json: the way to the first Atlas points"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_patch_names_what_is_typed_by_hand() {
        assert_eq!(after_patch("1.0", "1.0"), None);
        assert_eq!(after_patch("1.0.1", "1.0"), None);
        assert!(after_patch("1.0.1", "1.1").is_some() && after_patch("1.01", "1.0").is_some());
        let text = after_patch("1.0", "1.1").unwrap();
        assert!(["1.0", "1.1", "market.rs", "data.rs", "rewards.json"].iter().all(|t| text.contains(t)), "{text}");
    }
}
