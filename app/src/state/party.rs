//! The party that the player is in, and what the buttons of its page do. `core/src/party.rs` holds what the members say, and
//! `party/link` has the connection, in a thread of its own. This is what lies between them, with the party's file.
//!
//! Without a party there is no thread, no connection and no file.

use super::host::{self, Closing, Hosted, Hosting};
use super::router::Heard;
use super::{GUIDE, Msg, Post, State};
use autobuild_core::party::{self, Key, Party, Refused};
use autobuild_core::{loot, store};
use party_link::{Address, Checks, Code, Home, Link, Moved, Refusal, Secret, Status, Stop, Trouble, Version, View, Wrong, is_own_network, to_hex};
use poe2_autobuild_party::host::{Host, Problem};
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Holds the keys, so it is never in a backup or a report.
const FILE: &str = "party.json";
/// The shortest time between two looks at what to tell the others, and the longest, as a sign that the player is there.
/// A little more than the pause between two states, which goes by the computer's clock. A look that came too early for it would
/// tell nothing until the next sign.
const LOOK: Duration = Duration::from_millis(party::PAUSE + 100);
const TICK: Duration = Duration::from_secs(61);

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
    /// The player left, and the server does not know it yet.
    pub leaving: bool,
    /// Only the owner has any.
    pub requests: Vec<Request>,
    /// The code to ask with, which only the owner has.
    pub code: Option<String>,
    /// The code for members alone, who have to follow the server.
    way: Option<String>,
    /// The server is somewhere else now, says a code that the player pasted. Nothing connects there before a click.
    pub moves: Option<Place>,
    /// What to know about single members.
    pub notes: Vec<Note>,
    /// What to do about a server that is older than this app. For the owner.
    pub old_server: Option<String>,
}
/// Where a party's server is.
pub struct Place {
    pub address: String,
    /// It is inside the player's own network.
    pub near: bool,
}
#[derive(Default)]
pub enum Now {
    #[default]
    None,
    /// A code was pasted. Nothing connects before the player has seen where to.
    Invited(Place),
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
    /// How the connection is, when there is something to say, and whether it is a problem.
    pub line: (String, bool),
    /// The player can have it tried again now.
    pub again: bool,
    /// The connection knows the newest list, so the owner can change it.
    ready: bool,
    /// The app has shown itself to the server and the server to it.
    pub(super) online: bool,
    can_hand_over: bool,
    file: PathBuf,
    /// The file is there and could not be read, so there is no new party until it can.
    pub(super) unread: bool,
    link: Option<Link>,
    /// The player hosts the party.
    pub host: Option<Box<Hosted>>,
    /// The server of a party that has just ended.
    closing: Option<Closing>,
    /// The port was taken when the player wanted to host, so the page asks for another one.
    pub ask_port: bool,
    /// Which party this is and where, to compare a code with.
    home: Option<Home>,
    /// Counts the connections, so that an older one is no longer listened to.
    run: u64,
    code: Option<Code>,
    /// The player's own side while they wait to be let in.
    waiting: Option<Party>,
    /// Copy the code as soon as there is one.
    copy: bool,
    /// The states that were taken in already, so that they are not read again for each change.
    seen: Vec<party_link::Member>,
    /// Members whose last state could not be used.
    refused: Vec<(Key, Refused)>,
    /// The party as it is saved, and what the player chose as its host. The connection's thread writes the file.
    kept: Kept,
    /// Since when nobody looked at what to tell the others, and whether something may have changed.
    looked: Option<Instant>,
    changed: bool,
}
type Kept = Arc<Mutex<Keep>>;
#[derive(Clone, Default)]
struct Keep {
    party: Option<party::Saved>,
    host: Option<Hosting>,
}

#[derive(Serialize, Deserialize)]
struct Disk<L> {
    party: Option<party::Saved>,
    #[serde(default)]
    host: Option<Hosting>,
    link: L,
}

/// How friends get to the computer of a host.
pub enum Reach {
    /// The address in the home network.
    Home,
    /// The router is asked to let them in, with a click.
    Router,
    Typed(String),
}

