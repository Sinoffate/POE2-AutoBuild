//! Which friends in the party need what was just copied.

use super::{Now, State, hidden};
use crate::guide::copied::Copied;
use autobuild_core::friend::{Thing, needed};
use autobuild_core::gear::Verdict;

impl State {
    /// A line for each of them, with the number of their colour. It is worked out for each drawing, so that a new need, a muted
    /// member and hidden names count at once.
    pub fn friends(&self) -> Vec<(String, u8)> {
        let Now::In(l) = &self.party.now else { return vec![] };
        // In solo self-found nothing can be handed to anyone.
        if l.leaving || self.settings.modes.solo {
            return vec![];
        }
        let thing = match (&self.items.copied, &self.items.compared) {
            (Some(Copied::Stack(k)), _) => Thing::Stack(&k.name),
            (Some(Copied::Gem(g)), _) => Thing::Gem(&g.name),
            // What the player wears is theirs.
            (None, Some(r)) if r.verdict != Verdict::Wearing => Thing::Gear(&r.gear),
            _ => return vec![],
        };
        let name = |place: usize| if self.tracker.hide_names { hidden(place) } else { l.party.members()[place].said.as_ref().map_or_else(|| hidden(place), |s| s.name.clone()) };
        needed(&l.party, thing).iter().map(|n| (n.says(&name(n.place)), n.colour)).collect()
    }
}
