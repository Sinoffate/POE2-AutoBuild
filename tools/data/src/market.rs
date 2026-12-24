//! `market.json`: what the trade site can search for, which is uniques and stats.

use crate::{Section, Source, lua::Lua};
use serde_json::json;
use std::collections::HashMap;

pub fn sections(source: &Source) -> Result<Vec<Section>, String> {
    let bases = bases(source)?;
    let mut uniques = vec![];
    for file in source.list("src/Data/Uniques")? {
        for text in source.lua_list(&file)? {
            if let Some((name, base)) = unique(text.str().unwrap_or_default(), &bases)? {
                uniques.push(json!({"n": name, "b": base}));
            }
        }
    }
    uniques.sort_by_key(|u| u.to_string());
    uniques.dedup();

    let mut stats = vec![];
    for group in source.lua_list("src/Data/TradeSiteStats.lua")? {
        for entry in group.table().into_iter().flat_map(|g| &g.table("entries").list).filter_map(Lua::table) {
            // Those with an option in their id, such as one skill, have no number of their own.
            if let Some(id) = entry.str("id").strip_prefix("explicit.stat_").and_then(|id| id.parse::<u32>().ok()) {
                stats.push(json!({"i": id, "n": entry.str("text").replace('\n', " ")}));
            }
        }
    }
    if stats.is_empty() {
        return Err("TradeSiteStats.lua has no stats we can read".into());
    }
    Ok(vec![Section { name: "uniques", rows: uniques }, Section { name: "stats", rows: stats }])
}

/// The names of all bases, each with its implicit lines.
pub fn bases(source: &Source) -> Result<HashMap<String, Vec<String>>, String> {
    let mut bases = HashMap::new();
    for file in source.list("src/Data/Bases")? {
        bases.extend(source.lua(&file)?.into_iter().map(|(_, b)| (b.str("name").to_owned(), b.str("implicit").lines().map(str::to_owned).collect())));
    }
    Ok(bases)
}
/// The name and the base of a unique. None for an empty text.
pub fn unique<'a>(text: &'a str, bases: &HashMap<String, Vec<String>>) -> Result<Option<(&'a str, &'a str)>, String> {
    let lines: Vec<&str> = text.lines().map(untagged).filter(|l| !l.is_empty()).collect();
    let Some(name) = lines.first() else { return Ok(None) };
    // Some have had another base before. The current one comes last.
    let base = lines[1..].iter().rfind(|l| bases.contains_key(**l)).ok_or_else(|| format!("{name} has no base we know"))?;
    Ok(Some((name, base)))
}

/// A line without the `{…}` marks in front of it.
pub fn untagged(line: &str) -> &str {
    let mut line = line.trim();
    while let Some((_, rest)) = line.strip_prefix('{').and_then(|l| l.split_once('}')) {
        line = rest.trim();
    }
    line
}
