//! What things cost, from the one file that this project collects from poe.ninja every six hours. The app loads that file
//! and never contacts poe.ninja, which asks other apps not to do so from every player's computer.
//!
//! All prices are in Exalted Orbs. The file is made by `.github/prices.sh`.

use serde::Deserialize;
use std::collections::HashMap;

pub const PRICES: &str = "https://api.github.com/repos/Sinoffate/POE2-AutoBuild/contents/prices.json?ref=prices";
/// The first prices of the day a week ago, or of the oldest day there is, in the same form. `.github/price-days.sh` makes it.
pub const BEFORE: &str = "https://api.github.com/repos/Sinoffate/POE2-AutoBuild/contents/week.json?ref=prices";
/// Where they come from, for the browser only.
pub const SITE: &str = "https://poe.ninja/poe2/economy";
/// Prices are collected every 6 hours. When they are older than this, that has failed a few times.
const OLD: i64 = 24 * 60 * 60;
/// With fewer for sale than this, a price says little.
const FEW: u64 = 5;
/// By how many percent a price has to change to be shown. Our own judgement: smaller changes come and go every day.
pub const MOVED: i32 = 10;
/// Below this a price is only said to be under 1 exalted.
const LEAST: f64 = 0.95;
/// What most crafting uses, to show before anything is looked up.
const COMMON: [&str; 6] = ["Divine Orb", "Chaos Orb", "Orb of Annulment", "Regal Orb", "Vaal Orb", "Fracturing Orb"];

#[derive(Clone, Debug, PartialEq)]
pub struct Unique {
    pub name: String,
    pub base: String,
    pub price: f64,
    /// How many are for sale. With only a few, the price says little.
    pub listed: u64,
}
impl Unique {
    pub fn few(&self) -> bool {
        self.listed < FEW
    }
}
/// A rune, an essence or something else used to craft.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub name: String,
    pub kind: &'static str,
    pub price: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Prices {
    pub league: String,
    /// When they were collected, in seconds since 1970.
    pub at: i64,
    /// How many Exalted Orbs a Divine Orb costs.
    divine: f64,
    /// By name in small letters, because a name can come on several bases.
    uniques: HashMap<String, Vec<Unique>>,
    other: Vec<Other>,
}

/// Reads the file.
pub fn read(json: &[u8]) -> Result<Prices, String> {
    #[derive(Deserialize)]
    struct Raw {
        league: String,
        at: i64,
        divine: f64,
        uniques: Vec<(String, String, f64, u64)>,
        other: Vec<(String, String, f64)>,
    }
    let raw: Raw = serde_json::from_slice(json).map_err(|_| "The prices could not be read.")?;
    if raw.divine <= 0.0 {
        return Err("The prices could not be read.".into());
    }
    let mut p = Prices { league: raw.league, at: raw.at, divine: raw.divine, ..Default::default() };
    for (name, base, price, listed) in raw.uniques {
        p.uniques.entry(name.to_lowercase()).or_default().push(Unique { name, base, price, listed });
    }
    p.other = raw.other.into_iter().map(|(name, kind, price)| Other { name, kind: kind_name(&kind), price }).collect();
    Ok(p)
}
/// What poe.ninja's lists hold, in the game's words.
fn kind_name(list: &str) -> &'static str {
    match list {
        "Essences" => "Essence",
        "Runes" => "Rune",
        "SoulCores" => "Soul core",
        // These also hold things that are not used to craft, such as splinters.
        "Ritual" => "Ritual",
        "Delirium" => "Delirium",
        "Breach" => "Breach",
        "Abyss" => "Abyss",
        _ => "Currency",
    }
}

/// Something that was looked up.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub kind: String,
    pub price: String,
}

