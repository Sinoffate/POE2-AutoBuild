//! `items.json`: item bases, modifiers, essences and runes.

use crate::{Source, lua::Table};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

/// The files modifiers come from, and what we call each group.
const MODS: [(&str, &str); 5] = [("ModItem", "item"), ("ModJewel", "jewel"), ("ModFlask", "flask"), ("ModCharm", "charm"), ("ModVeiled", "desecrated")];

/// Path of Building gives each sort of shield, and the quarterstaff, a type of its own since 0.28. The app has them as
/// sorts of shields and staves. The tags still tell the shields apart.
fn kind<'a>(kind: &'a str, sub: &'a str) -> (&'a str, &'a str) {
    match kind {
        "Buckler" | "Targe" | "Crest Shield" | "Tower Shield" => ("Shield", sub),
        "Quarterstaff" => ("Staff", "Warstaff"),
        _ => (kind, sub),
    }
}

pub fn bases(source: &Source) -> Result<Vec<Value>, String> {
    let mut rows = vec![];
    for file in source.list("src/Data/Bases")? {
        for (_, b) in source.lua(&file)? {
            let req = b.table("req");
            let mut tags: Vec<&str> = b.table("tags").fields.iter().map(|(k, _)| k.as_str()).filter(|t| *t != "default").collect();
            tags.sort_unstable();
            let mut row = Map::new();
            row.insert("n".into(), b.str("name").into());
            let (kind, sub) = kind(b.str("type"), b.str("subType"));
            row.insert("t".into(), kind.into());
            row.insert("f".into(), tags.into());
            let mut set = |k: &str, v: Value, empty: bool| {
                if !empty {
                    row.insert(k.into(), v);
                }
            };
            set("u", sub.into(), sub.is_empty());
            let level = req.num("level") as u32;
            set("l", level.into(), level == 0);
            let need = ["str", "dex", "int"].map(|k| req.num(k) as u32);
            set("r", json!(need), need == [0; 3]);
            let implicit: Vec<&str> = b.str("implicit").lines().collect();
            set("i", json!(implicit), implicit.is_empty());
            let sockets = b.num("socketLimit") as u32;
            set("q", sockets.into(), sockets == 0);
            set("x", 1.into(), !b.flag("hidden"));
            let numbers = ["weapon", "armour", "flask", "charm"].iter().flat_map(|k| &b.table(k).fields);
            let numbers: Map<String, Value> = numbers.filter(|(k, _)| k != "Range" && k != "MovementPenalty").filter_map(|(k, v)| Some((k.clone(), number(v.num()?)))).collect();
            set("v", numbers.clone().into(), numbers.is_empty());
            rows.push(row.into());
        }
    }
    Ok(rows)
}

fn number(n: f64) -> Value {
    if n.fract() == 0.0 { (n as i64).into() } else { n.into() }
}

/// The modifiers that can appear on an item, and those that essences add.
pub fn mods(source: &Source, essences: &[Essence]) -> Result<Vec<Value>, String> {
    let wanted: HashSet<&str> = essences.iter().flat_map(|e| e.mods.keys()).map(String::as_str).collect();
    let mut found = HashSet::new();
    let mut rows = vec![];
    for (file, from) in MODS {
        for (id, m) in source.lua(&format!("src/Data/{file}.lua"))? {
            let fits = fits(&m);
            // Those that fit nothing are from older versions of the game.
            if m.str("type").is_empty() || (fits.is_empty() && !wanted.contains(id.as_str())) {
                continue;
            }
            rows.push(modifier(&id, from, &m, &fits));
            found.insert(id);
        }
    }
    for (id, m) in source.lua("src/Data/ModItemExclusive.lua")? {
        if wanted.contains(id.as_str()) && found.insert(id.clone()) {
            rows.push(modifier(&id, "essence", &m, &[]));
        }
    }
    let mut lost: Vec<_> = wanted.into_iter().filter(|id| !found.contains(*id)).collect();
    lost.sort_unstable();
    for id in lost {
        eprintln!("Note: an essence adds {id}, which Path of Building does not describe.");
    }
    Ok(rows)
}

