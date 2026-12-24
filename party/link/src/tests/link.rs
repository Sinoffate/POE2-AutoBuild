//! The real connection, over this computer's own network.

use super::{APP, NOW, Readable, START_KEY, Server};
use crate::link::{Times, write_within};
use crate::{App, Checks, Code, Link, Refusal, Saved, Secret, Status, Stop, Trouble, View};
use party_messages::{Address, CONNECTION, FRAME, Key, Purpose, ToApp, ToServer, frame_head, frame_length, prologue};
use snow::StatelessTransportState as Noise;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Line {
    stream: TcpStream,
    noise: Arc<Noise>,
    sent: u64,
}
impl Line {
    fn send(&mut self, bytes: &[u8]) {
        let mut out = vec![0; FRAME];
        let n = self.noise.write_message(self.sent, bytes, &mut out).unwrap();
        self.sent += 1;
        _ = self.stream.write_all(&[&frame_head(n).unwrap(), &out[..n]].concat());
    }
}
struct Inner {
    server: Server,
    lines: HashMap<Key, Line>,
    /// How many ever connected.
    count: usize,
}
#[derive(Clone)]
struct Host {
    inner: Arc<Mutex<Inner>>,
    address: Address,
}

fn frame(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut head = [0; 2];
    stream.read_exact(&mut head).ok()?;
    let mut frame = vec![0; frame_length(head).ok()?];
    stream.read_exact(&mut frame).ok()?;
    Some(frame)
}

impl Host {
    fn new() -> Self {
        let keys = snow::Builder::new(CONNECTION.parse().unwrap()).generate_keypair().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = Address::new("127.0.0.1", listener.local_addr().unwrap().port(), keys.public.try_into().unwrap()).unwrap();
        let host = Self { inner: Arc::new(Mutex::new(Inner { server: Server::new(START_KEY), lines: HashMap::new(), count: 0 })), address };
        let (this, private) = (host.clone(), keys.private);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (this, private) = (this.clone(), private.clone());
                thread::spawn(move || this.serve(stream.unwrap(), &private));
            }
        });
        host
    }
    fn serve(&self, mut stream: TcpStream, private: &[u8]) -> Option<()> {
        self.inner.lock().unwrap().count += 1;
        let about = prologue(Purpose::Connection, &[0; 32], 1);
        let mut noise = snow::Builder::new(CONNECTION.parse().unwrap()).prologue(&about).unwrap().local_private_key(private).unwrap().build_responder().unwrap();
        let mut out = vec![0; FRAME];
        while !noise.is_handshake_finished() {
            if noise.is_my_turn() {
                let n = noise.write_message(&[], &mut out).unwrap();
                stream.write_all(&[&frame_head(n).unwrap(), &out[..n]].concat()).ok()?;
            } else {
                assert_eq!(noise.read_message(&frame(&mut stream)?, &mut out).ok()?, 0, "nothing is sent inside the handshake");
            }
        }
        let who: Key = noise.get_remote_static().unwrap().try_into().unwrap();
        let noise = Arc::new(noise.into_stateless_transport_mode().unwrap());
        {
            let mut inner = self.inner.lock().unwrap();
            inner.lines.insert(who, Line { stream: stream.try_clone().unwrap(), noise: noise.clone(), sent: 0 });
            inner.server.connect(who);
        }
        for number in 0.. {
            let Some(frame) = frame(&mut stream) else { break };
            let n = noise.read_message(number, &frame, &mut out).unwrap();
            let message = ToServer::from_bytes(&out[..n]).unwrap();
            let Inner { server, lines, .. } = &mut *self.inner.lock().unwrap();
            server.hear(who, message);
            for (key, line) in lines.iter_mut() {
                for message in server.says(key) {
                    line.send(&message.to_bytes());
                    if matches!(message, ToApp::Refused(_)) {
                        _ = line.stream.shutdown(Shutdown::Both);
                    }
                }
            }
        }
        Some(())
    }
    /// Ends every connection.
    fn cut(&self) {
        self.inner.lock().unwrap().lines.values().for_each(|l| _ = l.stream.shutdown(Shutdown::Both));
    }
    fn count(&self) -> usize {
        self.inner.lock().unwrap().count
    }
}

