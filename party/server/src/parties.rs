//! Who may do what, and what waits for whom. Nothing in here knows about the network.
//!
//! There are no queues. A [`Mail`] only says which things are new for an app, and they are looked up when it can take the next one.
//! So a slow app gets the newest of everything, and what waits for it has a limit.

use crate::log;
use crate::settings::{Net, Settings};
use crate::store::{Code, Kept, Passing, Store};
use party_messages::{Bad, FORMAT, Hello, Key, Lists, MEMBERS, Party, Refusal, ToApp, ToServer, Version};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::rc::Rc;
use tokio::sync::Notify;

const DAY: u64 = 24 * 60 * 60;
/// Requests to join, for each party.
pub(crate) const WAITING: usize = 10;
const WAITING_PER_ADDRESS: usize = 3;
const REQUEST_TIME: u64 = 7 * DAY;
const CODE_TIME: u64 = DAY;
/// How many of those who were turned away it remembers for each code.
const DECLINED: usize = 32;
/// A party that nobody used for so many days is deleted.
const UNUSED: u32 = 60;
const WRONG_KEYS: u32 = 10;
const WRONG_KEYS_TIME: u64 = 60;
const PAUSE: u64 = 10 * 60;
/// Addresses with a wrong start key that it remembers.
const WRONG_ADDRESSES: usize = 1000;

pub const VERSION: Version = version(match option_env!("AUTOBUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
});
/// Reads something like 2.0.1 while it is compiled.
const fn version(text: &str) -> Version {
    let (bytes, mut parts, mut part, mut at) = (text.as_bytes(), [0u16; 3], 0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'.' => part += 1,
            d @ b'0'..=b'9' => parts[part] = parts[part] * 10 + (d - b'0') as u16,
            _ => panic!("the version has to be three numbers"),
        }
        at += 1;
    }
    Version(parts[0], parts[1], parts[2])
}

/// What is new for one app.
#[derive(Default)]
pub struct Mail {
    new: RefCell<New>,
    /// Woken when there is something.
    pub wake: Notify,
    /// Woken when the connection has to end.
    pub over: Notify,
}
#[derive(Default)]
struct New {
    hello: bool,
    party: bool,
    list: bool,
    refused: Option<Refusal>,
    waiting: bool,
    withdrawn: BTreeSet<Key>,
    requests: BTreeSet<Key>,
    left: BTreeSet<Key>,
    states: BTreeSet<Key>,
    alive: bool,
}
impl Mail {
    fn add(&self, change: impl FnOnce(&mut New)) {
        change(&mut self.new.borrow_mut());
        self.wake.notify_one();
    }
    /// The end of the connection. Nothing else is sent any more, except for a hello.
    pub fn refuse(&self, why: Refusal) {
        self.add(|n| *n = New { hello: n.hello, refused: Some(n.refused.unwrap_or(why)), ..New::default() });
        self.over.notify_one();
    }
    pub fn is_refused(&self) -> bool {
        self.new.borrow().refused.is_some()
    }
}

/// One connection, after its encryption is set up.
pub struct Session {
    key: Key,
    net: Net,
    pub mail: Rc<Mail>,
    said_hello: bool,
    party: Option<Party>,
}
impl Session {
    pub fn new(key: Key, net: Net) -> Self {
        Self { key, net, mail: Rc::default(), said_hello: false, party: None }
    }
    /// Whether it is a member, or waits to become one.
    pub fn signed_in(&self) -> bool {
        self.party.is_some() && !self.mail.is_refused()
    }
}

