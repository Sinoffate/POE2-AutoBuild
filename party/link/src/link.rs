//! The connection, in threads of its own. One thread owns the [`Seat`] and sleeps until something happens. While there is a
//! connection, a second one reads from it.

use crate::code::Code;
use crate::seat::{Checks, Save, Saved, Seat, Status, Trouble, View};
use crate::{Key, Refusal, Version};
use party_messages::{Address, Bad, CONNECTION, FRAME, Purpose, ToApp, ToServer, frame_head, frame_length, prologue};
use snow::StatelessTransportState as Noise;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// For one address, and a name can have several.
const CONNECTING: Duration = Duration::from_secs(5);
/// What the tests make shorter.
#[derive(Clone, Copy)]
pub(crate) struct Times {
    /// How long the server may take for a step of the handshake, or to take a message.
    pub answer: Duration,
    /// Between two signs of life. The server answers nothing else for sure, so they go out whatever else is said.
    pub alive: Duration,
    /// Without a word for this long, the connection is lost. Two signs of life went unanswered then.
    pub silence: Duration,
}
const TIMES: Times = Times { answer: Duration::from_secs(10), alive: Duration::from_secs(30), silence: Duration::from_secs(75) };
/// What the server may say in a second. The rest waits on the line.
const FRAMES_A_SECOND: u32 = 50;
/// States that others shared are only written this often.
const SAVING: Duration = Duration::from_secs(60);
const FIRST_WAIT: u64 = 2;
const LONGEST_WAIT: u64 = 300;
/// After this long, a connection counts as a good one, and the waits start from the beginning.
const GOOD: Duration = Duration::from_secs(60);

/// What the app does for its connection. It is called on the connection's own thread.
pub trait App: Checks + Send + 'static {
    /// Writes it to `party.json`. True only when it is on disk, because nothing is sent before that.
    fn save(&mut self, saved: &Saved) -> bool;
    /// Something changed that the page shows.
    fn show(&mut self, view: View);
}

type Act = Box<dyn FnOnce(&mut Seat, u64) + Send>;
enum Event {
    Act(Act),
    Pause(bool),
    Again,
    Close,
    /// The number says which try it belongs to, because an older one can still have something to say.
    Up(u64, Wire),
    /// The reader waits until this was dealt with.
    Got(u64, ToApp, SyncSender<()>),
    Lost(u64, Trouble),
}

