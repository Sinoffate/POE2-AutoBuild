//! Turns the game's internal stats into the lines a player sees, with the descriptions that Path of Building has.
//! It follows `src/Modules/StatDescriber.lua` there. What it does not know is left out, never guessed.

use crate::Source;
use crate::lua::{self, Lua, Table};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// The descriptions in one file, and the file to look in for the others.
struct Scope {
    /// Which description a stat belongs to.
    of: HashMap<String, u32>,
    all: HashMap<u32, Table>,
    parent: Option<Rc<Scope>>,
}

pub struct Describer<'a> {
    source: &'a Source,
    scopes: RefCell<HashMap<String, Rc<Scope>>>,
}

/// The file that those of single skills build on.
const GENERAL: &str = "skill_stat_descriptions";

/// The order of a line: descriptions of the most general file first, then as they are in the file.
pub type Place = (i32, u32, usize);

impl<'a> Describer<'a> {
    pub fn new(source: &'a Source) -> Self {
        Describer { source, scopes: RefCell::default() }
    }

    fn scope(&self, name: &str) -> Result<Rc<Scope>, String> {
        let name = name.trim_start_matches("specific_skill_stat_descriptions/");
        if let Some(s) = self.scopes.borrow().get(name) {
            return Ok(s.clone());
        }
        const FOLDER: &str = "src/Data/StatDescriptions";
        let own = format!("{FOLDER}/Specific_Skill_Stat_Descriptions/{name}.lua");
        let file = if self.source.has(&own) { own } else { format!("{FOLDER}/{name}.lua") };
        if name != GENERAL && !self.source.has(&file) {
            // A skill can name a file that Path of Building does not have yet. One such skill must not stop everything else.
            eprintln!("Note: there is no {file}, so the general descriptions are used.");
            let s = self.scope(GENERAL)?;
            self.scopes.borrow_mut().insert(name.to_owned(), s.clone());
            return Ok(s);
        }
        let t = lua::returned(&self.source.text(&file)?).map_err(|e| format!("{file}: {e}"))?;
        let (mut of, mut all) = (HashMap::new(), HashMap::new());
        for (k, v) in &t.fields {
            match v {
                Lua::Num(n) => drop(of.insert(k.clone(), *n as u32)),
                Lua::Table(t) => drop(k.parse().map(|k| all.insert(k, t.clone()))),
                _ => {}
            }
        }
        let parent = match t.str("parent") {
            "" => None,
            p => Some(self.scope(p)?),
        };
        let s = Rc::new(Scope { of, all, parent });
        self.scopes.borrow_mut().insert(name.to_owned(), s.clone());
        Ok(s)
    }

    /// The lines for these stats, in the order of the game. `quality` also uses the descriptions that are only for quality.
    pub fn lines(&self, scope: &str, stats: &BTreeMap<&str, f64>, quality: bool) -> Result<BTreeMap<Place, String>, String> {
        let first = self.scope(scope)?;
        let mut found = BTreeMap::new();
        for (stat, _) in stats.iter().filter(|s| *s.1 != 0.0) {
            let (mut at, mut depth) = (Some(&first), 0);
            while let Some(s) = at {
                if let Some(d) = s.of.get(*stat) {
                    if let Some(t) = s.all.get(d) {
                        found.insert((-depth, *d), t.clone());
                    }
                    break;
                }
                (at, depth) = (s.parent.as_ref(), depth + 1);
            }
        }
        let mut out = BTreeMap::new();
        for ((depth, order), t) in found {
            let values: Vec<f64> = keyed(t.table("stats")).iter().filter_map(|s| s.str()).map(|s| stats.get(s).copied().unwrap_or(0.0)).collect();
            let Some(text) = keyed(&t).first().and_then(|l| l.table()).and_then(|l| describe(l, values, quality)) else { continue };
            // A line can have a break of its own, which stays in it.
            let lines = text.split("\\n").map(str::trim).filter(|l| !l.is_empty());
            out.extend(lines.enumerate().map(|(i, l)| ((depth, order, i), l.to_owned())));
        }
        Ok(out)
    }
}

/// The values under `[1]`, `[2]` and so on, or those without a key.
fn keyed(t: &Table) -> Vec<&Lua> {
    if t.list.is_empty() { (1..).map_while(|i| t.get(&i.to_string())).collect() } else { t.list.iter().collect() }
}

