//! One app's place in a party: what it knows, whom it believes, and what it says next.

use crate::OLDEST_SERVER;
use crate::code::{Code, ticket};
use crate::keys::{Keys, Secret, text};
use crate::seal::{Opened, digits, open, open_request, seal, seal_request};
use party_messages::{Address, Bad, FORMAT, Hello, Key, Lists, MEMBERS, Party, Purpose, Refusal, STATE, ToApp, ToServer, Version};
use serde::{Deserialize, Serialize};

/// The most bytes that a member can share.
pub const CONTENT: usize = STATE;
/// The longest name, in bytes.
const NAME: usize = 96;
/// The most requests to join that an owner sees at once.
const REQUESTS: usize = 10;
/// The shortest time between two states, in milliseconds.
const BETWEEN_STATES: u64 = 2000;
const HOUR: u64 = 60 * 60 * 1000;
const DAY: u64 = 24 * HOUR;
/// How long an app asks again after the server said that it is not in the party. Without an end, an app that really was removed
/// would call someone's home server for ever.
const ASKS_AGAIN: u64 = 7 * DAY;
/// How long someone can wait to be let in.
const WAITS: u64 = 7 * DAY;
/// What a goodbye says.
const GOODBYE: &[u8] = b"leaves";

/// What only the rest of the app knows about what others send.
pub trait Checks {
    /// Whether a name can be shown as it is.
    fn name(&self, name: &str) -> bool;
    /// Whether what a member shared can be read.
    fn state(&self, content: &[u8]) -> bool;
}

