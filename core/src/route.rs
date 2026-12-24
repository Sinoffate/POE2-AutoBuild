//! What to do in each campaign zone and where to go next.
//! `data/route/` has one file for each act, written by hand in the order of the route. They have to be checked again after a new patch.
//! The log says which zones a character entered, not what it did there, so that is all this goes by.

use crate::data::act_of;
use serde::Deserialize;
use std::sync::LazyLock;

/// The acts that have a route, in their order.
#[derive(Debug)]
pub struct Route(pub Vec<Act>);

#[derive(Debug, Deserialize)]
pub struct Act {
    pub act: u8,
    /// The game patch it was checked for, such as `1.0`.
    pub patch: String,
    /// The day it was checked, such as `2026-12-24`.
    pub checked: String,
    /// Where its facts are from.
    pub sources: Vec<String>,
    /// In the order of the route.
    pub legs: Vec<Leg>,
}

/// One visit to a zone. A zone that the route comes back to has several.
#[derive(Debug, Deserialize)]
pub struct Leg {
    pub area: String,
    /// The zones that a character has entered before this visit.
    pub after: Vec<String>,
    /// What the route needs here, such as `find the Tree of Souls`. Empty when the zone's reward and boss say it all.
    #[serde(rename = "do")]
    pub task: String,
    /// What comes then, such as `go to The Red Vale`.
    pub go: String,
    pub optional: Vec<String>,
    /// Whether the zone's permanent reward proves that this was done.
    #[serde(default)]
    pub until_reward: bool,
}

static ROUTE: LazyLock<Route> = LazyLock::new(|| {
    let files = [
        include_str!("../data/route/act1.json"),
        include_str!("../data/route/act2.json"),
        include_str!("../data/route/act3.json"),
        include_str!("../data/route/act4.json"),
        include_str!("../data/route/act5.json"),
        include_str!("../data/route/act6.json"),
    ];
    Route(files.iter().map(|f| serde_json::from_str(f).expect("route data")).collect())
});

impl Route {
    pub fn get() -> &'static Route {
        &ROUTE
    }
    pub fn act(&self, act: u8) -> Option<&Act> {
        self.0.iter().find(|a| a.act == act)
    }
    /// The visit that a character is on in a zone, by the zones it has entered. Nothing once it has been in a later act.
    pub fn leg(&self, area: &str, entered: &[String]) -> Option<&Leg> {
        let act = act_of(area)?;
        if entered.iter().filter_map(|z| act_of(z)).any(|a| a > act) {
            return None;
        }
        self.act(act)?.legs.iter().rfind(|l| l.area == area && l.reached(entered))
    }
}

impl Act {
    /// Whether the route has already gone past a zone, even when the character left it out.
    pub fn past(&self, area: &str, entered: &[String]) -> bool {
        let furthest = self.legs.iter().rposition(|l| entered.contains(&l.area) && l.reached(entered));
        self.legs.iter().position(|l| l.area == area) < furthest
    }
}

impl Leg {
    fn reached(&self, entered: &[String]) -> bool {
        self.after.iter().all(|z| entered.contains(z))
    }
    /// How it is remembered when it is ticked by hand.
    pub fn key(&self) -> String {
        format!("w:{}/{}", self.area, self.after.join("+"))
    }
}

/// The same text with a capital letter in front.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}
