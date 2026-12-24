//! Whether the author of the followed build lists a newer version of it.
//!
//! A wrong suggestion is worse than none, so everything here has to be certain: who made both, that one is newer, and that
//! it is the same build. The limits come from the lists of December 24, 2026, as written in issue 81.

use crate::build::Build;
use crate::data::family;
use serde::{Deserialize, Serialize};

/// How much of all passives that either has, in percent, two versions share. Different builds of one author shared up to 65.
const PASSIVES: usize = 75;
/// How many skills of the one with fewer, in percent, two versions share. Different builds of one author shared up to 44.
const SKILLS: usize = 70;
/// Fewer skills than this do not tell one build from another.
const FEWEST_SKILLS: usize = 5;

/// When something was shared, in seconds since 1970. A page only says how many minutes, hours, days or months ago that was,
/// so it is some time between these two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posted {
    pub after: u64,
    pub by: u64,
}
impl Posted {
    /// Reads an age such as "8d ago". None for one that is written in another way.
    pub fn ago(text: &str, now: u64) -> Option<Posted> {
        const HOUR: u64 = 60 * 60;
        let age = text.trim().strip_suffix("ago")?.trim_end();
        let (n, unit) = age.split_at(age.find(|c: char| !c.is_ascii_digit())?);
        let unit = match unit {
            "m" => 60,
            "h" => HOUR,
            "d" => 24 * HOUR,
            // The longest a month can be.
            "mo" => 31 * 24 * HOUR,
            _ => return None,
        };
        let by = now.checked_sub(n.parse::<u64>().ok()?.checked_mul(unit)?)?;
        Some(Posted { after: by.checked_sub(unit)?, by })
    }
    /// Whether this was certainly shared later than the other.
    fn is_after(self, other: Posted) -> bool {
        self.after >= other.by
    }
}

/// The newest version of the followed build that its author lists. `known` says which ones the player declined or already has:
/// those are not suggested, and nothing older than them is.
pub fn newer<'a>(followed: &Build, listed: &'a [Build], known: impl Fn(&str) -> bool) -> Option<&'a Build> {
    // One that the player added has an id of its own, and no site that listed it.
    if followed.url.as_ref() != Some(&followed.id) || followed.found_on.is_empty() {
        return None;
    }
    let (author, posted) = (page(followed)?, followed.posted?);
    let later = |b: &'a Build| Some((b.posted?, b)).filter(|(p, _)| p.is_after(posted));
    let versions: Vec<(Posted, &Build)> = listed.iter().filter(|b| b.id != followed.id && page(b) == Some(author)).filter_map(later).filter(|(_, b)| same(followed, b)).collect();
    let seen: Vec<Posted> = versions.iter().filter(|(_, b)| known(&b.id)).map(|v| v.0).collect();
    let new = versions.into_iter().filter(|(p, b)| !known(&b.id) && seen.iter().all(|s| p.is_after(*s)));
    new.max_by_key(|(p, b)| (p.by, shared(followed, b))).map(|v| v.1)
}

/// The author's page. Two authors can have the same name, but not the same page.
fn page(b: &Build) -> Option<&str> {
    b.credit.as_ref()?.page.as_deref()
}
/// How many passives both builds take.
fn shared(a: &Build, b: &Build) -> usize {
    a.route.keys().filter(|i| b.route.contains_key(i)).count()
}
/// The skills in the set that the author left open, because the one in use changes with the player's level.
fn skills(b: &Build) -> Vec<&str> {
    let mut all: Vec<&str> = b.open_gems().iter().map(|g| family(&g.skill)).collect();
    all.sort_unstable();
    all.dedup();
    all
}
/// Whether two builds of one author are versions of the same one.
fn same(a: &Build, b: &Build) -> bool {
    if (&a.class, &a.ascendancy) != (&b.class, &b.ascendancy) {
        return false;
    }
    let both = shared(a, b);
    let (mine, theirs) = (skills(a), skills(b));
    let fewer = mine.len().min(theirs.len());
    let common = mine.iter().filter(|s| theirs.contains(s)).count();
    both * 100 >= (a.route.len() + b.route.len() - both) * PASSIVES && fewer >= FEWEST_SKILLS && common * 100 >= fewer * SKILLS
}