/// Everything that is kept in `party.json`. Whoever reads it can pose as this member, so it has no `Debug`.
#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    #[serde(with = "text")]
    address: Address,
    /// Where the others find the server, if this app reaches it in another way because it runs on this computer.
    #[serde(default, with = "text")]
    given: Option<Address>,
    /// Where the server was before it moved, until the app has reached it again. The two take turns.
    #[serde(default, with = "text")]
    before: Option<Address>,
    /// Only on the computer of someone who entered it to start the party.
    #[serde(default)]
    start_key: Option<Secret>,
    pub(crate) keys: Keys,
    /// None until the owner let this app in.
    #[serde(with = "text")]
    pub(crate) lists: Option<Lists>,
    #[serde(default)]
    asking: Option<Asking>,
    #[serde(default)]
    code: Option<OpenCode>,
    /// The highest counter that was used.
    #[serde(default)]
    counter: u64,
    #[serde(default)]
    mine: Option<Shared>,
    #[serde(default)]
    pub(crate) others: Vec<Other>,
    /// The names that people asked to join with. Only on the owner's computer.
    #[serde(default)]
    asked: Vec<AskedAs>,
    /// The server has to be asked to start the party.
    #[serde(default)]
    to_open: bool,
    #[serde(default)]
    leaving: bool,
    /// Who leaves was the owner when they chose to, so the party ends with it.
    #[serde(default)]
    ends: bool,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    stopped: Option<Stop>,
    /// Since when the server says that this member is not in the party, in milliseconds since 1970. Only a signed list proves that.
    #[serde(default)]
    not_known_since: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Asking {
    /// The key that the owner in the code signs with.
    #[serde(with = "text")]
    owner: Key,
    #[serde(with = "text")]
    party: Party,
    #[serde(with = "text")]
    ticket: [u8; 32],
    #[serde(with = "text")]
    sealed: Vec<u8>,
    digits: String,
    /// Whether the server has it, so that the next connection only looks for the answer.
    sent: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct OpenCode {
    secret: Secret,
    /// When people can't ask with it any more, in milliseconds since 1970. It is kept for as long as they can wait.
    until: u64,
}
#[derive(Clone, Serialize, Deserialize)]
struct AskedAs {
    #[serde(with = "text")]
    key: Key,
    name: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Shared {
    /// When it was shared.
    at: u64,
    #[serde(with = "text")]
    content: Vec<u8>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Other {
    #[serde(with = "text")]
    pub(crate) key: Key,
    pub(crate) counter: u64,
    #[serde(flatten)]
    last: Shared,
}

/// Why the app no longer connects, until the player does something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stop {
    /// This member left, and the server knows. Nothing is left to keep.
    Left,
    /// The owner ended the party.
    Ended,
    /// The owner took this member off the list, with a signature.
    Removed,
    /// The owner signed two different lists with the same number.
    TwoLists,
    /// Only the server says so, which proves nothing.
    #[serde(with = "refusal")]
    Refused(Refusal),
    /// The server is too old for this app.
    OldServer,
    /// Server and app have no format in common, and the app is the older one.
    OldApp,
}
mod refusal {
    use party_messages::{Refusal, ToApp};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    pub fn serialize<S: Serializer>(why: &Refusal, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_u8(*why as u8)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Refusal, D::Error> {
        let number = u8::deserialize(from)?;
        // The messages know which numbers there are.
        match ToApp::from_bytes(&[9, number]) {
            Ok(ToApp::Refused(why)) => Ok(why),
            _ => Err(D::Error::custom("an unknown reason")),
        }
    }
}

/// Why there is no connection right now. It is tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nothing answers at the address, or not in time.
    NoAnswer,
    /// Something answers, but it could not show that it has the key from the address. It can also be the right server that ended
    /// the connection at once, because it is busy or starts again.
    OtherServer,
    /// The connection ended.
    Lost,
    /// The server said something that makes no sense.
    Damaged,
    Refused(Refusal),
    /// The keys could not be saved, and without that nothing is sent.
    NotSaved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Paused,
    Connecting,
    /// The owner has not answered the request yet.
    Waiting,
    Online,
    /// The next try is at this time, in milliseconds since 1970.
    Offline {
        why: Trouble,
        again: u64,
    },
    Stopped(Stop),
}

/// What the page shows. It holds the party code, so it has no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct View {
    pub status: Status,
    /// None while waiting to be let in, and after the party ended.
    pub home: Option<Home>,
    pub me: Key,
    /// Everyone on the list, with this member. The owner comes first. Empty while waiting to be let in.
    pub members: Vec<Member>,
    /// The owner's app knows the newest list, so the owner can let people in, remove them and hand the party over.
    pub ready: bool,
    /// Who wants to join. Only for the owner.
    pub newcomers: Vec<Newcomer>,
    /// The 12 digits of this app's own request, while it waits.
    pub digits: Option<String>,
    /// The party code and when it runs out, while people can ask with it. Only for the owner.
    pub code: Option<(String, u64)>,
    /// The same without the right to ask, for members who have to follow the server when there is no code. Only for the owner.
    pub way: Option<String>,
    pub can_hand_over: bool,
    pub leaving: bool,
    pub server: Option<Version>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: Key,
    /// What they shared last, and when, in milliseconds since 1970.
    pub state: Option<(Vec<u8>, u64)>,
    /// What they share is for a newer version of the app.
    pub newer: bool,
    /// The name that they asked to join with. The owner has to see when it is another than the one they share.
    pub asked_as: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newcomer {
    pub key: Key,
    pub name: String,
    pub digits: String,
    sign: Key,
}

impl Saved {
    /// A new party with only its owner. None if the system has no random numbers, as in all the others.
    pub fn start(address: Address, start_key: Secret, now: u64) -> Option<Self> {
        let keys = Keys::new()?;
        let lists = Lists::start(keys.public, now, &keys.signing()).ok()?;
        Some(Self { start_key: Some(start_key), lists: Some(lists), to_open: true, ..Self::empty(address, keys) })
    }
    /// Asks to join a party. The name has to be one that [`Checks::name`] takes.
    pub fn ask(code: &Code, name: &str) -> Option<Self> {
        let keys = Keys::new()?;
        if name.is_empty() || name.len() > NAME {
            return None;
        }
        let content = [&keys.member().sign, name.as_bytes()].concat();
        let sealed = seal_request(&code.party, &keys, &code.owner.key, &code.secret, &content)?;
        let asking = Asking { owner: code.owner.sign, party: code.party, ticket: ticket(&code.secret), digits: digits(&sealed), sealed, sent: false };
        Some(Self { asking: Some(asking), ..Self::empty(code.address.clone(), keys) })
    }
    fn empty(address: Address, keys: Keys) -> Self {
        Self {
            address,
            given: None,
            before: None,
            start_key: None,
            keys,
            lists: None,
            asking: None,
            code: None,
            counter: 0,
            mine: None,
            others: vec![],
            asked: vec![],
            to_open: false,
            leaving: false,
            ends: false,
            paused: false,
            stopped: None,
            not_known_since: None,
        }
    }
    pub fn address(&self) -> &Address {
        &self.address
    }
    /// Another way to the same server. False, and nothing changes, if it has another key: the start key is only for this one.
    pub fn reach_at(&mut self, address: Address) -> bool {
        let same = address.key == self.address.key;
        if same {
            self.address = address;
        }
        same
    }
    /// From now on the party code says this place, while the app itself goes on as before. False if it cannot be right.
    pub fn give(&mut self, host: &str, port: u16) -> bool {
        let given = Address::new(host, port, self.address.key);
        let good = given.is_some();
        self.given = given.or(self.given.take());
        good
    }
    /// The place that the party code says.
    pub fn given(&self) -> &Address {
        self.given.as_ref().unwrap_or(&self.address)
    }
    fn home(&self) -> Option<Home> {
        let list = self.lists.as_ref()?;
        Some(Home { party: list.party(), owner: *list.owner()?, address: self.address.clone() })
    }
}

/// Which party this is, and where. A party code is compared with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    party: Party,
    owner: party_messages::Member,
    pub address: Address,
}
/// What a party code means to someone who is in a party already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// It is for another party, or not by the owner of this one.
    Other,
    /// This party is on another server now. Nobody follows it there, because all that a new address proves is this server's key.
    OtherServer,
    /// The server is where it was.
    No,
    Yes,
}
impl Home {
    pub fn moved(&self, code: &Code) -> Moved {
        if (code.party, code.owner) != (self.party, self.owner) {
            Moved::Other
        } else if code.address.key != self.address.key {
            Moved::OtherServer
        } else if code.address == self.address {
            Moved::No
        } else {
            Moved::Yes
        }
    }
}