/// What a click on the page asks for.
pub enum Act {
    Code(String),
    Join {
        name: String,
        colour: u8,
    },
    Start {
        name: String,
        colour: u8,
        address: String,
        key: String,
    },
    /// Host a new party on this computer.
    Host {
        name: String,
        colour: u8,
        port: u16,
    },
    /// Stop hosting for now, go on with it, or try once more.
    Hosting(bool),
    Port(u16),
    /// What friends connect to.
    Reach(Reach),
    /// Whether the app asks the same router by itself from now on.
    SameRouter(bool),
    /// Follow the server to where the pasted code says, or not.
    Move(bool),
    TakeBack,
    Copy,
    NewCode,
    Pause(bool),
    /// Try to connect now.
    Again,
    Leave,
    /// Leave without waiting for the server.
    Forget,
    HandOver(Key),
    End,
    LetIn(Key),
    Refuse(Key),
    Remove(Key),
    Mute(Key, bool),
    Mark(bool),
    Filter,
}

/// This app, as its connection sees it.
struct Page {
    file: PathBuf,
    kept: Kept,
    post: Post,
    run: u64,
}
impl Checks for Page {
    fn name(&self, name: &str) -> bool {
        party::is_name(name)
    }
    fn state(&self, content: &[u8]) -> bool {
        // One from another version is worth a note.
        !matches!(party::read(content), Err(Refused::Damaged | Refused::Stranger))
    }
}
impl party_link::App for Page {
    fn save(&mut self, link: &party_link::Saved) -> bool {
        let Keep { party, host } = self.kept.lock().unwrap_or_else(PoisonError::into_inner).clone();
        store::save_secret(&self.file, &Disk { party, host, link }).is_ok()
    }
    fn show(&mut self, view: View) {
        self.post.send(Msg::Party(self.run, Box::new(view)));
    }
}

