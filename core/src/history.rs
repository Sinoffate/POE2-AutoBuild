//! Where the time went: how long each character was in each act and area, and how often it died.
//!
//! All of it is worked out from the events that are kept from the game's log, so there is nothing else to save or to forget.

use crate::character::Characters;
use crate::log::{Event, Log, MAP, seconds};
use crate::tracker::ENDGAME_TOWN;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// The six acts, and everything after them.
pub const PARTS: usize = 7;
/// Without a line from the game for this long, nobody was playing. Older logs do not say when the game was closed.
const IDLE: i64 = 3 * 3600;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub secs: u32,
    pub deaths: u32,
    /// How long the character had played when it first came here.
    pub reached: Option<u32>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub secs: u32,
    pub deaths: u32,
    pub visits: u32,
    /// How long the character had played when it first came here.
    first: u32,
}
impl Zone {
    pub fn part(&self) -> usize {
        part(&self.id)
    }
    pub fn name(&self) -> String {
        area_name(&self.id)
    }
}

/// One map, also when the character left for the town or a hideout and came back.
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub id: String,
    pub level: u8,
    seed: Option<u64>,
    pub secs: u32,
    pub deaths: u32,
    pub visits: u32,
}
impl Map {
    pub fn name(&self) -> String {
        area_name(&self.id)
    }
}
/// All maps in one area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapArea {
    pub name: String,
    pub maps: u32,
    pub secs: u32,
    pub deaths: u32,
}
impl MapArea {
    /// The usual time for one of them.
    pub fn each(&self) -> u32 {
        self.secs / self.maps.max(1)
    }
}

/// One character from its first level-up in the log to its last line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub name: String,
    pub class: String,
    pub level: u8,
    pub secs: u32,
    pub deaths: u32,
    pub parts: [Part; PARTS],
    /// In the order of the first visits.
    pub zones: Vec<Zone>,
    /// The first one first.
    pub maps: Vec<Map>,
    /// The areas of those maps. The most deaths come first, and then the most time for one map.
    pub map_areas: Vec<MapArea>,
    /// How long the character had played when it got to a level.
    levels: Vec<(u8, u32)>,
}
impl Run {
    /// How long it took to get to a level. None when the log does not say.
    pub fn at_level(&self, level: u8) -> Option<u32> {
        self.levels.iter().find(|l| l.0 == level).map(|l| l.1)
    }
    /// The level from which the log has it, unless that is from the start.
    pub fn missing_before(&self) -> Option<u8> {
        self.levels.first().map(|l| l.0).filter(|l| *l > 2)
    }
    /// Which of the maps this is, after adding it when it is a new one.
    fn map(&mut self, id: &str, level: u8, seed: Option<u64>) -> usize {
        // An older one is no longer open.
        const OPEN: usize = 50;
        let from = self.maps.len().saturating_sub(if seed.is_some() { OPEN } else { 1 });
        let same = |m: &Map| m.seed == seed && m.level == level && m.id == id;
        self.maps[from..].iter().rposition(same).map(|i| from + i).unwrap_or_else(|| {
            self.maps.push(Map { id: id.into(), level, seed, secs: 0, deaths: 0, visits: 0 });
            self.maps.len() - 1
        })
    }
    fn add_up_maps(&mut self) {
        let mut all: HashMap<&str, MapArea> = HashMap::new();
        for m in &self.maps {
            let a = all.entry(&m.id).or_default();
            (a.maps, a.secs, a.deaths) = (a.maps + 1, a.secs + m.secs, a.deaths + m.deaths);
        }
        self.map_areas = all.into_iter().map(|(id, a)| MapArea { name: area_name(id), ..a }).collect();
        self.map_areas.sort_by(|a, b| (b.deaths, b.each()).cmp(&(a.deaths, a.each())).then_with(|| a.name.cmp(&b.name)));
    }
    /// The areas of the campaign and the town after it, each with how long the character had played when it first came there.
    /// Where it only went once it had been in a later act is left out, because that says nothing about how far it was.
    fn way(&self) -> impl Iterator<Item = &Zone> {
        let mut furthest = 0;
        self.zones.iter().filter(|z| z.part() + 1 < PARTS || z.id == ENDGAME_TOWN).filter(move |z| {
            furthest = furthest.max(z.part());
            z.part() == furthest
        })
    }
    /// How far this character is ahead of another one at the last place on the way that both came to. None when nothing
    /// can be compared: before the second area, in an act that the other one never saw, and once this one ran a map.
    pub fn race(&self, other: &Run) -> Option<Race> {
        if self.missing_before().is_some() || other.missing_before().is_some() || !self.maps.is_empty() {
            return None;
        }
        let theirs: HashMap<&str, u32> = other.way().map(|z| (z.id.as_str(), z.first)).collect();
        // In the order of the other one, so that areas done in another order do not take the race back.
        let mut last: Option<(&Zone, u32)> = None;
        for z in self.way() {
            if let Some(t) = theirs.get(z.id.as_str()).filter(|t| last.map_or(0, |l| l.1) < **t) {
                last = Some((z, *t));
            }
        }
        let furthest = |r: &Run| r.way().last().map(Zone::part);
        let (z, t) = last.filter(|_| furthest(self) <= furthest(other))?;
        Some(Race { name: other.name.clone(), zone: z.name(), ahead: i64::from(t) - i64::from(z.first) })
    }
    fn zone(&mut self, id: &str) -> &mut Zone {
        let i = self.zones.iter().position(|z| z.id == id).unwrap_or_else(|| {
            self.zones.push(Zone { id: id.into(), secs: 0, deaths: 0, visits: 0, first: self.secs });
            self.zones.len() - 1
        });
        &mut self.zones[i]
    }
}

