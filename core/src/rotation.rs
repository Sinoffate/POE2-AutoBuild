//! What a build does in a fight: which skills it uses and how often, and how much damage a round of them does.
//!
//! The numbers of each skill come from Path of Building, by the `engine` crate. Adding them up is done here.

use crate::build::{Build, plain};
use crate::damage::Totals;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The most skills in a round, uses of one, and settings about the fight. A build can come from anyone.
pub const MOST_SKILLS: usize = 16;
pub const MOST_USES: u8 = 20;
const MOST_CONDITIONS: usize = 60;
/// Gems marked by an author, with their supports, which are left out later.
const MOST_MARKED: usize = 200;

/// One of Path of Building's settings about the fight.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Setting {
    On(bool),
    Count(f64),
}

/// Whether it can be Path of Building's name for something about the fight.
fn is_setting(k: &str) -> bool {
    k.len() <= 60 && k.bytes().all(|b| b.is_ascii_alphanumeric()) && !["quest", "enemyLevel", "skill"].iter().any(|p| k.starts_with(p))
}

/// What an export says about how its author plays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fight {
    /// The skills marked for "Full DPS", and how many times each counts there.
    pub full: Vec<(String, u8)>,
    pub charms: bool,
    /// What is switched on, by Path of Building's own names, such as `conditionEnemyShocked`.
    pub conditions: BTreeMap<String, Setting>,
}
impl Fight {
    /// Leaves out what is not about the fight. The engine checks the names once more, against its own list.
    pub(crate) fn new(full: Vec<(String, u8)>, charms: bool, settings: impl Iterator<Item = (String, Setting)>) -> Self {
        let on = |s: &Setting| match s {
            Setting::On(on) => *on,
            Setting::Count(n) => n.is_finite() && n.abs() < 1e6,
        };
        let full = full.iter().filter_map(|(name, n)| Some((plain(name, 60)?, (*n).min(MOST_USES))));
        Fight { full: full.take(MOST_MARKED).collect(), charms, conditions: settings.filter(|(k, v)| is_setting(k) && on(v)).take(MOST_CONDITIONS).collect() }
    }
}

impl Fight {
    /// The same for one that did not come from an export, but from a file that can be from anyone.
    #[must_use]
    pub(crate) fn checked(self) -> Self {
        Fight::new(self.full, self.charms, self.conditions.into_iter())
    }
}

/// What the player set for a build.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Count the rotation for maps, not the one for bosses.
    pub maps: bool,
    /// The skills and their uses in a round, for bosses and for maps. None goes by the build.
    pub uses: [Option<Vec<(String, u8)>>; 2],
    pub no_flasks: bool,
    pub no_charms: bool,
    /// Settings of the build that do not count.
    pub off: BTreeSet<String>,
}
impl Choice {
    pub fn is_empty(&self) -> bool {
        *self == Choice::default()
    }
    /// The same for one from a file that can be from anyone, with the limits of a build.
    #[must_use]
    pub(crate) fn checked(mut self) -> Self {
        for own in self.uses.iter_mut().flatten() {
            *own = std::mem::take(own).into_iter().filter_map(|(name, n)| Some((plain(&name, 60)?, n.min(MOST_USES)))).take(MOST_SKILLS).collect();
        }
        self.off = self.off.into_iter().filter(|k| is_setting(k)).take(MOST_CONDITIONS).collect();
        self
    }
    pub fn own(&mut self) -> &mut Option<Vec<(String, u8)>> {
        &mut self.uses[usize::from(self.maps)]
    }
}

/// Where the rotation comes from, the first of these that there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Player,
    Bosses,
    Maps,
    /// What the author marked for Full DPS.
    Full,
    /// The build names none, so only the skill chosen in the player's save counts.
    Save,
}
impl From {
    pub fn told(self) -> &'static str {
        match self {
            From::Player => "The skills are the ones you set.",
            From::Bosses => "The skills are the build's steps for bosses.",
            From::Maps => "The skills are the build's steps for maps.",
            From::Full => "The skills are the ones the author marked for Full DPS in Path of Building, which counts each as if it were used all the time.",
            From::Save => "This build names no rotation, so only the skill chosen in your save counts.",
        }
    }
}