fn millis() -> u64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as u64)
}
fn version() -> Version {
    let mut parts = env!("CARGO_PKG_VERSION").split('.').map(|p| p.parse().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    Version(next(), next(), next())
}

impl Linkup {
    /// Goes on with the party that the player is in, if there is one.
    pub(super) fn open(dir: &Path, post: &Post) -> Self {
        Self::go_on(dir.join(FILE), 0, post)
    }
    fn go_on(file: PathBuf, run: u64, post: &Post) -> Self {
        let mut it = Linkup { file, run, ..Default::default() };
        let Ok((disk, damaged)) = store::load_sure::<Disk<party_link::Saved>>(&it.file) else {
            // The party is still in there, so it is neither deleted nor written over.
            it.unread = true;
            it.line = (UNREAD.into(), true);
            it.again = true;
            return it;
        };
        let damaged = damaged || disk.is_some();
        let party = disk.and_then(|d| Some((d.party.and_then(Party::open)?, d.host, d.link)));
        let dir = it.file.parent().unwrap_or(Path::new("")).to_owned();
        if party.as_ref().is_none_or(|(_, host, _)| host.is_none()) {
            host::clean(&dir);
        }
        match party {
            Some((party, host, saved)) => {
                it.host = host.map(|set| Box::new(Hosted::new(set, &dir)));
                it.start(party, saved, post);
                it.look();
                if let Some(h) = it.host.as_mut().filter(|h| h.set.on) {
                    h.start(None, post);
                }
            }
            None if damaged => {
                // It was read and makes no sense, and nothing else in the app depends on it.
                let _ = store::remove(&it.file);
                it.said = ("The app could not read what it had saved about your party. To come back, ask for a new party code.".into(), true);
            }
            None => {}
        }
        it
    }
    fn start(&mut self, party: Party, saved: party_link::Saved, post: &Post) {
        self.cut();
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = Keep { party: Some(party.save()), host: self.host.as_ref().map(|h| h.set.clone()) };
        self.waiting = Some(party);
        let page = Page { file: self.file.clone(), kept: self.kept.clone(), post: post.clone(), run: self.run };
        match Link::new(saved, version(), page) {
            Ok(link) => self.link = Some(link),
            Err(_) => self.said = ("The app could not start connecting. Restart it to try again.".into(), true),
        }
    }
    /// The player is in a party, and the app does not know yet who else is.
    pub(super) fn is_opening(&self) -> bool {
        self.link.is_some() && matches!(self.now, Now::None)
    }
    /// Ends the connection, and the server if the player hosts. The party stays in its file.
    pub fn end(&mut self) {
        self.cut();
        self.host = None;
        self.closing.take().into_iter().for_each(Closing::finish);
    }
    fn cut(&mut self) {
        self.link = None;
        (self.home, self.online) = (None, false);
        self.run += 1;
        (self.now, self.waiting, self.code, self.copy, self.ready, self.again, self.changed) = (Now::None, None, None, false, false, false, false);
        (self.line, self.looked) = (Default::default(), None);
        self.seen.clear();
        self.refused.clear();
        self.kept = Kept::default();
    }
    /// The player is in no party any more, and its keys are of no use.
    fn forget(&mut self, why: &str) {
        self.cut();
        if let Some(h) = self.host.take() {
            self.closing = h.over();
        }
        self.said = match store::remove(&self.file) {
            Ok(()) => (why.into(), false),
            Err(e) => (format!("{why} But the file with its keys, {FILE}, could not be deleted: {e}"), true),
        };
    }
    fn keep(&self, party: &Party) {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).party = Some(party.save());
    }
    /// Has what the player chose as the host saved.
    fn keep_host(&self) {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).host = self.host.as_ref().map(|h| h.set.clone());
        if let Some(link) = &self.link {
            link.save();
        }
    }
    /// Puts the address of today into the party code.
    fn look(&mut self) {
        let Some(h) = &mut self.host else { return };
        h.set.look();
        self.give();
    }
    /// What the party code says from now on.
    fn give(&self) {
        if let (Some(h), Some(link)) = (&self.host, &self.link) {
            link.give(h.set.given.0.clone(), h.set.given.1);
        }
        self.keep_host();
    }
    /// Whether the router can lead friends here. The connection of this app has proved that its own server has the port.
    pub fn can_ask_router(&self) -> bool {
        self.online && self.host.as_ref().is_some_and(|h| h.runs())
    }
    /// The router must not lead to a port that the server no longer has. Once the server has it, the app asks again by itself, if the
    /// player wants that.
    pub(super) fn watch(&mut self, post: &Post) {
        let ready = self.can_ask_router();
        match &mut self.host {
            Some(h) if !h.runs() => h.shut_router(),
            Some(h) if ready => h.ask_again(post),
            _ => {}
        }
    }
    pub(super) fn router(&mut self, id: u64, heard: Heard) {
        if self.host.as_mut().is_some_and(|h| h.heard(id, heard)) {
            self.give();
        }
    }
    /// Goes on once the server runs, or says why it doesn't.
    pub(super) fn hosted(&mut self, id: u64, went: Result<Host, Problem>, post: &Post) {
        let Some(h) = &mut self.host else {
            std::thread::spawn(move || drop(went));
            return;
        };
        let runs = h.started(id, went);
        if h.starting || !(runs || h.problem.is_some()) {
            return;
        }
        let (at, key) = (h.address(), h.server.as_ref().and_then(|s| Secret::from_hex(&to_hex(&s.start_key))));
        match (h.new.take(), at, key) {
            (Some(party), Some(at), Some(key)) => {
                h.set.given.1 = h.set.port;
                let given = h.set.given.clone();
                match party_link::Saved::start(at, key, millis()) {
                    Some(mut saved) => {
                        saved.give(&given.0, given.1);
                        self.start(party, saved, post);
                    }
                    None => {
                        self.end();
                        self.said = (NO_KEYS.into(), true);
                    }
                }
            }
            (Some(_), ..) => {
                // There is no party yet, so the page is where it was before the click.
                (self.said, self.ask_port) = h.problem.take().map_or_else(Default::default, |(text, port)| ((text, true), port));
                self.host = None;
            }
            (None, Some(at), _) => {
                if let Some(link) = &self.link {
                    link.reach_at(at);
                }
                self.look();
            }
            (None, ..) => {}
        }
    }
    /// How the connection is, whether that is a problem, and whether it can be tried again. While the player's own server does not
    /// run, there is something else to say.
    pub fn how(&self) -> (&str, bool, bool) {
        match &self.host {
            Some(h) if h.starting => ("Starting the party's server…", false, false),
            Some(h) if !h.set.on || h.trouble().is_some() => ("", false, false),
            _ => (&self.line.0, self.line.1, self.again),
        }
    }

    /// Takes over what the connection says.
    pub(super) fn show(&mut self, run: u64, v: View, post: &Post) {
        if run != self.run || self.link.is_none() {
            return;
        }
        if let Status::Stopped(why) = v.status
            && let Some(says) = over(why)
        {
            return self.forget(says);
        }
        self.line = line(v.status);
        if v.leaving {
            self.line = (format!("You are leaving. The party's server still has to hear about it. {}", self.line.0), self.line.1);
        }
        self.again = matches!(v.status, Status::Offline { .. } | Status::Stopped(Stop::Refused(_) | Stop::OldServer | Stop::OldApp));
        (self.ready, self.can_hand_over, self.online) = (v.ready, v.can_hand_over, v.status == Status::Online);
        if let Some(home) = &v.home
            && let Some(h) = &mut self.host
            && h.server.as_ref().is_some_and(|s| s.key != home.address.key)
        {
            h.problem = Some(("The files of the party's server are gone, and your friends' apps only trust the old one. End this party and start a new one.".into(), false));
        }
        self.home = v.home;
        // Without them, an empty list is that of a party that this player ended, which the server does not know yet.
        if let Some(digits) = v.digits {
            self.now = Now::Asking { digits: digits.replace(' ', "") };
            return;
        }
        let now = millis();
        let mut l = match (std::mem::take(&mut self.now), self.waiting.take()) {
            (Now::In(l), _) => l,
            (_, Some(party)) => Box::new(Linked { colour: party.colour(), party, owner: false, paused: false, leaving: false, requests: vec![], code: None, way: None, moves: None, notes: vec![], old_server: None }),
            _ => return,
        };
        let owner = v.members.first().is_some_and(|m| m.key == v.me);
        let others: Vec<_> = v.members.into_iter().filter(|m| m.key != v.me).collect();
        l.party.list(&others.iter().map(|m| m.key).collect::<Vec<_>>());
        for m in &others {
            if let Some((state, at)) = &m.state
                && !self.seen.iter().any(|s| s.key == m.key && s.state == m.state)
            {
                self.refused.retain(|(k, _)| *k != m.key);
                if let Err(why) = l.party.receive(m.key, state, *at, now) {
                    self.refused.push((m.key, why));
                }
            }
        }
        l.notes = others.iter().filter_map(|m| self.note(m, &l.party)).collect();
        self.seen = others;
        l.owner = owner;
        l.old_server = v.server.filter(|_| owner).and_then(|s| old_server(s, version()));
        (l.paused, l.leaving) = (v.status == Status::Paused, v.leaving);
        l.requests = v.newcomers.into_iter().map(|n| Request { key: n.key, name: n.name, digits: n.digits.replace(' ', "") }).collect();
        (l.code, l.way) = (v.code.map(|c| c.0), v.way);
        self.keep(&l.party);
        if let Some((c, says)) = self.to_copy(&l).filter(|_| self.copy) {
            post.ctx.copy_text(c);
            self.copy = false;
            self.said = (says.into(), false);
        }
        self.now = Now::In(l);
        // Whoever is new has not heard anything from this app.
        self.changed = true;
    }
    /// The code to send, and what to say about it. None while there is none, or while it has an address from before.
    fn to_copy(&self, l: &Linked) -> Option<(String, &'static str)> {
        let (code, says) = if is_full(l) {
            (l.way.as_ref().filter(|_| self.host.is_some())?, "The code is copied. The party is full, so it only shows your friends in it where to connect.")
        } else {
            (l.code.as_ref()?, "The code is copied. Send it only to people you trust. They can ask to join for 24 hours.")
        };
        let now = |h: &Hosted| Code::read(code).is_ok_and(|c| (c.address.host(), c.address.port()) == (h.set.given.0.as_str(), h.set.given.1));
        self.host.as_ref().is_none_or(|h| now(h)).then(|| (code.clone(), says))
    }
    fn note(&self, m: &party_link::Member, party: &Party) -> Option<Note> {
        let place = party.members().iter().position(|o| o.key == m.key)?;
        let shown = party.members()[place].said.as_ref().map(|s| s.name.as_str());
        let who = shown.or(m.asked_as.as_deref()).unwrap_or("Someone in the party");
        let both = |says: &dyn Fn(&str) -> String| Some(Note { named: says(who), hidden: says(&hidden(place)) });
        if m.newer {
            return both(&|who| format!("{who}: {}", Refused::Newer.says()));
        }
        if let Some((_, why)) = self.refused.iter().find(|(k, _)| *k == m.key) {
            return both(&|who| format!("{who}: {}", why.says()));
        }
        // The app itself puts a number behind a name that somebody else has.
        let (shown, asked) = (shown?, m.asked_as.as_deref()?);
        let same = shown.strip_prefix(asked).is_some_and(|end| end.is_empty() || end.strip_prefix(' ').is_some_and(|n| n.parse::<u8>().is_ok()));
        let says = |who: &str, asked: &str| format!("{who} asked to join as {asked}. If you do not know why, remove them.");
        (!same).then(|| Note { named: says(shown, asked), hidden: says(&hidden(place), "someone else") })
    }
}
fn is_full(l: &Linked) -> bool {
    l.party.members().len() + 1 >= party::MOST_PEOPLE
}

