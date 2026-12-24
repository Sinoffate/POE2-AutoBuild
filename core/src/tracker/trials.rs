//! Which ascendancy trial comes next, and what to know before it.

use super::{Me, Section, Step, Tracker};
use crate::trials::{Trial, Trials, resistances};

/// The ascendancy points that are missing next.
#[derive(Clone, Copy, Debug)]
pub struct NextTrial {
    /// Which two points they are, from 1 for the first pair to 4 for the last.
    pub pair: u8,
    /// The trial the character is in, or else the campaign's own one that is left. None when either will do.
    pub trial: Option<&'static Trial>,
    /// That trial already gave its campaign points.
    pub again: bool,
    /// The character is in it.
    pub here: bool,
    /// The kind of the reward that stands for these points.
    reward: &'static str,
}

impl Tracker {
    /// The next trial of the character, unless it has the points of all four.
    pub fn next_trial(&self) -> Option<NextTrial> {
        let me = self.me.as_ref()?;
        let all = &Trials::get().trials;
        // Points count wherever they are, because the build may not want them there.
        let points = self.ascendancy_points();
        let has = |kind: &str| self.data.rewards.iter().any(|r| r.kind == kind && self.has_reward(r)) || (kind == "asc1" && points > 0) || (kind == "asc2" && points > 2);
        let campaign = usize::from(has("asc1")) + usize::from(has("asc2"));
        let pairs = if has("asc4") {
            return None;
        } else if has("asc3") {
            3
        } else {
            campaign
        };
        // Which one gave the first two points is only certain when it was ticked. Otherwise it is the only one that was visited.
        let ticked = |t: &Trial| self.data.rewards.iter().any(|r| r.kind == t.reward && self.ticked(&r.id) == Some(true));
        let visited = |t: &Trial| self.entered(me).iter().any(|z| Trials::get().at(z).is_some_and(|x| x.name == t.name));
        let done = match pairs {
            0 => None,
            _ => all.iter().find(|t| ticked(t)).or_else(|| all.iter().find(|t| visited(t) && all.iter().filter(|o| visited(o)).count() == 1)).or(all.first()),
        };
        let is_done = |t: &Trial| pairs > 1 || done.is_some_and(|d| d.name == t.name);
        let here = self.here().and_then(|a| Trials::get().at(&a.id));
        let trial = here.or_else(|| all.iter().find(|t| !is_done(t)));
        let reward = match pairs {
            0 | 1 => trial.map(|t| t.reward.as_str()).filter(|r| !has(r)).unwrap_or(if has("asc1") { "asc2" } else { "asc1" }),
            2 => "asc3",
            _ => "asc4",
        };
        Some(NextTrial { pair: pairs as u8 + 1, trial, again: trial.is_some_and(is_done), here: here.is_some(), reward })
    }

    /// Whether the next trial is close enough to say what to know before it.
    pub fn trial_is_close(&self) -> bool {
        self.me.as_ref().is_some_and(|me| self.trial_step(me).is_some())
    }

    /// What to know before the next trial, once it is close: its key can drop, the character has its level, or it is there.
    pub(super) fn trial_step(&self, me: &Me) -> Option<(Step, NextTrial)> {
        let next = self.next_trial()?;
        if !next.here && self.build.ascendancy_nodes.is_empty() {
            return None;
        }
        let have = |stat: &str| me.stats.get(stat).copied();
        let (title, detail) = match next.trial {
            Some(t) => {
                let near = me.level >= t.level || self.entered(me).iter().any(|z| t.key_areas.contains(z));
                if !next.here && (!near || self.after_campaign()) {
                    return None;
                }
                // The campaign's own key is always right.
                let low = if next.pair > 2 || next.again { format!(" {}", Trials::get().low_key) } else { String::new() };
                let title = format!("{}: {}", if next.here { "Trial here" } else { "Next trial" }, t.name);
                let key = format!("Your key: {}{low}", t.key(next.pair, next.again));
                let rules = format!("{} {}", t.ends, t.bring_line(have));
                // Someone who is there has the key, most likely.
                (title, if next.here { format!("{rules} {key}") } else { format!("{key} {rules}") })
            }
            None if self.after_campaign() => {
                let ends = "The Trial of the Sekhemas ends when your Honour runs out or you die, and the Trial of Chaos when you die.";
                let which = if next.pair == 3 { "third" } else { "fourth" };
                (format!("Before the {which} trial: read your key"), format!("{} {ends} {}", Trials::get().low_key, resistances(true, have)))
            }
            None => return None,
        };
        let hardcore = if self.modes.hardcore { " In hardcore, play as if a death in there ends your character: guides do not say whether it does." } else { "" };
        // Done stands for the points, so it ticks their reward.
        let tick = self.data.rewards.iter().find(|r| r.kind == next.reward).map(|r| r.id.clone());
        Some((Step { tick, go: Some(Section::Campaign), title, detail: detail + hardcore, ..Default::default() }, next))
    }
}