/// Where a character is against the player's character before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Race {
    /// The one before.
    pub name: String,
    /// Where both have been.
    pub zone: String,
    /// In seconds. Less than 0 is behind.
    pub ahead: i64,
}

/// Which act an area is in, from 0. Everything after the campaign is the last one.
fn part(id: &str) -> usize {
    let act = id.strip_prefix('G').or_else(|| id.strip_prefix("C_G")).and_then(|r| r.split('_').next()).and_then(|n| n.parse::<usize>().ok());
    act.filter(|n| (1..PARTS).contains(n)).map_or(PARTS - 1, |n| n - 1)
}
#[derive(Deserialize)]
struct Known {
    id: String,
    zone: String,
}
static AREAS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let all: Vec<Known> = serde_json::from_str(include_str!("../data/areas.json")).expect("areas");
    all.into_iter().map(|a| (a.id, a.zone)).collect()
});
/// Every name in the data once, in order.
pub(crate) fn area_names() -> &'static [&'static str] {
    static NAMES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        let mut all: Vec<_> = AREAS.values().map(String::as_str).collect();
        all.sort_unstable();
        all.dedup();
        all
    });
    &NAMES
}
/// The name of an area that is in the data.
pub(crate) fn known_area(id: &str) -> Option<&'static str> {
    AREAS.get(id).map(String::as_str)
}
/// The name of an area. Maps and hideouts are not in the data, and their ids say enough, such as `MapSunTemple`.
pub fn area_name(id: &str) -> String {
    if let Some(n) = AREAS.get(id) {
        return n.clone();
    }
    let id = id.strip_prefix(MAP).filter(|r| !r.is_empty()).unwrap_or(id);
    let mut out = String::new();
    for c in id.chars() {
        if c == '_' {
            out.push(' ');
            continue;
        }
        if c.is_uppercase() && out.ends_with(|b: char| b.is_lowercase()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// The events between two visits to the character selection. The character cannot change in there.
struct Session<'a> {
    events: &'a [Event],
    who: Option<&'a str>,
    /// It is a new character, also when an older one had the same name.
    new: bool,
}

/// Every run in the log, the oldest first. `known` says which names are the player's own.
pub fn runs(log: &Log, known: &Characters) -> Vec<Run> {
    let own: HashSet<&str> = known.all.iter().map(|c| c.name.as_str()).collect();
    let mut breaks = log.breaks.iter().peekable();
    let mut starts = vec![0];
    for (i, e) in log.events.iter().enumerate() {
        let apart = breaks.next_if(|b| b.as_str() <= e.at()).is_some();
        if i > 0 && (apart || matches!(log.events[i - 1], Event::Away { .. })) {
            starts.push(i);
        }
    }
    starts.push(log.events.len());
    let mut last_level: HashMap<&str, u8> = HashMap::new();
    let mut sessions: Vec<Session> = vec![];
    for w in starts.windows(2) {
        let events = &log.events[w[0]..w[1]];
        let (mut who, mut new) = (None, false);
        for e in events {
            match e {
                Event::Level { name, level, .. } if own.contains(name.as_str()) => {
                    who = who.or(Some(name.as_str()));
                    let before = last_level.insert(name, *level);
                    new |= who == Some(name) && *level <= 2 && before.is_none_or(|b| b > *level);
                }
                Event::Death { name, .. } if own.contains(name.as_str()) => who = who.or(Some(name.as_str())),
                _ => {}
            }
        }
        sessions.push(Session { events, who, new });
    }
    // Without a level-up or a death it is most likely the same character as before, or else the next one.
    let first = sessions.iter().find_map(|s| s.who);
    let mut before = first;
    for s in &mut sessions {
        s.who = s.who.or(before);
        before = s.who;
    }

    let mut out: Vec<Run> = vec![];
    for s in &sessions {
        let Some(who) = s.who else { continue };
        let i = out.iter().rposition(|r| r.name == who).filter(|i| !s.new || out[*i].levels.is_empty()).unwrap_or_else(|| {
            out.push(Run { name: who.into(), level: 1, ..Default::default() });
            out.len() - 1
        });
        play(&mut out[i], s.events);
    }
    out.retain(|r| !r.class.is_empty());
    out.iter_mut().for_each(Run::add_up_maps);
    out
}

fn play(run: &mut Run, events: &[Event]) {
    // Where the character is and since when. Before the first area, nothing says that anyone is playing.
    let mut here: Option<(&str, i64)> = None;
    let mut map: Option<usize> = None;
    for e in events {
        if let Some((id, since)) = &mut here {
            let now = seconds(e.at());
            let secs = Some(now - *since).filter(|s| (0..IDLE).contains(s)).unwrap_or(0) as u32;
            *since = now;
            run.secs += secs;
            run.parts[part(id)].secs += secs;
            run.zone(id).secs += secs;
            if let Some(m) = map {
                run.maps[m].secs += secs;
            }
        }
        match e {
            Event::Area { at, id, level, seed } => {
                here = Some((id, seconds(at)));
                let so_far = run.secs;
                run.parts[part(id)].reached.get_or_insert(so_far);
                run.zone(id).visits += 1;
                map = id.starts_with(MAP).then(|| run.map(id, *level, *seed));
                if let Some(m) = map {
                    run.maps[m].visits += 1;
                }
            }
            Event::Level { name, class, level, .. } if *name == run.name => {
                (run.class, run.level) = (class.clone(), *level);
                run.levels.push((*level, run.secs));
            }
            Event::Death { name, .. } if *name == run.name => {
                run.deaths += 1;
                if let Some((id, _)) = here {
                    run.parts[part(id)].deaths += 1;
                    run.zone(id).deaths += 1;
                    if let Some(m) = map {
                        run.maps[m].deaths += 1;
                    }
                }
            }
            _ => {}
        }
    }
}