/// Fills in the first text whose limits fit the values. None when there is none, or when it needs something we can't work out.
fn describe(texts: &Table, mut values: Vec<f64>, quality: bool) -> Option<String> {
    let fits = |t: &&Table| {
        (quality || t.get("gem_quality").is_none())
            && keyed(t.table("limit")).iter().zip(&values).all(|(l, v)| {
                let l = l.table().map(keyed).unwrap_or_default();
                match (l.first(), l.get(1)) {
                    (Some(Lua::Str(s)), Some(Lua::Num(not))) if s == "!" => v != not,
                    (from, to) => from.and_then(|n| n.num()).is_none_or(|n| *v >= n) && to.and_then(|n| n.num()).is_none_or(|n| *v <= n),
                }
            })
    };
    let all = keyed(texts);
    let t = all.iter().filter_map(|t| t.table()).find(fits)?;
    let mut whole = vec![true; values.len()];
    for change in keyed(t).iter().filter_map(|c| c.table()) {
        let i = (change.num("v") as usize).checked_sub(1);
        match (change.str("k"), i) {
            ("reminderstring" | "canonical_line" | "canonical_stat", _) => {}
            (k, Some(i)) if i < values.len() => (values[i], whole[i]) = work_out(k, values[i], whole[i])?,
            _ => return None,
        }
    }
    let text = t.str("text");
    if text.contains("DNT") {
        return None; // the game never shows it
    }
    fill(text, &values, &whole)
}

/// The value after one change, and whether it is still shown without decimals.
fn work_out(kind: &str, v: f64, whole: bool) -> Option<(f64, bool)> {
    let to = |v: f64, places: i32| {
        let p = 10f64.powi(places);
        (v * p + 0.5).floor() / p
    };
    Some(match kind {
        "negate" => (-v, whole),
        "double" => (v * 2.0, whole),
        "negate_and_double" => (-2.0 * v, whole),
        "add_one" => (v + 1.0, whole),
        "subtract_one" => (v - 1.0, whole),
        "plus_two_hundred" => (v + 200.0, whole),
        "times_twenty" => (v * 20.0, whole),
        "times_one_point_five" => (v * 1.5, whole),
        "multiply_by_four" => (v * 4.0, whole),
        "multiply_by_ten" => (v * 10.0, whole),
        "multiply_by_one_hundred" => (v * 100.0, whole),
        "multiplicative_damage_modifier" => (v + 100.0, whole),
        "divide_by_two_0dp" => (to(v / 2.0, 0), whole),
        "divide_by_three" => (v / 3.0, false),
        "divide_by_four" => (v / 4.0, false),
        "divide_by_five" => (v / 5.0, false),
        "divide_by_six" => (v / 6.0, false),
        "divide_by_ten_0dp" => (to(v / 10.0, 0), whole),
        "divide_by_ten_1dp" | "divide_by_ten_1dp_if_required" => (to(v / 10.0, 1), false),
        "divide_by_twelve" => (v / 12.0, false),
        "divide_by_fifteen_0dp" => (to(v / 15.0, 0), whole),
        "divide_by_twenty" => (v / 20.0, false),
        "divide_by_twenty_then_double_0dp" => (to(v / 20.0, 0) * 2.0, whole),
        "divide_by_fifty" => (v / 50.0, false),
        "divide_by_one_hundred" => (v / 100.0, false),
        "divide_by_one_hundred_and_negate" => (-v / 100.0, false),
        "divide_by_one_hundred_0dp" => (to(v / 100.0, 0), false),
        "divide_by_one_hundred_1dp" => (to(v / 100.0, 1), false),
        "divide_by_one_hundred_2dp" | "divide_by_one_hundred_2dp_if_required" => (to(v / 100.0, 2), false),
        "divide_by_one_thousand" => (v / 1000.0, false),
        "divide_by_ten_thousand_1dp" => (to(v / 10000.0, 1), false),
        "per_minute_to_per_second" => ((v / 60.0 * 10.0).floor() / 10.0, false),
        "per_minute_to_per_second_0dp" => (to(v / 60.0, 0), whole),
        "per_minute_to_per_second_1dp" => (to(v / 60.0, 1), false),
        "per_minute_to_per_second_2dp" | "per_minute_to_per_second_2dp_if_required" => (to(v / 60.0, 2), false),
        "milliseconds_to_seconds" => (v / 1000.0, false),
        "milliseconds_to_seconds_0dp" => (to(v / 1000.0, 0), whole),
        "milliseconds_to_seconds_1dp" => (to(v / 1000.0, 1), false),
        "milliseconds_to_seconds_2dp" | "milliseconds_to_seconds_2dp_if_required" => (to(v / 1000.0, 2), false),
        "deciseconds_to_seconds" => (v / 10.0, false),
        _ => return None,
    })
}

