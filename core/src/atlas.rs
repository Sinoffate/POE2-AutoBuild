//! What to do after the campaign, up to the first points for the Atlas tree.
//! `data/atlas.json` is written by hand, and `left_out` says what its sources do not agree on. It has to be checked again after a new patch.
//! The log says which areas a character entered, not whether it finished a map, so leaving one counts until something says otherwise.

use crate::tracker::{Step, Tracker};
use serde::Deserialize;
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
    /// Areas that only open after it.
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
    /// The next step, or nothing when all are done.
    pub fn next(&self, t: &Tracker) -> Option<Step> {
        let (i, s) = self.steps.iter().enumerate().find(|(i, _)| !self.has(*i, t))?;
        let step = |title, detail| Some(Step { title, detail, tick: Some(s.key()), route: true, ..Default::default() });
        if s.stands_in(t) {
            return step(format!("Here in {}: {}", s.name, s.here), format!("Then {}.", s.then));
        }
        let unsure = self.steps[..i].iter().rfind(|b| !b.areas.is_empty() && t.ticked(&b.key()).is_none());
        let first = unsure.map(|b| format!(" If you left the {} early, finish it first.", b.name)).unwrap_or_default();
        step(s.go.clone(), format!("{}{first}", s.why))
    }
    /// Whether a step is done. A tick by hand wins, then the later steps, then where the character has been.
    pub fn has(&self, i: usize, t: &Tracker) -> bool {
        let s = &self.steps[i];
        if let Some(on) = t.ticked(&s.key()) {
            return on;
        }
        let later = &self.steps[i + 1..];
        let past = |z: &String| s.opens.contains(z) || later.iter().any(|l| l.areas.contains(z) || l.opens.contains(z));
        been(t).iter().any(past) || later.iter().any(|l| t.ticked(&l.key()) == Some(true)) || s.left(t)
    }
}

impl AtlasStep {
    /// How it is remembered when it is ticked by hand.
    pub fn key(&self) -> String {
        format!("atlas:{}", self.id)
    }
    fn stands_in(&self, t: &Tracker) -> bool {
        t.here().is_some_and(|a| self.areas.contains(&a.id))
    }
    /// Whether the character was in its area and is not there now. The first map counts at once, because any map can be it.
    fn left(&self, t: &Tracker) -> bool {
        if self.areas.is_empty() {
            return self.opens.is_empty() && been(t).iter().any(|z| z.starts_with("Map") && !z.contains("Hideout"));
        }
        !self.stands_in(t) && been(t).iter().any(|z| self.areas.contains(z))
    }
}

/// The areas the character has entered, in order.
fn been(t: &Tracker) -> &[String] {
    t.me.as_ref().map_or(&[], |me| t.entered(me))
}
