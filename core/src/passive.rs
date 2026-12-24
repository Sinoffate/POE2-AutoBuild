//! What a passive does for the character: damage first, then life and defences.
//!
//! The totals come from the `engine` crate, which finds the way to the passive. Here they are put into words.

use crate::build::{Build, Set};
use crate::damage::{Effect, Totals, whose};
use crate::data::NodeKind;
use crate::rotation::{From, Round};
use std::collections::BTreeMap;

/// The most lines about life and defences.
const MOST: usize = 3;
/// A smaller change than this, in percent, is not worth a word. One point does little, so it is less than for an item.
const SMALL: f64 = 0.1;

/// How the build takes a passive, for the engine.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick {
    /// 1 or 2 for a weapon set, and 0 for both.
    pub set: u8,
    /// What it picks for the passives that let you choose an attribute, and what for those it does not say.
    pub attributes: BTreeMap<u32, String>,
    pub other: String,
}
impl Pick {
    pub fn new(b: &Build, node: u32) -> Pick {
        let set = match b.route.get(&node) {
            Some((Set::One, _)) => 1,
            Some((Set::Two, _)) => 2,
            _ => 0,
        };
        let count = |a: &str| b.attributes.values().filter(|x| *x == a).count();
        let other = ["Strength", "Dexterity", "Intelligence"].into_iter().filter(|a| count(a) > 0).max_by_key(|a| count(a)).unwrap_or_default();
        Pick { set, attributes: b.attributes.clone(), other: other.into() }
    }
}

/// What the engine found.
#[derive(Clone, Debug)]
pub struct Tried<'a> {
    /// Whether the saved character has it.
    pub taken: bool,
    /// How many points were counted, with the passive itself.
    pub points: usize,
    pub kind: NodeKind,
    /// The skill chosen in the save.
    pub skill: &'a str,
    pub before: &'a Totals,
    pub after: &'a Totals,
    pub from: From,
    pub round: &'a Round,
}

/// What it says, and what was counted for it.
pub fn title(taken: bool, points: usize) -> String {
    match (taken, points) {
        (false, 0..=1) => "If you take it".into(),
        (false, n) => format!("If you take it, with the way there: {n} points"),
        (true, 0..=1) => "If you take it out".into(),
        (true, 2) => "If you take it out, with the one that hangs on it".into(),
        (true, n) => format!("If you take it out, with the {} that hang on it", n - 1),
    }
}

/// One line for each thing that changes. Damage always comes first, even when it stays the same.
pub fn lines(t: &Tried) -> Vec<Effect> {
    let mut out = vec![];
    if t.round.before > 0.0 {
        out.push(change(t.round.before, t.round.after, whose(t.from)).unwrap_or_else(|| same(whose(t.from))));
    } else {
        let with = if t.skill.is_empty() { String::new() } else { format!(" with {}", t.skill) };
        for (k, name) in [("DPS", "DPS"), ("PerUse", "damage per use"), ("MinionCombinedDPS", "minion DPS")] {
            if let Some((a, b)) = t.before.get(k).filter(|a| **a > 0.0).zip(t.after.get(k)) {
                let name = format!("{name}{with}");
                out.push(change(*a, *b, &name).unwrap_or_else(|| same(&name)));
            }
        }
        if out.is_empty() {
            out.push(Effect::plain("No damage to compare for the skill chosen in your save"));
        }
    }
    let of = |t: &Totals, k: &str| t.get(k).copied().unwrap_or_default();
    let all = [("Life", "life"), ("EnergyShield", "energy shield"), ("Mana", "mana"), ("Armour", "armour"), ("Evasion", "evasion"), ("PhysicalMaximumHitTaken", "largest physical hit you survive")];
    let mut changed: Vec<_> = all.iter().filter_map(|(k, name)| change(of(t.before, k), of(t.after, k), name)).collect();
    // The largest ones, in the usual order.
    let mut sizes: Vec<_> = changed.iter().filter_map(|e| e.change).map(f32::abs).collect();
    sizes.sort_by(|a, b| b.total_cmp(a));
    if let Some(least) = sizes.get(MOST - 1) {
        changed.retain(|e| e.change.is_some_and(|c| c.abs() >= *least));
        changed.truncate(MOST);
    }
    if changed.is_empty() {
        // Resistances and the like are not among the totals, so nothing is said about them.
        changed.push(same("life, mana, energy shield, armour and evasion"));
    }
    out.extend(changed);
    if t.kind == NodeKind::Jewel && !t.taken {
        out.push(Effect::plain("The socket is counted without a jewel"));
    }
    out
}

fn same(what: &str) -> Effect {
    Effect { change: Some(0.0), ..Effect::plain(format!("The same {what}")) }
}
fn change(a: f64, b: f64, name: &str) -> Option<Effect> {
    if a <= 0.0 {
        return (b >= 1.0).then(|| Effect { text: format!("+{b:.0} {name}, from nothing"), good: Some(true), change: Some(f32::INFINITY) });
    }
    let p = (b / a - 1.0) * 100.0;
    if p.abs() < SMALL {
        return None;
    }
    let digits = usize::from(p.abs() < 9.95);
    Some(Effect { text: format!("{}{:.digits$}% {name}", if p > 0.0 { "+" } else { "−" }, p.abs()), good: Some(p > 0.0), change: Some(p as f32) })
}
