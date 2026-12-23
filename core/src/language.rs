//! Level-ups and rewards in the log of a game that is not in English.
//!
//! The rest of what the app reads from the log is English in every language. `core/data/languages.json` has the game's
//! own words, by hand from the pages of poe2db.tw in each language. The whole sentences are not known for every
//! language, so a line counts when it has the words that matter, and is then told as the English log would.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// What a line said, in English.
#[derive(Debug, PartialEq)]
pub enum Said {
    Level { name: String, class: String, level: u8 },
    Gain(String),
}

#[derive(Deserialize)]
pub struct Language {
    pub name: String,
    /// Part of the word for a level.
    level: String,
    /// Parts of the words that can say that something was received.
    received: Vec<String>,
    /// The name of weapon set points, without the end that changes with their number.
    points: String,
    /// How two of them start, where the number is a word.
    two: String,
    /// What a reward gives, and the same in English.
    stats: HashMap<String, String>,
    pub classes: HashMap<String, String>,
}

/// The languages the game has besides English.
pub fn languages() -> &'static [Language] {
    static ALL: LazyLock<Vec<Language>> = LazyLock::new(|| {
        let mut all: Vec<Language> = serde_json::from_str(include_str!("../data/languages.json")).expect("languages.json is part of the app");
        for l in &mut all {
            l.received.iter_mut().chain([&mut l.points, &mut l.two]).for_each(|t| *t = plain(t));
            l.stats = l.stats.drain().map(|(k, v)| (plain(&k), v)).collect();
        }
        all
    });
    &ALL
}

/// Without spaces and capitals, because those change with the place in a sentence.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).map(|c| if c == '’' { '\'' } else { c }).collect()
}

/// Reads a line the game itself wrote, without the colon in front of it.
pub fn read(text: &str) -> Option<Said> {
    level(text).or_else(|| gain(&plain(text)))
}

/// Such as `Bob (Hexe) hat Stufe 12 erreicht.` or `Bob(위치) 님이 12레벨이 되었습니다.`
fn level(text: &str) -> Option<Said> {
    let (before, rest) = text.split_once('(')?;
    let (class, after) = rest.split_once(')')?;
    let english = languages().iter().filter(|l| after.contains(&l.level)).find_map(|l| l.classes.get(class))?;
    let mut numbers = after.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty());
    let level = numbers.next()?.parse().ok().filter(|l| (2..=100).contains(l))?;
    let name = before.split_whitespace().last()?;
    numbers.next().is_none().then(|| Said::Level { name: name.into(), class: english.clone(), level })
}

fn gain(text: &str) -> Option<Said> {
    languages().iter().filter(|l| l.received.iter().any(|r| text.contains(r))).find_map(|l| {
        if text.contains(&l.points) {
            let digits: String = text.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
            let n = match digits.parse() {
                Ok(n) => n,
                // These languages always write the number, so without one the line says something else.
                Err(_) if l.two.is_empty() => return None,
                Err(_) if text.contains(&l.two) => 2,
                Err(_) => 1,
            };
            // One book gives two. A larger number is a count of all of them.
            return (n <= 2).then(|| Said::Gain(if n == 1 { "1 Weapon Set Passive Skill Point".into() } else { format!("{n} Weapon Set Passive Skill Points") }));
        }
        let whole = |stat: &str| text.match_indices(stat).any(|(i, _)| !text[..i].ends_with(|c: char| c.is_ascii_digit()) && !text[i + stat.len()..].starts_with(|c: char| c.is_ascii_digit()));
        l.stats.iter().find(|(stat, _)| whole(stat)).map(|(_, english)| Said::Gain(english.clone()))
    })
}