/// How the build is played, as it is worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub from: From,
    /// Each skill once, with its uses in a round.
    pub skills: Vec<(String, u8)>,
    pub flasks: bool,
    pub charms: bool,
    pub conditions: BTreeMap<String, Setting>,
}
impl Plan {
    pub fn new(b: &Build, level: u8, choice: &Choice) -> Plan {
        let steps = b.guide.as_ref().map(|g| if choice.maps { &g.rotation.maps } else { &g.rotation.bosses });
        let steps = steps.and_then(|all| all.iter().rfind(|r| r.level <= level)).map(|r| r.steps.iter().map(|s| (s.0.clone(), 1)).collect::<Vec<_>>());
        let full: Vec<_> = b.fight.iter().flat_map(|f| &f.full).filter(|s| s.1 > 0).cloned().collect();
        let own = choice.uses[usize::from(choice.maps)].clone().filter(|u| u.iter().any(|s| s.1 > 0));
        let (from, all) = match (own, steps) {
            (Some(own), _) => (From::Player, own),
            (None, Some(steps)) if !steps.is_empty() => (if choice.maps { From::Maps } else { From::Bosses }, steps),
            _ if !full.is_empty() => (From::Full, full),
            _ => (From::Save, vec![]),
        };
        // A step can come twice in a round.
        let mut skills: Vec<(String, u8)> = vec![];
        for (name, n) in all.into_iter().filter(|s| s.1 > 0) {
            match skills.iter().position(|s| s.0 == name) {
                Some(i) => skills[i].1 = skills[i].1.saturating_add(n).min(MOST_USES),
                None if skills.len() < MOST_SKILLS => skills.push((name, n.min(MOST_USES))),
                None => {}
            }
        }
        let fight = b.fight.as_ref();
        Plan {
            from,
            skills,
            flasks: !choice.no_flasks,
            charms: !choice.no_charms && fight.is_some_and(|f| f.charms),
            conditions: fight.iter().flat_map(|f| &f.conditions).filter(|(k, _)| !choice.off.contains(*k)).map(|(k, v)| (k.clone(), *v)).collect(),
        }
    }
}

/// Path of Building's name for a setting, as words.
pub fn words(name: &str) -> String {
    let rest = ["condition", "multiplier", "override", "buff", "use"].iter().find_map(|p| name.strip_prefix(p).filter(|r| r.starts_with(|c: char| c.is_ascii_uppercase()))).unwrap_or(name);
    let mut out = String::new();
    let mut before = ' ';
    for c in rest.chars() {
        if c.is_ascii_uppercase() && before.is_ascii_lowercase() || c.is_ascii_digit() && before.is_ascii_alphabetic() || c.is_ascii_uppercase() && before.is_ascii_digit() {
            out.push(' ');
        }
        out.push(if out.is_empty() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() });
        before = c;
    }
    out
}

/// Why a skill of the rotation does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// The character has no such skill.
    Missing,
    /// It is held down, for as long as the player likes.
    Held,
    /// Path of Building has damage for it, but not how long a use takes.
    NoTime,
}
impl Out {
    pub fn told(self) -> &'static str {
        match self {
            Out::Missing => "not on your character",
            Out::Held => "not counted, as you hold it for as long as you like",
            Out::NoTime => "not counted, as Path of Building has no time for one use",
        }
    }
}

/// One skill in the round.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub uses: u8,
    /// Its part of the damage before, from 0 to 1.
    pub share: f64,
    /// How much its own damage changes, in percent. None when it does none.
    pub change: Option<f64>,
    pub out: Option<Out>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub before: f64,
    pub after: f64,
    pub parts: Vec<Part>,
}

/// What `uses` holds is by the place in the rotation, from 1, as the engine counts.
pub type Uses = BTreeMap<usize, Totals>;