/// How soon something has to be written to disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Save {
    #[default]
    No,
    /// What others shared. Losing it only means that it is sent again.
    Later,
    /// Before anything else is sent. After a crash, an owner would otherwise sign another list with the same number.
    Now,
}

pub(crate) struct Seat {
    pub(crate) saved: Saved,
    newcomers: Vec<Newcomer>,
    /// Members whose last state is in a newer format.
    newer: Vec<Key>,
    server: Option<Hello>,
    /// The server took this member in, on this connection.
    online: bool,
    /// The last message of someone who leaves, or of an owner who ended the party, was sent on this connection.
    said_goodbye: bool,
    /// Everything that waited on the server has arrived, also the lists in it. An owner signs nothing before that.
    caught_up: bool,
    /// Who said goodbye to the owner and is still on the list.
    gone: Vec<Key>,
    out: Vec<ToServer>,
    /// The state has to go to everyone.
    unsent: bool,
    sent_at: u64,
    pub(crate) save: Save,
}

impl Seat {
    pub fn new(saved: Saved) -> Self {
        Self { saved, newcomers: vec![], newer: vec![], server: None, online: false, said_goodbye: false, caught_up: false, gone: vec![], out: vec![], unsent: false, sent_at: 0, save: Save::No }
    }
    fn me(&self) -> Key {
        self.saved.keys.public
    }
    pub(crate) fn secret(&self) -> [u8; 32] {
        self.saved.keys.secret.0
    }
    fn list(&self) -> Option<&Lists> {
        self.saved.lists.as_ref()
    }
    fn is_owner(&self) -> bool {
        self.list().and_then(Lists::owner).is_some_and(|o| o.key == self.me())
    }
    fn ended(&self) -> bool {
        self.list().is_some_and(|l| l.members().is_empty())
    }
    pub(crate) fn stopped(&self) -> Option<Stop> {
        self.saved.stopped
    }
    /// How long to wait after the server did not know this member, in milliseconds.
    pub(crate) fn asks_again_after(&self, now: u64) -> u64 {
        let since = self.saved.not_known_since.map_or(0, |s| now.saturating_sub(s));
        if since < HOUR { HOUR / 12 } else { HOUR }
    }
    /// Whether the server answered with what was asked for.
    pub(crate) fn settled(&self) -> Option<Status> {
        match &self.saved.asking {
            _ if self.online => Some(Status::Online),
            Some(a) if a.sent => Some(Status::Waiting),
            _ => None,
        }
    }
    pub(crate) fn view(&self, status: Status, now: u64) -> View {
        let member = |m: &party_messages::Member| {
            let state = if m.key == self.me() { self.saved.mine.as_ref() } else { self.saved.others.iter().find(|o| o.key == m.key).map(|o| &o.last) };
            // Another computer's clock can be ahead.
            Member { key: m.key, state: state.map(|s| (s.content.clone(), s.at.min(now))), newer: self.newer.contains(&m.key), asked_as: self.saved.asked.iter().find(|a| a.key == m.key).map(|a| a.name.clone()) }
        };
        let list = self.list();
        View {
            status,
            home: self.saved.home(),
            me: self.me(),
            members: list.iter().flat_map(|l| l.members()).map(member).collect(),
            ready: self.caught_up && self.is_owner(),
            newcomers: self.newcomers.clone(),
            digits: self.saved.asking.as_ref().map(|a| a.digits.clone()),
            code: self.code(now),
            way: self.code_with(Secret([0; 32])),
            can_hand_over: self.is_owner() && list.is_some_and(Lists::can_hand_over),
            leaving: self.saved.leaving,
            server: self.server.map(|h| h.version),
        }
    }
    fn code(&self, now: u64) -> Option<(String, u64)> {
        let c = self.saved.code.as_ref().filter(|c| c.until > now)?;
        Some((self.code_with(c.secret.clone())?, c.until))
    }
    fn code_with(&self, secret: Secret) -> Option<String> {
        let party = self.list().filter(|_| self.is_owner())?.party();
        Some(Code { address: self.saved.given().clone(), party, owner: self.saved.keys.member(), secret }.to_text())
    }