struct Room {
    kept: Kept,
    passing: Passing,
    /// Whether `passing` has something that is not on the disk.
    unsaved: bool,
    /// Where the requests came from. Never written to the disk.
    from: HashMap<Key, Net>,
    /// Connected members and those who wait.
    here: HashMap<Key, Rc<Mail>>,
}
impl Room {
    fn new(kept: Kept, passing: Passing) -> Self {
        Self { kept, passing, unsaved: false, from: HashMap::new(), here: HashMap::new() }
    }
    fn ended(&self) -> bool {
        self.kept.lists.owner().is_none()
    }
    /// On the list, and did not leave.
    fn member(&self, key: &Key) -> bool {
        self.kept.lists.has(key) && !self.kept.left.contains_key(key)
    }
    fn owner(&self, key: &Key) -> bool {
        self.kept.lists.owner().is_some_and(|o| o.key == *key)
    }
    fn tell(&self, key: &Key, change: impl FnOnce(&mut New)) {
        if let Some(mail) = self.here.get(key) {
            mail.add(change);
        }
    }
    fn tell_owner(&self, change: impl FnOnce(&mut New)) {
        if let Some(o) = self.kept.lists.owner() {
            self.tell(&o.key, change);
        }
    }
    fn refuse(&mut self, key: &Key, why: Refusal) {
        if let Some(mail) = self.here.remove(key) {
            mail.refuse(why);
        }
    }
    /// Tells the owner that a request is gone. If they have not heard of it yet, there is nothing to say.
    fn take_back(&self, key: Key) {
        self.tell_owner(|n| {
            if !n.requests.remove(&key) {
                n.withdrawn.insert(key);
            }
        });
    }
    /// Turns away one who waits.
    fn turn_away(&mut self, key: &Key, why: Refusal) {
        self.unsaved |= self.passing.waiting.remove(key).is_some();
        self.from.remove(key);
        self.refuse(key, why);
    }
    fn turn_all_away(&mut self) {
        let all: Vec<Key> = self.passing.waiting.keys().copied().collect();
        all.iter().for_each(|k| self.turn_away(k, Refusal::Code));
        self.passing.declined.clear();
        self.unsaved = true;
    }
    /// Lets go of states from and for everyone who is no longer a member.
    fn forget_strangers(&mut self) {
        let mut states = std::mem::take(&mut self.passing.states);
        states.retain(|(from, to), _| self.member(from) && self.member(to));
        self.passing.states = states;
        self.unsaved = true;
    }
    /// Everything that is there for this member.
    fn tell_all(&self, key: &Key) {
        self.tell(key, |n| {
            n.party = true;
            n.waiting = false;
            n.states.extend(self.passing.states.keys().filter(|(_, to)| to == key).map(|(from, _)| *from));
            if self.owner(key) {
                n.requests.extend(self.passing.waiting.keys());
                n.left.extend(self.kept.left.keys());
            }
        });
    }
}

pub struct Parties {
    rooms: HashMap<Party, Room>,
    store: Store,
    start_key: [u8; 32],
    limit: usize,
    per_address: bool,
    /// Since when, how many, and until when this address has to wait.
    wrong_keys: HashMap<Net, (u64, u32, u64)>,
    /// The problem of the last writing, so that the log does not repeat it.
    problem: Cell<Option<io::ErrorKind>>,
}

const START_KEY: &str = "start.key";
fn new_key() -> io::Result<[u8; 32]> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).map_err(io::Error::from)?;
    Ok(key)
}
fn day(now: u64) -> u32 {
    (now / DAY) as u32
}

impl Parties {
    pub fn open(store: Store, settings: &Settings) -> io::Result<Self> {
        let start_key = store.key(START_KEY, new_key)?;
        let rooms = store.load()?.into_iter().map(|(id, kept, passing)| {
            let mut room = Room::new(kept, passing);
            room.forget_strangers();
            // The list is on the disk first, so after a power cut these can be older than it.
            room.passing.waiting.retain(|key, _| !room.kept.lists.has(key));
            room.passing.declined.retain(|key| !room.kept.lists.has(key));
            (id, room)
        });
        Ok(Self { rooms: rooms.collect(), store, start_key, limit: settings.parties, per_address: settings.per_address > 0, wrong_keys: HashMap::new(), problem: Cell::new(None) })
    }

