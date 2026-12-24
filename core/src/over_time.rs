//! How a character's numbers changed from one save in Path of Building to the next.
//!
//! Path of Building writes over its file, so the app keeps a point for each save: the numbers it worked out, and what the
//! character had at that time, to say what was different. Whose a point is follows from whose the save is.

use crate::build::plain;
use crate::gear::{SLOTS, slot_name};
use crate::log::{Event, Stamp, minutes};
use crate::pob::{Import, Origin};
use crate::text::listed;
use crate::tracker::{IMPORTED, Tracker};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The most points of one character, and of all together.
pub const MOST: usize = 60;
const MOST_IN_ALL: usize = 600;
/// The most passives in a point, the most gems and items, and the most letters in a name. A backup can be from anyone.
const PASSIVES: usize = 400;
const GEMS: usize = 200;
const NAME: usize = 100;
/// No number in the game comes near this.
const HIGHEST: u64 = 1 << 50;
/// How many names one line lists.
const LISTED: usize = 5;

/// What the damage in a save is. Two of them can only be compared when they are for the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// All the skills that the player marked for it.
    Full,
    Second,
    /// For a skill without damage per second.
    Use,
    Minions,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Damage {
    pub kind: Kind,
    /// The skill chosen in the save. Empty when it has no name there.
    pub skill: String,
    pub value: u64,
}
impl Damage {
    pub fn same(&self, other: &Damage) -> bool {
        self.kind == other.kind && (self.kind == Kind::Full || self.skill == other.skill)
    }
    /// Such as "DPS with Spark".
    pub fn name(&self) -> String {
        let what = match self.kind {
            Kind::Full => return "Full DPS".into(),
            Kind::Second => "DPS",
            Kind::Use => "Damage per use",
            Kind::Minions => "Minion DPS",
        };
        if self.skill.is_empty() { what.into() } else { format!("{what} with {}", self.skill) }
    }
    /// Reads it from the totals in a save, which has those of the chosen skill and of its minions apart.
    ///
    /// Only a skill that Path of Building shows per second has a "CombinedDPS". For one that it shows per use, such as Viper
    /// Strike, the save has the parts, and its "With" totals are of one use. Those are added up here, as `bridge.lua` does.
    pub(crate) fn read(own: &HashMap<String, f64>, minions: &HashMap<String, f64>, skill: String) -> Option<Damage> {
        let get = |of: &HashMap<String, f64>, k: &str| of.get(k).copied().filter(|v| v.is_finite()).unwrap_or_default();
        let second = |of| {
            let over_time = get(of, "TotalDotDPS").max(get(of, "TotalDot"));
            get(of, "CombinedDPS").max(get(of, "TotalDPS") + over_time)
        };
        let one_use = if own.contains_key("CombinedDPS") { 0.0 } else { ["CombinedAvg", "AverageDamage", "AverageHit"].iter().map(|k| get(own, k)).fold(0.0, f64::max) };
        let of = |kind, value: f64| (value >= 0.5).then(|| Damage { kind, skill: skill.clone(), value: value.round() as u64 });
        of(Kind::Full, get(own, "FullDPS")).or_else(|| of(Kind::Second, second(own))).or_else(|| of(Kind::Minions, second(minions))).or_else(|| of(Kind::Use, one_use))
    }
}

pub const RESISTANCES: [&str; 4] = ["Fire", "Cold", "Lightning", "Chaos"];

/// What Path of Building worked out for a save.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbers {
    pub damage: Option<Damage>,
    pub life: u64,
    pub shield: u64,
    /// In the order of [`RESISTANCES`]. None when the save has none, such as chaos for a character that is immune to it.
    pub resistances: [Option<i32>; 4],
}
impl Numbers {
    /// None when Path of Building had worked nothing out.
    fn of(i: &Import) -> Option<Numbers> {
        let get = |k: &str| i.stats.get(k).copied().filter(|v| v.is_finite());
        let whole = |k| get(k).unwrap_or_default().round() as u64;
        get("Life")?;
        Some(Numbers { damage: i.damage.clone(), life: whole("Life"), shield: whole("EnergyShield"), resistances: RESISTANCES.map(|r| get(&format!("{r}Resist")).map(|v| v.round() as i32)) })
    }
}

