//! Reads the lines this app needs from the game's log. Everything else, chat included, is dropped on sight.

use crate::language::{self, Said};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read as _, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

/// Raise this when `parse` finds more in the log than before, or reads a line differently.
/// The app then reads the whole log once more. Changes to what is made of the events do not need it.
pub const PARSER: u32 = 4;

/// What the names of maps begin with, such as `MapSunTemple`.
pub const MAP: &str = "Map";
/// Whether an area is a map. Claiming a hideout, which can happen in the campaign, leads to one such as `MapHideoutShoreline_Claimable`.
pub fn is_map(id: &str) -> bool {
    id.strip_prefix(MAP).is_some_and(|name| !name.starts_with("Hideout"))
}

/// `YYYY/MM/DD HH:MM:SS`, which also sorts by time.
pub type Stamp = String;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Event {
    Level {
        at: Stamp,
        name: String,
        class: String,
        level: u8,
    },
    Area {
        at: Stamp,
        level: u8,
        id: String,
        /// The same each time you come back to the same map, and another one for the next. Only for maps.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seed: Option<u64>,
    },
    Place {
        name: String,
    },
    Take {
        at: Stamp,
        key: String,
    },
    Drop {
        at: Stamp,
        key: String,
    },
    Gain {
        at: Stamp,
        text: String,
    },
    /// Anyone nearby can die, so it can be a party member.
    Death {
        at: Stamp,
        name: String,
    },
    /// Nobody is playing from here on until the next area: the character selection, or the last line before the game started again.
    Away {
        at: Stamp,
    },
}

impl Event {
    pub(crate) fn at(&self) -> &str {
        match self {
            Event::Level { at, .. } | Event::Area { at, .. } | Event::Take { at, .. } | Event::Drop { at, .. } | Event::Gain { at, .. } | Event::Death { at, .. } | Event::Away { at } => at,
            Event::Place { .. } => "",
        }
    }
}

static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4}/\d\d/\d\d \d\d:\d\d:\d\d) (?:\S+ ){0,2}\[[A-Z]+ Client \d+\] (.*)$").unwrap());
static LEVEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\S+) \(([^)]+)\) is now level (\d+)$").unwrap());
static AREA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^Generating level (\d+) area "(\w+)"(?: with seed (\d+))?"#).unwrap());
static PLACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[SCENE\] Set Source \[([^\]]+)\]").unwrap());
static POINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Successfully (un)?allocated passive skill id: ([^,\s]+)").unwrap());

static OPENING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4}/\d\d/\d\d \d\d:\d\d:\d\d) \*{5} LOG FILE OPENING").unwrap());
static DEATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\S+) has (?:been slain|committed suicide)\.?$").unwrap());

/// The time of a line, if it has one.
pub(crate) fn stamp(line: &str) -> Option<&str> {
    let at = line.get(..19)?;
    at.bytes()
        .enumerate()
        .all(|(i, b)| {
            if matches!(i, 4 | 7) {
                b == b'/'
            } else if i == 10 {
                b == b' '
            } else if matches!(i, 13 | 16) {
                b == b':'
            } else {
                b.is_ascii_digit()
            }
        })
        .then_some(at)
}
/// Whether the game started here.
pub(crate) fn opening(line: &str) -> bool {
    OPENING.is_match(line)
}

