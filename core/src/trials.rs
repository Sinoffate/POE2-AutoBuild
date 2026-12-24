//! What to know before each ascendancy trial: the key, what ends a run and what to bring.
//! `data/trials.json` is written by hand, like the boss advice. Everything in it was found in at least two of the sources it
//! lists, and `left_out` says what was not clear. After a new patch it has to be checked again by hand.

use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Trials {
    /// The game patch it was checked for, such as `1.0`.
    pub patch: String,
    /// The day it was checked, such as `2026-12-24`.
    pub checked: String,
    /// What a key of too low a level does.
    pub low_key: String,
    pub trials: Vec<Trial>,
}

#[derive(Debug, Deserialize)]
pub struct Trial {
    pub name: String,
    /// The kind of the campaign reward it gives.
    pub reward: String,
    /// The zone it starts in.
    pub area: String,
    /// How the ids of its other zones begin.
    inside: Vec<String>,
    /// The campaign zones where its first key drops.
    pub key_areas: Vec<String>,
    /// The level of the campaign's own trial.
    pub level: u8,
    first: String,
    second: String,
    again: String,
    third: String,
    fourth: String,
    pub ends: String,
    bring: String,
    /// Chaos resistance helps too.
    chaos: bool,
    /// Movement speed helps.
    speed: bool,
    pub sources: Vec<String>,
    /// What the sources do not agree on.
    pub left_out: String,
}

static TRIALS: LazyLock<Trials> = LazyLock::new(|| serde_json::from_str(include_str!("../data/trials.json")).expect("trial data"));

impl Trials {
    pub fn get() -> &'static Trials {
        &TRIALS
    }
    /// The trial that a zone belongs to.
    pub fn at(&self, area: &str) -> Option<&Trial> {
        self.trials.iter().find(|t| t.area == area || t.inside.iter().any(|p| area.starts_with(p.as_str())))
    }
    pub fn of(&self, reward: &str) -> Option<&Trial> {
        self.trials.iter().find(|t| t.reward == reward)
    }
}

impl Trial {
    /// The key for the next two points, from 1 for the first pair to 4 for the last. `again` says that this trial already
    /// gave its campaign points, so the second pair needs a better key here.
    pub fn key(&self, pair: u8, again: bool) -> &str {
        match pair {
            1 => &self.first,
            2 if again => &self.again,
            2 => &self.second,
            3 => &self.third,
            _ => &self.fourth,
        }
    }
    /// What to bring. `have` gives a number of the saved character, such as `FireResist`, when it is known.
    pub fn bring_line(&self, have: impl Fn(&str) -> Option<f64>) -> String {
        let mut out = resistances(self.chaos, &have);
        out += &format!(" {}", self.bring);
        if let Some(speed) = have("EffectiveMovementSpeedMod").filter(|v| self.speed && v.is_finite()) {
            out += &format!(" Your movement speed was {:+.0}% at your last import.", (speed - 1.0) * 100.0);
        }
        out
    }
}

/// Which resistances to raise, and how far the character is from full ones.
pub fn resistances(chaos: bool, have: impl Fn(&str) -> Option<f64>) -> String {
    let elements = ["Fire", "Cold", "Lightning"];
    let own: Vec<(&str, f64)> = elements.iter().chain(chaos.then_some(&"Chaos")).filter_map(|r| Some((*r, have(&format!("{r}Resist"))?))).collect();
    let low: Vec<String> = own.iter().filter(|r| r.1 < 75.0).map(|(r, v)| format!("{v:.0}% {}", r.to_lowercase())).collect();
    let all = if chaos { "elemental and chaos" } else { "elemental" };
    if !low.is_empty() {
        return format!("Raise your {all} resistances. You had {} at your last import.", crate::tracker::listed(&low));
    }
    if elements.iter().all(|e| own.iter().any(|o| o.0 == *e)) && own.len() == elements.len() + usize::from(chaos) {
        return format!("Your {all} resistances were full at your last import.");
    }
    format!("Raise your {all} resistances.")
}
