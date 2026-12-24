//! Works out what each change to the character does, one after the other, in a process of its own that ends with the last one.

use super::{LOADING, Running, TRYING, odd, play, read};
use crate::state::{Msg, Post};
use autobuild_core::damage::{Totals, matches, saved};
use autobuild_core::data::GameData;
use autobuild_core::improve::{Change, Found, Gap, Idea, Subject};
use autobuild_core::pob::{Origin, to_xml};
use autobuild_core::rotation::{Plan, Uses};
use engine::{Answer, Ask};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

/// How often it looks whether it should stop.
const LOOK: Duration = Duration::from_millis(100);
/// An item that changes nothing about the totals from before it, which is all this is for.
const ANYTHING: &str = "Rarity: NORMAL\nRuby Ring\n";

/// What arrives while it works.
pub enum News {
    /// What is wrong without working anything out, how many changes there are to try, and what cannot be worked out.
    Start(Vec<Gap>, usize, Vec<String>),
    /// Something that does not count.
    Note(String),
    /// What one change does, or why that is not known.
    Tried(Box<Result<Found, String>>),
    /// It is over, with the reason when it could not go on.
    End(Option<String>),
}

pub struct Job {
    pub id: u64,
    pub subject: Subject,
    pub origin: Origin,
    /// Items that are newer than the save, as copied from the game.
    pub worn: BTreeMap<String, String>,
    pub plan: Plan,
    pub stop: Arc<AtomicBool>,
}

/// Does all of it. Nothing more is sent once it was told to stop.
pub fn work(job: Job, exe: Option<PathBuf>, post: &Post) {
    let send = |n| {
        if !job.stop.load(Ordering::Relaxed) {
            post.send(Msg::Improve(job.id, n));
        }
    };
    let end = all(&job, exe, &send).err();
    send(News::End(end));
}

/// The character's totals and what each skill of the rotation does.
type Numbers = (Totals, Uses);

fn all(job: &Job, exe: Option<PathBuf>, send: &impl Fn(News)) -> Result<(), String> {
    let xml = match &job.origin {
        Origin::File(f) => fs::read_to_string(f).map_err(|_| "Your Path of Building save could not be opened.")?,
        Origin::Code(c) => to_xml(c)?,
    };
    let written = saved(&xml)?;
    let ideas = job.subject.ideas(&xml, GameData::get())?;
    send(News::Start(ideas.gaps, ideas.ideas.len(), ideas.unknown));

    let mut run = Run { job, exe, engine: None, play: Some(play(&job.plan)) };
    let first = run.open(&xml, Some(&written));
    let (skill, base) = match first {
        Err(_) if run.checked() => {
            // The rotation can't be worked out, so only the skill chosen in the save counts.
            (run.engine, run.play) = (None, None);
            let found = run.open(&xml, Some(&written))?;
            send(News::Note("Your whole rotation. Only the skill chosen in your save counts.".into()));
            found
        }
        other => other?,
    };
    if run.play.is_some() {
        job.subject.not_counted(&base.1, &ideas.missing).into_iter().for_each(|l| send(News::Note(l)));
    }
    let mut at_base = true;
    for idea in &ideas.ideas {
        let found = run.one(idea, &xml, &skill, &base, &mut at_base);
        if job.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if found.is_err() {
            // Parts of a build that went wrong can stay behind.
            run.engine = None;
        }
        send(News::Tried(Box::new(found.map_err(|why| format!("{}: {why}", idea.title)))));
    }
    Ok(())
}

struct Run<'a> {
    job: &'a Job,
    exe: Option<PathBuf>,
    engine: Option<Running>,
    /// How the build is played. Nothing when only the skill chosen in the save counts.
    play: Option<Ask>,
}
impl Run<'_> {
    /// Whether the save was loaded with the right numbers, and it was the rotation that went wrong.
    fn checked(&self) -> bool {
        self.engine.as_ref().is_some_and(|e| e.right)
    }
    fn ask(&mut self, ask: &Ask, within: Duration) -> Result<Answer, String> {
        let e = match &mut self.engine {
            Some(e) => e,
            None => self.engine.insert(Running::start(self.exe.as_ref())?),
        };
        e.send(ask)?;
        let until = Instant::now() + within;
        loop {
            if self.job.stop.load(Ordering::Relaxed) {
                self.engine = None;
                return Err("Stopped.".into());
            }
            match e.from.recv_timeout(LOOK) {
                Err(RecvTimeoutError::Timeout) if Instant::now() < until => {}
                got => return read(got),
            }
        }
    }
    /// Loads a save and plays it. `written` are the numbers it has to have.
    fn open(&mut self, xml: &str, written: Option<&Totals>) -> Result<(String, Numbers), String> {
        let Answer::Opened { totals } = self.ask(&Ask::Open { xml: xml.to_owned(), worn: self.job.worn.clone() }, LOADING)? else { return Err(odd()) };
        if let Some(written) = written {
            if !matches(written, &totals) {
                return Err(
                    "This app gets other numbers than your save, so they could be wrong. Update Path of Building, then open your character there and save it again. If that does not help, this app may need an update."
                        .into(),
                );
            }
            self.engine.iter_mut().for_each(|e| e.right = true);
        }
        let mut uses = Uses::new();
        if let Some(play) = self.play.clone() {
            let Answer::Playing { uses: all } = self.ask(&play, LOADING)? else { return Err(odd()) };
            uses = all;
        }
        // The totals with the newer items and the flasks are the ones from before an item.
        let (skill, before, ..) = self.wear("Ring 1", ANYTHING, false)?;
        Ok((skill, (before, uses)))
    }
    fn wear(&mut self, slot: &str, item: &str, equip: bool) -> Result<(String, Totals, Totals, Uses), String> {
        match self.ask(&Ask::Try { slot: slot.into(), item: item.into(), equip }, TRYING)? {
            Answer::Tried { skill, before, after, uses } => Ok((skill, before, after, uses)),
            _ => Err(odd()),
        }
    }
    fn one(&mut self, idea: &Idea, xml: &str, skill: &str, base: &Numbers, at_base: &mut bool) -> Result<Found, String> {
        let (totals, uses) = match &idea.change {
            Change::Wear { slot, item } => {
                if !*at_base || self.engine.is_none() {
                    self.open(xml, None)?;
                    *at_base = true;
                }
                let (_, _, after, uses) = self.wear(slot, item, super::equips(slot))?;
                (after, uses)
            }
            Change::Save(new) => {
                *at_base = false;
                self.open(new, None)?.1
            }
        };
        self.job.subject.judge(idea, skill, (&base.0, &base.1), (&totals, &uses))
    }
}

#[cfg(test)]
#[path = "improve_tests.rs"]
mod tests;
