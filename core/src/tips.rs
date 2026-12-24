//! What a tooltip says about a gem at a level, and about a unique item.
//!
//! The text is large and rarely needed, so it is never read as a whole. Each item has a line of its own in the file, and
//! only that line is read when someone asks for it. That is quick, but keep the answer rather than asking at each frame.

use serde::Deserialize;
use serde_json::Value;

/// `gems` first and then `uniques`, one item on each line. Made by `tools/data`.
const TIPS: &str = include_str!("../data/tips.json");
const UNIQUES: &str = "\"uniques\": [";

/// A part of what a gem does. The first one also has its cost and times. A line can have a line break in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Empty for the gem itself.
    pub title: String,
    pub lines: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GemTip {
    pub parts: Vec<Part>,
    /// What 20% quality adds.
    pub quality: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct UniqueTip {
    #[serde(rename = "b")]
    pub base: String,
    #[serde(rename = "i", default)]
    pub implicit: Vec<String>,
    /// With what each can roll, such as `+(40-60) to maximum Life`.
    #[serde(rename = "l")]
    pub lines: Vec<String>,
    /// Only some of these are on one that drops.
    #[serde(rename = "o", default)]
    pub some_of: Vec<String>,
}

#[derive(Deserialize)]
struct Gem {
    #[serde(rename = "p")]
    parts: Vec<GemPart>,
    #[serde(rename = "q", default)]
    quality: Vec<String>,
}
#[derive(Deserialize)]
struct GemPart {
    #[serde(rename = "t", default)]
    title: String,
    #[serde(rename = "l")]
    lines: Vec<Line>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Line {
    /// The same at each level.
    Always(String),
    /// The text with `#` for each number, the first level it is for, how many levels, and a list of numbers for each `#`.
    Levels(Vec<Value>),
}
impl Line {
    /// The last level this line says anything about.
    fn last(&self) -> usize {
        let Line::Levels(v) = self else { return 0 };
        let n = |i: usize| v.get(i).and_then(Value::as_u64).unwrap_or(0) as usize;
        (n(1) + n(2)).saturating_sub(1)
    }
    fn at(&self, level: usize) -> Option<String> {
        let v = match self {
            Line::Always(s) => return Some(s.clone()),
            Line::Levels(v) => v,
        };
        let [Value::String(text), from, count, columns @ ..] = &v[..] else { return None };
        let i = level.checked_sub(from.as_u64()? as usize).filter(|i| *i < count.as_u64().unwrap_or(0) as usize)?;
        let mut out = String::new();
        let mut columns = columns.iter();
        for (n, piece) in text.split('#').enumerate() {
            if n > 0 {
                match columns.next()?.get(i)? {
                    Value::String(s) => out += s,
                    v => out += &v.to_string(),
                }
            }
            out += piece;
        }
        Some(out)
    }
}

/// The lines of the file for the items with this name.
fn rows<'a>(list: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    let key = format!("\"n\":{}", Value::from(name));
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = from + list[from..].find(&key)?;
        let start = list[..at].rfind('\n').map_or(0, |i| i + 1);
        from = at + list[at..].find('\n').unwrap_or(list.len() - at);
        Some(list[start..from].trim_end_matches(','))
    })
}
fn lists() -> (&'static str, &'static str) {
    TIPS.split_once(UNIQUES).unwrap_or((TIPS, ""))
}

/// What a gem does at a level. A level past the last one that is known counts as that one.
pub fn gem(name: &str, level: u8) -> Option<GemTip> {
    let g: Gem = serde_json::from_str(rows(lists().0, name).next()?).ok()?;
    let last = g.parts.iter().flat_map(|p| &p.lines).map(Line::last).max().unwrap_or(0).max(1);
    let level = (level as usize).clamp(1, last);
    let parts = g.parts.into_iter().map(|p| Part { title: p.title, lines: p.lines.iter().filter_map(|l| l.at(level)).collect() });
    Some(GemTip { parts: parts.filter(|p| !p.lines.is_empty()).collect(), quality: g.quality })
}
/// The name and base of every unique.
pub fn uniques() -> impl Iterator<Item = (String, String)> {
    #[derive(Deserialize)]
    struct Named {
        n: String,
        b: String,
    }
    lists().1.lines().filter_map(|l| serde_json::from_str::<Named>(l.trim_end_matches(',')).ok()).map(|u| (u.n, u.b))
}
/// What a unique does. A few share a name, so the base decides between them.
pub fn unique(name: &str, base: &str) -> Option<UniqueTip> {
    let mut all: Vec<UniqueTip> = rows(lists().1, name).filter_map(|r| serde_json::from_str(r).ok()).collect();
    let i = all.iter().position(|u| u.base == base).unwrap_or(0);
    (i < all.len()).then(|| all.swap_remove(i))
}