/// One save.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub at: Stamp,
    pub level: u8,
    class: String,
    /// Which file it is from, without its path. None for a code that was pasted.
    file: Option<u64>,
    /// The character, once that is known.
    who: Option<String>,
    pub numbers: Numbers,
    /// What the character had, to say what changed: its passives in order, its gems, and each item with a number for all of it.
    passives: Vec<u32>,
    gems: BTreeSet<String>,
    gear: BTreeMap<String, (String, u64)>,
}

/// The same number in every version of the app (FNV-1a).
fn mark<'a>(parts: impl IntoIterator<Item = &'a str>) -> u64 {
    let bytes = parts.into_iter().flat_map(|p| p.bytes().chain([0]));
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}
fn file_of(i: &Import) -> Option<u64> {
    match &i.origin {
        Some(Origin::File(f)) => Some(mark([f.to_string_lossy().as_ref()])),
        _ => None,
    }
}

impl Point {
    fn new(i: &Import) -> Option<Point> {
        let mut passives = i.have.clone();
        passives.sort_unstable();
        passives.dedup();
        let gear = i.gear.iter().map(|(slot, g)| {
            let all = [&g.name, &g.base].into_iter().chain(&g.mods).chain(&g.runes);
            (slot.clone(), (if g.name.is_empty() { &g.base } else { &g.name }.clone(), mark(all.map(String::as_str))))
        });
        let gems = i.gems.iter().flatten().cloned().collect();
        Some(Point { at: i.at.clone(), level: i.level, class: i.class.clone(), file: file_of(i), who: None, numbers: Numbers::of(i)?, passives, gems, gear: gear.collect() })
    }
    /// Such as "December 20".
    pub fn day(&self) -> String {
        crate::tracker::day(&self.at)
    }
    fn is_of(&self, i: &Import) -> bool {
        self.class == i.class && self.file == file_of(i)
    }
    /// What the player did between two saves, each in a line of its own.
    pub fn changes_since(&self, before: &Point) -> Vec<String> {
        let mut out = vec![];
        if self.level != before.level {
            out.push(format!("Level {} to {}", before.level, self.level));
        }
        let missing = |a: &[u32], b: &[u32]| a.iter().filter(|i| b.binary_search(i).is_err()).count();
        for (n, did) in [(missing(&self.passives, &before.passives), "taken"), (missing(&before.passives, &self.passives), "refunded")] {
            if n > 0 {
                out.push(format!("{n} passive{} {did}", if n == 1 { "" } else { "s" }));
            }
        }
        // In the order of the Gear page, and what that does not know after it.
        let place = |s: &str| SLOTS.iter().position(|x| *x == s).unwrap_or(SLOTS.len());
        let mut slots: Vec<&String> = self.gear.keys().chain(before.gear.keys()).collect();
        slots.sort_by_key(|s| (place(s), *s));
        slots.dedup();
        let gear = slots.into_iter().filter_map(|slot| {
            let name = slot_name(slot);
            match (before.gear.get(slot), self.gear.get(slot)) {
                (a, b) if a == b => None,
                (Some(a), Some(b)) if a.0 == b.0 => Some(format!("{name} changed ({})", b.0)),
                (_, Some(b)) => Some(format!("{name}: {}", b.0)),
                _ => Some(format!("{name} taken off")),
            }
        });
        out.extend(gear);
        for (new, old, did) in [(&self.gems, &before.gems, "added"), (&before.gems, &self.gems, "removed")] {
            let names: Vec<&String> = new.difference(old).collect();
            if !names.is_empty() {
                out.push(format!("Gems {did}: {}", some(&names)));
            }
        }
        out
    }
    /// Only what this app could have written, from a file that can be from anyone.
    fn checked(mut self) -> Option<Point> {
        let digits = |r: std::ops::Range<usize>| self.at.get(r).is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit()));
        // As in "2026/12/20 10:00:00".
        let time = self.at.len() == 19 && [0..4, 5..7, 8..10, 11..13, 14..16, 17..19].into_iter().all(digits);
        if !time || !(1..=100).contains(&self.level) {
            return None;
        }
        self.class = plain(&self.class, NAME)?;
        let n = &mut self.numbers;
        (n.life, n.shield) = (n.life.min(HIGHEST), n.shield.min(HIGHEST));
        n.resistances.iter_mut().flatten().for_each(|r| *r = (*r).clamp(-1000, 1000));
        self.who = self.who.and_then(|w| plain(&w, NAME));
        if let Some(d) = &mut self.numbers.damage {
            d.skill = plain(&d.skill, NAME).unwrap_or_default();
            d.value = d.value.min(HIGHEST);
        }
        self.passives.truncate(PASSIVES);
        self.passives.sort_unstable();
        self.passives.dedup();
        self.gems = self.gems.iter().filter_map(|g| plain(g, NAME)).take(GEMS).collect();
        self.gear = self.gear.into_iter().filter_map(|(slot, (name, n))| Some((plain(&slot, NAME)?, (plain(&name, NAME)?, n)))).take(GEMS).collect();
        Some(self)
    }
}
/// The first few of them.
fn some(names: &[&String]) -> String {
    let mut all: Vec<String> = names.iter().take(LISTED).map(|n| (*n).clone()).collect();
    if names.len() > LISTED {
        all.push(format!("{} more", names.len() - LISTED));
    }
    listed(&all)
}

