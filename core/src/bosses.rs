//! What to expect from the boss that ends each act, and from the dreams of Act 6.
//! `data/bosses.json` is written by hand. Everything in it was found in at least two of the sources it lists, and
//! `left_out` says what was not clear. After a new patch it has to be checked again by hand.

use crate::data::act_of;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Bosses {
    /// The game patch it was checked for, such as `1.0`.
    pub patch: String,
    /// The day it was checked, such as `2026-12-24`.
    pub checked: String,
    pub bosses: Vec<Boss>,
}

#[derive(Debug, Deserialize)]
pub struct Boss {
    pub area: String,
    pub name: String,
    /// The zones that lead to it.
    pub before: Vec<String>,
    /// The kinds of damage it deals, in lower case.
    pub damage: Vec<String>,
    /// The resistances that help most. Empty when none does.
    pub resist: Vec<String>,
    pub avoid: Vec<String>,
    pub sources: Vec<String>,
    /// What the sources do not agree on.
    pub left_out: String,
}

static BOSSES: LazyLock<Bosses> = LazyLock::new(|| serde_json::from_str(include_str!("../data/bosses.json")).expect("boss data"));

impl Bosses {
    pub fn get() -> &'static Bosses {
        &BOSSES
    }
    /// The boss of a zone.
    pub fn of(&self, area: &str) -> Option<&Boss> {
        self.bosses.iter().find(|b| b.area == area)
    }
    /// The boss that a zone leads to.
    pub fn after(&self, area: &str) -> Option<&Boss> {
        self.bosses.iter().find(|b| b.before.iter().any(|z| z == area))
    }
}

impl Boss {
    pub fn act(&self) -> u8 {
        act_of(&self.area).unwrap_or_default()
    }
    /// Its damage and what helps against it. `have` gives the character's own resistance, such as `Fire`, when it is known.
    pub fn damage_line(&self, have: impl Fn(&str) -> Option<f64>) -> String {
        let damage = listed(&self.damage);
        if self.resist.is_empty() {
            return format!("Deals {damage} damage, so resistances do not help much.");
        }
        let resist = listed(&self.resist);
        let own: Vec<(&String, f64)> = self.resist.iter().filter_map(|r| Some((r, have(&capital(r))?))).collect();
        let low: Vec<String> = own.iter().filter(|(_, v)| *v < 75.0).map(|(r, v)| format!("{v:.0}% {r}")).collect();
        if own.len() == self.resist.len() && low.is_empty() {
            return format!("Deals {damage} damage. Your {resist} resistance was full at your last import.");
        }
        let yours = if low.is_empty() { String::new() } else { format!(" You had {} at your last import.", listed(&low)) };
        format!("Deals {damage} damage. Raise your {resist} resistance.{yours}")
    }
}

fn capital(s: &str) -> String {
    s[..1].to_uppercase() + &s[1..]
}
/// `a, b and c`
fn listed(all: &[String]) -> String {
    match all {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => all.concat(),
    }
}
