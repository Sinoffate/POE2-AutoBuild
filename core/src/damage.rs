//! What an item changes about damage and defences, going by Path of Building's own calculation.
//!
//! The totals come from the `engine` crate. Here they are checked against the player's save and put into words.

use crate::pob::{self, Result};
use crate::rotation::{From, Plan, Round};
use std::collections::BTreeMap;

/// Numbers by Path of Building's own names for them, such as `Life`.
pub type Totals = BTreeMap<String, f64>;

/// How far the engine may be from the save, as a part of the whole.
const APART: f64 = 0.02;
/// A smaller change than this, in percent, is not worth a word.
const SMALL: f64 = 2.0;

/// What a save can be checked by. The first list is about damage.
const DAMAGE: [&str; 6] = ["TotalDPS", "CombinedDPS", "AverageDamage", "CombinedAvg", "MinionTotalDPS", "MinionCombinedDPS"];
const DEFENCE: [&str; 6] = ["Life", "Mana", "EnergyShield", "Armour", "Evasion", "PhysicalMaximumHitTaken"];

/// The totals that Path of Building wrote down when the build was saved.
pub fn saved(xml: &str) -> Result<Totals> {
    let doc = pob::open(xml)?;
    let stats = doc.descendants().filter_map(|n| {
        let of = match n.tag_name().name() {
            "PlayerStat" => "",
            "MinionStat" => "Minion",
            _ => return None,
        };
        Some((format!("{of}{}", n.attribute("stat")?), n.attribute("value")?.parse::<f64>().ok().filter(|v| v.is_finite())?))
    });
    Ok(stats.collect())
}

/// Whether the engine got the same totals as the save, for everything both of them know.
pub fn matches(saved: &Totals, now: &Totals) -> bool {
    let both = |keys: &[&str]| keys.iter().filter_map(|k| Some((*saved.get(*k)?, *now.get(*k)?))).collect::<Vec<_>>();
    let near = |(a, b): &(f64, f64)| (a - b).abs() <= (APART * a.abs().max(b.abs())).max(1.0);
    let (damage, defence) = (both(&DAMAGE), both(&DEFENCE));
    !damage.is_empty() && !defence.is_empty() && damage.iter().chain(&defence).all(near)
}

/// One line about what the item does.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub text: String,
    /// Better, worse, or neither.
    pub good: Option<bool>,
    /// By how many percent, where it says so. Infinite if there was nothing before.
    pub change: Option<f32>,
}
impl Effect {
    pub fn plain(text: impl Into<String>) -> Self {
        Effect { text: text.into(), good: None, change: None }
    }
}

/// What the damage of a rotation is called.
pub(crate) fn whose(from: From) -> &'static str {
    match from {
        From::Player => "DPS with your rotation",
        From::Bosses => "DPS with the boss rotation",
        From::Maps => "DPS with the map rotation",
        From::Full | From::Save => "Full DPS",
    }
}

/// What changes, with the damage of the whole rotation in the place of the one skill chosen in the save.
pub fn effects_of_round(plan: &Plan, round: &Round, before: &Totals, after: &Totals) -> Vec<Effect> {
    let what = whose(plan.from);
    let one = |v| Totals::from([("DPS".to_owned(), v)]);
    let mut out = vec![change_or_same(&one(round.before), &one(round.after), "DPS", what)];
    let left_out: Vec<_> = round.parts.iter().filter(|p| p.out.is_some()).map(|p| p.name.as_str()).collect();
    if !left_out.is_empty() {
        out.push(Effect::plain(format!("Not counted: {}", left_out.join(", "))));
    }
    out.extend(defences(before, after));
    out
}