struct Player {
    link: Option<Link>,
    views: Receiver<View>,
    now: Option<View>,
    file: Arc<Mutex<String>>,
}
struct Page {
    views: Sender<View>,
    file: Arc<Mutex<String>>,
    saves: bool,
}
impl Checks for Page {
    fn name(&self, name: &str) -> bool {
        Readable.name(name)
    }
    fn state(&self, content: &[u8]) -> bool {
        Readable.state(content)
    }
}
impl App for Page {
    fn save(&mut self, saved: &Saved) -> bool {
        *self.file.lock().unwrap() = serde_json::to_string(saved).unwrap();
        self.saves
    }
    fn show(&mut self, view: View) {
        _ = self.views.send(view);
    }
}
impl Player {
    fn new(saved: Saved, saves: bool) -> Self {
        let long = Duration::from_secs(20);
        Self::with(saved, saves, Times { answer: long, alive: long, silence: long * 2 })
    }
    fn with(saved: Saved, saves: bool, times: Times) -> Self {
        let (views, inbox) = channel();
        let file = Arc::new(Mutex::new(String::new()));
        let link = Link::with(saved, APP, Page { views, file: file.clone(), saves }, times).unwrap();
        Self { link: Some(link), views: inbox, now: None, file }
    }
    fn start(host: &Host) -> Self {
        Self::new(Saved::start(host.address.clone(), Secret(START_KEY), NOW).unwrap(), true)
    }
    fn link(&self) -> &Link {
        self.link.as_ref().unwrap()
    }
    /// Waits until the page shows it.
    fn until(&mut self, what: &str, is: impl Fn(&View) -> bool) -> View {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(v) = self.now.as_ref().filter(|v| is(v)) {
                return v.clone();
            }
            match self.views.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(v) => self.now = Some(v),
                Err(_) => panic!("never: {what}, but {:?}", self.now.as_ref().map(|v| v.status)),
            }
        }
    }
    fn online(&mut self) -> View {
        self.until("online", |v| v.status == Status::Online)
    }
}
fn has(view: &View, text: &str) -> bool {
    view.members.iter().any(|m| m.state.as_ref().is_some_and(|(s, _)| s == text.as_bytes()))
}

#[test]
fn two_apps_meet_and_come_back() {
    let host = Host::new();
    let mut owner = Player::start(&host);
    owner.until("ready", |v| v.ready);
    owner.link().new_code();
    let code = Code::read(&owner.until("a code", |v| v.code.is_some()).code.unwrap().0).unwrap();
    let mut friend = Player::new(Saved::ask(&code, "Friend").unwrap(), true);
    let digits = friend.until("waiting", |v| v.status == Status::Waiting).digits.unwrap();
    let new = owner.until("a newcomer", |v| !v.newcomers.is_empty()).newcomers.remove(0);
    assert_eq!((new.name.as_str(), &new.digits), ("Friend", &digits));
    owner.link().let_in(new.key);
    friend.online();
    owner.link().share(b"from the owner".to_vec());
    friend.link().share(b"from the friend".to_vec());
    friend.until("the owner's state", |v| has(v, "from the owner"));
    owner.until("the friend's state", |v| has(v, "from the friend"));

    // The connection breaks, and both come back by themselves.
    host.cut();
    let v = friend.until("offline", |v| matches!(v.status, Status::Offline { .. }));
    assert!(matches!(v.status, Status::Offline { why: Trouble::Lost, .. }) && has(&v, "from the owner"));
    friend.online();
    owner.until("offline too", |v| !v.ready);
    owner.until("ready again", |v| v.ready);

    // Paused, there is no connection at all.
    friend.link().pause(true);
    friend.until("paused", |v| v.status == Status::Paused);
    let count = host.count();
    owner.link().share(b"while the friend is away".to_vec());
    thread::sleep(Duration::from_secs(3));
    assert_eq!(host.count(), count);
    friend.link().pause(false);
    friend.until("what was missed", |v| has(v, "while the friend is away"));

    // The file has everything after the app closed.
    drop(friend.link.take());
    let saved = serde_json::from_str(&friend.file.lock().unwrap()).unwrap();
    let mut friend = Player::new(saved, true);
    assert!(has(&friend.online(), "while the friend is away"));

    owner.link().leave();
    owner.until("the end", |v| v.status == Status::Stopped(Stop::Ended));
    friend.until("the end", |v| v.status == Status::Stopped(Stop::Ended));
}

#[test]
fn a_server_with_another_key_is_not_talked_to() {
    let host = Host::new();
    let other = Address::new("127.0.0.1", host.address.port(), Host::new().address.key).unwrap();
    let mut player = Player::new(Saved::start(other, Secret(START_KEY), NOW).unwrap(), true);
    player.until("another server", |v| matches!(v.status, Status::Offline { why: Trouble::OtherServer, .. }));
    assert!(host.inner.lock().unwrap().lines.is_empty());
}

#[test]
fn nothing_answers() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut player = Player::new(Saved::start(Address::new("127.0.0.1", port, [1; 32]).unwrap(), Secret(START_KEY), NOW).unwrap(), true);
    player.until("offline", |v| matches!(v.status, Status::Offline { why: Trouble::NoAnswer, .. }));
}

