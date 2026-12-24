use crate::bytes::Reader;
use crate::{Bad, Key, Lists, Party, SEALED_NOTE, SEALED_STATE};

/// Of the app or the server, such as 2.0.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16, pub u16, pub u16);
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The first message of each side. This one keeps its form in every later format, so that both can say who is too old.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    /// The newest format that the sender knows. The connection uses the lower one of the two, or ends if that is too old.
    pub format: u8,
    pub version: Version,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToServer {
    Hello(Hello),
    /// Starts a party, or brings it back to a server that lost its files. From anyone on the list.
    /// If the server has the party already, this is the same as `Enter` and then `List`, and the start key does not matter.
    Open {
        start_key: [u8; 32],
        lists: Lists,
    },
    /// Comes back to a party as a member, or to see if a request was answered.
    /// The answer is `Party`, and then everything that waits for this app, or else `Waiting` or `Refused`.
    Enter {
        party: Party,
    },
    /// Asks to join. The answer is `Waiting` or `Refused`.
    Ask {
        party: Party,
        ticket: [u8; 32],
        sealed: Vec<u8>,
    },
    /// Takes the request back. The answer is `Refused` with [`Refusal::NotMember`].
    Withdraw,

    /// A newer list, from anyone on the list that the server has, because only the signature counts. The answer is `List` once it is
    /// saved, with the newest one that the server knows.
    List(Lists),
    /// Lets people ask to join for this many seconds, at most a day. Only from the owner. A handover ends it.
    ///
    /// The ticket comes from the secret in the party code and does not give it away. Another ticket turns away
    /// everyone who waits with the old one. The same one again changes nothing, so the owner sends it on each connection.
    Code {
        ticket: [u8; 32],
        seconds: u32,
    },
    /// Nobody can ask to join any more, and everyone who waits is turned away. Only from the owner.
    NoCode,
    /// Says no to one request, only from the owner. Letting someone in is a new list with them on it.
    Decline {
        who: Key,
    },

    /// What this member shares, sealed for one other. The server keeps the last one.
    State {
        to: Key,
        sealed: Vec<u8>,
    },
    /// Leaves the party, with a message for the owner. The server deletes what waits from and for this member. The answer is
    /// `Refused` with [`Refusal::NotMember`], also on every later connection.
    Leave {
        sealed: Vec<u8>,
    },
    /// A sign of life. The answer is the same, and comes after everything that waited for this app.
    Alive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToApp {
    Hello(Hello),
    /// The answer to `Open` and `Enter`. What waits for this app comes right after it.
    Party(Lists),
    /// There is a newer list, or the server saved the one that this app sent. Whoever is no longer on it gets `Refused` instead,
    /// but when the party ends, all who were in it get that last list.
    List(Lists),
    /// The request is with the server, and the owner has not answered yet.
    Waiting,
    /// What another member shares.
    State {
        from: Key,
        sealed: Vec<u8>,
    },
    /// Someone asks to join. Only for the owner.
    Request {
        from: Key,
        sealed: Vec<u8>,
    },
    /// That request is gone. Only for the owner.
    Withdrawn {
        from: Key,
    },
    /// A member's message that they leave. Only for the owner, and again on each connection until a list is without them.
    Left {
        from: Key,
        sealed: Vec<u8>,
    },
    /// The last message before the server ends the connection.
    Refused(Refusal),
    Alive,
}

/// Nothing in here is proven, because a server could say anything. So the app never deletes its keys because of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Refusal {
    /// The formats have nothing in common. The server's `Hello` says who is too old.
    Format = 1,
    StartKey = 2,
    /// Too many wrong start keys came from this address.
    Pause = 3,
    /// The server has all the parties it takes.
    ServerFull = 4,
    /// Not on the list, or there is no such party. The server does not say which.
    NotMember = 5,
    /// The code is too old, was replaced, or belongs to no party here. The server does not say which.
    Code = 6,
    /// Too many are waiting already, in all or from this address.
    WaitingFull = 7,
    /// The owner said no.
    Declined = 8,
    /// The list contradicts the one that the server has, see [`Bad::Split`].
    List = 9,
    /// Only the owner may do this.
    NotOwner = 10,
    /// Six members are in the party already.
    PartyFull = 11,
    /// The same member connected again, so this older connection ends.
    Replaced = 12,
    /// The server stops, for example to be updated.
    Stopping = 13,
    /// A message that the server could not read, or not at this point.
    Message = 14,
}
impl Refusal {
    const ALL: [Self; 14] = {
        use Refusal::*;
        [Format, StartKey, Pause, ServerFull, NotMember, Code, WaitingFull, Declined, List, NotOwner, PartyFull, Replaced, Stopping, Message]
    };
    /// Whether trying again later can help without anyone doing something.
    pub fn may_pass(self) -> bool {
        matches!(self, Self::Pause | Self::ServerFull | Self::WaitingFull | Self::Stopping)
    }
}