fn get(t: &Totals, k: &str) -> f64 {
    t.get(k).copied().unwrap_or_default()
}
/// The change of one number, unless it is too small for a word.
fn change(before: &Totals, after: &Totals, k: &str, name: &str) -> Option<Effect> {
    let (a, b) = (get(before, k), get(after, k));
    if a <= 0.0 {
        // There is no percentage of nothing.
        return (b >= 1.0).then(|| Effect { text: format!("+{b:.0} {name}, from nothing"), good: Some(true), change: Some(f32::INFINITY) });
    }
    let p = (b / a - 1.0) * 100.0;
    (p.abs() >= SMALL).then(|| Effect { text: percent(p) + " " + name, good: Some(p > 0.0), change: Some(p as f32) })
}
/// The same with a word for a small change too.
fn change_or_same(before: &Totals, after: &Totals, k: &str, name: &str) -> Effect {
    let (a, b) = (get(before, k), get(after, k));
    change(before, after, k, name).unwrap_or_else(|| Effect { change: (a > 0.0).then(|| (b / a * 100.0 - 100.0) as f32), ..Effect::plain(format!("About the same {name}")) })
}
pub fn percent(p: f64) -> String {
    format!("{}{:.0}%", if p > 0.0 { "+" } else { "−" }, p.abs())
}
/// What changes about staying alive.
fn defences(before: &Totals, after: &Totals) -> Vec<Effect> {
    let all = [("Life", "life"), ("EnergyShield", "energy shield"), ("Mana", "mana"), ("Armour", "armour"), ("Evasion", "evasion"), ("PhysicalMaximumHitTaken", "largest physical hit you survive")];
    let changed: Vec<_> = all.iter().filter_map(|(k, name)| change(before, after, k, name)).collect();
    if changed.is_empty() { vec![Effect { change: Some(0.0), ..Effect::plain("About the same life and defences") }] } else { changed }
}

