//! What to do after the campaign, through the Fortress to its last boss.
//! `data/atlas.json` is written by hand, and `left_out` says what its sources do not agree on. It has to be checked again after a new patch.
//! The log says which areas a character entered, not whether it finished a map, so leaving one counts until something says otherwise.

use crate::tracker::{Step, Tracker};
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub struct Atlas {
    /// The game patch it was checked for, such as `1.0`.
    pub patch: String,
    /// The day it was checked, such as `2026-12-24`.
    pub checked: String,
    pub sources: Vec<String>,
    pub left_out: String,
    /// In the order of the quest.
    pub steps: Vec<AtlasStep>,
}

#[derive(Debug, Deserialize)]
pub struct AtlasStep {
    pub id: String,
    /// The game's name of its areas, or our own when it has none.
    pub name: String,
    /// The areas it is done in. Empty when that can be any map.
    pub areas: Vec<String>,
    /// The steps that have to be done before it. Two steps that name the same one can be done in any order.
    pub after: Vec<String>,
    /// Whether its area was already visited for an earlier step, so that only a visit after the steps before it counts.
    #[serde(default)]
    pub again: bool,
    /// Other areas that only open after it.
    pub opens: Vec<String>,
    /// What to do from outside, such as `Go to the Ancient Gateway`.
    pub go: String,
    pub why: String,
    /// What to do in its areas, such as `kill the boss`.
    pub here: String,
    /// What comes then, such as `go to the Ancient Gateway`.
    pub then: String,
}

static ATLAS: LazyLock<Atlas> = LazyLock::new(|| serde_json::from_str(include_str!("../data/atlas.json")).expect("atlas data"));

impl Atlas {
    pub fn get() -> &'static Atlas {
        &ATLAS
    }
    /// Which steps are done, and the next one unless that is all of them.
    pub fn look(&self, t: &Tracker) -> (Vec<bool>, Option<Step>) {
        let entered = t.me.as_ref().map_or(&[][..], |me| t.entered(me));
        // A long history has thousands of maps, and only a few of them are looked at again and again.
        let fixed: HashSet<&str> = self.steps.iter().flat_map(|s| s.areas.iter().chain(&s.opens)).map(String::as_str).collect();
        let look = Look { steps: &self.steps, t, been: entered.iter().map(String::as_str).filter(|z| fixed.contains(z)).collect(), any_map: entered.iter().any(|z| z.starts_with("Map") && !z.contains("Hideout")) };
        (self.steps.iter().map(|s| look.has(s)).collect(), look.next())
    }
}

/// The steps as one character has them.
struct Look<'a> {
    steps: &'a [AtlasStep],
    t: &'a Tracker,
    /// The areas of the steps that it has entered, in order.
    been: Vec<&'a str>,
    any_map: bool,
}
impl Look<'_> {
    /// Where the character stands comes first, because some steps have no fixed order.
    fn next(&self) -> Option<Step> {
        let step = |s: &AtlasStep, title, detail| Some(Step { title, detail, tick: Some(s.key()), route: true, ..Default::default() });
        let mut open = self.steps.iter().filter(|s| !self.has(s));
        if let Some(s) = open.clone().find(|s| s.stands_in(self.t) && self.entered(s)) {
            return step(s, format!("Here in {}: {}", s.name, s.here), format!("Then {}.", s.then));
        }
        let s = open.next()?;
        // The last one that counts only because the character is not there any more
        let unsure = self.steps.iter().filter(|b| !b.areas.is_empty() && self.left(b) && self.t.ticked(&b.key()).is_none() && !self.proven(b));
        let unsure = unsure.max_by_key(|b| self.been.iter().rposition(|z| b.is_in(z)));
        let first = unsure.map(|b| format!(" If you left {}{} early, finish it first.", if b.name.starts_with("The ") { "" } else { "the " }, b.name));
        step(s, s.go.clone(), format!("{}{}", s.why, first.unwrap_or_default()))
    }
    /// Whether a step is done. A tick by hand wins, then what comes after it, then where the character has been.
    fn has(&self, s: &AtlasStep) -> bool {
        self.t.ticked(&s.key()).unwrap_or_else(|| self.proven(s) || self.left(s))
    }
    /// Whether something that needs this step was reached or ticked.
    fn proven(&self, s: &AtlasStep) -> bool {
        let next = |n: &AtlasStep| self.t.ticked(&n.key()) == Some(true) || self.entered(n) || self.proven(n);
        self.been.iter().any(|z| s.opens.iter().any(|o| o == z)) || self.steps.iter().filter(|n| n.after.contains(&s.id)).any(next)
    }
    fn entered(&self, s: &AtlasStep) -> bool {
        self.been[if s.again { self.since(s) } else { 0 }..].iter().any(|z| s.is_in(z))
    }
    /// Where the visits begin that came after the steps before this one.
    fn since(&self, s: &AtlasStep) -> usize {
        let all = self.been.len();
        let visit = |b: &AtlasStep| match self.been.iter().position(|z| b.is_in(z)) {
            Some(i) => i,
            // Ticked by hand and never seen, so only the visit that is going on is sure to be after it.
            None if s.stands_in(self.t) && self.t.ticked(&b.key()) == Some(true) => all.saturating_sub(1),
            None => all,
        };
        self.steps.iter().filter(|b| s.after.contains(&b.id)).map(visit).max().unwrap_or(0)
    }
    /// Whether the character was in its area and is not there now. The first map counts at once, because any map can be it.
    fn left(&self, s: &AtlasStep) -> bool {
        if s.areas.is_empty() { s.after.is_empty() && self.any_map } else { !s.stands_in(self.t) && self.entered(s) }
    }
}

impl AtlasStep {
    /// How it is remembered when it is ticked by hand.
    pub fn key(&self) -> String {
        format!("atlas:{}", self.id)
    }
    /// Whether the character is in one of its areas.
    pub fn stands_in(&self, t: &Tracker) -> bool {
        t.here().is_some_and(|a| self.is_in(&a.id))
    }
    fn is_in(&self, area: &str) -> bool {
        self.areas.iter().any(|a| a == area)
    }
}
