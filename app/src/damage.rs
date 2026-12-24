//! Asks Path of Building's calculation what a copied item changes.
//!
//! It runs in a second process, which is this same program started with `--engine`. Nothing of it exists before the
//! first question, and it goes away again once nobody has asked for a while.

use crate::state::{Msg, Post};
use crate::update::version;
use autobuild_core::damage::{Effect, effects, effects_of_round, matches, saved};
use autobuild_core::pob::{Origin, to_xml};
use autobuild_core::rotation::{self, Plan, Round, Setting, Uses};
use engine::{Answer, Ask};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{env, fs, thread};

/// How this program is started to be the engine.
pub const FLAG: &str = "--engine";
/// Windows' own number for it, `BELOW_NORMAL_PRIORITY_CLASS`.
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY: u32 = 0x4000;
/// How long it stays after the last question.
const IDLE: Duration = Duration::from_secs(600);
/// Loading takes about 4 seconds and an item well under one. A build made to take forever ends here.
const LOADING: Duration = Duration::from_secs(60);
const TRYING: Duration = Duration::from_secs(15);
/// The longest answer to read, in bytes. They are under a thousand.
const LONGEST: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Damage {
    Working,
    /// What changes, and what was counted for it.
    Known(Vec<Effect>, Box<Counted>),
    /// Why there is nothing to show.
    Unknown(String),
}

/// How the build is played, and what each of its skills does.
#[derive(Clone, Debug, PartialEq)]
pub struct Counted {
    pub plan: Plan,
    pub round: Round,
}

/// A character, and what it wears that is newer than its save.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    pub origin: Origin,
    pub at: String,
    pub worn: BTreeMap<String, String>,
}
pub struct Question {
    pub id: u64,
    pub who: Who,
    pub slot: String,
    pub item: String,
    pub plan: Plan,
}

/// Runs the engine if this program was started for that.
pub fn is_engine() -> bool {
    let mut args = env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        return false;
    }
    // After an update the file on disk can be newer than the app that starts it. They may not understand each other.
    if args.next().as_deref() == Some(version()) {
        engine::serve(engine::LIMIT);
    }
    true
}

/// The way to the engine. Making one starts nothing.
#[derive(Default)]
pub struct Asker(Option<Sender<Question>>);
impl Asker {
    pub fn ask(&mut self, q: Question, exe: Option<PathBuf>, post: &Post) {
        let tx = self.0.get_or_insert_with(|| {
            let (tx, rx) = channel();
            let post = post.clone();
            thread::spawn(move || work(rx, exe, post));
            tx
        });
        let _ = tx.send(q);
    }
}