pub fn parse(line: &str) -> Option<Event> {
    if let Some(m) = OPENING.captures(line) {
        return Some(Event::Away { at: m[1].into() });
    }
    let head = HEAD.captures(line.trim_end())?;
    let (at, rest) = (head[1].to_owned(), head.get(2)?.as_str());
    // Only the game itself writes a line with nobody's name in front of the colon.
    if let Some(text) = rest.strip_prefix(": ") {
        return system(at, text);
    }
    if let Some(m) = AREA.captures(rest) {
        let id = m[2].trim_end_matches('_');
        // Areas that look the same for everyone, such as towns, have 1.
        let seed = m.get(3).filter(|_| id.starts_with(MAP)).and_then(|s| s.as_str().parse().ok()).filter(|s| *s > 1);
        return Some(Event::Area { at, level: m[1].parse().ok()?, id: id.into(), seed });
    }
    if let Some(m) = PLACE.captures(rest) {
        return match &m[1] {
            // Also shows for a moment while an area loads, and behind some full-screen panels. Then the area's name follows.
            "(unknown)" => Some(Event::Away { at }),
            name => (!name.starts_with('(')).then(|| Event::Place { name: name.into() }),
        };
    }
    if let Some(m) = POINT.captures(rest) {
        let key = m[2].to_owned();
        return Some(if m.get(1).is_some() { Event::Drop { at, key } } else { Event::Take { at, key } });
    }
    None
}
fn system(at: Stamp, text: &str) -> Option<Event> {
    // Some languages have marks in front, which say whether a word is male or female, such as `<<set:M>>`.
    let text = text.rsplit_once(">>").filter(|_| text.starts_with("<<")).map_or(text, |t| t.1);
    if let Some(m) = LEVEL.captures(text) {
        return Some(Event::Level { at, name: m[1].into(), class: m[2].into(), level: m[3].parse().ok()? });
    }
    if let Some(m) = DEATH.captures(text) {
        return Some(Event::Death { at, name: m[1].into() });
    }
    if let Some(t) = text.strip_prefix("You have received ") {
        return Some(Event::Gain { at, text: t.into() });
    }
    Some(match language::read(text)? {
        Said::Level { name, class, level } => Event::Level { at, name, class, level },
        Said::Gain(text) => Event::Gain { at, text },
    })
}

/// Minutes since year 0, near enough to compare two stamps.
pub(crate) fn minutes(at: &str) -> f64 {
    seconds(at) as f64 / 60.0
}
/// The same in seconds.
pub(crate) fn seconds(at: &str) -> i64 {
    let mut n = at.split(['/', ' ', ':']).map_while(|p| p.parse::<i64>().ok());
    let mut next = || n.next();
    let (Some(y), Some(m), Some(d), Some(h), Some(mi), Some(s)) = (next(), next(), next(), next(), next(), next()) else { return 0 };
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d;
    (days * 1440 + h * 60 + mi) * 60 + s
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub id: String,
    pub level: u8,
    pub name: Option<String>,
}

/// How far a log was read, and how to tell that it is still the same log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub path: String,
    /// Bytes read. This is always the end of a line.
    pub pos: u64,
    /// A checksum of the bytes just before that. Not the bytes themselves, because they can be chat.
    tail: String,
    pub parser: u32,
}
impl Mark {
    pub(crate) fn new(path: &Path, file: &mut File, pos: u64) -> std::io::Result<Self> {
        Ok(Mark { path: path.to_string_lossy().into(), pos, tail: tail(file, pos)?, parser: PARSER })
    }
    /// Whether the file still has what was read, so that reading can go on from there.
    pub(crate) fn fits(&self, file: &mut File) -> std::io::Result<bool> {
        Ok(file.metadata()?.len() >= self.pos && tail(file, self.pos)? == self.tail)
    }
    /// Whether this log is the one that was read: in the same place, or the same file moved.
    pub fn is_for(&self, path: &Path) -> bool {
        path.to_string_lossy() == self.path || (self.pos > 0 && File::open(path).and_then(|mut f| self.fits(&mut f)).unwrap_or(false))
    }
}
fn tail(file: &mut File, pos: u64) -> std::io::Result<String> {
    let mut b = vec![0; pos.min(256) as usize];
    file.seek(SeekFrom::Start(pos - b.len() as u64))?;
    file.read_exact(&mut b)?;
    Ok(Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect())
}

/// Leaves out where nobody seemed to play, but the same area went on.
fn settle(all: Vec<Event>) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::with_capacity(all.len());
    for e in all {
        let away = |e: &mut Event| matches!(e, Event::Away { .. });
        match e {
            Event::Place { .. } => _ = out.pop_if(away),
            Event::Away { .. } if out.last_mut().is_none_or(away) => continue,
            _ => {}
        }
        out.push(e);
    }
    out
}

/// New events from the log.
#[derive(Debug)]
pub struct Read {
    pub events: Vec<Event>,
    pub mark: Mark,
    /// These are from the start of the file, not from where reading had stopped.
    pub whole: bool,
}