    /// Does what an app asks for. An error ends its connection. The time is in seconds since 1970.
    pub fn receive(&mut self, s: &mut Session, message: ToServer, now: u64) -> Result<(), Refusal> {
        // Someone who was refused may still have sent something before they heard of it.
        if s.mail.is_refused() {
            return Ok(());
        }
        if let ToServer::Hello(hello) = message {
            if std::mem::replace(&mut s.said_hello, true) {
                return Err(Refusal::Message);
            }
            s.mail.add(|n| n.hello = true);
            // Both use the lower format of the two, and there is none below this one yet.
            return if hello.format < FORMAT { Err(Refusal::Format) } else { Ok(()) };
        }
        if !s.said_hello {
            return Err(Refusal::Message);
        }
        match (s.party, message) {
            (_, ToServer::Alive) => s.mail.add(|n| n.alive = true),
            (None, ToServer::Open { start_key, lists }) => self.start(s, start_key, lists, now)?,
            (None, ToServer::Enter { party }) => self.enter(s, party, now)?,
            (None, ToServer::Ask { party, ticket, sealed }) => self.ask(s, party, ticket, sealed, now)?,
            (Some(party), m) => self.in_party(s.key, party, m, now)?,
            _ => return Err(Refusal::Message),
        }
        Ok(())
    }
    /// After the connection has ended.
    pub fn gone(&mut self, s: &Session) {
        if let Some(room) = s.party.and_then(|p| self.rooms.get_mut(&p))
            && room.here.get(&s.key).is_some_and(|m| Rc::ptr_eq(m, &s.mail))
        {
            room.here.remove(&s.key);
        }
    }

    /// The next message for this app, and if it is the last one.
    pub fn next(&self, s: &Session) -> Option<(ToApp, bool)> {
        let mut n = s.mail.new.borrow_mut();
        if std::mem::take(&mut n.hello) {
            return Some((ToApp::Hello(Hello { format: FORMAT, version: VERSION }), false));
        }
        let room = s.party.and_then(|p| self.rooms.get(&p));
        if let Some(room) = room {
            if std::mem::take(&mut n.party) {
                return Some((ToApp::Party(room.kept.lists.clone()), false));
            }
            if std::mem::take(&mut n.list) {
                return Some((ToApp::List(room.kept.lists.clone()), false));
            }
        }
        if let Some(why) = n.refused {
            return Some((ToApp::Refused(why), true));
        }
        if let Some(room) = room {
            if std::mem::take(&mut n.waiting) {
                return Some((ToApp::Waiting, false));
            }
            if let Some(from) = n.withdrawn.pop_first() {
                return Some((ToApp::Withdrawn { from }, false));
            }
            while let Some(from) = n.requests.pop_first() {
                if let Some((_, sealed)) = room.passing.waiting.get(&from) {
                    return Some((ToApp::Request { from, sealed: sealed.clone() }, false));
                }
            }
            while let Some(from) = n.left.pop_first() {
                if let Some(sealed) = room.kept.left.get(&from) {
                    return Some((ToApp::Left { from, sealed: sealed.clone() }, false));
                }
            }
            while let Some(from) = n.states.pop_first() {
                if let Some(sealed) = room.passing.states.get(&(from, s.key)) {
                    return Some((ToApp::State { from, sealed: sealed.clone() }, false));
                }
            }
        }
        std::mem::take(&mut n.alive).then_some((ToApp::Alive, false))
    }

    /// Changes what has to be on the disk before anyone hears of it. If that fails, nothing has changed.
    fn keep(&mut self, party: Party, change: impl FnOnce(&mut Kept)) -> Result<&mut Room, Refusal> {
        let room = self.rooms.get_mut(&party).ok_or(Refusal::NotMember)?;
        let mut kept = room.kept.clone();
        change(&mut kept);
        if kept != room.kept {
            written(&self.problem, self.store.save(&party, &kept)).ok_or(Refusal::Stopping)?;
            room.kept = kept;
        }
        Ok(room)
    }