fn hello(r: &mut Reader) -> Result<Hello, Bad> {
    let hello = Hello { format: r.u8()?, version: Version(r.u16()?, r.u16()?, r.u16()?) };
    // Whatever a later format adds here is of no use to this one.
    r.0 = &[];
    if hello.format == 0 { Err(Bad::Content) } else { Ok(hello) }
}
fn message(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![kind];
    parts.iter().for_each(|p| out.extend(*p));
    out
}
fn say(h: &Hello) -> Vec<u8> {
    let Version(a, b, c) = h.version;
    message(HELLO, &[&[h.format], &a.to_be_bytes(), &b.to_be_bytes(), &c.to_be_bytes()])
}
/// The same number in both directions and all formats.
const HELLO: u8 = 1;

impl ToServer {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Hello(h) => say(h),
            Self::Open { start_key, lists } => message(2, &[start_key, &lists.to_bytes()]),
            Self::Enter { party } => message(3, &[party]),
            Self::Ask { party, ticket, sealed } => message(4, &[party, ticket, sealed]),
            Self::Withdraw => message(5, &[]),
            Self::List(l) => message(6, &[&l.to_bytes()]),
            Self::Code { ticket, seconds } => message(7, &[ticket, &seconds.to_be_bytes()]),
            Self::NoCode => message(8, &[]),
            Self::Decline { who } => message(9, &[who]),
            Self::State { to, sealed } => message(10, &[to, sealed]),
            Self::Leave { sealed } => message(11, &[sealed]),
            Self::Alive => message(12, &[]),
        }
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Bad> {
        let mut r = Reader(bytes);
        let it = match r.u8()? {
            HELLO => Self::Hello(hello(&mut r)?),
            2 => Self::Open { start_key: r.array()?, lists: Lists::read(&mut r)? },
            3 => Self::Enter { party: r.array()? },
            4 => Self::Ask { party: r.array()?, ticket: r.array()?, sealed: r.rest(SEALED_NOTE)? },
            5 => Self::Withdraw,
            6 => Self::List(Lists::read(&mut r)?),
            7 => Self::Code { ticket: r.array()?, seconds: r.u32()? },
            8 => Self::NoCode,
            9 => Self::Decline { who: r.array()? },
            10 => Self::State { to: r.array()?, sealed: r.rest(SEALED_STATE)? },
            11 => Self::Leave { sealed: r.rest(SEALED_NOTE)? },
            12 => Self::Alive,
            _ => return Err(Bad::Content),
        };
        r.end().map(|()| it)
    }
}

impl ToApp {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Hello(h) => say(h),
            Self::Party(l) => message(2, &[&l.to_bytes()]),
            Self::List(l) => message(3, &[&l.to_bytes()]),
            Self::Waiting => message(4, &[]),
            Self::State { from, sealed } => message(5, &[from, sealed]),
            Self::Request { from, sealed } => message(6, &[from, sealed]),
            Self::Withdrawn { from } => message(7, &[from]),
            Self::Left { from, sealed } => message(8, &[from, sealed]),
            Self::Refused(why) => message(9, &[&[*why as u8]]),
            Self::Alive => message(10, &[]),
        }
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Bad> {
        let mut r = Reader(bytes);
        let it = match r.u8()? {
            HELLO => Self::Hello(hello(&mut r)?),
            2 => Self::Party(Lists::read(&mut r)?),
            3 => Self::List(Lists::read(&mut r)?),
            4 => Self::Waiting,
            5 => Self::State { from: r.array()?, sealed: r.rest(SEALED_STATE)? },
            6 => Self::Request { from: r.array()?, sealed: r.rest(SEALED_NOTE)? },
            7 => Self::Withdrawn { from: r.array()? },
            8 => Self::Left { from: r.array()?, sealed: r.rest(SEALED_NOTE)? },
            9 => {
                let why = r.u8()?;
                Self::Refused(Refusal::ALL.into_iter().find(|w| *w as u8 == why).ok_or(Bad::Content)?)
            }
            10 => Self::Alive,
            _ => return Err(Bad::Content),
        };
        r.end().map(|()| it)
    }
}