/// The damage of the rotation with and without the item. Nothing before when no skill in it does damage that can be counted.
pub fn round(plan: &Plan, before: &Uses, after: &Uses) -> Round {
    let (mut known, mut parts) = (vec![], vec![]);
    for (i, (name, uses)) in plan.skills.iter().enumerate() {
        let one = before.get(&(i + 1)).ok_or(Out::Missing).and_then(Skill::read);
        parts.push(Part { name: name.clone(), uses: *uses, share: 0.0, change: None, out: one.as_ref().err().copied() });
        if let Ok(one) = one {
            // An item can take a skill away, or the weapon it needs. Then it does nothing.
            let then = after.get(&(i + 1)).and_then(|t| Skill::read(t).ok());
            known.push((i, *uses, one, then));
        }
    }
    let full = plan.from == From::Full;
    let all_the_time = full || known.len() == 1;
    // How often a single skill is used changes nothing.
    let uses = |n: u8| if all_the_time && !full { 1 } else { n };
    let old = add_up(&known.iter().map(|k| (uses(k.1), Some(&k.2))).collect::<Vec<_>>(), all_the_time);
    let new = add_up(&known.iter().map(|k| (uses(k.1), k.3.as_ref())).collect::<Vec<_>>(), all_the_time);
    let total: f64 = old.iter().sum();
    for ((i, ..), (a, b)) in known.iter().zip(old.iter().zip(&new)) {
        parts[*i].share = if total > 0.0 { a / total } else { 0.0 };
        parts[*i].change = (*a > 0.0).then(|| (b / a - 1.0) * 100.0);
    }
    Round { before: total, after: new.iter().sum(), parts }
}

/// Damage over time of the kinds that do not add up: only the strongest of each counts.
const AILMENTS: [(&str, &str); 3] = [("IgniteDPS", "IgniteDuration"), ("BleedDPS", "BleedDuration"), ("PoisonDPS", "PoisonDuration")];

#[derive(Clone, Debug)]
struct Skill {
    /// Damage of its hits each second, when it is used all the time.
    hits: f64,
    /// The time from one use to the next when it is used all the time. The hits of one use are `hits` times this.
    every: f64,
    /// How long one use keeps the player busy, and the most uses each second that its cooldown allows.
    time: f64,
    most: f64,
    /// Hits by itself for this long after a use, like a storm.
    stays: Option<f64>,
    /// Works by itself, and takes none of the player's time.
    alone: bool,
    /// Damage each second and how long one use of it lasts. The first adds up with that of other skills.
    over_time: [(f64, f64); 4],
}
impl Skill {
    fn read(t: &Totals) -> Result<Skill, Out> {
        let get = |k: &str| t.get(k).copied().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
        let is = |k: &str| t.contains_key(k);
        let more = get("CullMultiplier").max(1.0) * get("ReservationDpsMultiplier").max(1.0);
        let (speed, held, minion, hit_time) = (get("Speed"), is("Held"), get("MinionCombinedDPS"), get("HitTime"));
        let every = if held {
            hit_time
        } else if speed > 0.0 {
            1.0 / speed
        } else {
            0.0
        };
        // Path of Building gives this one for a single use when it shows damage per use.
        let impale = if is("PerUse") && every > 0.0 { get("ImpaleDPS") / every } else { get("ImpaleDPS") };
        let hits = (get("TotalDPS") + impale) * more;
        let lasting = |(dps, time): (&str, &str)| (get(dps) * more, get(time));
        let over_time = [lasting(("TotalDot", "Duration")), lasting(AILMENTS[0]), lasting(AILMENTS[1]), lasting(AILMENTS[2])];
        let alone = is("Triggered") || is("Totem") || minion > 0.0;
        let harms = hits > 0.0 || over_time.iter().any(|o| o.0 > 0.0) || !is("TotalDPS");
        let time = match get("Rate") {
            _ if is("Reload") || held && hit_time > 0.0 => every,
            r if r > 0.0 => 1.0 / r,
            _ => 0.0,
        };
        if harms && !alone {
            if held && hit_time <= 0.0 {
                return Err(Out::Held);
            }
            if time <= 0.0 || every <= 0.0 {
                return Err(Out::NoTime);
            }
        }
        let cooldown = get("Cooldown");
        let most = if cooldown > 0.0 { get("Repeats").max(1.0) / cooldown } else { f64::INFINITY };
        let stays = (hit_time > 0.0 && !held).then(|| get("Duration"));
        Ok(Skill { hits: hits + minion, every, time: if alone { 0.0 } else { time }, most, stays, alone, over_time })
    }
}