impl Prices {
    pub fn is_empty(&self) -> bool {
        self.uniques.is_empty() && self.other.is_empty()
    }
    /// Whether they are for the league the person searches in. Empty is for the current league, as in the settings.
    pub fn are_for(&self, league: &str) -> bool {
        !self.is_empty() && (league.is_empty() || league == self.league)
    }
    pub fn old(&self, now: i64) -> bool {
        now - self.at > OLD
    }
    /// A unique on this base. On a base that has no price, it is the cheapest one with the same name.
    pub fn unique(&self, name: &str, base: &str) -> Option<&Unique> {
        let all = self.uniques.get(&name.to_lowercase())?;
        let cheapest = || all.iter().min_by(|a, b| a.price.total_cmp(&b.price));
        all.iter().find(|u| u.base.eq_ignore_ascii_case(base)).or_else(cheapest)
    }
    /// Something other than a unique, by its whole name.
    pub fn other(&self, name: &str) -> Option<&Other> {
        self.other.iter().find(|o| o.name.eq_ignore_ascii_case(name))
    }
    /// The day they were collected on, counted from 1970.
    pub fn day(&self) -> i64 {
        day(self.at)
    }
    /// How many days older the other prices are, if these can be compared with them.
    pub fn days_since(&self, before: &Prices) -> Option<i64> {
        Some(self.day() - before.day()).filter(|d| *d > 0 && self.league == before.league)
    }
    /// By how many percent a unique is cheaper (below 0) or dearer than before, if that is enough to show.
    pub fn unique_moved(&self, now: &Unique, before: &Prices) -> Option<i32> {
        let then = before.unique(&now.name, &now.base).filter(|u| u.base == now.base && !u.few() && !now.few())?;
        self.moved(now.price, then.price, before)
    }
    /// The same for something other than a unique.
    pub fn other_moved(&self, now: &Other, before: &Prices) -> Option<i32> {
        self.moved(now.price, before.other(&now.name)?.price, before)
    }
    /// It is counted in what the price is said in now, so that it fits what the player sees: the value of a Divine Orb in Exalted
    /// Orbs changes too.
    fn moved(&self, now: f64, then: f64, before: &Prices) -> Option<i32> {
        self.days_since(before)?;
        if then <= 0.0 || now.max(then) < LEAST {
            return None;
        }
        let (now, then) = if now >= self.divine { (now / self.divine, then / before.divine) } else { (now, then) };
        // What still costs something is never 100% cheaper.
        let percent = (((now / then - 1.0) * 100.0).round() as i32).max(-99);
        (percent.abs() >= MOVED).then_some(percent)
    }
    /// The first `most` things with every word of the text in their name or kind. Without a text, what most crafting uses.
    pub fn find(&self, text: &str, most: usize) -> Vec<Found> {
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let other = |o: &Other| Found { name: o.name.clone(), kind: o.kind.into(), price: self.say_for(&o.name, o.price) };
        if words.is_empty() {
            return COMMON.iter().filter_map(|c| self.other.iter().find(|o| o.name == *c)).map(other).take(most).collect();
        }
        let has = |name: &str, kind: &str| {
            let all = format!("{name} {kind}").to_lowercase();
            words.iter().all(|w| all.contains(w))
        };
        let mut found: Vec<Found> = self.other.iter().filter(|o| has(&o.name, o.kind)).map(other).collect();
        let uniques = self.uniques.values().flatten().filter(|u| has(&u.name, &u.base));
        found.extend(uniques.map(|u| Found { name: u.name.clone(), kind: format!("Unique {}", u.base), price: self.say(u.price) }));
        // A name that begins with the text is most likely the one that is meant.
        found.sort_by_cached_key(|f| (!f.name.to_lowercase().starts_with(&text), f.name.clone(), f.kind.clone()));
        found.truncate(most);
        found
    }
    /// The price of something with this name. That a Divine Orb costs "1 divine" helps nobody.
    pub fn say_for(&self, name: &str, price: f64) -> String {
        if name == "Divine Orb" { format!("{price:.0} exalted") } else { self.say(price) }
    }
    /// A price as players say it: in Divine Orbs from one on, and in Exalted Orbs below that.
    pub fn say(&self, price: f64) -> String {
        let short = |n: f64| if n < 9.95 { format!("{n:.1}").trim_end_matches(".0").to_owned() } else { format!("{n:.0}") };
        if price >= self.divine {
            format!("{} divine", short(price / self.divine))
        } else if price >= LEAST {
            format!("{} exalted", short(price))
        } else {
            "under 1 exalted".into()
        }
    }
}

/// The day of a time in seconds since 1970, counted from then.
pub fn day(at: i64) -> i64 {
    at.div_euclid(24 * 60 * 60)
}
/// How long ago something was, in words.
pub fn age(at: i64, now: i64) -> String {
    let some = |n: i64, what: &str| format!("{n} {what}{} ago", if n == 1 { "" } else { "s" });
    match (now - at).max(0) / 60 {
        0 => "just now".into(),
        m @ 1..=59 => some(m, "minute"),
        m @ 60..=2879 => some(m / 60, "hour"),
        m => some(m / 1440, "day"),
    }
}
