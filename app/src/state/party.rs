//! The party that the player is in, and what the buttons of its page do. `core/src/party.rs` holds what the members say.
//!
//! Nothing in here connects to a server yet. What needs one says so, and the rest already works.

use super::State;
use autobuild_core::party::{Key, Party};
use autobuild_core::{loot, tracker::Tracker};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Someone who has the party code and waits for the owner.
pub struct Request {
    pub key: Key,
    pub name: String,
    /// Twelve digits that the owner's app and theirs both show.
    pub digits: String,
}
pub struct Linked {
    pub party: Party,
    /// The player's own colour.
    pub colour: u8,
    /// Whether the player started the party, or was given it.
    pub owner: bool,
    pub paused: bool,
    /// Only the owner has any.
    pub requests: Vec<Request>,
    /// The code to ask with, which only the owner has.
    pub code: Option<String>,
}
#[derive(Default)]
pub enum Now {
    #[default]
    None,
    /// A code was pasted. Nothing connects before the player has seen where to.
    Invited {
        address: String,
        /// The address is inside the player's own network.
        near: bool,
    },
    Asking {
        digits: String,
    },
    In(Box<Linked>),
}
#[derive(Default)]
pub struct Linkup {
    pub now: Now,
    /// How the last click went: text, and whether it is a problem.
    pub said: (String, bool),
}
/// What a click on the page asks for.
#[expect(dead_code, reason = "the connection to a server reads the rest")]
pub enum Act {
    Code(String),
    Join { name: String, colour: u8 },
    Start { name: String, colour: u8, address: String, key: String },
    TakeBack,
    Copy,
    NewCode,
    Pause(bool),
    Leave,
    HandOver(Key),
    End,
    LetIn(Key),
    Refuse(Key),
    Remove(Key),
    Mute(Key, bool),
    Mark(bool),
    Filter,
}

impl State {
    pub fn party_act(&mut self, a: Act) {
        self.party.said = Default::default();
        match a {
            Act::Mark(on) => {
                self.settings.no_party_marks = !on;
                return self.touch();
            }
            Act::Filter => return self.save_filter(),
            _ => {}
        }
        let done = match (a, &mut self.party.now) {
            (Act::Mute(who, on), Now::In(l)) => {
                l.party.mute(who, on);
                true
            }
            (Act::Pause(on), Now::In(l)) => {
                l.paused = on;
                true
            }
            (Act::Refuse(who), Now::In(l)) => {
                l.requests.retain(|r| r.key != who);
                true
            }
            (Act::Copy, Now::In(l)) => match &l.code {
                Some(c) => {
                    self.post.ctx.copy_text(c.clone());
                    self.party.said = ("The code is copied. Send it only to people you trust. They can ask to join for 24 hours.".into(), false);
                    true
                }
                None => false,
            },
            (Act::TakeBack | Act::Leave | Act::End, now) => {
                *now = Now::None;
                true
            }
            _ => false,
        };
        if !done {
            self.party.said = ("This version of the app cannot connect to a party yet.".into(), true);
        }
    }
    /// Whose needs the loot filter marks.
    pub(super) fn marked(&self) -> Vec<loot::Member> {
        match &self.party.now {
            Now::In(l) if !self.settings.no_party_marks => {
                let mut all = l.party.for_filter();
                if self.tracker.hide_names {
                    let place = |name: &str| l.party.members().iter().position(|m| m.said.as_ref().is_some_and(|s| s.name == name));
                    all.iter_mut().for_each(|m| m.name = place(&m.name).map_or("Member".into(), hidden));
                }
                all
            }
            _ => vec![],
        }
    }
}
/// What a member is called while names are hidden, by their place in the list.
pub fn hidden(place: usize) -> String {
    format!("Member {}", place + 1)
}
/// A number that tells what was marked for the party, so that no name or need of a member gets into the app's own file.
/// Zero when nothing was. Names are not in it, because the filter has them only in comments.
pub(super) fn sum(marked: &[loot::Member]) -> u64 {
    let mut h = DefaultHasher::new();
    for m in marked.iter().filter(|m| !m.wants.is_empty()) {
        m.colour.hash(&mut h);
        m.wants.iter().for_each(|w| (w.names(), w.gem_level()).hash(&mut h));
    }
    if marked.iter().all(|m| m.wants.is_empty()) { 0 } else { h.finish().max(1) }
}

/// A made-up party, to see and test the page without a server. Never in a release.
#[cfg(any(test, debug_assertions))]
pub fn made_up(what: &str) -> Now {
    use autobuild_core::log::Event;
    let digits = |d: &str| d.to_owned();
    match what {
        "invited" => return Now::Invited { address: "192.168.1.20:7777".into(), near: true },
        "asking" => return Now::Asking { digits: digits("402917735806") },
        "member" | "owner" => {}
        _ => return Now::None,
    }
    let now = crate::time::now() as u64 * 1000;
    let mut party = Party::new("Kess", 0).expect("it is a name");
    let who = |n: u8| -> Key { [n; 32] };
    party.list(&[1, 2, 3, 4, 5].map(who));
    let others = [("Brannoc", 1, 42, "G3_town", "Shadow", 0), ("Ilse the Unready of Kin", 2, 12, "G1_4", "Ranger", 40), ("Tam", 3, 67, "G4_town", "Witch", 60 * 26), ("Odd", 4, 30, "G2_town", "Monk", 0)];
    for (i, (name, colour, level, area, class, minutes)) in others.into_iter().enumerate() {
        let (mut t, key, at) = (Tracker::new(Default::default()), who(i as u8 + 1), now - minutes * 60_000);
        t.live = true;
        t.feed(vec![Event::Level { at: "2026/12/20 10:00:00".into(), name: "x".into(), class: class.into(), level }, Event::Area { at: "2026/12/20 10:01:00".into(), level, id: area.into() }]);
        let said = Party::new(name, colour).and_then(|mut p| p.tell(&t, at)).expect("there is something to say");
        party.receive(key, &said, at, now).expect("this app wrote it");
    }
    party.mute(who(4), true);
    let owner = what == "owner";
    let requests = if owner { vec![Request { key: who(9), name: "Marla".into(), digits: digits("118204667093") }] } else { vec![] };
    Now::In(Box::new(Linked { party, colour: 0, owner, paused: false, requests, code: owner.then(|| "made-up code".into()) }))
}