    // What goes out

    fn say(&mut self, message: ToServer) {
        if self.online {
            self.out.push(message);
        }
    }
    pub(crate) fn take_out(&mut self) -> Vec<ToServer> {
        std::mem::take(&mut self.out)
    }
    /// The first messages on a new connection.
    pub(crate) fn hello(&mut self, app: Version) -> Vec<ToServer> {
        self.disconnected();
        std::iter::once(ToServer::Hello(Hello { format: FORMAT, version: app })).chain(self.first()).collect()
    }
    /// What this app wants from the server.
    pub(crate) fn first(&self) -> Option<ToServer> {
        match (&self.saved.asking, &self.saved.lists, &self.saved.start_key) {
            (Some(a), ..) if a.sent => Some(ToServer::Enter { party: a.party }),
            (Some(a), ..) => Some(ToServer::Ask { party: a.party, ticket: a.ticket, sealed: a.sealed.clone() }),
            (None, Some(lists), Some(key)) if self.saved.to_open => Some(ToServer::Open { start_key: key.0, lists: lists.clone() }),
            (None, Some(lists), _) => Some(ToServer::Enter { party: lists.party() }),
            (None, None, _) => None,
        }
    }
    pub(crate) fn disconnected(&mut self) {
        (self.server, self.online, self.said_goodbye, self.caught_up) = (None, false, false, false);
        self.out.clear();
        // The server names them again.
        self.newcomers.clear();
        self.gone.clear();
    }
    /// When the state may go out. None if there is nothing to send.
    pub(crate) fn sends_at(&self) -> Option<u64> {
        // Before that, someone could still get it whom a waiting list has taken off.
        let there = self.caught_up && self.unsent && !self.saved.leaving && self.saved.mine.is_some() && self.list().is_some_and(|l| l.members().len() > 1);
        there.then(|| self.sent_at.saturating_add(BETWEEN_STATES))
    }
    /// Seals the state for everyone, if it is time.
    pub(crate) fn send_state(&mut self, now: u64) {
        // After a clock was set back, waiting for the old time could take for ever.
        if self.sends_at().is_none_or(|at| at > now && self.sent_at <= now) {
            return;
        }
        let (Some(mine), Some(list)) = (&self.saved.mine, self.list()) else { return };
        let counter = now.max(self.saved.counter + 1);
        let bytes = list.to_bytes();
        let content = [&counter.to_be_bytes()[..], &mine.at.to_be_bytes(), &(bytes.len() as u16).to_be_bytes(), &bytes, &mine.content].concat();
        let others = list.members().iter().filter(|m| m.key != self.me());
        let sealed: Vec<_> = others.filter_map(|m| Some(ToServer::State { to: m.key, sealed: seal(Purpose::State, &list.party(), &self.saved.keys, &m.key, &content)? })).collect();
        self.out.extend(sealed);
        self.saved.counter = counter;
        (self.unsent, self.sent_at) = (false, now);
        self.save = self.save.max(Save::Later);
    }