/// What the log has said so far. This is saved, so that it outlives the log and only new lines have to be read.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub events: Vec<Event>,
    pub area: Option<Area>,
    pub points: usize,
    pub mark: Option<Mark>,
    /// When a new file began that did not follow on from the last one. Lines from before it can be missing.
    pub(crate) breaks: Vec<Stamp>,
    /// The same, for a new file that has nothing of its own yet.
    apart: bool,
}
impl Log {
    /// Whether a character levelled up between two files without the app seeing it, so that its points are missing too.
    /// Only looks at what came after `since`.
    pub fn missed(&self, who: &str, since: Option<&str>) -> bool {
        let mut last: Option<(&str, u8)> = None;
        let mut missed = false;
        for e in &self.events {
            let Event::Level { at, name, level, .. } = e else { continue };
            if name != who {
                continue;
            }
            if *level <= 2 {
                missed = false; // a new character with an old name
            } else if let Some((before, l)) = last {
                missed |= *level > l + 1 && self.breaks.iter().any(|b| *before < **b && **b <= **at && since.is_none_or(|s| *s < **b));
            }
            last = Some((at, *level));
        }
        missed
    }
    pub fn read(&mut self, r: Read) {
        if r.whole {
            self.whole(r.events, self.mark.as_ref().is_some_and(|m| m.parser != r.mark.parser));
        } else {
            if let Some(at) = r.events.iter().map(Event::at).find(|at| self.apart && !at.is_empty()) {
                self.breaks.push(at.to_owned());
                self.apart = false;
            }
            r.events.into_iter().for_each(|e| self.push(e));
        }
        self.mark = Some(r.mark);
    }
    /// Adds a file that was read from its start to what earlier files said, without counting anything twice.
    /// `again` is set when a new parser reads it. What the old one made of the same time is then dropped.
    fn whole(&mut self, new: Vec<Event>, again: bool) {
        let new = settle(new);
        // The file knows better whether an area followed this.
        self.events.pop_if(|e| matches!(e, Event::Away { .. }));
        let first = new.iter().map(Event::at).find(|at| !at.is_empty()).unwrap_or("9").to_owned();
        if again {
            self.events.retain(|e| *e.at() < *first);
            self.breaks.retain(|b| *b < first);
        }
        let mut known: HashMap<Event, usize> = HashMap::new();
        for e in self.events.iter().filter(|e| *e.at() >= *first) {
            *known.entry(e.clone()).or_default() += 1;
        }
        let (mut last, mut left, mut joined) = (None, vec![], false);
        for e in new {
            match &e {
                Event::Place { name } => {
                    if let Some((_, n)) = &mut last {
                        *n = Some(name.clone());
                    }
                    continue;
                }
                Event::Area { .. } => last = Some((e.clone(), None)),
                _ => {}
            }
            match known.get_mut(&e).filter(|n| **n > 0) {
                Some(n) => (*n, joined) = (*n - 1, true),
                None => left.push(e),
            }
        }
        // Lines from before anything known, such as an old log that was put back, go in front.
        let start = self.events.first().map_or("", Event::at).to_owned();
        let (mut events, after): (Vec<_>, Vec<_>) = left.into_iter().partition(|e| *e.at() < *start);
        self.apart = !self.events.is_empty() && !joined;
        if let Some(e) = after.first().filter(|_| self.apart) {
            self.breaks.push(e.at().to_owned());
            self.apart = false;
        }
        events.append(&mut self.events);
        events.extend(after);

        let before = self.area.take();
        self.points = 0;
        events.into_iter().for_each(|e| self.push(e));
        if let Some(a) = &mut self.area {
            let same = |e: &Event| matches!(e, Event::Area { id, .. } if *id == a.id);
            a.name = match last {
                Some((e, name)) if same(&e) => name,
                _ => before.filter(|b| b.id == a.id).and_then(|b| b.name),
            };
        }
    }
    pub fn push(&mut self, e: Event) {
        match &e {
            Event::Place { name } => {
                if let Some(a) = &mut self.area {
                    a.name = Some(name.clone());
                }
                self.events.pop_if(|e| matches!(e, Event::Away { .. }));
                return;
            }
            Event::Away { .. } if self.events.last().is_none_or(|e| matches!(e, Event::Away { .. })) => return,
            Event::Area { level, id, .. } => self.area = Some(Area { id: id.clone(), level: *level, name: None }),
            Event::Take { .. } => self.points += 1,
            _ => {}
        }
        self.events.push(e);
    }
}
