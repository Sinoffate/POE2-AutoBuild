//! What the passives on the map change, for as long as the character stays the same.

use super::State;
use crate::damage::{Question, Told, What, Who};
use autobuild_core::passive::Pick;
use autobuild_core::rotation::Plan;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Passives {
    /// The character, build and way of playing that the answers are for.
    about: Option<(Who, String, Plan)>,
    known: HashMap<u32, Told>,
    /// The last question, and the passive it is about. Nothing once it is answered.
    pub asked: (u64, Option<u32>),
}
impl Passives {
    /// Keeps an answer, unless the character has changed since, or something else was asked.
    pub fn answered(&mut self, id: u64, told: Told) {
        if id == self.asked.0
            && let Some(node) = self.asked.1.take()
        {
            self.known.insert(node, told);
        }
    }
}

impl State {
    /// What a passive changes. Nothing while that is worked out in another process, which this starts if need be.
    /// Ask once the player stays on a passive, and keep the answer rather than asking at each frame.
    pub fn passive(&mut self, node: u32) -> Option<Told> {
        let Some(who) = self.saved_character() else {
            return Some(Told { title: "To see what this does for you, save your character in Path of Building.".into(), ..Told::default() });
        };
        let about = (who, self.tracker.build().id.clone(), self.plan());
        let p = &mut self.passives;
        if p.about.as_ref() != Some(&about) {
            (p.known, p.asked.1, p.about) = (HashMap::new(), None, Some(about.clone()));
        }
        if let Some(t) = p.known.get(&node) {
            return Some(t.clone());
        }
        if p.asked.1 != Some(node)
            && let Some(n) = self.tracker.data.node(node)
        {
            p.asked = (p.asked.0 + 1, Some(node));
            let what = What::Passive { id: node, kind: n.kind, pick: Pick::new(self.tracker.build(), node) };
            let q = Question { id: p.asked.0, who: about.0, what, plan: about.2 };
            self.items.asker.ask(q, self.items.exe.clone(), &self.post);
        }
        None
    }
}