    /// The server has shown that it has the key of this address.
    pub(crate) fn reached(&mut self) {
        if self.saved.before.take().is_some() {
            self.save = Save::Now;
        }
    }
    /// It did not, so after a move the other address has its turn.
    pub(crate) fn not_reached(&mut self) {
        if let Some(other) = &mut self.saved.before {
            std::mem::swap(other, &mut self.saved.address);
        }
    }

    // What the player does

    /// Goes on at the address in this code, which has to be of this party and this server. Only the address is taken from it.
    pub fn move_to(&mut self, code: &Code) {
        if self.saved.home().is_some_and(|h| h.moved(code) == Moved::Yes) && !self.is_owner() {
            let old = std::mem::replace(&mut self.saved.address, code.address.clone());
            // Of two moves in a row, the older address is the one that worked.
            self.saved.before.get_or_insert(old);
            self.save = Save::Now;
        }
    }
    pub fn give(&mut self, host: &str, port: u16) {
        if self.is_owner() && self.saved.give(host, port) {
            self.save = Save::Now;
        }
    }
    /// Shares this from now on. The same once more says that this member is still there. False if it is too long.
    pub fn share(&mut self, content: Vec<u8>, now: u64) -> bool {
        if content.len() > CONTENT {
            return false;
        }
        self.saved.mine = Some(Shared { at: now, content });
        self.unsent = true;
        self.save = self.save.max(Save::Later);
        true
    }
    /// Makes a code with which people can ask to join for a day. An older one stops working.
    pub fn new_code(&mut self, now: u64) {
        let room = self.list().is_some_and(|l| l.members().len() < MEMBERS);
        if self.is_owner()
            && room
            && let Some(secret) = Secret::random()
        {
            self.newcomers.clear();
            self.saved.code = Some(OpenCode { secret, until: now + DAY });
            self.save = Save::Now;
            self.say_code(now);
        }
    }
    /// Nobody can ask to join any more.
    pub fn stop_code(&mut self) {
        if self.is_owner() {
            self.newcomers.clear();
            self.saved.code = None;
            self.save = Save::Now;
            self.say(ToServer::NoCode);
        }
    }
    fn say_code(&mut self, now: u64) {
        match &self.saved.code {
            Some(c) if c.until > now => {
                let seconds = ((c.until - now).min(DAY) / 1000) as u32;
                let ticket = ticket(&c.secret);
                self.say(ToServer::Code { ticket, seconds });
            }
            // Those who asked in time still wait.
            Some(c) if c.until + WAITS > now => {}
            _ => self.stop_code(),
        }
    }
    pub fn let_in(&mut self, who: &Key, now: u64) {
        let Some(new) = self.newcomers.iter().find(|n| n.key == *who) else { return };
        let (member, name) = (party_messages::Member { key: new.key, sign: new.sign }, new.name.clone());
        let Some(list) = self.list() else { return };
        if self.sign([list.members(), &[member]].concat(), now) {
            self.saved.asked.push(AskedAs { key: *who, name });
            if self.list().is_some_and(|l| l.members().len() == MEMBERS) {
                self.stop_code();
            }
        }
    }
    pub fn decline(&mut self, who: &Key) {
        self.newcomers.retain(|n| n.key != *who);
        if self.is_owner() {
            self.say(ToServer::Decline { who: *who });
        }
    }
    /// Takes a member off the list, who also has the code. So people need a new one, if there was one.
    pub fn remove(&mut self, who: &Key, now: u64) {
        if self.take_off(who, now) && self.saved.code.is_some() {
            self.new_code(now);
        }
    }
    fn take_off(&mut self, who: &Key, now: u64) -> bool {
        let Some(list) = self.list().filter(|l| l.has(who) && *who != self.me()) else { return false };
        self.sign(list.members().iter().filter(|m| m.key != *who).copied().collect(), now)
    }
    pub fn hand_over(&mut self, to: &Key, now: u64) {
        let Some(list) = self.list().filter(|l| self.is_owner() && l.has(to) && *to != self.me()) else { return };
        if !self.caught_up || !list.can_hand_over() {
            return;
        }
        let mut members = list.members().to_vec();
        members.sort_by_key(|m| m.key != *to);
        // The code leads to this owner's key, and later only the new owner may stop it.
        self.stop_code();
        self.sign(members, now);
    }
    /// Signs the next list and tells everyone. False if this app may not, or it is no valid list.
    fn sign(&mut self, members: Vec<party_messages::Member>, now: u64) -> bool {
        if !self.is_owner() || !self.caught_up || self.saved.stopped.is_some() {
            return false;
        }
        let Some(Ok(next)) = self.list().map(|l| l.next(now, members, &self.saved.keys.signing())) else { return false };
        self.say(ToServer::List(next.clone()));
        self.saved.lists = Some(next);
        self.list_changed();
        true
    }
    /// Leaves the party, or takes the request back. An owner ends the party for everyone, unless it was handed over before.
    /// It is only over once the server was told, and then the status says [`Stop::Left`] or [`Stop::Ended`].
    pub fn leave(&mut self, now: u64) {
        if !self.saved.leaving {
            (self.saved.leaving, self.saved.ends) = (true, self.is_owner());
        }
        // The others have to be told.
        self.saved.paused = false;
        self.save = Save::Now;
        if let Some(asking) = &self.saved.asking {
            if asking.sent && self.server.is_some() {
                self.out.push(ToServer::Withdraw);
            }
            // If the server is not there, the request runs out by itself.
            self.saved.stopped = Some(Stop::Left);
        } else if self.saved.stopped.is_some() {
            // There is nobody left to tell.
            self.saved.stopped = Some(Stop::Left);
        }
        self.say_goodbye(now);
    }
    /// Tells the owner, or ends the party as its owner. Again on each connection, until the server has it.
    fn say_goodbye(&mut self, now: u64) {
        if !self.saved.leaving || !self.caught_up || self.said_goodbye || self.ended() {
            return;
        }
        // The owner can have handed the party to someone who was already on the way out. They never chose to end it, so it goes back.
        let back = self.list().filter(|l| self.is_owner() && !self.saved.ends && l.can_hand_over()).and_then(|l| l.members().get(1)).map(|m| m.key);
        if let Some(to) = back {
            self.hand_over(&to, now);
        }
        if self.is_owner() {
            self.sign(vec![], now);
        } else if let Some((list, owner)) = self.list().and_then(|l| Some((l, l.owner()?)))
            && let Some(sealed) = seal(Purpose::Goodbye, &list.party(), &self.saved.keys, &owner.key, GOODBYE)
        {
            self.say(ToServer::Leave { sealed });
        }
        self.said_goodbye = true;
    }
    /// Tries again after the server's word stopped it.
    pub fn again(&mut self) {
        if let Some(Stop::Refused(_) | Stop::OldServer | Stop::OldApp) = self.saved.stopped {
            (self.saved.stopped, self.saved.not_known_since) = (None, None);
            self.save = Save::Now;
        }
    }

