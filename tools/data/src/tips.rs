//! `tips.json`: what a tooltip says about a gem at each level, and about a unique item.
//! Path of Building works out the same lines in `src/Classes/GemTooltip.lua`.

use crate::describe::{Describer, Place};
use crate::gems::best;
use crate::lua::{Lua, Table};
use crate::market::{bases, unique, untagged};
use crate::{Section, Source};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// Gems do not go higher, also with every bonus.
const LEVELS: usize = 40;
const QUALITY: f64 = 20.0;

pub fn sections(source: &Source) -> Result<Vec<Section>, String> {
    Ok(vec![Section { name: "gems", rows: gems(source)? }, Section { name: "uniques", rows: uniques(source)? }])
}

fn gems(source: &Source) -> Result<Vec<Value>, String> {
    let mut skills = HashMap::new();
    for file in source.list("src/Data/Skills")? {
        skills.extend(source.lua(&file)?);
    }
    let all = source.lua("src/Data/Gems.lua")?;
    let mut versions: BTreeMap<&str, Vec<&Table>> = BTreeMap::new();
    for (_, g) in &all {
        versions.entry(g.str("name")).or_default().push(g);
    }
    let costs = source.lua("src/Data/Costs.lua")?.into_iter().map(|(k, c)| (k.parse::<usize>().unwrap_or(usize::MAX), c));
    let costs: Vec<Table> = costs.collect::<BTreeMap<_, _>>().into_values().collect();
    let words = Describer::new(source);
    versions.iter().map(|(name, gems)| gem(name, best(name, gems), &skills, &costs, &words).map_err(|e| format!("{name}: {e}"))).collect()
}

fn gem(name: &str, g: &Table, skills: &HashMap<String, Table>, costs: &[Table], words: &Describer) -> Result<Value, String> {
    let (mut parts, mut quality) = (vec![], vec![]);
    let more = (1..).map(|i| g.str(&format!("additionalGrantedEffectId{i}"))).take_while(|id| !id.is_empty());
    for (i, id) in std::iter::once(g.str("grantedEffectId")).chain(more).enumerate() {
        let Some(skill) = skills.get(id) else {
            // Path of Building names some extra ones that it does not have.
            if i > 0 {
                continue;
            }
            return Err(format!("there is no skill {id}"));
        };
        let support = skill.flag("support");
        // A support that comes with a skill has no costs of its own.
        let head = if i == 0 || !support { by_level(skill, |l| Ok(head(skill, l, g, costs, i == 0)))? } else { vec![] };
        let label = if i == 0 || support { "" } else { skill.str("name") };
        let mut first = Some(head);
        for (n, set) in sets(skill).into_iter().enumerate() {
            let mut lines = first.take().unwrap_or_default();
            lines.extend(by_level(skill, |l| stats(set, l, words))?);
            // The first set often has the name of the gem itself.
            let own = set.str("label");
            let label = if n == 0 && (own == skill.str("name") || !label.is_empty() || support) { label } else { own };
            let label = if label == name { "" } else { label };
            if !lines.is_empty() {
                parts.push(if label.is_empty() { json!({"l": lines}) } else { json!({"t": label, "l": lines}) });
            }
        }
        if let Some(lines) = first.filter(|l| !l.is_empty()) {
            parts.push(json!({"l": lines}));
        }
        quality.extend(at_quality(skill, words)?);
    }
    let mut v = json!({"n": name, "p": parts});
    if !quality.is_empty() {
        v["q"] = quality.into();
    }
    Ok(v)
}

fn sets(skill: &Table) -> Vec<&Table> {
    numbered(skill.table("statSets")).into_iter().map(|s| s.1).collect()
}
/// The tables under number keys, in their order.
fn numbered(t: &Table) -> Vec<(usize, &Table)> {
    let mut all: Vec<_> = t.fields.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.table()?))).collect();
    all.sort_by_key(|x| x.0);
    all
}
fn level(t: &Table, level: usize) -> Option<&Table> {
    t.table("levels").get(&level.to_string()).and_then(Lua::table)
}