fn work(questions: Receiver<Question>, exe: Option<PathBuf>, post: Post) {
    let mut engine: Option<Running> = None;
    // A character that could not be loaded. Trying it again for every item would only keep the processor busy.
    let mut bad: Option<(Who, String)> = None;
    loop {
        let next = if engine.is_some() { questions.recv_timeout(IDLE) } else { questions.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        let q = match next {
            // Only the newest item matters by now.
            Ok(q) => questions.try_iter().last().unwrap_or(q),
            Err(RecvTimeoutError::Timeout) => {
                engine = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let id = q.id;
        if let Some((_, why)) = bad.as_ref().filter(|b| b.0 == q.who) {
            post.send(Msg::Damage(id, Damage::Unknown(why.clone())));
            continue;
        }
        let who = q.who.clone();
        let answer = answer(&mut engine, q, exe.as_ref()).unwrap_or_else(|why| {
            // Whatever went wrong, the next question starts clean.
            if engine.take().is_some_and(|e| e.who.is_none()) {
                bad = Some((who, why.clone()));
            }
            Damage::Unknown(why)
        });
        post.send(Msg::Damage(id, answer));
    }
}

fn answer(engine: &mut Option<Running>, q: Question, exe: Option<&PathBuf>) -> Result<Damage, String> {
    let e = match engine {
        Some(e) => e,
        None => engine.insert(Running::start(exe)?),
    };
    if e.who.as_ref() != Some(&q.who) {
        (e.who, e.playing) = (None, None);
        let xml = match &q.who.origin {
            Origin::File(f) => fs::read_to_string(f).map_err(|_| "Your Path of Building save could not be opened.")?,
            Origin::Code(c) => to_xml(c)?,
        };
        let before = saved(&xml)?;
        let Answer::Opened { totals } = e.ask(&Ask::Open { xml, worn: q.who.worn.clone() }, LOADING)? else { return Err(odd()) };
        e.right = matches(&before, &totals);
        e.who = Some(q.who);
    }
    if !e.right {
        return Ok(Damage::Unknown("No damage shown: this app gets other numbers than your save, so they could be wrong. Update Path of Building, then open your character there and save it again.".into()));
    }
    if e.playing.as_ref().is_none_or(|p| p.0 != q.plan) {
        e.playing = None;
        let conditions = q.plan.conditions.iter().map(|(k, v)| {
            let v = match *v {
                Setting::On(on) => engine::Setting::On(on),
                Setting::Count(n) => engine::Setting::Count(n),
            };
            (k.clone(), v)
        });
        let ask = Ask::Play { skills: q.plan.skills.iter().map(|s| s.0.clone()).collect(), flasks: q.plan.flasks, charms: q.plan.charms, conditions: conditions.collect() };
        let Answer::Playing { uses } = e.ask(&ask, LOADING)? else { return Err(odd()) };
        e.playing = Some((q.plan.clone(), uses));
    }
    let base = e.playing.as_ref().map(|p| p.1.clone()).unwrap_or_default();
    // These can also change what other slots hold, such as charms and the other hand.
    let equip = q.slot == "Belt" || q.slot.starts_with("Weapon");
    match e.ask(&Ask::Try { slot: q.slot, item: q.item, equip }, TRYING)? {
        Answer::Tried { skill, before, after, uses } => {
            let round = rotation::round(&q.plan, &base, &uses);
            let all = if round.before > 0.0 { effects_of_round(&q.plan, &round, &before, &after) } else { effects(&skill, &before, &after) };
            Ok(Damage::Known(all, Box::new(Counted { plan: q.plan, round })))
        }
        _ => Err(odd()),
    }
}
fn odd() -> String {
    "The damage calculation gave no answer.".into()
}

/// The engine's process. Dropping this ends it.
struct Running {
    child: Child,
    to: ChildStdin,
    from: Receiver<String>,
    /// The character it has loaded, and whether its numbers are the same as in the save.
    who: Option<Who>,
    right: bool,
    /// How it is played now, and what each skill does without a new item.
    playing: Option<(Plan, Uses)>,
}
impl Running {
    fn start(exe: Option<&PathBuf>) -> Result<Self, String> {
        let failed = |e: String| format!("The damage calculation could not start: {e}");
        let mut c = Command::new(exe.ok_or_else(|| failed("the app cannot find its own file".into()))?);
        c.args([FLAG, version()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).env_clear();
        #[cfg(windows)]
        c.envs(env::var_os("SystemRoot").map(|r| ("SystemRoot", r))); // Windows itself needs this one
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, BELOW_NORMAL_PRIORITY); // the game goes first
        let mut child = c.spawn().map_err(|e| failed(e.to_string()))?;
        let (Some(to), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return Err(failed("no connection".into())) };
        let (tx, from) = channel();
        thread::spawn(move || {
            let mut out = BufReader::new(out);
            loop {
                let mut line = String::new();
                let read = (&mut out).take(LONGEST).read_line(&mut line);
                if read.is_err() || !line.ends_with('\n') || tx.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(Running { child, to, from, who: None, right: false, playing: None })
    }
    fn ask(&mut self, ask: &Ask, within: Duration) -> Result<Answer, String> {
        let mut line = serde_json::to_vec(ask).map_err(|e| e.to_string())?;
        line.push(b'\n');
        let sent = self.to.write_all(&line).and_then(|_| self.to.flush());
        let got = sent.map_err(|_| RecvTimeoutError::Disconnected).and_then(|_| self.from.recv_timeout(within));
        match got {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(Answer::Failed(why)) => Err(explain(&why)),
                Ok(a) => Ok(a),
                Err(_) => Err(odd()),
            },
            Err(RecvTimeoutError::Timeout) => Err("The damage calculation took too long, so it was stopped.".into()),
            Err(RecvTimeoutError::Disconnected) => Err("The damage calculation stopped. If the app was just updated, restart it.".into()),
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The engine's own messages are for programmers, except for the few that `bridge.lua` writes.
fn explain(why: &str) -> String {
    let known = [
        ("item is not known", "Path of Building does not know this item yet."),
        ("does not fit there", "This item can't be worn in that slot."),
        ("older passive tree", "Your save uses an older passive tree. Open it in Path of Building, update the tree and save."),
    ];
    known.iter().find(|(k, _)| why.contains(k)).map_or_else(|| "Path of Building's calculation could not read this build or item.".into(), |(_, t)| (*t).into())
}
