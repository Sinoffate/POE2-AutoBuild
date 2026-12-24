//! Reads a waystone copied in game, and says which of its modifiers are dangerous for the build.
//!
//! The modifiers are in `data/waystones.json`, with the patch they were checked for. One is only called dangerous for a reason that
//! the numbers of the build show, such as a low resistance. What those numbers do not show is said too, and never guessed.

use crate::gear::{MAX_LINES, MAX_TEXT, plain};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

/// What a modifier can do to a build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Fire,
    Cold,
    Lightning,
    Chaos,
    /// Gets through the resistances to fire, cold and lightning.
    Penetration,
    /// Lowers the highest resistances a player can have.
    Maximum,
    /// A curse that lowers resistances to fire, cold and lightning.
    Weakness,
    Bleeding,
    /// Takes away armour.
    Armour,
    /// Hits in spite of evasion.
    Evasion,
    /// Harder for every build, or for a reason that its numbers do not show.
    Any,
    /// Makes monsters harder to kill, not more dangerous.
    Tougher,
    /// Only more monsters or rewards.
    None,
}
#[derive(Debug, Deserialize)]
pub struct Mod {
    /// With `#` for every number.
    pub text: String,
    pub risk: Risk,
}
/// Resistances below these are low.
#[derive(Debug, Deserialize)]
pub struct Low {
    pub elemental: f32,
    pub chaos: f32,
}
#[derive(Debug, Deserialize)]
pub struct Waystones {
    pub patch: String,
    /// The day the modifiers were last checked.
    pub checked: String,
    pub sources: Vec<String>,
    pub unverified: Vec<String>,
    /// The numbers of a build that was saved below this level say nothing about maps.
    pub level: u8,
    pub low: Low,
    pub mods: Vec<Mod>,
}
impl Waystones {
    /// Read when the first waystone is copied.
    pub fn get() -> &'static Waystones {
        static DATA: LazyLock<Waystones> = LazyLock::new(|| serde_json::from_str(include_str!("../data/waystones.json")).expect("waystone data"));
        &DATA
    }
    fn risk(&self, line: &str) -> Option<Risk> {
        static BY_KEY: LazyLock<HashMap<String, Risk>> = LazyLock::new(|| Waystones::get().mods.iter().map(|m| (key(&m.text), m.risk)).collect());
        BY_KEY.get(&key(line)).copied()
    }
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?(?:\d+(?:\.\d+)?|#)").unwrap());
/// The same for every number in a line, and for one or more of something.
fn key(line: &str) -> String {
    let line = NUMBER.replace_all(line, "#").to_lowercase();
    line.split_whitespace().map(|w| w.trim_end_matches('s')).collect::<Vec<_>>().join(" ")
}

/// How well a build is protected, as Path of Building worked it out. What it does not say is missing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defences {
    /// The level it was saved at.
    pub level: u8,
    /// Against fire, cold, lightning and chaos.
    pub resist: [Option<f32>; 4],
    /// How much more resistance there is than counts.
    pub spare: [Option<f32>; 4],
    pub life: Option<f32>,
    pub shield: Option<f32>,
    pub armour: Option<f32>,
    pub evasion: Option<f32>,
}
const KINDS: [&str; 4] = ["Fire", "Cold", "Lightning", "Chaos"];
const CHAOS: usize = 3;
impl Defences {
    /// From Path of Building's names for them. None when it has no resistances at all.
    pub fn new(level: u8, stats: &HashMap<String, f64>) -> Option<Defences> {
        let get = |name: &str| stats.get(name).map(|v| *v as f32);
        let all = |after: &str| KINDS.map(|k| get(&format!("{k}{after}")));
        let mut d = Defences { level, resist: all("Resist"), spare: all("ResistOverCap"), life: get("Life"), shield: get("EnergyShield"), armour: get("Armour"), evasion: get("Evasion") };
        d.limit();
        d.resist.iter().any(Option::is_some).then_some(d)
    }
    /// Whether it was saved at a level that is high enough to say something about maps.
    pub fn for_maps(&self) -> bool {
        self.level >= Waystones::get().level
    }
    /// A shared build can say anything.
    pub(crate) fn limit(&mut self) {
        for v in self.resist.iter_mut().chain(&mut self.spare) {
            *v = v.filter(|v| v.abs() <= 1000.0);
        }
        for v in [&mut self.life, &mut self.shield, &mut self.armour, &mut self.evasion] {
            *v = v.filter(|v| (0.0..=1e7).contains(v));
        }
    }
    /// Only Chaos Inoculation leaves a character with 1 life. It also makes it immune to chaos damage and bleeding.
    pub(crate) fn immune(&self) -> bool {
        self.life == Some(1.0)
    }
    /// Whether this is what mainly protects it, compared with the other two of armour, evasion and energy shield.
    fn mainly(&self, this: Option<f32>) -> Option<bool> {
        let (this, all) = (this?, [self.armour?, self.evasion?, self.shield?]);
        Some(this > 0.0 && all.iter().filter(|v| **v >= this).count() == 1)
    }
    /// Its fire, cold and lightning resistances for which `test` holds, or None when one of them is not known.
    fn elements(&self, test: impl Fn(usize, f32) -> Option<bool>) -> Option<Vec<usize>> {
        let mut found = vec![];
        for (i, r) in self.resist.iter().enumerate().take(CHAOS) {
            if test(i, (*r)?)? {
                found.push(i);
            }
        }
        Some(found)
    }
    fn low(&self, i: usize) -> Option<Vec<String>> {
        let r = self.resist[i]?;
        let least = if i == CHAOS { Waystones::get().low.chaos } else { Waystones::get().low.elemental };
        Some(if r < least { vec![format!("{} resistance is {}%", KINDS[i], whole(r))] } else { vec![] })
    }
    /// Why a modifier is dangerous. Empty when it is not, and None when that cannot be told.
    fn why(&self, risk: Risk, value: f32) -> Option<Vec<String>> {
        let no = Some(vec![]);
        match risk {
            Risk::Fire => self.low(0),
            Risk::Cold => self.low(1),
            Risk::Lightning => self.low(2),
            Risk::Chaos if self.immune() => no,
            Risk::Chaos => {
                let mut why = self.low(CHAOS)?;
                if self.shield? > self.life? {
                    why.push("Chaos damage takes twice as much from energy shield, and you have more of that than life".into());
                }
                Some(why)
            }
            Risk::Penetration => {
                self.resist[..CHAOS].iter().all(Option::is_some).then_some(())?;
                Some((0..CHAOS).filter_map(|i| self.low(i)).flatten().collect())
            }
            Risk::Maximum => {
                // One that is below its maximum by more than this stays as it is, and is low already.
                let full = self.elements(|i, r| Some(self.spare[i]? > 0.0 || r >= Waystones::get().low.elemental))?;
                let worst = full.iter().filter_map(|i| self.resist[*i]).filter(|r| *r < 100.0).fold(None, |a: Option<f32>, r| Some(a.map_or(r, |a| a.max(r))));
                let Some(r) = worst.filter(|_| value != 0.0) else { return no };
                let more = value.abs() / (100.0 - r) * 100.0;
                Some(vec![format!("You take up to {}% more damage from {}", whole(more), names(&full))])
            }
            Risk::Weakness => {
                let bare = self.elements(|i, _| Some(self.spare[i]? <= 0.0))?;
                Some(if bare.is_empty() { vec![] } else { vec![format!("You have no {} resistance to spare", names(&bare))] })
            }
            Risk::Bleeding => {
                if self.immune() {
                    no
                } else {
                    None
                }
            }
            Risk::Armour => self.mainly(self.armour).map(|y| if y { vec!["Armour is your main defence".into()] } else { vec![] }),
            Risk::Evasion => self.mainly(self.evasion).map(|y| if y { vec!["Evasion is your main defence".into()] } else { vec![] }),
            Risk::Any => None,
            Risk::Tougher | Risk::None => no,
        }
    }
}
fn whole(v: f32) -> i32 {
    v.round() as i32
}
/// Such as "fire, cold and lightning".
fn names(which: &[usize]) -> String {
    let all: Vec<String> = which.iter().map(|i| KINDS[*i].to_lowercase()).collect();
    match all.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// Whose numbers a waystone was checked against.
#[derive(Clone, Debug, PartialEq)]
pub enum Whose {
    /// The person's own character, saved in Path of Building, and how long ago.
    Own(String),
    /// The build that is followed.
    Build,
}

/// What the app says about a copied waystone.
#[derive(Clone, Debug, PartialEq)]
pub struct Waystone {
    /// Such as "Waystone (Tier 14)".
    pub name: String,
    pub unidentified: bool,
    pub whose: Option<(Whose, u8)>,
    /// The dangerous modifiers, each with the reasons.
    pub dangers: Vec<(String, Vec<String>)>,
    /// Those that are hard in a way the numbers of the build do not show.
    pub unsure: Vec<String>,
    pub unknown: Vec<String>,
    /// How many modifiers it has.
    pub mods: usize,
}
impl Waystone {
    /// Whether a copied text is a waystone, in English.
    pub fn is(text: &str) -> bool {
        text.trim_start().lines().next().is_some_and(|l| l.trim_end() == "Item Class: Waystones")
    }
    /// Reads what the game copies with Ctrl+C or Ctrl+Alt+C, and checks it. Gives None for any other text.
    pub fn check(text: &str, build: Option<(&Defences, Whose)>) -> Option<Waystone> {
        if text.len() > MAX_TEXT || !Waystone::is(text) {
            return None;
        }
        let sections: Vec<Vec<&str>> = text.split("--------").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).collect()).collect();
        let name = sections[0].iter().rev().find(|l| l.contains("Waystone") && !l.starts_with("Item Class"))?;
        let data = Waystones::get();
        let build = build.filter(|b| b.0.for_maps());
        let mut w = Waystone { name: (*name).into(), unidentified: false, whose: build.as_ref().map(|b| (b.1.clone(), b.0.level)), dangers: vec![], unsure: vec![], unknown: vec![], mods: 0 };
        let mut lines = vec![];
        for s in &sections[1..] {
            // How to use it.
            if s.first().is_some_and(|l| l.starts_with("Can be used in")) {
                continue;
            }
            for l in s {
                if *l == "Unidentified" {
                    w.unidentified = true;
                } else if !(l.starts_with(['{', '(']) || l.contains(": ") || ["Corrupted", "Twice Corrupted", "Mirrored", "Sanctified", "Split"].contains(l)) {
                    lines.push(plain(l));
                }
            }
        }
        lines.truncate(MAX_LINES);
        let mut left = lines.into_iter().peekable();
        while let Some(mut line) = left.next() {
            let mut risk = data.risk(&line);
            // The game writes a long one on two lines.
            if risk.is_none()
                && let Some(both) = left.peek().map(|next| format!("{line} {next}"))
                && let Some(r) = data.risk(&both)
            {
                left.next();
                (line, risk) = (both, Some(r));
            }
            w.mods += 1;
            let Some(risk) = risk else {
                w.unknown.push(line);
                continue;
            };
            let value = NUMBER.find(&line).and_then(|n| n.as_str().parse().ok()).unwrap_or(0.0);
            let known = match (&build, risk) {
                (_, Risk::Tougher | Risk::None) => Some(vec![]),
                (Some((d, _)), r) => d.why(r, value),
                (None, _) => None,
            };
            match known {
                None => w.unsure.push(line),
                Some(why) if !why.is_empty() => w.dangers.push((line, why)),
                Some(_) => {}
            }
        }
        Some(w)
    }
    pub fn title(&self) -> String {
        match (self.dangers.len(), &self.whose) {
            _ if self.unidentified => "Identify it first".into(),
            _ if self.mods == 0 => "It has no modifiers".into(),
            (1, _) => "1 modifier is dangerous for you".into(),
            (n, _) if n > 0 => format!("{n} modifiers are dangerous for you"),
            (_, None) => "Not checked against your build".into(),
            _ if !self.unknown.is_empty() => "No danger found, but not all of it is known".into(),
            _ => "No danger that your build shows".into(),
        }
    }
    /// What the check goes by, or what is missing for it.
    pub fn basis(&self) -> String {
        match &self.whose {
            Some((Whose::Own(when), level)) => format!("Checked against your character, saved in Path of Building at level {level}, {when}."),
            Some((Whose::Build, level)) => format!("Checked against the finished build at level {level}, not your own gear. For that, save your character in Path of Building."),
            None => format!("The app does not know your resistances. Save your character in Path of Building at level {} or higher.", Waystones::get().level),
        }
    }
}
