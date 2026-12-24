//! What to improve next: starts the work when the player asks, keeps what was found so far, and stops it.

use super::State;
use crate::damage::Damage;
use crate::damage::improve::{Job, News, work};
use crate::time::minutes_since;
use autobuild_core::gear::ago;
use autobuild_core::improve::{Found, Gap, Subject, insert};
use autobuild_core::pob::Import;
use autobuild_core::rotation::Plan;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Going {
    #[default]
    No,
    Yes,
    /// The player stopped it.
    Stopped,
    Done,
}

/// The character, its save and how it is played. The answers are only about this one.
#[derive(Clone, Debug, PartialEq)]
struct About {
    character: String,
    build: String,
    sets: [usize; 2],
    saved: String,
    worn: BTreeMap<String, String>,
    plan: Plan,
}

#[derive(Default)]
pub struct Improve {
    pub going: Going,
    pub gaps: Vec<Gap>,
    /// The one that helps most first.
    pub found: Vec<Found>,
    pub unknown: Vec<String>,
    /// How many changes there are to try, and how many of them are done.
    pub all: usize,
    pub tried: usize,
    /// Why it could not go on.
    pub wrong: Option<String>,
    about: Option<About>,
    id: u64,
    stop: Arc<AtomicBool>,
}
impl Improve {
    pub(super) fn hear(&mut self, id: u64, n: News) {
        if id != self.id || self.going != Going::Yes {
            return;
        }
        match n {
            News::Start(gaps, all, unknown) => (self.gaps, self.all, self.unknown) = (gaps, all, unknown),
            News::Note(line) => self.unknown.push(line),
            News::Tried(one) => {
                self.tried += 1;
                match *one {
                    Ok(f) => insert(&mut self.found, f),
                    Err(why) => self.unknown.push(why),
                }
            }
            News::End(wrong) => (self.going, self.wrong) = (Going::Done, wrong),
        }
    }
    /// Ends the work and the engine's process. What was found so far stays.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.going == Going::Yes {
            self.going = Going::Stopped;
        }
    }
}

impl State {
    fn import(&self) -> Option<&Import> {
        self.tracker.save().filter(|i| i.origin.is_some())
    }
    fn about(&self) -> Option<About> {
        let i = self.import()?;
        let b = self.tracker.build();
        let worn = self.items.worn.newer(self.character(), Some((&i.at, &i.gear)));
        Some(About { character: self.character().into(), build: b.id.clone(), sets: self.tracker.using(), saved: i.at.clone(), worn, plan: self.plan() })
    }
    /// Why there is nothing to measure against, or nothing when there is.
    pub fn cannot_improve(&self) -> Option<&'static str> {
        if self.import().is_none() {
            if self.tracker.unclear().any(|u| u.1.iter().any(|n| n == self.character())) {
                return Some("The app does not know which character your save is of. Say so on the Characters page first.");
            }
            return Some("This needs your character. Save it in Path of Building and the app finds it by itself, or paste its export code here.");
        }
        let t = &self.tracker;
        let fits = t.me.as_ref().is_some_and(|m| t.build().fits_class(&m.class, t.data));
        (!fits).then_some("The build you follow is for another class. Pick the one for this character first.")
    }
    /// How old the save is, and what the character gained since.
    pub fn save_age(&self) -> Option<(String, bool)> {
        let i = self.import()?;
        let age = minutes_since(&i.at).map_or_else(|| i.at.clone(), ago);
        let level = self.tracker.me.as_ref().map_or(i.level, |m| m.level);
        let text = format!("Measured against your character as saved in Path of Building at level {}, {age}.", i.level);
        Some(if level > i.level { (format!("{text} You are level {level} now, so save it again first."), true) } else { (text, false) })
    }
    /// Starts over from the first change.
    pub fn improve(&mut self) {
        self.improve.stop();
        let Some((about, origin)) = self.about().zip(self.import().and_then(|i| i.origin.clone())).filter(|_| self.cannot_improve().is_none()) else { return };
        let worn = self.wears().into_iter().map(|(k, g)| (k.to_owned(), g.clone())).collect();
        let Some(subject) = Subject::new(&self.tracker, worn, about.plan.clone()) else { return };
        // The process that compares items holds up to half a gigabyte. The next copied item starts it again.
        if self.items.damage != Some(Damage::Working) {
            self.items.asker = Default::default();
        }
        let (id, stop) = (self.improve.id + 1, Arc::new(AtomicBool::new(false)));
        let job = Job { id, subject, origin, worn: about.worn.clone(), plan: about.plan.clone(), stop: stop.clone() };
        self.improve = Improve { going: Going::Yes, about: Some(about), id, stop, ..Default::default() };
        let (exe, post) = (self.items.exe.clone(), self.post.clone());
        thread::spawn(move || work(job, exe, &post));
    }
    /// Drops the answers when they are about another character, save or build than now.
    pub fn check_improve(&mut self) {
        if self.improve.about.is_some() && self.improve.about != self.about() {
            self.improve.stop();
            self.improve = Improve { id: self.improve.id, ..Default::default() };
        }
    }
}