/// A party that this app is in. Dropping it ends the connection, and saves what is new.
pub struct Link {
    events: Sender<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Link {
    /// Connects, unless it is paused. `version` is the app's own.
    pub fn new(saved: Saved, version: Version, app: impl App) -> io::Result<Self> {
        Self::with(saved, version, app, TIMES)
    }
    pub(crate) fn with(saved: Saved, version: Version, app: impl App, times: Times) -> io::Result<Self> {
        let (events, inbox) = channel();
        let own = events.clone();
        let thread = thread::Builder::new().name("party".into()).spawn(move || Running::new(saved, version, app, times, own).run(&inbox))?;
        Ok(Self { events, thread: Some(thread) })
    }
    fn act(&self, act: impl FnOnce(&mut Seat, u64) + Send + 'static) {
        _ = self.events.send(Event::Act(Box::new(act)));
    }
    /// What this member shares from now on. The others see by the time of the last one who is there, so the app calls this
    /// about once a minute, also with the same as before. At most [`crate::CONTENT`] bytes, or else nothing changes.
    pub fn share(&self, content: Vec<u8>) {
        self.act(move |s, now| _ = s.share(content, now));
    }
    /// Has the app save soon, because of something of its own that it keeps beside this.
    pub fn save(&self) {
        self.act(|s, _| s.save = Save::Now);
    }
    pub fn pause(&self, on: bool) {
        _ = self.events.send(Event::Pause(on));
    }
    /// Tries now: instead of waiting for the next time, or after a stop that only the server caused.
    pub fn again(&self) {
        _ = self.events.send(Event::Again);
    }
    /// Leaves the party, or ends it as its owner. The server is told now, whatever the app waits for.
    pub fn leave(&self) {
        self.act(|s, now| s.leave(now));
        self.again();
    }

    /// Follows the server to the address in this code, if it is of this party and this server.
    pub fn move_to(&self, code: Code) {
        self.act(move |s, _| s.move_to(&code));
        self.again();
    }
    /// The server on this computer has another port now. Nothing changes if it has another key.
    pub fn reach_at(&self, address: Address) {
        self.act(|s, _| {
            if s.saved.reach_at(address) {
                s.save = Save::Now;
            }
        });
        self.again();
    }
    /// From now on the party code says this place. Only for the owner.
    pub fn give(&self, host: String, port: u16) {
        self.act(move |s, _| s.give(&host, port));
    }

    // Only the owner can do these, while the view says `ready`. Otherwise nothing happens.

    pub fn new_code(&self) {
        self.act(|s, now| s.new_code(now));
    }
    pub fn stop_code(&self) {
        self.act(|s, _| s.stop_code());
    }
    pub fn let_in(&self, who: Key) {
        self.act(move |s, now| s.let_in(&who, now));
    }
    pub fn decline(&self, who: Key) {
        self.act(move |s, _| s.decline(&who));
    }
    pub fn remove(&self, who: Key) {
        self.act(move |s, now| s.remove(&who, now));
    }
    pub fn hand_over(&self, to: Key) {
        self.act(move |s, now| s.hand_over(&to, now));
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        _ = self.events.send(Event::Close);
        if let Some(t) = self.thread.take() {
            _ = t.join();
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
/// The wait after this many failed tries in a row, in milliseconds. Up to a quarter more by chance, so that a party does not
/// come back all at once.
pub(crate) fn wait(tries: u32) -> u64 {
    let seconds = FIRST_WAIT.saturating_mul(1u64.checked_shl(tries).unwrap_or(u64::MAX)).min(LONGEST_WAIT);
    let mut chance = [0; 2];
    _ = getrandom::fill(&mut chance);
    seconds * 1000 + seconds * 250 * u64::from(u16::from_be_bytes(chance)) / u64::from(u16::MAX)
}

/// The writing end of a connection.
struct Wire {
    stream: TcpStream,
    noise: Arc<Noise>,
    sent: u64,
    answer: Duration,
}
impl Wire {
    fn send(&mut self, message: &ToServer) -> Option<()> {
        let bytes = message.to_bytes();
        let mut frame = vec![0; 2 + bytes.len() + party_messages::TAG];
        let n = self.noise.write_message(self.sent, &bytes, &mut frame[2..]).ok()?;
        self.sent += 1;
        frame[..2].copy_from_slice(&frame_head(n).ok()?);
        write_within(&mut self.stream, &frame[..2 + n], self.answer).ok()
    }
}
/// One limit for all of it. The system's own limit starts again with each byte that a slow server takes, and closing the app
/// waits for this.
pub(crate) fn write_within(stream: &mut TcpStream, mut bytes: &[u8], limit: Duration) -> io::Result<()> {
    let start = Instant::now();
    while !bytes.is_empty() {
        let left = limit.checked_sub(start.elapsed()).filter(|l| !l.is_zero()).ok_or(io::ErrorKind::TimedOut)?;
        stream.set_write_timeout(Some(left))?;
        match stream.write(bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
impl Drop for Wire {
    fn drop(&mut self) {
        _ = self.stream.shutdown(Shutdown::Both);
    }
}

enum Line {
    /// Not in a try and not waiting for one.
    Off,
    Connecting,
    Up {
        wire: Wire,
        since: Instant,
        alive: Instant,
    },
    Waiting {
        why: Trouble,
        until: Instant,
        /// The same as a time that can be shown.
        again: u64,
    },
}

struct Running<A> {
    seat: Seat,
    version: Version,
    app: A,
    times: Times,
    events: Sender<Event>,
    line: Line,
    /// The number of the present try.
    id: u64,
    tries: u32,
    quick: bool,
    saved_at: Instant,
    shown: Option<View>,
}

impl<A: App> Running<A> {
    fn new(saved: Saved, version: Version, app: A, times: Times, events: Sender<Event>) -> Self {
        Self { seat: Seat::new(saved), version, app, times, events, line: Line::Off, id: 0, tries: 0, quick: false, saved_at: Instant::now(), shown: None }
    }
    fn run(mut self, inbox: &Receiver<Event>) {
        // New keys have to be on disk before the server knows them.
        self.seat.save = Save::Now;
        loop {
            self.settle();
            let event = match self.wakes() {
                Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match event {
                Ok(Event::Act(act)) => act(&mut self.seat, now()),
                Ok(Event::Pause(on)) => {
                    self.seat.saved.paused = on;
                    self.seat.save = Save::Now;
                    self.tries = 0;
                }
                Ok(Event::Again) => {
                    self.seat.again();
                    self.tries = 0;
                    if let Line::Waiting { until, .. } = &mut self.line {
                        *until = Instant::now();
                    }
                }
                Ok(Event::Up(id, wire)) if id == self.id => self.up(wire),
                Ok(Event::Got(id, message, done)) if id == self.id => {
                    self.got(message);
                    _ = done.send(());
                }
                Ok(Event::Lost(id, why)) if id == self.id => self.lost(why),
                // From an older try. Dropping what it holds ends it.
                Ok(Event::Up(..) | Event::Got(..) | Event::Lost(..)) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Event::Close) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.hang_up();
        if self.seat.save != Save::No {
            self.app.save(&self.seat.saved);
        }
    }

    /// The next time that something is due without an event.
    fn wakes(&self) -> Option<Instant> {
        let line = match &self.line {
            Line::Up { alive, .. } => Some(*alive),
            Line::Waiting { until, .. } => Some(*until),
            Line::Off | Line::Connecting => None,
        };
        let state = self.seat.sends_at().map(|at| Instant::now() + Duration::from_millis(at.saturating_sub(now()).min(60_000)));
        let save = (self.seat.save == Save::Later).then(|| self.saved_at + SAVING);
        [line, state, save].into_iter().flatten().min()
    }

    /// Does everything that is due: saves, sends, connects, and shows what changed. In this order.
    fn settle(&mut self) {
        self.seat.send_state(now());
        let due = match self.seat.save {
            Save::Now => true,
            Save::Later => self.saved_at.elapsed() >= SAVING,
            Save::No => false,
        };
        if due {
            self.saved_at = Instant::now();
            if self.app.save(&self.seat.saved) {
                self.seat.save = Save::No;
            } else if self.seat.save == Save::Now {
                // It is tried again before the next connection.
                self.lost(Trouble::NotSaved);
            }
        }
        let mut out = self.seat.take_out();
        if let Line::Up { wire, alive, .. } = &mut self.line {
            if *alive <= Instant::now() {
                out.push(ToServer::Alive);
            }
            if out.contains(&ToServer::Alive) {
                *alive = Instant::now() + self.times.alive;
            }
            if out.iter().try_for_each(|m| wire.send(m)).is_none() {
                self.lost(Trouble::Lost);
            }
        }
        if self.seat.saved.paused || self.seat.stopped().is_some() {
            self.hang_up();
        } else if self.seat.save != Save::Now {
            match &self.line {
                Line::Waiting { until, .. } if *until > Instant::now() => {}
                Line::Off | Line::Waiting { .. } => self.connect(),
                Line::Connecting | Line::Up { .. } => {}
            }
        } else if let Line::Waiting { until, .. } = &self.line
            && *until <= Instant::now()
        {
            // Still not saved. Without this it would be tried without a pause.
            self.lost(Trouble::NotSaved);
        }
        let view = self.seat.view(self.status(), now());
        if self.shown.as_ref() != Some(&view) {
            self.app.show(view.clone());
            self.shown = Some(view);
        }
    }
    fn status(&self) -> Status {
        if let Some(why) = self.seat.stopped() {
            return Status::Stopped(why);
        }
        match &self.line {
            _ if self.seat.saved.paused => Status::Paused,
            Line::Waiting { why, again, .. } => Status::Offline { why: *why, again: *again },
            Line::Up { .. } => self.seat.settled().unwrap_or(Status::Connecting),
            Line::Off | Line::Connecting => Status::Connecting,
        }
    }

    fn connect(&mut self) {
        self.id += 1;
        let (id, times, events, address, secret) = (self.id, self.times, self.events.clone(), self.seat.saved.address().clone(), self.seat.secret());
        let reader = thread::Builder::new().name("party reader".into()).spawn(move || {
            let why = read(id, times, &events, &address, &secret);
            _ = events.send(Event::Lost(id, why));
        });
        match reader {
            Ok(_) => self.line = Line::Connecting,
            Err(_) => self.lost(Trouble::NoAnswer),
        }
    }
    fn up(&mut self, mut wire: Wire) {
        self.seat.reached();
        if self.seat.hello(self.version).iter().try_for_each(|m| wire.send(m)).is_none() {
            return self.lost(Trouble::Lost);
        }
        self.line = Line::Up { wire, since: Instant::now(), alive: Instant::now() + self.times.alive };
    }
    fn got(&mut self, message: ToApp) {
        let refused = if let ToApp::Refused(why) = message { Some(why) } else { None };
        let before = self.seat.first();
        if self.seat.receive(message, now(), &self.app).is_err() {
            self.lost(Trouble::Damaged);
        } else if let Some(why) = refused {
            // The next connection asks for something else, such as to open the party again.
            self.quick = self.seat.first() != before;
            self.lost(Trouble::Refused(why));
        }
    }
    fn hang_up(&mut self) {
        // What the reader of the old connection still has to say does not count any more.
        self.id += 1;
        self.line = Line::Off;
        self.seat.disconnected();
    }
    fn lost(&mut self, why: Trouble) {
        if matches!(&self.line, Line::Up { since, .. } if since.elapsed() >= GOOD) {
            self.tries = 0;
        }
        self.hang_up();
        if matches!(why, Trouble::NoAnswer | Trouble::OtherServer) {
            self.seat.not_reached();
        }
        let wait = match why {
            Trouble::Refused(Refusal::NotMember) if !self.quick => self.seat.asks_again_after(now()),
            _ => wait(self.tries),
        };
        self.tries = self.tries.saturating_add(1);
        self.line = Line::Waiting { why, until: Instant::now() + Duration::from_millis(wait), again: now() + wait };
    }
}

/// Connects and reads until the connection ends. Returns why it did.
fn read(id: u64, times: Times, events: &Sender<Event>, address: &Address, secret: &[u8; 32]) -> Trouble {
    let Some(mut stream) = dial(address, times.answer) else { return Trouble::NoAnswer };
    let noise = match shake_hands(&mut stream, address, secret) {
        Ok(noise) => noise,
        // This says nothing about its key.
        Err(e) if [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock].contains(&e.kind()) => return Trouble::NoAnswer,
        Err(_) => return Trouble::OtherServer,
    };
    let noise = Arc::new(noise);
    let Ok(writer) = stream.try_clone() else { return Trouble::Lost };
    if stream.set_read_timeout(Some(times.silence)).is_err() || events.send(Event::Up(id, Wire { stream: writer, noise: noise.clone(), sent: 0, answer: times.answer })).is_err() {
        return Trouble::Lost;
    }
    let (mut second, mut frames) = (Instant::now(), 0);
    for number in 0.. {
        if frames == FRAMES_A_SECOND {
            thread::sleep(Duration::from_secs(1).saturating_sub(second.elapsed()));
        }
        if second.elapsed() >= Duration::from_secs(1) {
            (second, frames) = (Instant::now(), 0);
        }
        frames += 1;
        let frame = match read_frame(&mut stream) {
            Ok(Ok(frame)) => frame,
            Ok(Err(_)) => return Trouble::Damaged,
            Err(_) => return Trouble::Lost,
        };
        let mut message = vec![0; frame.len()];
        let Ok(n) = noise.read_message(number, &frame, &mut message) else { return Trouble::Damaged };
        let Ok(message) = ToApp::from_bytes(&message[..n]) else { return Trouble::Damaged };
        let (done, wait) = sync_channel(1);
        if events.send(Event::Got(id, message, done)).is_err() || wait.recv().is_err() {
            break;
        }
    }
    Trouble::Lost
}
fn read_frame(stream: &mut TcpStream) -> io::Result<Result<Vec<u8>, Bad>> {
    let mut head = [0; 2];
    stream.read_exact(&mut head)?;
    let length = match frame_length(head) {
        Ok(n) => n,
        Err(bad) => return Ok(Err(bad)),
    };
    let mut frame = vec![0; length];
    stream.read_exact(&mut frame)?;
    Ok(Ok(frame))
}
fn dial(address: &Address, answer: Duration) -> Option<TcpStream> {
    // A name with very many addresses should not keep this busy for long.
    let all = (address.host(), address.port()).to_socket_addrs().ok()?.take(4);
    let stream = all.into_iter().find_map(|a| TcpStream::connect_timeout(&a, CONNECTING).ok())?;
    stream.set_nodelay(true).ok()?;
    stream.set_read_timeout(Some(answer)).ok()?;
    stream.set_write_timeout(Some(answer)).ok()?;
    Some(stream)
}
/// An error if it is not the server with the key from the address. Nothing that means anything is sent before that is sure.
fn shake_hands(stream: &mut TcpStream, address: &Address, secret: &[u8; 32]) -> io::Result<Noise> {
    let wrong = |_| io::Error::from(io::ErrorKind::InvalidData);
    let about = prologue(Purpose::Connection, &[0; 32], 1);
    let noise = CONNECTION.parse().and_then(|c| snow::Builder::new(c).prologue(&about)?.local_private_key(secret)?.remote_public_key(&address.key)?.build_initiator());
    let mut noise = noise.map_err(wrong)?;
    let mut buffer = vec![0; FRAME];
    while !noise.is_handshake_finished() {
        if noise.is_my_turn() {
            let n = noise.write_message(&[], &mut buffer).map_err(wrong)?;
            let head = frame_head(n).map_err(|_| io::ErrorKind::InvalidData)?;
            stream.write_all(&[&head, &buffer[..n]].concat())?;
        } else {
            let frame = read_frame(stream)?.map_err(|_| io::ErrorKind::InvalidData)?;
            if noise.read_message(&frame, &mut buffer).map_err(wrong)? != 0 {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
    }
    noise.into_stateless_transport_mode().map_err(wrong)
}