/// What changes from one set of totals to the other. Damage always comes first, even when it stays the same.
pub fn effects(skill: &str, before: &Totals, after: &Totals) -> Vec<Effect> {
    let with = if skill.is_empty() { String::new() } else { format!(" with {skill}") };
    let mut out = vec![];
    let kinds = [("DPS", "DPS"), ("PerUse", "damage per use"), ("MinionCombinedDPS", "minion DPS")];
    let known: Vec<_> = kinds.iter().filter(|(k, _)| get(before, k) > 0.0 && after.contains_key(*k)).collect();
    for (k, name) in &known {
        out.push(change_or_same(before, after, k, &format!("{name}{with}")));
    }
    if known.is_empty() {
        out.push(Effect::plain(match kinds.iter().any(|(k, _)| get(before, k) > 0.0) {
            true => "This item changes which skill counts, so its damage can't be compared.".into(),
            false if skill.is_empty() => "No damage skill is chosen in your Path of Building save.".into(),
            false => format!("Path of Building has no damage for {skill}, the skill chosen in your save."),
        }));
    }
    out.extend(defences(before, after));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotation::{Out, Part};

    fn totals(of: &[(&str, f64)]) -> Totals {
        of.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }
    fn say(before: &[(&str, f64)], after: &[(&str, f64)]) -> Vec<String> {
        effects("Spark", &totals(before), &totals(after)).into_iter().map(|e| e.text).collect()
    }

    #[test]
    fn says_what_changes() {
        let all =
            effects("Spark", &totals(&[("DPS", 1000.0), ("Life", 2000.0), ("Armour", 100.0), ("Mana", 500.0)]), &totals(&[("DPS", 1084.0), ("Life", 1900.0), ("Armour", 101.0), ("Mana", 500.0), ("EnergyShield", 40.0)]));
        let lines: Vec<_> = all.iter().map(|e| (e.text.as_str(), e.good)).collect();
        assert_eq!(lines, [("+8% DPS with Spark", Some(true)), ("−5% life", Some(false)), ("+40 energy shield, from nothing", Some(true))]);
        assert_eq!(say(&[("DPS", 1000.0), ("Life", 100.0)], &[("DPS", 1010.0), ("Life", 101.0)]), ["About the same DPS with Spark", "About the same life and defences"]);
        assert_eq!(say(&[("PerUse", 100.0), ("Life", 100.0)], &[("PerUse", 50.0), ("Life", 100.0)])[0], "−50% damage per use with Spark");
        // A weapon the skill can't use.
        assert_eq!(say(&[("DPS", 100.0)], &[("DPS", 0.0)])[0], "−100% DPS with Spark");
    }

    #[test]
    fn says_what_the_rotation_does() {
        let plan = |from| Plan { from, skills: vec![], flasks: true, charms: false, conditions: Default::default() };
        let first = |from, after| effects_of_round(&plan(from), &Round { before: 200.0, after, parts: vec![] }, &totals(&[("Life", 100.0)]), &totals(&[("Life", 110.0)])).into_iter().map(|e| e.text).collect::<Vec<_>>();
        assert_eq!(first(From::Bosses, 216.0), ["+8% DPS with the boss rotation", "+10% life"]);
        assert_eq!(first(From::Full, 201.0)[0], "About the same Full DPS");
        assert_eq!(first(From::Player, 0.0)[0], "−100% DPS with your rotation");
        // A skill that is left out is named right away.
        let part = |name: &str, out| Part { name: name.into(), uses: 1, share: 1.0, change: None, out };
        let round = Round { before: 200.0, after: 100.0, parts: vec![part("Spark", None), part("Despair", Some(Out::Missing)), part("Parry", Some(Out::Held))] };
        assert_eq!(effects_of_round(&plan(From::Maps), &round, &totals(&[]), &totals(&[]))[1].text, "Not counted: Despair, Parry");
    }

    #[test]
    fn says_when_there_is_no_damage() {
        assert!(say(&[("DPS", 0.0), ("Life", 1.0)], &[("DPS", 0.0), ("Life", 1.0)])[0].contains("no damage for Spark"));
        assert!(say(&[("DPS", 5.0)], &[])[0].contains("changes which skill counts"));
        assert!(effects("", &totals(&[]), &totals(&[]))[0].text.contains("No damage skill"));
    }

    #[test]
    fn a_save_has_to_agree() {
        let xml = r#"<PathOfBuilding2><Build level="1"><PlayerStat stat="TotalDPS" value="1000"/><PlayerStat stat="Life" value="500"/><PlayerStat stat="Odd" value="inf"/><MinionStat stat="CombinedDPS" value="70"/></Build></PathOfBuilding2>"#;
        let s = saved(xml).unwrap();
        assert_eq!(s, totals(&[("TotalDPS", 1000.0), ("Life", 500.0), ("MinionCombinedDPS", 70.0)]));
        let now = |dps, life, minion| totals(&[("TotalDPS", dps), ("Life", life), ("MinionCombinedDPS", minion), ("Mana", 9.0)]);
        assert!(matches(&s, &now(1015.0, 495.0, 70.5)));
        assert!(!matches(&s, &now(1100.0, 500.0, 70.0)));
        assert!(!matches(&s, &now(1000.0, 470.0, 70.0)));
        assert!(!matches(&s, &now(1000.0, 500.0, 90.0)));
        // A save without numbers says nothing either way, so it does not count.
        assert!(!matches(&totals(&[]), &now(1000.0, 500.0, 70.0)));
        assert!(!matches(&totals(&[("Life", 500.0)]), &now(1000.0, 500.0, 70.0)));
    }

    #[test]
    fn a_change_says_how_large_it_is() {
        let now = [("DPS", 1000.0), ("Life", 2000.0), ("Mana", 500.0)];
        let found = effects("", &totals(&now), &totals(&[("DPS", 1000.0), ("Life", 1500.0), ("Mana", 500.0), ("EnergyShield", 40.0)]));
        assert_eq!(found.iter().map(|e| e.change).collect::<Vec<_>>(), [Some(0.0), Some(-25.0), Some(f32::INFINITY)]);
        assert_eq!(Effect::plain("Not counted: Shroud").change, None);
    }
}