    fn start(&mut self, s: &mut Session, key: [u8; 32], lists: Lists, now: u64) -> Result<(), Refusal> {
        let party = lists.party();
        if self.rooms.contains_key(&party) {
            self.new_list(party, &lists)?;
            return self.enter(s, party, now);
        }
        self.check_start_key(s.net, key, now)?;
        if !lists.has(&s.key) {
            return Err(Refusal::NotMember);
        }
        if self.rooms.values().filter(|r| !r.ended()).count() >= self.limit {
            return Err(Refusal::ServerFull);
        }
        // Those that ended only wait for members who have not heard of it, and there is a limit to that too.
        if self.rooms.len() >= 2 * self.limit
            && let Some(oldest) = self.rooms.iter().filter(|(_, r)| r.ended()).min_by_key(|(_, r)| r.kept.used).map(|(p, _)| *p)
        {
            self.delete(oldest);
        }
        let kept = Kept { lists, code: None, left: Default::default(), used: day(now) };
        written(&self.problem, self.store.save(&party, &kept)).ok_or(Refusal::Stopping)?;
        self.rooms.insert(party, Room::new(kept, Passing::default()));
        self.enter(s, party, now)
    }
    fn check_start_key(&mut self, net: Net, key: [u8; 32], now: u64) -> Result<(), Refusal> {
        let wrong = self.wrong_keys.get(&net).copied().filter(|_| self.per_address);
        if wrong.is_some_and(|(_, _, until)| now < until) {
            return Err(Refusal::Pause);
        }
        // How long it takes to compare two hashes says nothing about the key.
        if Sha256::digest(key) == Sha256::digest(self.start_key) {
            return Ok(());
        }
        self.wrong_keys.retain(|_, (since, _, until)| now < (*since + WRONG_KEYS_TIME).max(*until));
        if self.wrong_keys.len() >= WRONG_ADDRESSES {
            self.wrong_keys.clear();
        }
        let (_, count, until) = self.wrong_keys.entry(net).or_insert((now, 0, 0));
        *count += 1;
        if *count >= WRONG_KEYS {
            *until = now + PAUSE;
        }
        Err(Refusal::StartKey)
    }

    fn enter(&mut self, s: &mut Session, party: Party, now: u64) -> Result<(), Refusal> {
        let room = self.rooms.get(&party).ok_or(Refusal::NotMember)?;
        if room.ended() {
            // The last list says so. It names nobody.
            s.party = Some(party);
            s.mail.refuse(Refusal::NotMember);
            s.mail.add(|n| n.party = true);
            return Ok(());
        }
        let waits = room.passing.waiting.contains_key(&s.key);
        if room.passing.declined.contains(&s.key) {
            return Err(Refusal::Declined);
        }
        if !room.member(&s.key) && !waits {
            return Err(Refusal::NotMember);
        }
        if !waits {
            // Only the day, and never an earlier one, because some computers start with a wrong clock.
            // If it cannot be written, that is no reason to keep a member out.
            let _ = self.keep(party, |k| k.used = k.used.max(day(now)));
        }
        let room = self.rooms.get_mut(&party).ok_or(Refusal::NotMember)?;
        s.party = Some(party);
        if let Some(older) = room.here.insert(s.key, s.mail.clone()) {
            older.refuse(Refusal::Replaced);
        }
        if waits {
            s.mail.add(|n| n.waiting = true)
        } else {
            room.tell_all(&s.key)
        }
        Ok(())
    }

    fn ask(&mut self, s: &mut Session, party: Party, ticket: [u8; 32], sealed: Vec<u8>, now: u64) -> Result<(), Refusal> {
        let room = self.rooms.get_mut(&party).ok_or(Refusal::Code)?;
        let good = room.kept.code.is_some_and(|c| now < c.until && Sha256::digest(c.ticket) == Sha256::digest(ticket));
        if !good {
            return Err(Refusal::Code);
        }
        if room.member(&s.key) || room.passing.declined.contains(&s.key) {
            return self.enter(s, party, now);
        }
        // Whoever left uses a new key to come back.
        if room.kept.lists.has(&s.key) {
            return Err(Refusal::NotMember);
        }
        if room.kept.lists.members().len() >= MEMBERS {
            return Err(Refusal::PartyFull);
        }
        if !room.passing.waiting.contains_key(&s.key) {
            let near = room.passing.waiting.keys().filter(|k| room.from.get(*k) == Some(&s.net)).count();
            if room.passing.waiting.len() >= WAITING || (self.per_address && near >= WAITING_PER_ADDRESS) {
                return Err(Refusal::WaitingFull);
            }
        }
        room.passing.waiting.insert(s.key, (now, sealed));
        room.from.insert(s.key, s.net);
        room.unsaved = true;
        let key = s.key;
        room.tell_owner(|n| {
            n.withdrawn.remove(&key);
            n.requests.insert(key);
        });
        self.enter(s, party, now)
    }