/// The cost, the times and what else is above the description, at one level.
fn head(skill: &Table, l: usize, g: &Table, costs: &[Table], first: bool) -> BTreeMap<Place, String> {
    let mut out = BTreeMap::new();
    let Some(at) = level(skill, l) else { return out };
    // Each kind of line has a place of its own, so that it stays one line when another is missing at some level.
    let mut say = |place: u32, line: String| _ = out.insert((0, place, 0), line);
    let get = |k: &str| at.get(k).and_then(Lua::num);
    if skill.flag("support") {
        match (get("manaMultiplier"), get("reservationMultiplier")) {
            (Some(a), Some(b)) if a == b => say(0, format!("Cost & Reservation Multiplier: {}%", plain(a + 100.0))),
            (a, b) => {
                b.into_iter().for_each(|b| say(0, format!("Reservation Multiplier: {}%", plain(b + 100.0))));
                a.into_iter().for_each(|a| say(1, format!("Cost Multiplier: {}%", plain(a + 100.0))));
            }
        }
        get("spiritReservationFlat").into_iter().for_each(|s| say(2, format!("Additional Reservation: {} Spirit", plain(s))));
    } else {
        get("spiritReservationFlat").into_iter().for_each(|s| say(0, format!("Reservation: {} Spirit", plain(s))));
        let cost: Vec<String> = costs
            .iter()
            .filter_map(|c| {
                let n = at.table("cost").get(c.str("Resource"))?.num()?;
                Some(c.str("ResourceString").replace("{0}", &plain(n / c.num("Divisor").max(1.0))))
            })
            .collect();
        if !cost.is_empty() {
            say(1, format!("Cost: {}", cost.join(", ")));
        }
    }
    if let Some(c) = get("cooldown") {
        let uses = get("storedUses").filter(|n| *n > 1.0).map(|n| format!(" ({} uses)", plain(n))).unwrap_or_default();
        say(3, format!("Cooldown Time: {c:.2} sec{uses}"));
    }
    if g.table("tags").flag("attack") {
        get("attackSpeedMultiplier").into_iter().for_each(|n| say(4, format!("Attack Speed: {}% of base", plain(n + 100.0))));
        get("attackTime").into_iter().for_each(|n| say(5, format!("Attack Time: {:.2} sec", n / 1000.0)));
        get("baseMultiplier").into_iter().for_each(|n| say(6, format!("Attack Damage: {}% of base", plain(n * 100.0))));
    } else if !skill.flag("hidden") && !skill.flag("support") {
        // Path of Building calls a time of 0 instant, but skills that are never cast have it too.
        skill.get("castTime").and_then(Lua::num).filter(|t| *t > 0.0).into_iter().for_each(|t| say(4, format!("Cast Time: {t:.2} sec")));
    }
    get("critChance").into_iter().for_each(|n| say(7, format!("Critical Hit Chance: {n:.2}%")));
    if first {
        get("levelRequirement").filter(|n| *n > 1.0).into_iter().for_each(|n| say(8, format!("Requires: Level {}", plain(n))));
    }
    out
}
fn plain(n: f64) -> String {
    format!("{}", (n * 100.0).round() / 100.0)
}

/// What one part of a skill does at a level.
fn stats(set: &Table, l: usize, words: &Describer) -> Result<BTreeMap<Place, String>, String> {
    let mut all: BTreeMap<&str, f64> = BTreeMap::new();
    let none = Table::default();
    let at = level(set, l).or_else(|| level(set, 1)).unwrap_or(&none);
    // How a number grows with the character's level is only a guess in Path of Building, so such numbers are left out.
    let grows: Vec<f64> = at.table("statInterpolation").list.iter().filter_map(Lua::num).collect();
    let mut unsure = vec![];
    for (i, s) in set.table("stats").strings().enumerate() {
        if grows.get(i).is_some_and(|g| *g > 1.0) {
            unsure.push(s);
        }
        *all.entry(s).or_default() += at.list.get(i).and_then(Lua::num).unwrap_or(1.0);
    }
    for s in &set.table("constantStats").list {
        if let Some([Lua::Str(k), Lua::Num(n), ..]) = s.table().map(|t| &t.list[..]) {
            *all.entry(k).or_default() += n;
        }
    }
    unsure.iter().for_each(|s| _ = all.remove(s));
    let mut out = BTreeMap::new();
    let own = |k: &str| at.get(k).and_then(Lua::num);
    own("critChance").into_iter().for_each(|n| _ = out.insert((i32::MIN, 0, 0), format!("Critical Hit Chance: {n:.2}%")));
    own("baseMultiplier").into_iter().for_each(|n| _ = out.insert((i32::MIN, 1, 0), format!("Attack Damage: {}%", plain(n * 100.0))));
    out.extend(words.lines(set.str("statDescriptionScope"), &all, false)?);
    Ok(out)
}