/// The server answers no state, so somebody who shares a lot has to ask for a sign of life all the same.
#[test]
fn who_shares_a_lot_stays_connected() {
    let host = Host::new();
    let mut owner = Player::start(&host);
    owner.until("ready", |v| v.ready);
    owner.link().new_code();
    let code = Code::read(&owner.until("a code", |v| v.code.is_some()).code.unwrap().0).unwrap();
    let mut friend = Player::new(Saved::ask(&code, "Friend").unwrap(), true);
    let key = owner.until("a newcomer", |v| !v.newcomers.is_empty()).newcomers[0].key;
    owner.link().let_in(key);
    friend.online();
    // The friend is away, and the owner starts again with short times.
    drop((friend, owner.link.take()));
    let saved = serde_json::from_str(&owner.file.lock().unwrap()).unwrap();
    let mut owner = Player::with(saved, true, Times { answer: Duration::from_secs(20), alive: Duration::from_secs(3), silence: Duration::from_secs(7) });
    owner.until("ready", |v| v.ready);
    let count = host.count();
    for i in 0..20 {
        owner.link().share(vec![i]);
        thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(owner.online().status, Status::Online);
    assert_eq!(host.count(), count, "it had to connect again");
}

#[test]
fn a_server_that_says_nothing_is_not_called_another_one() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = Address::new("127.0.0.1", listener.local_addr().unwrap().port(), [1; 32]).unwrap();
    let short = Duration::from_millis(300);
    let mut player = Player::with(Saved::start(address, Secret(START_KEY), NOW).unwrap(), true, Times { answer: short, alive: short, silence: short });
    let v = player.until("offline", |v| matches!(v.status, Status::Offline { .. }));
    assert!(matches!(v.status, Status::Offline { why: Trouble::NoAnswer, .. }));
}

#[test]
fn nothing_is_sent_before_the_keys_are_saved() {
    let host = Host::new();
    let mut player = Player::new(Saved::start(host.address.clone(), Secret(START_KEY), NOW).unwrap(), false);
    player.until("not saved", |v| matches!(v.status, Status::Offline { why: Trouble::NotSaved, .. }));
    // Longer than the first wait.
    thread::sleep(Duration::from_secs(4));
    assert_eq!(host.count(), 0);
}

#[test]
fn a_stop_ends_the_tries_until_the_player_asks() {
    let host = Host::new();
    host.inner.lock().unwrap().server.start_key = [8; 32];
    let mut player = Player::start(&host);
    player.until("refused", |v| v.status == Status::Stopped(Stop::Refused(Refusal::StartKey)));
    thread::sleep(Duration::from_secs(3));
    assert_eq!(host.count(), 1);
    host.inner.lock().unwrap().server.start_key = START_KEY;
    player.link().again();
    player.online();
}

#[test]
fn a_flood_waits_on_the_line_and_is_not_dropped() {
    let host = Host::new();
    let mut player = Player::start(&host);
    let me = player.until("ready", |v| v.ready).me;
    let before = Instant::now();
    {
        let mut inner = host.inner.lock().unwrap();
        let line = inner.lines.get_mut(&me).unwrap();
        for _ in 0..120 {
            line.send(&ToApp::Alive.to_bytes());
        }
        line.send(&ToApp::Refused(Refusal::Declined).to_bytes());
    }
    player.until("the last one", |v| v.status == Status::Stopped(Stop::Refused(Refusal::Declined)));
    assert!(before.elapsed() >= Duration::from_millis(1500), "{:?}", before.elapsed());
}

#[test]
fn the_waits_grow_up_to_five_minutes() {
    let waits: Vec<_> = (0..12).map(crate::link::wait).collect();
    for (i, w) in waits.iter().enumerate() {
        let least = (2000 << i).min(300_000);
        assert!((least..=least + least / 4).contains(w), "{i}: {w}");
    }
    assert!(crate::link::wait(u32::MAX) >= 300_000);
}

#[test]
fn a_server_that_takes_a_little_at_a_time_holds_nothing_up() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut slow, _) = listener.accept().unwrap();
    // Until the other end is closed.
    let reader = thread::spawn(move || {
        while slow.read(&mut [0; 100_000]).is_ok_and(|n| n > 0) {
            thread::sleep(Duration::from_millis(5));
        }
    });
    // Windows takes the first message whole, whatever its size, when nothing else waits.
    let late = (0..3).any(|_| {
        let start = Instant::now();
        let late = write_within(&mut stream, &vec![0; 100_000_000], Duration::from_millis(500)).is_err();
        assert!(start.elapsed() < Duration::from_millis(1500), "{:?}", start.elapsed());
        late
    });
    assert!(late);
    stream.shutdown(Shutdown::Both).unwrap();
    drop(stream);
    reader.join().unwrap();
}

#[test]
fn a_member_follows_the_server_to_a_new_address() {
    let host = Host::new();
    let mut owner = Player::start(&host);
    owner.until("ready", |v| v.ready);
    owner.link().new_code();
    let code = Code::read(&owner.until("a code", |v| v.code.is_some()).code.unwrap().0).unwrap();
    let mut friend = Player::new(Saved::ask(&code, "Friend").unwrap(), true);
    let new = owner.until("a newcomer", |v| !v.newcomers.is_empty()).newcomers.remove(0);
    owner.link().let_in(new.key);
    friend.online();
    drop(friend.link.take());

    // The friend's app knows an address where nothing is any more.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut saved: Saved = serde_json::from_str(&friend.file.lock().unwrap()).unwrap();
    assert!(saved.reach_at(Address::new("127.0.0.1", gone, host.address.key).unwrap()));
    let mut friend = Player::new(saved, true);
    friend.until("no answer", |v| matches!(v.status, Status::Offline { why: Trouble::NoAnswer, .. }));
    friend.link().move_to(code);
    assert_eq!(friend.online().home.unwrap().address, host.address);
}