/// The points of every character, in the order of their time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverTime {
    points: Vec<Point>,
    /// The saves that were there before the app kept points have theirs. A point that is removed does not come back then.
    begun: bool,
}
impl OverTime {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.points.iter().filter_map(|p| p.who.as_deref())
    }
    #[must_use]
    pub fn checked(self) -> Self {
        let mut points: Vec<Point> = self.points.into_iter().filter_map(Point::checked).collect();
        points.sort_by(|a, b| a.at.cmp(&b.at));
        // The app never writes more than this, and thinning out far more would take minutes.
        points.drain(..points.len().saturating_sub(MOST_IN_ALL));
        let mut all = OverTime { points, begun: true };
        all.limit();
        all
    }
    /// Returns whether anything changed.
    fn add(&mut self, i: &Import) -> bool {
        let Some(mut new) = Point::new(i) else { return false };
        // The same save, of which more is read now.
        if let Some(old) = self.points.iter_mut().find(|p| p.at == new.at && p.is_of(i)) {
            new.who.clone_from(&old.who);
            let changed = *old != new;
            *old = new;
            return changed;
        }
        // What was different without changing a number is told with the next one that does.
        if self.points.iter().rev().find(|p| p.is_of(i)).is_some_and(|p| p.at <= new.at && p.level == new.level && p.numbers == new.numbers) {
            return false;
        }
        let place = self.points.partition_point(|p| p.at <= new.at);
        self.points.insert(place, new);
        true
    }
    /// Leaves out points where there are too many. The first and the last of a character stay, unless all characters
    /// together have too many. Then the oldest go.
    fn limit(&mut self) {
        let of = |p: &Point| (p.class.clone(), p.who.clone(), p.file.filter(|_| p.who.is_none()));
        let mut by: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, p) in self.points.iter().enumerate() {
            by.entry(of(p)).or_default().push(i);
        }
        let mut out = BTreeSet::new();
        for mut own in by.into_values() {
            while own.len() > MOST {
                // The one with the least time around it.
                let around = |n: usize| minutes(&self.points[own[n + 1]].at) - minutes(&self.points[own[n - 1]].at);
                let least = (1..own.len() - 1).min_by(|a, b| around(*a).total_cmp(&around(*b))).unwrap_or(1);
                out.insert(own.remove(least));
            }
        }
        let mut i = 0;
        self.points.retain(|_| {
            i += 1;
            !out.contains(&(i - 1))
        });
        let over = self.points.len().saturating_sub(MOST_IN_ALL);
        self.points.drain(..over);
    }
}

/// Says whether a point cannot be of a character: one that was below its level after it was made is not the one in it.
fn ruled_out(events: &[Event]) -> impl Fn(&str, &Point) -> bool {
    let mut by: HashMap<&str, Vec<(&str, u8)>> = HashMap::new();
    for e in events {
        if let Event::Level { at, name, level, .. } = e {
            by.entry(name).or_default().push((at, *level));
        }
    }
    move |who, p| by.get(who).is_some_and(|all| all.iter().any(|(at, level)| *at > p.at.as_str() && *level < p.level))
}