    /// From someone who is a member or waits.
    fn in_party(&mut self, key: Key, party: Party, message: ToServer, now: u64) -> Result<(), Refusal> {
        let room = self.rooms.get_mut(&party).ok_or(Refusal::NotMember)?;
        if !room.member(&key) {
            return match message {
                ToServer::Withdraw => {
                    room.turn_away(&key, Refusal::NotMember);
                    room.take_back(key);
                    Ok(())
                }
                _ => Err(Refusal::Message),
            };
        }
        let owner = room.owner(&key);
        match message {
            ToServer::State { to, sealed } => {
                // Someone who was just removed or left is no mistake of the sender.
                if to != key && room.member(&to) {
                    room.passing.states.insert((key, to), sealed);
                    room.unsaved = true;
                    room.tell(&to, |n| _ = n.states.insert(key));
                }
                Ok(())
            }
            ToServer::List(lists) if lists.party() == party => {
                self.new_list(party, &lists)?;
                if let Some(room) = self.rooms.get(&party) {
                    room.tell(&key, |n| n.list = true);
                }
                Ok(())
            }
            ToServer::Leave { sealed } if !owner => {
                let room = self.keep(party, |k| _ = k.left.insert(key, sealed))?;
                room.forget_strangers();
                room.refuse(&key, Refusal::NotMember);
                room.tell_owner(|n| _ = n.left.insert(key));
                self.save_passing(party);
                Ok(())
            }
            ToServer::Code { .. } | ToServer::NoCode | ToServer::Decline { .. } if !owner => Err(Refusal::NotOwner),
            ToServer::Code { ticket, .. } if room.kept.code.is_some_and(|c| c.ticket == ticket) => Ok(()),
            ToServer::Code { ticket, seconds } => {
                let until = now + u64::from(seconds).min(CODE_TIME);
                self.keep(party, |k| k.code = Some(Code { ticket, until }))?.turn_all_away();
                self.save_passing(party);
                Ok(())
            }
            ToServer::NoCode => {
                self.keep(party, |k| k.code = None)?.turn_all_away();
                self.save_passing(party);
                Ok(())
            }
            ToServer::Decline { who } => {
                if room.passing.waiting.contains_key(&who) {
                    room.turn_away(&who, Refusal::Declined);
                    if room.passing.declined.len() < DECLINED {
                        room.passing.declined.insert(who);
                    }
                }
                Ok(())
            }
            _ => Err(Refusal::Message),
        }
    }

    /// Takes over a list if it is newer. Its signatures were checked when it was read, so it does not matter who brought it.
    fn new_list(&mut self, party: Party, lists: &Lists) -> Result<(), Refusal> {
        let room = self.rooms.get(&party).ok_or(Refusal::NotMember)?;
        let mut newest = room.kept.lists.clone();
        match newest.take(lists) {
            Ok(false) => return Ok(()),
            Err(Bad::Split) => return Err(Refusal::List),
            Err(_) => return Err(Refusal::Message),
            Ok(true) => {}
        }
        let (before, owner) = (room.kept.lists.clone(), newest.owner().copied());
        let same_owner = owner == before.owner().copied();
        let room = self.keep(party, |k| {
            k.left.retain(|key, _| newest.has(key));
            // A request is sealed for the owner of that time.
            k.code = k.code.filter(|_| same_owner);
            k.lists = newest;
        })?;
        if room.ended() {
            room.turn_all_away();
            for (_, mail) in room.here.drain().filter(|(key, _)| before.has(key)) {
                mail.refuse(Refusal::NotMember);
                mail.add(|n| n.list = true);
            }
        }
        for m in before.members() {
            if !room.kept.lists.has(&m.key) {
                room.refuse(&m.key, Refusal::NotMember);
            }
        }
        let joined: Vec<Key> = room.kept.lists.members().iter().map(|m| m.key).filter(|k| !before.has(k)).collect();
        for key in &joined {
            room.passing.waiting.remove(key);
            room.passing.declined.remove(key);
            room.from.remove(key);
        }
        if !same_owner {
            room.turn_all_away();
        }
        room.forget_strangers();
        for key in room.here.keys().filter(|k| room.member(k)) {
            if joined.contains(key) { room.tell_all(key) } else { room.tell(key, |n| n.list = true) }
        }
        if !same_owner {
            room.tell_owner(|n| n.left.extend(room.kept.left.keys()));
        }
        self.save_passing(party);
        Ok(())
    }

