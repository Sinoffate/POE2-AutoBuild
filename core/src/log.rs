//! Reads the lines this app needs from the game's log. Everything else, chat included, is dropped on sight.

use regex::Regex;
use std::sync::LazyLock;

/// `YYYY/MM/DD HH:MM:SS`, which also sorts by time.
pub type Stamp = String;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Level { at: Stamp, name: String, class: String, level: u8 },
    Area { at: Stamp, level: u8, id: String },
    Place { name: String },
    Take { at: Stamp, key: String },
    Drop { at: Stamp, key: String },
    Gain { at: Stamp, text: String },
}

static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4}/\d\d/\d\d \d\d:\d\d:\d\d) (?:\S+ ){0,2}\[[A-Z]+ Client \d+\] (.*)$").unwrap());
static LEVEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^: (\S+) \(([^)]+)\) is now level (\d+)$").unwrap());
static AREA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^Generating level (\d+) area "(\w+)""#).unwrap());
static PLACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[SCENE\] Set Source \[([^\]]+)\]").unwrap());
static POINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Successfully (un)?allocated passive skill id: ([^,\s]+)").unwrap());

pub fn parse(line: &str) -> Option<Event> {
    let head = HEAD.captures(line.trim_end())?;
    let (at, rest) = (head[1].to_owned(), head.get(2)?.as_str());
    if let Some(m) = LEVEL.captures(rest) {
        return Some(Event::Level { at, name: m[1].into(), class: m[2].into(), level: m[3].parse().ok()? });
    }
    if let Some(m) = AREA.captures(rest) {
        return Some(Event::Area { at, level: m[1].parse().ok()?, id: m[2].trim_end_matches('_').into() });
    }
    if let Some(m) = PLACE.captures(rest) {
        return (!m[1].starts_with('(')).then(|| Event::Place { name: m[1].into() });
    }
    if let Some(m) = POINT.captures(rest) {
        let key = m[2].to_owned();
        return Some(if m.get(1).is_some() { Event::Drop { at, key } } else { Event::Take { at, key } });
    }
    rest.strip_prefix(": You have received ").map(|t| Event::Gain { at, text: t.into() })
}

/// Minutes since year 0, near enough to compare two stamps.
pub(crate) fn minutes(at: &str) -> f64 {
    let n: Vec<i64> = at.split(['/', ' ', ':']).filter_map(|p| p.parse().ok()).collect();
    let [y, m, d, h, mi, s] = n[..] else { return 0.0 };
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d;
    (days * 1440 + h * 60 + mi) as f64 + s as f64 / 60.0
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub id: String,
    pub level: u8,
    pub name: Option<String>,
}

/// What the log has said so far.
#[derive(Default, Clone)]
pub struct Log {
    pub events: Vec<Event>,
    pub area: Option<Area>,
    pub points: usize,
}
impl Log {
    pub fn push(&mut self, e: Event) {
        match &e {
            Event::Place { name } => {
                if let Some(a) = &mut self.area {
                    a.name = Some(name.clone());
                }
                return;
            }
            Event::Area { level, id, .. } => self.area = Some(Area { id: id.clone(), level: *level, name: None }),
            Event::Take { .. } => self.points += 1,
            _ => {}
        }
        self.events.push(e);
    }
}