/// The damage each skill adds each second. The hits of all skills add up, and so does what each keeps doing by itself.
fn add_up(skills: &[(u8, Option<&Skill>)], all_the_time: bool) -> Vec<f64> {
    let rates = rates(skills);
    let part = |rate: f64, lasts: f64| if all_the_time || lasts <= 0.0 { 1.0 } else { (rate * lasts).min(1.0) };
    let mut out: Vec<f64> = skills
        .iter()
        .zip(&rates)
        .map(|((uses, s), rate)| {
            let Some(s) = s else { return 0.0 };
            let hits = match s.stays {
                _ if all_the_time => s.hits * f64::from(*uses),
                _ if s.alone => s.hits,
                // A second storm takes the place of the first.
                Some(lasts) => s.hits * part(*rate, lasts),
                None => s.hits * s.every * rate,
            };
            hits + s.over_time[0].0 * if s.alone { 1.0 } else { part(*rate, s.over_time[0].1) }
        })
        .collect();
    for kind in 1..=AILMENTS.len() {
        let each = skills.iter().zip(&rates).map(|((_, s), rate)| s.map_or(0.0, |s| s.over_time[kind].0 * if s.alone { 1.0 } else { part(*rate, s.over_time[kind].1) }));
        if let Some((i, best)) = each.enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) {
            out[i] += best;
        }
    }
    out
}