/// A number as the game writes it: without decimals, or with as many as it needs.
fn number(v: f64, whole: bool) -> String {
    let v = if whole { v.trunc() } else { (v * 1e4).round() / 1e4 };
    // Without this, nothing could be written as -0.
    format!("{}", if v == 0.0 { 0.0 } else { v })
}

/// Puts the values in the places of a text: `{0}`, `{0:+d}`, `{:+d}` and `{}`.
fn fill(text: &str, values: &[f64], whole: &[bool]) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let (place, after) = after.split_once('}')?;
        let (i, how) = place.split_once(':').unwrap_or((place, ""));
        let i = if i.is_empty() { 0 } else { i.parse().ok()? };
        let v = *values.get(i)?;
        if !["", "d", "+d"].contains(&how) {
            return None;
        }
        out.push_str(before);
        if how == "+d" && v >= 0.0 {
            out.push('+');
        }
        out.push_str(&number(v, whole[i]));
        rest = after;
    }
    out.push_str(rest);
    Some(out.replace("%%", "%"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lua: &str, values: &[f64], quality: bool) -> Option<String> {
        describe(&lua::returned(&format!("return {lua}")).unwrap(), values.to_vec(), quality)
    }

    #[test]
    fn a_text_is_chosen_by_its_limits() {
        let t = r##"{ [1]={ limit={[1]={[1]=1,[2]=1}}, text="Fires an additional Projectile" }, [2]={ limit={[1]={[1]="#",[2]=-1}}, [1]={ k="negate", v=1 }, text="Fires {0} fewer Projectiles" },
            [3]={ limit={[1]={[1]=2,[2]="#"}}, text="Fires {0:+d} Projectiles" } }"##;
        assert_eq!(text(t, &[1.0], false).unwrap(), "Fires an additional Projectile");
        assert_eq!(text(t, &[-3.0], false).unwrap(), "Fires 3 fewer Projectiles");
        assert_eq!(text(t, &[4.0], false).unwrap(), "Fires +4 Projectiles");
        assert_eq!(text(t, &[0.0], false), None);
    }

    #[test]
    fn numbers_are_written_as_in_the_game() {
        let t = |k: &str| format!(r##"{{ {{ limit={{ {{ "#", "#" }} }}, {{ k="{k}", v=1 }}, text="{{0}}%% for {{0}} seconds" }} }}"##);
        assert_eq!(text(&t("milliseconds_to_seconds_2dp_if_required"), &[1250.0], false).unwrap(), "1.25% for 1.25 seconds");
        assert_eq!(text(&t("milliseconds_to_seconds"), &[8000.0], false).unwrap(), "8% for 8 seconds");
        assert_eq!(text(&t("per_minute_to_per_second"), &[100.0], false).unwrap(), "1.6% for 1.6 seconds");
        assert_eq!(text(&t("passive_hash"), &[100.0], false), None, "what it can't work out is left out");
        assert_eq!(number(-0.0, true), "0");
        assert_eq!(number(-0.5, false), "-0.5");
    }

    #[test]
    fn a_text_for_quality_is_only_for_quality() {
        let t = r##"{ { gem_quality=true, limit={ { "#", "#" } }, text="{0} more" }, { limit={ { "!", 0 } }, text="{0}" } }"##;
        assert_eq!((text(t, &[5.0], true).unwrap(), text(t, &[5.0], false).unwrap()), ("5 more".into(), "5".into()));
    }

    #[test]
    fn a_skill_that_names_a_missing_file_uses_the_general_one() {
        let dir = std::env::temp_dir().join(format!("game-data-descriptions-{}", std::process::id()));
        let folder = dir.join("src/Data/StatDescriptions");
        std::fs::create_dir_all(&folder).unwrap();
        let source = Source(dir.clone());
        let lines = |scope| Describer::new(&source).lines(scope, &BTreeMap::from([("more", 3.0)]), false).map(|l| l.into_values().collect::<Vec<_>>());
        assert!(lines("missing").is_err(), "without the general file, nothing can be trusted");
        std::fs::write(folder.join("skill_stat_descriptions.lua"), r##"return { [1]={ [1]={ [1]={ limit={ { "#", "#" } }, text="{0} more" } }, stats={ [1]="more" } }, ["more"]=1 }"##).unwrap();
        assert_eq!(lines("missing").unwrap(), ["3 more"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
