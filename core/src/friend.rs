//! Whether something that was just copied in the game is what somebody in the party still needs.
//!
//! It goes by the needs that their apps shared. Those have names of items and never what a rare one should have on it, so for
//! a base this says no more than that their build uses it.

use crate::gear::Gear;
use crate::loot::{Kind, SUPPORT, Want};
use crate::party::{Next, Party};

/// What was copied.
#[derive(Clone, Copy, Debug)]
pub enum Thing<'a> {
    Gear(&'a Gear),
    /// The name of a rune, an uncut gem or something else in a stack.
    Stack(&'a str),
    /// The name of a gem that is cut already.
    Gem(&'a str),
}

/// A member who can use it.
#[derive(Clone, Debug, PartialEq)]
pub struct Needed {
    /// Their place in the party's list of the others.
    pub place: usize,
    pub colour: u8,
    how: How,
}
#[derive(Clone, Debug, PartialEq)]
enum How {
    This,
    /// It was not identified, and can be one of these.
    CanBe(String),
    /// Some unique on this base, but their app did not say which.
    SomeUnique(String),
    /// Whether it has modifiers that nobody can judge here.
    Base(bool),
    Support,
    NextGem,
}
impl Needed {
    pub fn says(&self, who: &str) -> String {
        match &self.how {
            How::This => format!("{who}'s build needs this"),
            How::CanBe(names) => format!("This can be {names}, which {who}'s build needs"),
            How::SomeUnique(base) => format!("{who}'s build needs a unique {base}, perhaps another one"),
            How::Base(true) => format!("{who}'s build uses this base. The app cannot say if the modifiers suit it"),
            How::Base(false) => format!("{who}'s build uses this base"),
            How::Support => format!("{who}'s build needs an uncut support gem, perhaps of a higher level"),
            How::NextGem => format!("{who}'s next step is to get this gem"),
        }
    }
}

/// Who needs it, in the order of the party's list. Nobody who is muted.
pub fn needed(p: &Party, t: Thing) -> Vec<Needed> {
    let others = p.members().iter().enumerate().filter(|(_, m)| !m.muted);
    others
        .filter_map(|(place, m)| {
            let said = m.said.as_ref()?;
            let how = match t {
                Thing::Gear(g) => said.needs.iter().find_map(|w| gear(w, g)),
                Thing::Stack(name) => said.needs.iter().find_map(|w| stack(w, name)),
                Thing::Gem(name) => matches!(&said.next, Some(Next::Gem(n)) if n == name).then_some(How::NextGem),
            }?;
            Some(Needed { place, colour: said.colour, how })
        })
        .collect()
}

fn gear(w: &Want, g: &Gear) -> Option<How> {
    if !w.names().contains(&g.base.as_str()) {
        return None;
    }
    match w.kind {
        Kind::Unique if !g.unique => None,
        Kind::Unique if w.uniques().is_empty() => Some(How::SomeUnique(g.base.clone())),
        Kind::Unique if g.unidentified => Some(How::CanBe(w.uniques().join(" or "))),
        Kind::Unique => w.uniques().contains(&g.name.as_str()).then_some(How::This),
        Kind::Base => (!g.unique).then_some(How::Base(g.unidentified || g.own_mods(&g.given()).next().is_some())),
        Kind::Gem | Kind::Rune => None,
    }
}
fn stack(w: &Want, name: &str) -> Option<How> {
    match w.kind {
        Kind::Rune => w.names().contains(&name).then_some(How::This),
        Kind::Gem => {
            // Such as "Uncut Skill Gem (Level 19)".
            let level = name.strip_prefix(w.names()[0])?.strip_prefix(" (Level ")?.strip_suffix(')')?.parse::<u8>().ok()?;
            match w.gem_level() {
                Some(least) => (level >= least).then_some(How::This),
                None => (w.names() == [SUPPORT]).then_some(How::Support),
            }
        }
        Kind::Unique | Kind::Base => None,
    }
}