/// What the points were last shared out by: the newest save of each character.
#[derive(Default)]
pub struct Shared {
    saves: Vec<(String, Stamp)>,
    /// How many of the log's events were looked at for that.
    events: usize,
}

impl Tracker {
    /// Goes on with the points that were kept.
    pub fn keep_over_time(&mut self, mut kept: OverTime) {
        let mut new = false;
        if !std::mem::replace(&mut kept.begun, true) {
            for i in self.saved.imports.values() {
                new |= kept.add(i);
            }
        }
        self.over_time = kept;
        self.over_time_changed |= new;
        self.share_points(true);
    }
    /// Takes the point of a save that was just read.
    pub(crate) fn take_point(&mut self, i: &Import) {
        if self.over_time.add(i) {
            self.over_time_changed = true;
            self.over_time.limit();
        }
    }
    /// The points of a character, from the first. Without a name, those of the newest save, as long as nobody owns that.
    pub fn points(&self, who: Option<&str>) -> Vec<&Point> {
        let all = self.over_time.points.iter();
        match who.filter(|w| *w != IMPORTED) {
            Some(who) => all.filter(|p| p.who.as_deref() == Some(who)).collect(),
            None => match self.saved.imports.get(&self.build().class) {
                Some(save) => all.filter(|p| p.who.is_none() && p.is_of(save)).collect(),
                None => vec![],
            },
        }
    }
    /// Takes a point out, for example of something that was only tried in Path of Building.
    pub fn remove_point(&mut self, p: &Point) -> Option<Point> {
        let i = self.over_time.points.iter().position(|x| x == p)?;
        self.over_time_changed = true;
        Some(self.over_time.points.remove(i))
    }
    pub fn put_point_back(&mut self, p: Point) {
        let place = self.over_time.points.partition_point(|x| x.at <= p.at);
        self.over_time.points.insert(place, p);
        self.over_time_changed = true;
        self.share_points(true);
    }
    /// Forgets all of them.
    pub fn forget_points(&mut self) {
        self.over_time = OverTime { begun: true, ..Default::default() };
        self.over_time_changed = true;
    }

    /// Gives each point to the character that its save belongs to, and takes it from one that the log rules out.
    /// This runs after every line of the log, so it only looks when a save or a level is new.
    pub(crate) fn share_points(&mut self, now: bool) {
        let start = if self.log.events.len() < self.shared.events { 0 } else { self.shared.events };
        let levels = self.log.events[start..].iter().filter(|e| matches!(e, Event::Level { .. })).count();
        self.shared.events = self.log.events.len();
        let owned = &self.saved.owned;
        let same = owned.len() == self.shared.saves.len() && self.shared.saves.iter().all(|(who, at)| owned.get(who).is_some_and(|o| o.save.at == *at));
        if (same && levels == 0 && !now) || self.over_time.points.is_empty() {
            return;
        }
        self.shared.saves = owned.iter().map(|(who, o)| (who.clone(), o.save.at.clone())).collect();
        let ruled_out = ruled_out(&self.log.events);
        let mut changed = false;
        for p in &mut self.over_time.points {
            if p.who.as_ref().is_some_and(|w| ruled_out(w, p)) {
                p.who = None;
                changed = true;
            }
            if p.who.is_none() {
                // A file can go to another character later, so the first save after the point counts.
                let fits = owned.iter().filter(|(who, o)| p.is_of(&o.save) && (p.file.is_some() || p.at == o.save.at) && p.at <= o.save.at && !ruled_out(who, p));
                p.who = fits.min_by(|a, b| (&a.1.save.at, a.0).cmp(&(&b.1.save.at, b.0))).map(|(who, _)| who.clone());
                changed |= p.who.is_some();
            }
        }
        if changed {
            self.over_time_changed = true;
        }
        self.over_time.limit();
    }
    /// The player said that a save is of somebody else than the app thought, so the other points of that file are too.
    /// The ones that cannot be of that one stay.
    pub(crate) fn move_points(&mut self, save: &Import, from: &str, to: &str) {
        let ruled_out = ruled_out(&self.log.events);
        for p in &mut self.over_time.points {
            if p.is_of(save) && (p.file.is_some() || p.at == save.at) && p.who.as_deref() == Some(from) && !ruled_out(to, p) {
                p.who = Some(to.to_owned());
                self.over_time_changed = true;
            }
        }
    }
}