    fn save_passing(&mut self, party: Party) {
        if let Some(room) = self.rooms.get_mut(&party).filter(|r| r.unsaved) {
            room.unsaved = written(&self.problem, self.store.save_passing(&party, &room.passing)).is_none();
        }
    }

    /// Every few minutes: lets go of what is too old, and writes what is new.
    pub fn look_after(&mut self, now: u64) {
        let all: Vec<Party> = self.rooms.keys().copied().collect();
        for party in all {
            let Some(room) = self.rooms.get_mut(&party) else { continue };
            let old: Vec<Key> = room.passing.waiting.iter().filter(|(_, (since, _))| now >= since + REQUEST_TIME).map(|(k, _)| *k).collect();
            for key in old {
                room.turn_away(&key, Refusal::Code);
                room.take_back(key);
            }
            if room.here.keys().any(|k| room.member(k)) {
                let _ = self.keep(party, |k| k.used = k.used.max(day(now)));
            } else if day(now) > room.kept.used + UNUSED {
                self.delete(party);
            }
            self.save_passing(party);
        }
        self.wrong_keys.retain(|_, (since, _, until)| now < (*since + WRONG_KEYS_TIME).max(*until));
    }
    /// Before the server stops.
    pub fn stop(&mut self) {
        let all: Vec<Party> = self.rooms.keys().copied().collect();
        for party in all {
            self.save_passing(party);
            self.rooms.get_mut(&party).into_iter().flat_map(|r| r.here.drain()).for_each(|(_, mail)| mail.refuse(Refusal::Stopping));
        }
    }

    pub fn start_key(&self) -> &[u8; 32] {
        &self.start_key
    }
    pub fn new_start_key(&mut self) -> io::Result<()> {
        let key = new_key()?;
        self.store.write_key(START_KEY, &key)?;
        self.start_key = key;
        Ok(())
    }
    /// Each party with its number, how many members it has, and how many days ago one was last here.
    pub fn list(&self, now: u64) -> Vec<(Party, usize, u32)> {
        let mut all: Vec<_> = self.rooms.iter().map(|(p, r)| (*p, r.kept.lists.members().len(), day(now).saturating_sub(r.kept.used))).collect();
        all.sort_by_key(|(p, _, days)| (*days, *p));
        all
    }
    /// Whether it was there.
    pub fn delete(&mut self, party: Party) -> bool {
        let Some(mut room) = self.rooms.remove(&party) else { return false };
        room.here.drain().for_each(|(_, mail)| mail.refuse(Refusal::NotMember));
        written(&self.problem, self.store.delete(&party));
        true
    }
}

/// Says once that writing does not work, and once that it works again.
fn written(problem: &Cell<Option<io::ErrorKind>>, result: io::Result<()>) -> Option<()> {
    // The name of a file would have the party's number in it.
    let now = result.err().map(|e| e.kind());
    if problem.replace(now) != now {
        match now {
            Some(kind) => log(format_args!("The data folder cannot be written to: {kind}. Changes to parties are refused until it works.")),
            None => log(format_args!("The data folder can be written to again.")),
        }
    }
    if now.is_none() { Some(()) } else { None }
}
