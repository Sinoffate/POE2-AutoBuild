//! `gems.json`: every skill and support gem, once per name.

use crate::{Source, lua::Table};
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn rows(source: &Source) -> Result<Vec<Value>, String> {
    let gems = source.lua("src/Data/Gems.lua")?;
    let mut skills = HashMap::new();
    for file in source.list("src/Data/Skills")? {
        skills.extend(source.lua(&file)?);
    }

    let mut names: Vec<&str> = vec![];
    let mut versions: HashMap<&str, Vec<&Table>> = HashMap::new();
    for (_, g) in &gems {
        let list = versions.entry(g.str("name")).or_default();
        if list.is_empty() {
            names.push(g.str("name"));
        }
        list.push(g);
    }
    names.into_iter().map(|name| row(name, &versions[name], &skills)).collect()
}

/// Some gems have old versions, or ones that an item grants, under the same name. This finds the one you can cut:
/// it has its own name in its id, is in the main folder, and does not come with an item.
pub fn best<'a>(name: &str, gems: &[&'a Table]) -> &'a Table {
    let flat: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let rank = |g: &&&Table| {
        let (id, variant) = (g.str("gameId"), g.str("variantId"));
        (!id.to_lowercase().ends_with(&format!("gem{flat}")), !id.contains("/Gems/"), ["Unique", "Default", "Corpsewade"].iter().any(|x| variant.contains(x)))
    };
    gems.iter().min_by_key(rank).expect("every name has a gem")
}

fn row(name: &str, gems: &[&Table], skills: &HashMap<String, Table>) -> Result<Value, String> {
    let g = best(name, gems);
    let skill = skills.get(g.str("grantedEffectId")).ok_or_else(|| format!("{name} grants no skill"))?;
    let support = g.str("gemType") == "Support";
    let spirit = if support { 0.0 } else { spirit(skill) };
    let kind = match () {
        () if support => "support",
        () if spirit > 0.0 => "spirit",
        () => "skill",
    };
    let need = |k| g.num(k);
    // The first of equal ones, in the game's order.
    let colour = [("int", need("reqInt")), ("dex", need("reqDex")), ("str", need("reqStr"))].into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).expect("three").0;

    let mut v = json!({"n": name, "k": kind, "t": g.num("Tier") as u8, "c": colour});
    let mut set = |k: &str, x: Value| v[k] = x;
    set("g", g.str("gemType").into());
    // The first of several is enough for people, but nothing says that a targe does what a buckler does.
    let weapon = match g.str("weaponRequirements") {
        "Buckler, Targe" => "Buckler or Targe",
        w => w.split(", ").next().unwrap_or_default(),
    };
    set("w", weapon.into());
    set("d", skill.str("description").replace('\n', " ").into());
    if !support {
        // Shares of a full requirement, in percent.
        set("a", json!([need("reqStr") as u8, need("reqDex") as u8, need("reqInt") as u8]));
    }
    if spirit > 0.0 {
        set("sp", (spirit as u32).into());
    }
    set("i", g.str("gameId").into());
    if g.table("tags").flag("meta") || g.str("gemType") == "Meta" {
        set("m", 1.into());
    }
    Ok(v)
}

/// The spirit it reserves at the first level that says so.
fn spirit(skill: &Table) -> f64 {
    let levels = skill.table("levels").fields.iter().map(|(_, l)| l).chain(&skill.table("levels").list);
    levels.filter_map(|l| l.table()?.get("spiritReservationFlat")?.num()).find(|n| *n > 0.0).unwrap_or(0.0)
}