const NO_KEYS: &str = "Your system gave the app no random numbers for its keys.";
const UNREAD: &str = "The app could not read what it saved about your party, perhaps because another program uses the file. Nothing is lost.";

/// A server does not update itself, so this is how its host hears of a new version.
fn old_server(server: Version, app: Version) -> Option<String> {
    (server < app).then(|| format!("The party's server has version {server}, which is older than this app. Ask whoever runs it to update it."))
}
/// Why there is no party any more, when that is sure.
fn over(why: Stop) -> Option<&'static str> {
    Some(match why {
        Stop::Left => "You are no longer in the party.",
        Stop::Ended => "The party has ended.",
        Stop::Removed => "The owner of the party removed you.",
        Stop::TwoLists | Stop::Refused(_) | Stop::OldServer | Stop::OldApp => return None,
    })
}
/// How the connection is, and whether it is a problem.
fn line(status: Status) -> (String, bool) {
    let retry = |s: &str| (format!("{s} The app tries again by itself."), true);
    let stop = |s: &str| (s.to_owned(), true);
    match status {
        Status::Paused | Status::Online | Status::Waiting | Status::Stopped(Stop::Left | Stop::Ended | Stop::Removed) => Default::default(),
        Status::Connecting => ("Connecting…".into(), false),
        Status::Offline { why, .. } => match why {
            Trouble::NoAnswer => retry("The party's server does not answer."),
            Trouble::OtherServer => retry("The party's server ended the connection before it began. It can be busy, or another server is at this address now."),
            Trouble::Lost => retry("The connection to the party's server was lost."),
            Trouble::Damaged => retry("The party's server sent something that the app cannot read. Perhaps one of them needs an update."),
            Trouble::NotSaved => retry("The party could not be saved on this computer, so the app does not connect. Is the disk full?"),
            Trouble::Refused(Refusal::NotMember) => retry("The party's server says that you are not in this party. It can have lost its files, or the owner removed you."),
            Trouble::Refused(Refusal::Pause) => retry("The party's server had too many wrong start keys from your address and waits a while."),
            Trouble::Refused(Refusal::ServerFull) => retry("The server has no room for another party now."),
            Trouble::Refused(Refusal::WaitingFull) => retry("Too many people are waiting to join this party now."),
            Trouble::Refused(_) => retry("The party's server is restarting."),
        },
        Status::Stopped(Stop::TwoLists) => stop("The owner's app has made two lists of members that do not fit together, so nothing is shared any more. Leave, and ask for a new party."),
        Status::Stopped(Stop::OldServer) => stop("The party's server is too old for this app. Whoever runs it has to update it."),
        Status::Stopped(Stop::OldApp) => stop("The party's server is newer than this app. Update the app to connect."),
        Status::Stopped(Stop::Refused(why)) => stop(match why {
            Refusal::StartKey => "The server does not accept this start key. Leave, and start again with the right one.",
            Refusal::NotMember => "For 7 days the server has said that you are not in this party. Ask its owner about it, or leave.",
            Refusal::Code => "This party code no longer works. Take the request back and ask for a new one.",
            Refusal::Declined => "The owner of the party said no.",
            Refusal::PartyFull => "Six people are in the party already.",
            Refusal::Replaced => "This party is open in another copy of the app, so this one does not connect.",
            _ => "The party's server refused what the app asked for.",
        }),
    }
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
        // Muting someone, or leaving, takes marks out of the loot filter.
        self.filter_news();
        if let Err(why) = self.party.act(a, &self.post) {
            self.party.said = (why.into(), true);
        }
    }
    /// Tells the others what is new, at most every 2 seconds, and that the player is still there. `changed` says whether there
    /// may be something. Not a line of this runs without a party.
    pub(super) fn tell_party(&mut self, changed: bool) {
        let p = &mut self.party;
        let (Some(link), Now::In(l)) = (&p.link, &mut p.now) else { return };
        if l.paused || l.leaving {
            return;
        }
        p.changed |= changed;
        let since = p.looked.map_or(TICK, |t| t.elapsed());
        let mut left = if p.changed { LOOK } else { TICK }.saturating_sub(since);
        if left.is_zero() {
            (p.looked, p.changed, left) = (Some(Instant::now()), false, TICK);
            if let Some(state) = l.party.tell(&self.tracker, millis()) {
                link.share(state);
                p.kept.lock().unwrap_or_else(PoisonError::into_inner).party = Some(l.party.save());
            }
        }
        self.post.ctx.request_repaint_after_for(left, GUIDE);
    }
    /// Goes on with the party after the app could not be restarted.
    pub fn reopen_party(&mut self) {
        self.party = Linkup::go_on(self.party.file.clone(), self.party.run, &self.post);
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
impl Linkup {
    /// Does what a click asks for, or says why it can't.
    fn act(&mut self, a: Act, post: &Post) -> Result<(), &'static str> {
        const NOT_READY: &str = "This needs the connection to the party's server. Try again when the app is connected.";
        const LOW_PORT: &str = "The port has to be a number from 1024 to 65535.";
        const NOT_NOW: &str = "This is not possible now.";
        if self.unread {
            *self = Self::go_on(std::mem::take(&mut self.file), self.run, post);
            if self.unread {
                return Err("Nothing can be started or joined until the app can read that file.");
            }
            // The party is back, or its file is damaged and it says so.
            if self.link.is_some() || !self.said.0.is_empty() || matches!(a, Act::Again) {
                return Ok(());
            }
        }
        match a {
            Act::Code(text) => {
                let code = Code::read(&text).map_err(|e| match e {
                    Wrong::NoCode => "That is not a party code. It starts with POE2PARTY.",
                    Wrong::Damaged => "The party code is not complete. Copy all of it.",
                    Wrong::Newer => "This code is from a newer version of the app. Update yours to join.",
                })?;
                let to = Place { address: place(&code.address), near: is_own_network(&code.address) };
                if let Now::In(l) = &mut self.now {
                    match self.home.as_ref().ok_or(NOT_NOW)?.moved(&code) {
                        _ if l.owner => return Err("You are in this party already, and it is yours."),
                        Moved::Other => return Err("This code is for another party. To join that one, leave this one first."),
                        Moved::OtherServer => return Err("This code leads to another server than the one your party is on. To go there, leave this party and ask to join again."),
                        Moved::No => self.said = ("The party's server is still at this address.".into(), false),
                        Moved::Yes => (l.moves, self.code) = (Some(to), Some(code)),
                    }
                    return Ok(());
                }
                if self.link.is_some() || self.host.is_some() {
                    return Err(NOT_NOW);
                }
                (self.now, self.code) = (Now::Invited(to), Some(code));
            }
            Act::Move(go) => {
                let (Now::In(l), Some(link)) = (&mut self.now, &self.link) else { return Err(NOT_NOW) };
                l.moves = None;
                if let Some(code) = self.code.take().filter(|_| go) {
                    link.move_to(code);
                }
            }
            Act::Host { name, colour, port } => {
                let party = Party::new(&name, colour).ok_or("Choose another name.")?;
                if self.link.is_some() || self.host.is_some() {
                    return Err(NOT_NOW);
                }
                if port < 1024 {
                    return Err(LOW_PORT);
                }
                let set = Hosting::new(port).ok_or("This computer is not connected to a network, so nobody could join.")?;
                (self.now, self.code, self.ask_port) = (Now::None, None, false);
                let mut host = Hosted::new(set, self.file.parent().unwrap_or(Path::new("")));
                host.new = Some(party);
                host.start(self.closing.take(), post);
                self.host = Some(Box::new(host));
            }
            Act::Hosting(on) => {
                self.online = false;
                let h = self.host.as_mut().ok_or(NOT_NOW)?;
                if on {
                    h.set.on = true;
                    h.start(None, post);
                } else {
                    h.stop();
                }
                self.keep_host();
            }
            Act::Port(port) => {
                let h = self.host.as_mut().ok_or(NOT_NOW)?;
                if port < 1024 {
                    return Err(LOW_PORT);
                }
                self.online = false;
                h.set.port = port;
                // It leads to the old port.
                h.shut_router();
                if h.set.on {
                    h.start(None, post);
                }
                self.look();
            }
            Act::Reach(Reach::Router) if !self.can_ask_router() => return Err("The router can be asked once this app is connected to your party's server."),
            Act::Reach(to) => {
                let h = self.host.as_mut().ok_or(NOT_NOW)?;
                let typed = match &to {
                    Reach::Typed(t) => Some(host::read_place(t).ok_or("Enter a name or an address that leads to this computer, such as home.example.org or 203.0.113.7.")?),
                    _ => None,
                };
                (h.set.typed, h.set.router) = (typed, matches!(to, Reach::Router));
                if !h.set.router {
                    h.set.again = None;
                    h.shut_router();
                } else {
                    h.ask_router(post);
                }
                self.look();
            }
            Act::SameRouter(on) => {
                let h = self.host.as_mut().ok_or(NOT_NOW)?;
                if on {
                    h.set.again = Some(h.known.clone().filter(|_| h.set.router).ok_or(NOT_NOW)?);
                } else {
                    h.never_again();
                }
                self.keep_host();
            }
            Act::Join { name, colour } => {
                let party = Party::new(&name, colour).ok_or("Choose another name.")?;
                let code = self.code.take().ok_or("Paste the party code first.")?;
                let saved = party_link::Saved::ask(&code, party.name()).ok_or(NO_KEYS)?;
                self.start(party, saved, post);
            }
            Act::Start { .. } if self.link.is_some() || self.host.is_some() => return Err(NOT_NOW),
            Act::Start { name, colour, address, key } => {
                let party = Party::new(&name, colour).ok_or("Choose another name.")?;
                let address: Address = address.parse().map_err(|_| "That is not the address of a party server. Copy all of it, with the long key at its end.")?;
                let key = Secret::from_hex(&key).ok_or("That is not a start key. It has 64 letters and digits.")?;
                let saved = party_link::Saved::start(address, key, millis()).ok_or(NO_KEYS)?;
                self.start(party, saved, post);
            }
            Act::TakeBack if self.link.is_none() => (self.now, self.code) = (Now::None, None),
            Act::TakeBack | Act::Leave | Act::End => self.link.as_ref().ok_or(NOT_NOW)?.leave(),
            Act::Forget => self.forget("You left the party. The others still see you in it until its owner removes you."),
            Act::Again => self.link.as_ref().ok_or(NOT_NOW)?.again(),
            Act::Copy | Act::NewCode => {
                if self.host.is_some() {
                    self.look();
                    self.host.iter_mut().for_each(|h| h.set.resend = false);
                    self.keep_host();
                }
                let (Now::In(l), Some(link)) = (&self.now, &self.link) else { return Err(NOT_NOW) };
                let copies = matches!(a, Act::Copy);
                if is_full(l) && !(copies && self.host.is_some()) {
                    return Err("Six people are in the party already.");
                }
                if let Some((c, says)) = self.to_copy(l).filter(|_| copies) {
                    post.ctx.copy_text(c);
                    self.said = (says.into(), false);
                    return Ok(());
                }
                // With another address, the connection is about to show it anew.
                if !copies || (l.code.is_none() && !is_full(l)) {
                    link.new_code();
                }
                self.copy = copies;
                if !copies {
                    self.said = ("The old code no longer works. Copy the new one and send it.".into(), false);
                }
            }
            Act::Pause(on) => self.link.as_ref().ok_or(NOT_NOW)?.pause(on),
            Act::Refuse(who) => self.link.as_ref().ok_or(NOT_NOW)?.decline(who),
            Act::HandOver(_) if self.host.is_some() => return Err("The party's server runs in this app, so the party stays yours."),
            Act::LetIn(_) | Act::Remove(_) | Act::HandOver(_) if !self.ready => return Err(NOT_READY),
            Act::HandOver(_) if !self.can_hand_over => return Err("This party has changed hands 8 times, which is the most. End it and start a new one."),
            Act::LetIn(who) => self.link.as_ref().ok_or(NOT_NOW)?.let_in(who),
            Act::Remove(who) => {
                self.link.as_ref().ok_or(NOT_NOW)?.remove(who);
                self.said = ("They are removed. If you had a party code, it no longer works.".into(), false);
            }
            Act::HandOver(who) => self.link.as_ref().ok_or(NOT_NOW)?.hand_over(who),
            Act::Mute(who, on) => {
                let Now::In(l) = &mut self.now else { return Err(NOT_NOW) };
                l.party.mute(who, on);
                self.kept.lock().unwrap_or_else(PoisonError::into_inner).party = Some(l.party.save());
                if let Some(link) = &self.link {
                    link.save();
                }
            }
            Act::Mark(_) | Act::Filter => {}
        }
        Ok(())
    }
}
/// The server without its key, which nobody can compare by eye.
fn place(a: &Address) -> String {
    let (host, port) = (a.host(), a.port());
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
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

/// Something about one member that the player should know.
pub struct Note {
    pub named: String,
    /// Without a name, for while names are hidden.
    pub hidden: String,
}

/// A made-up party, to see and test the page without a server.
#[cfg(test)]
pub fn made_up(what: &str) -> Now {
    use autobuild_core::log::Event;
    use autobuild_core::tracker::Tracker;
    let digits = |d: &str| d.to_owned();
    match what {
        "invited" => return Now::Invited(Place { address: "192.168.1.20:7777".into(), near: true }),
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
        t.feed(vec![Event::Level { at: "2026/12/20 10:00:00".into(), name: "x".into(), class: class.into(), level }, Event::Area { at: "2026/12/20 10:01:00".into(), level, id: area.into(), seed: None }]);
        let said = Party::new(name, colour).and_then(|mut p| p.tell(&t, at)).expect("there is something to say");
        party.receive(key, &said, at, now).expect("this app wrote it");
    }
    party.mute(who(4), true);
    let owner = what == "owner";
    let requests = if owner { vec![Request { key: who(9), name: "Marla".into(), digits: digits("118204667093") }] } else { vec![] };
    Now::In(Box::new(Linked { party, colour: 0, owner, paused: false, leaving: false, requests, notes: vec![], old_server: None, way: None, moves: None, code: owner.then(|| "made-up code".into()) }))
}

#[cfg(test)]
#[test]
fn the_owner_hears_of_an_old_server() {
    let app = Version(2, 1, 0);
    assert!(old_server(Version(2, 0, 9), app).unwrap().contains("2.0.9"));
    assert!(old_server(app, app).is_none() && old_server(Version(2, 1, 1), app).is_none());
}

#[cfg(test)]
#[test]
fn notes_about_members_have_no_name_while_names_are_hidden() {
    let Now::In(l) = made_up("member") else { panic!("not in a party") };
    let mut it = Linkup::default();
    let about = |it: &Linkup, newer: bool| {
        let m = party_link::Member { key: l.party.members()[2].key, state: None, newer, asked_as: Some("Mallory".into()) };
        it.note(&m, &l.party).unwrap()
    };
    let old = |it: &Linkup| about(it, false);
    let first = [about(&it, true), old(&it)];
    it.refused.push((l.party.members()[2].key, Refused::Damaged));
    for note in first.into_iter().chain([old(&it)]) {
        assert!(note.named.starts_with("Tam") && note.hidden.starts_with("Member 3"), "{} {}", note.named, note.hidden);
        assert!(!note.hidden.contains("Tam") && !note.hidden.contains("Mallory"), "{}", note.hidden);
    }
}

#[cfg(test)]
#[test]
fn an_ended_party_can_be_left_when_its_server_is_gone() {
    let folder = std::env::temp_dir().join(format!("autobuild-ended-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (tx, _rx) = std::sync::mpsc::channel();
    let post = Post { tx, ctx: Default::default() };
    // Nothing answers there.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let address: Address = format!("127.0.0.1:{port}/{}", "ab".repeat(32)).parse().unwrap();
    let saved = || party_link::Saved::start(address.clone(), Secret::from_hex(&"7".repeat(64)).unwrap(), millis()).unwrap();
    // The last list has nobody on it, and the server never said that it has it.
    let view = || {
        let status = Status::Offline { why: Trouble::NoAnswer, again: 0 };
        View { status, home: None, me: [1; 32], members: vec![], ready: false, newcomers: vec![], digits: None, code: None, way: None, can_hand_over: false, leaving: true, server: None }
    };
    // At once, and after a new start of the app.
    for known in [true, false] {
        let mut it = Linkup { file: folder.join(FILE), ..Default::default() };
        it.start(Party::new("Olive", 0).unwrap(), saved(), &post);
        if known {
            let me = party_link::Member { key: [1; 32], state: None, newer: false, asked_as: None };
            it.show(it.run, View { members: vec![me], leaving: false, ..view() }, &post);
        }
        it.show(it.run, view(), &post);
        assert!(matches!(&it.now, Now::In(l) if l.leaving && l.party.members().is_empty()), "known before: {known}");
        assert!(it.act(Act::Forget, &post).is_ok() && matches!(it.now, Now::None) && !it.file.exists());
    }
    std::fs::remove_dir_all(folder).unwrap();
}