/// The item tags a modifier fits, in the order the game checks them. One with a dash in front rules an item out.
fn fits(m: &Table) -> Vec<String> {
    let weights = m.table("weightVal").list.iter().map(|w| w.num().unwrap_or(0.0) > 0.0);
    let mut fits: Vec<(String, bool)> = m.table("weightKey").strings().map(str::to_owned).zip(weights).collect();
    while fits.pop_if(|(_, on)| !*on).is_some() {}
    fits.into_iter().map(|(tag, on)| if on { tag } else { format!("-{tag}") }).collect()
}

fn modifier(id: &str, from: &str, m: &Table, fits: &[String]) -> Value {
    let lines: Vec<&str> = m.strings().collect();
    let place = |s: &str| lines.iter().position(|l| s.ends_with(l)).unwrap_or(lines.len());
    let mut stats = stats(m);
    stats.sort_by_key(|(line, _)| place(line));
    let mut row = json!({"k": id, "o": from, "n": m.str("affix"), "l": m.num("level") as u32, "g": m.str("group"), "s": stats});
    if m.str("type") == "Suffix" {
        row["x"] = 1.into();
    }
    if !fits.is_empty() {
        row["f"] = json!(fits);
    }
    row
}

/// A line of text, and the number the trade site knows it by.
type Stat<'a> = (&'a str, u32);

/// Each line of text with the number the trade site knows it by.
fn stats(m: &Table) -> Vec<Stat<'_>> {
    let hashes = m.table("tradeHashes").fields.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.table()?)));
    // Some have an empty line for an effect that the game does not show.
    hashes.flat_map(|(hash, t)| t.strings().filter(|s| !s.is_empty()).map(move |s| (s, hash))).collect()
}

pub struct Essence {
    name: String,
    tier: u32,
    /// Modifier, and the kinds of item it is added to.
    mods: BTreeMap<String, Vec<String>>,
}

pub fn essences(source: &Source) -> Result<Vec<Essence>, String> {
    let read = |(_, e): (String, Table)| {
        let mut mods: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (item, m) in &e.table("mods").fields {
            mods.entry(m.str().unwrap_or_default().to_owned()).or_default().push(item.clone());
        }
        Essence { name: e.str("name").into(), tier: e.num("tierLevel") as u32, mods }
    };
    Ok(source.lua("src/Data/Essence.lua")?.into_iter().map(read).collect())
}

pub fn essence_rows(essences: &[Essence]) -> Vec<Value> {
    essences.iter().map(|e| json!({"n": e.name, "l": e.tier, "m": e.mods})).collect()
}

pub fn runes(source: &Source) -> Result<Vec<Value>, String> {
    let mut rows = vec![];
    for (name, slots) in source.lua("src/Data/ModRunes.lua")? {
        // What one rune does is often the same in several kinds of item.
        let mut effects: Vec<(Map<String, Value>, Vec<&str>)> = vec![];
        let mut first = None;
        for (slot, r) in &slots.fields {
            let Some(r) = r.table() else { continue };
            first.get_or_insert(r);
            let mut effect = Map::from_iter([("s".to_owned(), json!(stats(r)))]);
            let bonded: Vec<&str> = r.table("bonded").strings().collect();
            if !bonded.is_empty() {
                effect.insert("b".into(), json!(bonded));
            }
            match effects.iter_mut().find(|(have, _)| *have == effect) {
                Some((_, slots)) => slots.push(slot),
                None => effects.push((effect, vec![slot])),
            }
        }
        let Some(r) = first else { continue };
        let slots = |(mut effect, slots): (Map<String, Value>, Vec<&str>)| {
            effect.insert("f".into(), json!(slots));
            effect
        };
        let effects: Vec<_> = effects.into_iter().map(slots).collect();
        let mut row = json!({"n": name, "t": r.str("type"), "l": r.num("levelReq") as u32, "e": effects});
        let limit = r.num("limit") as u32;
        if limit > 0 {
            row["q"] = limit.into();
        }
        rows.push(row);
    }
    Ok(rows)
}

/// Campaign areas, for checking the rewards that are written by hand.
pub fn areas(source: &Source) -> Result<Vec<Value>, String> {
    let campaign = |id: &str| id.starts_with('G') && id.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
    let areas = source.lua("src/Data/WorldAreas.lua")?;
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    for (id, a) in areas.into_iter().filter(|(id, _)| campaign(id)) {
        let name = if a.str("baseName").is_empty() { a.str("name") } else { a.str("baseName") };
        let row = json!({"id": id, "zone": name, "level": a.num("level") as u32});
        rows.insert(id, row);
    }
    Ok(rows.into_values().collect())
}