/// What 20% quality adds.
fn at_quality(skill: &Table, words: &Describer) -> Result<Vec<String>, String> {
    let sets = sets(skill);
    let mut out: Vec<String> = vec![];
    for q in &skill.table("qualityStats").list {
        let Some([Lua::Str(stat), Lua::Num(each), Lua::Table(of), ..]) = q.table().map(|t| &t.list[..]) else { continue };
        let of = of.list.first().and_then(Lua::num).unwrap_or(0.0) as usize;
        let Some(set) = sets.get(of).or(sets.first()) else { continue };
        for line in words.lines(set.str("statDescriptionScope"), &BTreeMap::from([(stat.as_str(), (each * QUALITY).trunc())]), true)?.into_values() {
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    Ok(out)
}

/// The lines of all levels in one list. A line that never changes is a text. Any other is `["text with #", first level, numbers…]`,
/// with a list of numbers for each `#`, or a single number that is the same at each level.
fn by_level(skill: &Table, lines: impl Fn(usize) -> Result<BTreeMap<Place, String>, String>) -> Result<Vec<Value>, String> {
    struct Run {
        text: String,
        from: usize,
        numbers: Vec<Vec<String>>,
    }
    let levels: Vec<usize> = numbered(skill.table("levels")).into_iter().map(|l| l.0).filter(|l| (1..=LEVELS).contains(l)).collect();
    let mut all: BTreeMap<Place, Vec<Run>> = BTreeMap::new();
    for l in &levels {
        for (place, line) in lines(*l)? {
            if line.contains('#') {
                return Err(format!("{line} has a # of its own"));
            }
            let (text, numbers) = apart(&line);
            let runs = all.entry(place).or_default();
            match runs.last_mut().filter(|r| r.text == text && r.from + r.numbers.len() == *l) {
                Some(r) => r.numbers.push(numbers),
                None => runs.push(Run { text, from: *l, numbers: vec![numbers] }),
            }
        }
    }
    let mut out = vec![];
    for r in all.into_values().flatten() {
        let same = |i: usize| r.numbers.iter().all(|n| n[i] == r.numbers[0][i]);
        // Numbers that never change go back in the text.
        let mut text = String::new();
        let mut columns = vec![];
        for (i, piece) in r.text.split('#').enumerate() {
            if i > 0 {
                if same(i - 1) {
                    text += &r.numbers[0][i - 1];
                } else {
                    text.push('#');
                    columns.push(Value::from(r.numbers.iter().map(|n| number(&n[i - 1])).collect::<Vec<_>>()));
                }
            }
            text += piece;
        }
        if columns.is_empty() && r.numbers.len() == levels.len() {
            out.push(text.into());
            continue;
        }
        let mut row = vec![text.into(), r.from.into(), r.numbers.len().into()];
        row.extend(columns);
        out.push(row.into());
    }
    Ok(out)
}
/// A number as such, or as a text when it would lose the zeros at its end.
fn number(s: &str) -> Value {
    let read: Option<Value> = serde_json::from_str(s).ok();
    let kept = read.as_ref().is_some_and(|v| {
        let back = v.to_string();
        back == s
    });
    read.filter(|_| kept).unwrap_or_else(|| s.into())
}
/// A line with `#` for each number, and the numbers.
fn apart(line: &str) -> (String, Vec<String>) {
    let (mut text, mut numbers) = (String::new(), vec![]);
    let mut rest = line;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let end = rest[at..].find(|c: char| !c.is_ascii_digit() && c != '.').map_or(rest.len(), |e| at + e);
        let end = at + rest[at..end].trim_end_matches('.').len();
        text += &rest[..at];
        text.push('#');
        numbers.push(rest[at..end].to_owned());
        rest = &rest[end..];
    }
    (text + rest, numbers)
}

/// What a unique says as it drops now. Lines that depend on which one drops are in a list of their own.
fn uniques(source: &Source) -> Result<Vec<Value>, String> {
    let bases = bases(source)?;
    let mut out = vec![];
    for file in source.list("src/Data/Uniques")? {
        for text in source.lua_list(&file)? {
            let text = text.str().unwrap_or_default();
            let Some((name, base)) = unique(text, &bases)? else { continue };
            let (mut implicit, always, some) = says(text, name, base);
            // The uniques are written by hand and can lag behind, such as the charm slots of belts. The bases come from the game's files.
            for line in &mut implicit {
                if let Some(now) = bases[base].iter().find(|l| apart(l).0 == apart(line).0) {
                    line.clone_from(now);
                }
            }
            let mut v = json!({"n": name, "b": base, "l": always});
            for (k, list) in [("i", implicit), ("o", some)] {
                if !list.is_empty() {
                    v[k] = list.into();
                }
            }
            out.push(v);
        }
    }
    out.sort_by_key(|u| (u["n"].to_string(), u["b"].to_string()));
    out.dedup();
    Ok(out)
}

/// What only Path of Building needs.
const ABOUT: [&str; 14] = ["Version", "Variant", "League", "Source", "Implicits", "LevelReq", "Sockets", "Radius", "Base Type Id", "Crafted", "Allow Duplicate Variants", "Item Level", "Quality", "Rune"];

/// The implicit lines, those that are always there, and those of which only some are.
fn says(text: &str, name: &str, base: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let all: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let named = |what: &str| -> Vec<&str> { all.iter().filter_map(|l| l.strip_prefix(what)?.strip_prefix(": ")).collect() };
    let (versions, variants) = (named("Version"), named("Variant"));
    let old = |v: &str| v.contains("Pre ") || v.starts_with(|c: char| c.is_ascii_digit()) && v.contains('.');
    // Old variants stand for older versions of the game. The others are a choice, unless the only one left is the current one.
    let now: Vec<usize> = (1..=variants.len()).filter(|i| !old(variants[i - 1])).collect();
    let ids = |line: &str, tag: &str| -> Option<Vec<usize>> { Some(line.split_once(tag)?.1.split_once('}')?.0.split(',').filter_map(|n| n.trim().parse().ok()).collect()) };
    let mut implicits: usize = named("Implicits").first().and_then(|n| n.parse().ok()).unwrap_or(0);
    let (mut implicit, mut always, mut some) = (vec![], vec![], vec![]);
    for line in &all[1..] {
        let plain = untagged(line);
        let about = plain.split_once(": ").is_some_and(|(k, _)| ABOUT.contains(&k) || k.starts_with("Selected ") || k.starts_with("Has Alt "));
        if about || plain == base || plain == name || plain.starts_with("Requires Level ") {
            continue;
        }
        // They are counted with those of other versions.
        let is_implicit = implicits > 0;
        implicits = implicits.saturating_sub(1);
        if ids(line, "{version:").is_some_and(|v| !v.contains(&versions.len())) || plain.contains('{') {
            continue;
        }
        let of = ids(line, "{variant:");
        let list = match of {
            Some(v) if !now.iter().any(|n| v.contains(n)) => continue,
            Some(v) if !now.iter().all(|n| v.contains(n)) => &mut some,
            _ if is_implicit => &mut implicit,
            _ => &mut always,
        };
        list.push(plain.to_owned());
    }
    (implicit, always, some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unique_says_what_it_does_now() {
        let text = "Test Ring\nGold Ring\nVersion: Pre 1.0.0\nVersion: Current\nRequires Level 52\nVariant: Pre 0.2.0\nVariant: Fire\nVariant: Cold\nLeague: Old\nImplicits: 2\n{version:1}(1-2)% old implicit\n{version:2}{tags:drop}(3-4)% implicit\n{tags:life}+(5-6) to maximum Life\n{version:1}Gone\n{variant:1}Gone too\n{variant:2}+1 Fire\n{variant:3}+1 Cold\n{variant:2,3}Both\nLeft ring slot: Yes";
        let (implicit, always, some) = says(text, "Test Ring", "Gold Ring");
        assert_eq!(implicit, ["(3-4)% implicit"]);
        assert_eq!(always, ["+(5-6) to maximum Life", "Both", "Left ring slot: Yes"]);
        assert_eq!(some, ["+1 Fire", "+1 Cold"]);
    }

    #[test]
    fn numbers_come_apart_from_a_line() {
        assert_eq!(apart("Deals 1.50 to 20% more."), ("Deals # to #% more.".into(), vec!["1.50".into(), "20".into()]));
        assert_eq!((number("1.50"), number("1.5"), number("20")), (json!("1.50"), json!(1.5), json!(20)));
    }
}