    // What comes in

    /// Takes a message from the server, which could say anything. After an error the connection has to end.
    pub(crate) fn receive(&mut self, message: ToApp, now: u64, checks: &dyn Checks) -> Result<(), Bad> {
        if self.server.is_none() && !matches!(message, ToApp::Hello(_)) {
            return Err(Bad::Content);
        }
        match message {
            ToApp::Hello(h) => {
                if self.server.replace(h).is_some() {
                    return Err(Bad::Content);
                }
                if h.version < OLDEST_SERVER {
                    self.stop(Stop::OldServer);
                }
            }
            ToApp::Party(lists) => self.enter(&lists, now)?,
            ToApp::List(list) => {
                self.offer(&list);
                // This is also the server's word that it saved the end.
                if self.ended() && self.list() == Some(&list) {
                    self.stop(Stop::Ended);
                }
            }
            ToApp::Waiting => {
                let asking = self.saved.asking.as_mut().ok_or(Bad::Content)?;
                if !asking.sent {
                    asking.sent = true;
                    self.save = Save::Now;
                }
            }
            ToApp::State { from, sealed } => self.state(&from, &sealed, checks),
            ToApp::Request { from, sealed } => self.request(from, &sealed, now, checks),
            ToApp::Withdrawn { from } => self.newcomers.retain(|n| n.key != from),
            ToApp::Left { from, sealed } => {
                // Only the member's own seal counts, never the server's word.
                let sure = self.list().is_some_and(|l| l.has(&from) && open(Purpose::Goodbye, &l.party(), &self.saved.keys, &from, &sealed) == Opened::Content(GOODBYE.to_vec()));
                if sure && !self.gone.contains(&from) {
                    self.gone.push(from);
                    self.take_off_gone(now);
                }
            }
            ToApp::Refused(why) => self.refused(why, now),
            ToApp::Alive => {
                // The first one after the server let this app in. It was asked for after everything that waited there.
                if self.online && !self.caught_up {
                    self.caught_up = true;
                    self.take_off_gone(now);
                    self.say_goodbye(now);
                }
            }
        }
        Ok(())
    }
    fn take_off_gone(&mut self, now: u64) {
        if self.caught_up && self.is_owner() {
            std::mem::take(&mut self.gone).iter().for_each(|k| _ = self.take_off(k, now));
        }
    }
    fn stop(&mut self, why: Stop) {
        self.saved.stopped = Some(why);
        self.save = Save::Now;
    }
    /// The server says that this member is in the party, and shows who owns it.
    fn enter(&mut self, theirs: &Lists, now: u64) -> Result<(), Bad> {
        if let Some(asking) = &self.saved.asking {
            // A server could work with someone who owned the party before and signs a list of their own.
            if theirs.party() != asking.party || !theirs.was_owned_by(&asking.owner) || !theirs.members().contains(&self.saved.keys.member()) {
                return Err(Bad::List);
            }
            self.saved.asking = None;
            self.saved.lists = Some(theirs.clone());
            self.list_changed();
        }
        self.offer(theirs);
        let ours = self.list().ok_or(Bad::Content)?;
        if theirs.party() != ours.party() {
            return Err(Bad::List);
        }
        // The server went back to an older copy, or heard of a list later than this app.
        let news = (ours != theirs).then(|| ToServer::List(ours.clone()));
        if self.saved.stopped.is_some() {
            return Ok(());
        }
        self.online = true;
        if self.saved.not_known_since.take().is_some() {
            self.save = Save::Now;
        }
        // The server may have lost what it had.
        self.unsent = true;
        if self.saved.to_open {
            self.saved.to_open = false;
            self.save = Save::Now;
        }
        self.out.extend(news);
        if self.is_owner() {
            self.say_code(now);
        }
        // The answer comes after everything that waits for this app.
        self.say(ToServer::Alive);
        Ok(())
    }
    /// Takes a list if it is newer. A list proves by itself who may have signed it, so it does not matter where it is from.
    fn offer(&mut self, list: &Lists) {
        let Some(ours) = &mut self.saved.lists else { return };
        match ours.take(list) {
            Ok(true) => self.list_changed(),
            Ok(false) => {}
            Err(Bad::Split) => self.stop(Stop::TwoLists),
            Err(_) => {}
        }
    }
    fn list_changed(&mut self) {
        let Some(list) = &self.saved.lists else { return };
        self.saved.others.retain(|o| list.has(&o.key));
        self.saved.asked.retain(|a| list.has(&a.key));
        self.newcomers.retain(|n| !list.has(&n.key));
        self.newer.retain(|k| list.has(k));
        self.gone.retain(|k| list.has(k));
        let there = list.has(&self.saved.keys.public);
        // Each state carries the list, so that nobody can be kept from it.
        self.unsent = true;
        self.save = Save::Now;
        if there {
            if !self.is_owner() {
                self.newcomers.clear();
                self.saved.code = None;
                self.saved.asked.clear();
            }
        } else if self.ended() {
            // Whoever ended it waits until the server has saved that.
            if !self.saved.leaving {
                self.stop(Stop::Ended);
            }
        } else {
            self.stop(if self.saved.leaving { Stop::Left } else { Stop::Removed });
        }
    }
    fn state(&mut self, from: &Key, sealed: &[u8], checks: &dyn Checks) {
        let Some(party) = self.list().map(Lists::party).filter(|_| *from != self.me()) else { return };
        let content = match open(Purpose::State, &party, &self.saved.keys, from, sealed) {
            Opened::Content(c) => c,
            Opened::Newer => {
                // The format number is in the open, so this only shows a note.
                if self.list().is_some_and(|l| l.has(from)) && !self.newer.contains(from) {
                    self.newer.push(*from);
                }
                return;
            }
            Opened::Bad => return,
        };
        let read = || {
            let (counter, rest) = content.split_first_chunk()?;
            let (at, rest) = rest.split_first_chunk()?;
            let (length, rest) = rest.split_first_chunk()?;
            let (list, rest) = rest.split_at_checked(u16::from_be_bytes(*length).into())?;
            Some((u64::from_be_bytes(*counter), u64::from_be_bytes(*at), list, rest))
        };
        let Some((counter, at, list, rest)) = read() else { return };
        // It may be from someone that the server did not tell about, with the list that proves it.
        // Reading a list checks every signature in it, so not again for the one that this app has.
        if self.list().is_some_and(|l| l.to_bytes() != list) {
            let Ok(list) = Lists::from_bytes(list) else { return };
            self.offer(&list);
        }
        if self.saved.stopped.is_some() || !self.list().is_some_and(|l| l.has(from)) || rest.len() > CONTENT || !checks.state(rest) {
            return;
        }
        let other = Other { key: *from, counter, last: Shared { at, content: rest.to_vec() } };
        match self.saved.others.iter_mut().find(|o| o.key == *from) {
            Some(o) if o.counter >= counter => return,
            Some(o) => *o = other,
            None => self.saved.others.push(other),
        }
        self.newer.retain(|k| k != from);
        self.save = self.save.max(Save::Later);
    }
    fn request(&mut self, from: Key, sealed: &[u8], now: u64, checks: &dyn Checks) {
        let Some((list, code)) = self.list().zip(self.saved.code.as_ref().filter(|c| c.until + WAITS > now)).filter(|_| self.is_owner()) else { return };
        if self.newcomers.iter().any(|n| n.key == from) || self.newcomers.len() >= REQUESTS || list.has(&from) {
            return;
        }
        let read = |content: &[u8]| {
            let (sign, name) = content.split_first_chunk()?;
            let name = std::str::from_utf8(name).ok().filter(|n| !n.is_empty() && n.len() <= NAME && checks.name(n))?;
            let taken = list.members().iter().any(|m| m.sign == *sign);
            (!taken).then(|| Newcomer { key: from, name: name.to_owned(), digits: digits(sealed), sign: *sign })
        };
        match open_request(&list.party(), &self.saved.keys, &from, &code.secret, sealed) {
            Opened::Content(c) if let Some(new) = read(&c) => self.newcomers.push(new),
            // It would only take the place of someone who can be let in.
            _ => self.say(ToServer::Decline { who: from }),
        }
    }
    /// The server ends the connection. What it says proves nothing, so the keys stay in any case.
    fn refused(&mut self, why: Refusal, now: u64) {
        let gone = why == Refusal::NotMember;
        if gone && self.ended() {
            self.stop(Stop::Ended);
        } else if gone && self.saved.leaving {
            self.stop(Stop::Left);
        } else if let Some(asking) = self.saved.asking.as_mut().filter(|a| gone && a.sent) {
            // The server lost its files, so it has to be asked again.
            asking.sent = false;
            self.save = Save::Now;
        } else if gone && self.saved.start_key.is_some() && !self.saved.to_open {
            self.saved.to_open = true;
            self.save = Save::Now;
        } else if why == Refusal::Format {
            self.stop(if self.server.is_some_and(|h| h.format < FORMAT) { Stop::OldServer } else { Stop::OldApp });
        } else if gone && self.saved.asking.is_none() {
            // The server can have lost its files, and then the owner brings the party back.
            let since = *self.saved.not_known_since.get_or_insert(now);
            self.save = Save::Now;
            if now.saturating_sub(since) >= ASKS_AGAIN {
                self.stop(Stop::Refused(why));
            }
        } else if !why.may_pass() {
            self.stop(Stop::Refused(why));
        }
    }
}