/// How often each skill is used each second. The round is repeated without a break. A skill that is not ready by then is
/// used as soon as it is, while the others go on.
fn rates(skills: &[(u8, Option<&Skill>)]) -> Vec<f64> {
    let mut waits = vec![false; skills.len()];
    loop {
        let (mut round, mut busy) = (0.0, 0.0);
        for ((uses, s), waits) in skills.iter().zip(&waits) {
            let Some(s) = s else { continue };
            if *waits { busy += s.time * s.most } else { round += s.time * f64::from(*uses) }
        }
        // Skills that all wait leave time over, which nothing here uses.
        let round = round / (1.0 - busy).max(1e-6);
        let mut again = false;
        let all: Vec<f64> = skills
            .iter()
            .zip(&mut waits)
            .map(|((uses, s), waits)| {
                let Some(s) = s else { return 0.0 };
                let rate = if round > 0.0 { f64::from(*uses) / round } else { f64::INFINITY };
                if !*waits && rate > s.most {
                    (*waits, again) = (true, true);
                }
                if *waits {
                    s.most
                } else if rate.is_finite() {
                    rate
                } else {
                    0.0
                }
            })
            .collect();
        if !again {
            return all;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn totals(of: &[(&str, f64)]) -> Totals {
        of.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }
    /// A skill that hits for this much each use, and takes this long.
    fn hit(damage: f64, time: f64) -> Totals {
        totals(&[("TotalDPS", damage / time), ("Speed", 1.0 / time), ("Rate", 1.0 / time)])
    }
    fn with(mut t: Totals, more: &[(&str, f64)]) -> Totals {
        t.extend(totals(more));
        t
    }
    fn plan(from: From, skills: &[(&str, u8)]) -> Plan {
        Plan { from, skills: skills.iter().map(|s| (s.0.into(), s.1)).collect(), flasks: true, charms: false, conditions: BTreeMap::new() }
    }
    fn dps(from: From, skills: &[(u8, Totals)]) -> f64 {
        let names: Vec<(&str, u8)> = skills.iter().zip(["a", "b", "c", "d"]).map(|(s, n)| (n, s.0)).collect();
        let uses: Uses = skills.iter().enumerate().map(|(i, s)| (i + 1, s.1.clone())).collect();
        round(&plan(from, &names), &uses, &uses).before
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6 * b, "{a:?} is not {b}");
    }

    #[test]
    fn a_round_is_damage_over_time() {
        // 100 + 2 × 30 in 1 + 2 × 0.5 seconds.
        near(dps(From::Player, &[(1, hit(100.0, 1.0)), (2, hit(30.0, 0.5))]), 80.0);
        // A skill that only helps takes its time.
        near(dps(From::Player, &[(1, hit(100.0, 1.0)), (1, hit(0.0, 1.0))]), 50.0);
        // The author's Full DPS counts each as if it were used all the time, and as often as the author says.
        near(dps(From::Full, &[(1, hit(100.0, 1.0)), (2, hit(30.0, 0.5))]), 220.0);
        // What works by itself takes no time.
        near(dps(From::Player, &[(1, hit(100.0, 1.0)), (1, with(hit(40.0, 2.0), &[("Triggered", 1.0)]))]), 120.0);
        near(dps(From::Player, &[(1, hit(100.0, 1.0)), (1, totals(&[("TotalDPS", 0.0), ("MinionCombinedDPS", 70.0)]))]), 170.0);
    }

    #[test]
    fn a_cooldown_is_the_most_there_can_be() {
        // Path of Building's speed already has the cooldown in it: 500 every 5 seconds, and it takes half a second.
        let slow = totals(&[("TotalDPS", 100.0), ("Speed", 0.2), ("Rate", 2.0), ("Cooldown", 5.0)]);
        near(dps(From::Player, &[(1, slow.clone())]), 100.0);
        // The other skill has the rest of the time, which is 90% of it.
        near(dps(From::Player, &[(1, slow.clone()), (1, hit(100.0, 1.0))]), 190.0);
        // Used less often than it could be: once in 10.5 seconds.
        near(dps(From::Player, &[(1, slow.clone()), (10, hit(100.0, 1.0))]), 1500.0 / 10.5);
        // Two of them leave time over.
        near(dps(From::Player, &[(1, slow.clone()), (1, slow)]), 200.0);
    }

    #[test]
    fn damage_that_lasts() {
        let storm = with(hit(0.0, 1.0), &[("TotalDPS", 50.0), ("HitTime", 0.2), ("Duration", 4.0)]);
        near(dps(From::Player, &[(1, storm.clone())]), 50.0);
        near(dps(From::Player, &[(1, storm.clone()), (1, hit(100.0, 1.0))]), 100.0);
        // Once in 8 seconds it is there half of the time.
        near(dps(From::Player, &[(1, storm), (7, hit(80.0, 1.0))]), 95.0);
        // Only the strongest ignite counts.
        let ignite = |n| with(hit(100.0, 1.0), &[("IgniteDPS", n), ("IgniteDuration", 4.0)]);
        near(dps(From::Player, &[(1, ignite(40.0)), (1, ignite(60.0))]), 160.0);
        // Impale and culling belong to the hits. For damage per use, the first is given for one use.
        near(dps(From::Player, &[(1, with(hit(100.0, 0.5), &[("PerUse", 1.0), ("ImpaleDPS", 50.0), ("CullMultiplier", 1.1)]))]), 330.0);
    }

    #[test]
    fn what_cannot_be_counted_is_named() {
        let endless = totals(&[("Rate", 0.0)]);
        let held = with(hit(10.0, 0.5), &[("Held", 1.0)]);
        let release = with(held.clone(), &[("HitTime", 2.0)]);
        let uses: Uses = [(1, hit(100.0, 1.0)), (2, endless), (3, held)].into();
        let p = plan(From::Bosses, &[("a", 1), ("b", 1), ("c", 1), ("d", 1)]);
        let r = round(&p, &uses, &uses);
        assert_eq!(r.parts.iter().map(|p| p.out).collect::<Vec<_>>(), [None, Some(Out::NoTime), Some(Out::Held), Some(Out::Missing)]);
        assert_eq!((r.before, r.parts[0].share), (100.0, 1.0));
        // One that lets go at the end has a time of its own.
        near(dps(From::Player, &[(1, release)]), 20.0);
        assert_eq!(dps(From::Player, &[(1, hit(0.0, 1.0))]), 0.0);
        assert_eq!(round(&plan(From::Save, &[]), &Uses::new(), &Uses::new()).before, 0.0);
    }

    #[test]
    fn an_item_changes_the_parts_and_the_round() {
        let p = plan(From::Bosses, &[("a", 1), ("b", 1)]);
        let before: Uses = [(1, hit(100.0, 1.0)), (2, hit(300.0, 1.0))].into();
        // The first one gets twice as fast.
        let after: Uses = [(1, hit(100.0, 0.5)), (2, hit(300.0, 1.0))].into();
        let r = round(&p, &before, &after);
        assert_eq!((r.before, r.parts[0].share, r.parts[1].share), (200.0, 0.25, 0.75));
        assert!((r.after - 400.0 / 1.5).abs() < 1e-9);
        // It takes the second skill away.
        let r = round(&p, &before, &[(1, hit(100.0, 1.0))].into());
        assert_eq!((r.after, r.parts[1].change), (100.0, Some(-100.0)));
    }

    #[test]
    fn the_first_source_that_there_is() {
        let mut b = Build::sample();
        let names = |p: &Plan| p.skills.iter().map(|s| format!("{} {}", s.0, s.1)).collect::<Vec<_>>().join(", ");
        let p = Plan::new(&b, 31, &Choice::default());
        assert_eq!((p.from, names(&p)), (From::Bosses, "Despair 1, Blade of Night 2, Whirling Blades 1".into()));
        let mut c = Choice { maps: true, ..Default::default() };
        let p = Plan::new(&b, 31, &c);
        assert_eq!((p.from, names(&p)), (From::Maps, "Shroud 2, Blade of Night 1, Whirling Blades 1".into()));
        *c.own() = Some(vec![("Shroud".into(), 0), ("Whirling Blades".into(), 200)]);
        let p = Plan::new(&b, 31, &c);
        assert_eq!((p.from, names(&p)), (From::Player, "Whirling Blades 20".into()));
        // Bosses still go by the build, and so does a list with nothing in it.
        c.maps = false;
        assert_eq!(Plan::new(&b, 31, &c).from, From::Bosses);
        *c.own() = Some(vec![("Shroud".into(), 0)]);
        assert_eq!(Plan::new(&b, 31, &c).from, From::Bosses);

        b.guide = None;
        assert_eq!(Plan::new(&b, 31, &Choice::default()).from, From::Save);
        let on = [("conditionEnemyShocked", Setting::On(true)), ("multiplierRage", Setting::Count(30.0)), ("conditionMoving", Setting::On(false)), ("questAct 1Beira", Setting::On(true)), ("x y", Setting::On(true))];
        b.fight = Some(Fight::new(vec![("Spark".into(), 1)], true, on.into_iter().map(|(k, v)| (k.to_string(), v))));
        let p = Plan::new(&b, 31, &Choice { off: ["multiplierRage".to_string()].into(), no_flasks: true, ..Default::default() });
        assert_eq!((p.from, names(&p), p.flasks, p.charms), (From::Full, "Spark 1".into(), false, true));
        assert_eq!(p.conditions.keys().collect::<Vec<_>>(), ["conditionEnemyShocked"]);
    }

    #[test]
    fn settings_read_as_words() {
        for (name, say) in [
            ("conditionEnemyShocked", "Enemy shocked"),
            ("useFrenzyCharges", "Frenzy charges"),
            ("conditionCritInPast8Sec", "Crit in past 8 sec"),
            ("windDancerStacks", "Wind dancer stacks"),
            ("buffOnslaught", "Onslaught"),
            ("ShockStacks", "Shock stacks"),
        ] {
            assert_eq!(words(name), say);
        }
    }
}
