//! The server as an app sees it: over the network, with real encryption.
#![cfg(target_os = "linux")]

use ed25519_dalek::SigningKey;
use party_messages::*;
use poe2_autobuild_party::{control, server, settings::Settings};
use snow::{Builder, StatelessTransportState};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};
use std::{fs, thread};
use tokio::sync::watch;

const SOON: Duration = Duration::from_secs(20);

/// A server in a thread, with a folder of its own.
struct Running {
    at: SocketAddr,
    key: Key,
    folder: PathBuf,
    stop: watch::Sender<bool>,
    thread: Option<JoinHandle<()>>,
}
impl Running {
    fn start(folder: &Path, change: impl FnOnce(&mut Settings)) -> Self {
        let mut settings = Settings { data: folder.into(), per_address: 0, ..Settings::default() };
        change(&mut settings);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let thread = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build_local(Default::default()).unwrap();
            runtime.block_on(server::run(listener, settings, stopped)).unwrap();
        });
        let mut it = Self { at, key: [0; 32], folder: folder.into(), stop, thread: Some(thread) };
        let begin = Instant::now();
        let address = loop {
            match control::ask(folder, &["address".into(), "home".into()]) {
                Ok(a) => break a,
                Err(e) => assert!(begin.elapsed() < SOON, "{e}"),
            }
            sleep(Duration::from_millis(5));
        };
        it.key = address.parse::<Address>().unwrap().key;
        it
    }
    fn new() -> Self {
        Self::start(&folder(), |_| {})
    }
    fn with(change: impl FnOnce(&mut Settings)) -> Self {
        Self::start(&folder(), change)
    }
    /// The same folder in a new server.
    fn again(mut self) -> Self {
        self.end();
        Self::start(&self.folder, |_| {})
    }
    fn end(&mut self) {
        let _ = self.stop.send(true);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
    fn command(&self, words: &str) -> Result<String, String> {
        control::ask(&self.folder, &words.split(' ').map(String::from).collect::<Vec<_>>())
    }
    fn start_key(&self) -> [u8; 32] {
        from_hex(&self.command("start-key").unwrap()).unwrap()
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}
fn folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!("party-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&folder);
    folder
}

/// Someone with an app.
struct Person {
    private: Vec<u8>,
    key: Key,
    sign: SigningKey,
}
impl Person {
    fn new(n: u8) -> Self {
        let pair = Builder::new(CONNECTION.parse().unwrap()).generate_keypair().unwrap();
        Self { private: pair.private, key: pair.public.try_into().unwrap(), sign: SigningKey::from_bytes(&[n; 32]) }
    }
    fn member(&self) -> Member {
        Member { key: self.key, sign: self.sign.verifying_key().to_bytes() }
    }
    fn connect(&self, to: &Running) -> App {
        let mut app = self.shake_hands(to).unwrap();
        app.send(ToServer::Hello(Hello { format: FORMAT, version: Version(2, 0, 0) }));
        assert!(matches!(app.next(), ToApp::Hello(Hello { format: FORMAT, .. })));
        app
    }
    fn shake_hands(&self, to: &Running) -> std::io::Result<App> {
        let mut stream = TcpStream::connect(to.at)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(SOON))?;
        let prologue = prologue(Purpose::Connection, &[0; 32], 1);
        let builder = Builder::new(CONNECTION.parse().unwrap()).prologue(&prologue).unwrap();
        let mut noise = builder.local_private_key(&self.private).unwrap().remote_public_key(&to.key).unwrap().build_initiator().unwrap();
        let mut b = [0; 128];
        let n = noise.write_message(&[], &mut b).unwrap();
        write_frame(&mut stream, &b[..n])?;
        noise.read_message(&read_frame(&mut stream)?, &mut b).map_err(std::io::Error::other)?;
        let n = noise.write_message(&[], &mut b).unwrap();
        write_frame(&mut stream, &b[..n])?;
        Ok(App { stream, noise: noise.into_stateless_transport_mode().unwrap(), sent: 0, got: 0 })
    }
    /// Connects and is in the party.
    fn enter(&self, to: &Running, party: Party) -> App {
        let mut app = self.connect(to);
        app.send(ToServer::Enter { party });
        assert!(matches!(app.next(), ToApp::Party(l) if l.party() == party));
        app
    }
    fn refused(&self, to: &Running, message: ToServer) -> Refusal {
        let mut app = self.connect(to);
        app.send(message);
        app.refusal()
    }
}
fn write_frame(s: &mut TcpStream, frame: &[u8]) -> std::io::Result<()> {
    s.write_all(&[&frame_head(frame.len()).unwrap()[..], frame].concat())
}
fn read_frame(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut head = [0; 2];
    s.read_exact(&mut head)?;
    let mut frame = vec![0; frame_length(head).unwrap()];
    s.read_exact(&mut frame).map(|()| frame)
}
struct App {
    stream: TcpStream,
    noise: StatelessTransportState,
    sent: u64,
    got: u64,
}
impl App {
    fn send(&mut self, m: ToServer) {
        self.send_bytes(&m.to_bytes());
    }
    fn send_bytes(&mut self, m: &[u8]) {
        let mut b = vec![0; m.len() + TAG];
        self.noise.write_message(self.sent, m, &mut b).unwrap();
        self.sent += 1;
        // The server may have ended it already.
        let _ = write_frame(&mut self.stream, &b);
    }
    fn try_next(&mut self) -> std::io::Result<ToApp> {
        let frame = read_frame(&mut self.stream)?;
        let mut b = vec![0; frame.len()];
        let n = self.noise.read_message(self.got, &frame, &mut b).unwrap();
        self.got += 1;
        Ok(ToApp::from_bytes(&b[..n]).unwrap())
    }
    fn next(&mut self) -> ToApp {
        self.try_next().unwrap()
    }
    /// Everything up to now, without the sign of life that marks the end of it.
    fn all(&mut self) -> Vec<ToApp> {
        self.send(ToServer::Alive);
        std::iter::from_fn(|| Some(self.next()).filter(|m| *m != ToApp::Alive)).collect()
    }
    /// What comes last before the server ends the connection.
    fn refusal(&mut self) -> Refusal {
        loop {
            if let ToApp::Refused(why) = self.next() {
                assert!(self.try_next().is_err(), "the connection goes on");
                return why;
            }
        }
    }
    fn state(&mut self, to: &Person, text: &[u8]) {
        self.send(ToServer::State { to: to.key, sealed: text.to_vec() });
    }
}
fn state(from: &Person, text: &[u8]) -> ToApp {
    ToApp::State { from: from.key, sealed: text.to_vec() }
}

/// People with a party. The first one owns it.
fn friends(server: &Running, count: u8) -> (Vec<Person>, Lists) {
    let people: Vec<Person> = (1..=count).map(Person::new).collect();
    let lists = started(&people);
    let mut app = people[0].connect(server);
    app.send(ToServer::Open { start_key: server.start_key(), lists: lists.clone() });
    assert_eq!(app.next(), ToApp::Party(lists.clone()));
    (people, lists)
}
fn started(people: &[Person]) -> Lists {
    Lists::start(people[0].key, 1000, &people[0].sign).unwrap().next(0, members(people), &people[0].sign).unwrap()
}
fn members(people: &[Person]) -> Vec<Member> {
    people.iter().map(Person::member).collect()
}

#[test]
fn six_members_get_the_newest_state_of_each_other() {
    let server = Running::new();
    let (people, lists) = friends(&server, 6);
    let mut apps: Vec<App> = people.iter().map(|p| p.enter(&server, lists.party())).collect();
    for round in 0..2 {
        for (i, app) in apps.iter_mut().enumerate() {
            for (j, to) in people.iter().enumerate().filter(|(j, _)| *j != i) {
                app.state(to, format!("{round}: {i} for {j}").as_bytes());
            }
            assert!(app.all().iter().all(|m| matches!(m, ToApp::State { .. })));
        }
    }
    drop(apps);
    // Also for someone who was not connected, and after a restart of the server.
    let server = server.again();
    for (j, p) in people.iter().enumerate() {
        let mut got = p.enter(&server, lists.party()).all();
        let mut expected: Vec<ToApp> = (0..6).filter(|i| *i != j).map(|i| state(&people[i], format!("1: {i} for {j}").as_bytes())).collect();
        let key = |m: &ToApp| format!("{m:?}");
        got.sort_by_key(key);
        expected.sort_by_key(key);
        assert_eq!(got, expected);
    }
}

#[test]
fn a_state_arrives_at_once() {
    let server = Running::new();
    let (people, lists) = friends(&server, 2);
    let (mut a, mut b) = (people[0].enter(&server, lists.party()), people[1].enter(&server, lists.party()));
    let largest = vec![7; SEALED_STATE];
    a.state(&people[1], &largest);
    assert_eq!(b.next(), state(&people[0], &largest));
}

#[test]
fn only_the_start_key_starts_a_party() {
    let server = Running::with(|s| s.per_address = 4);
    let people = [Person::new(1)];
    let lists = started(&people);
    let open = |start_key| ToServer::Open { start_key, lists: lists.clone() };
    for _ in 0..10 {
        assert_eq!(people[0].refused(&server, open([0; 32])), Refusal::StartKey);
    }
    let right = server.start_key();
    assert_eq!(people[0].refused(&server, open(right)), Refusal::Pause);
    assert_eq!(server.command("parties").unwrap(), "There are no parties.");
}

#[test]
fn there_is_a_limit_to_parties() {
    let server = Running::with(|s| s.parties = 1);
    let (people, lists) = friends(&server, 1);
    let other = [Person::new(9)];
    let open = ToServer::Open { start_key: server.start_key(), lists: started(&other) };
    assert_eq!(other[0].refused(&server, open.clone()), Refusal::ServerFull);
    // One that ended makes room.
    let mut app = people[0].enter(&server, lists.party());
    app.send(ToServer::List(lists.next(0, vec![], &people[0].sign).unwrap()));
    assert_eq!(app.refusal(), Refusal::NotMember);
    let mut app = other[0].connect(&server);
    app.send(open);
    assert!(matches!(app.next(), ToApp::Party(_)));
}

#[test]
fn a_stranger_gets_nothing() {
    let server = Running::new();
    let (_, lists) = friends(&server, 2);
    let stranger = Person::new(9);
    assert_eq!(stranger.refused(&server, ToServer::Enter { party: lists.party() }), Refusal::NotMember);
    assert_eq!(stranger.refused(&server, ToServer::Enter { party: [5; 32] }), Refusal::NotMember);
    assert_eq!(stranger.refused(&server, ToServer::Ask { party: lists.party(), ticket: [0; 32], sealed: vec![1] }), Refusal::Code);
    // It shows its own list with the same people in it.
    let theirs = Lists::start(stranger.key, 5, &stranger.sign).unwrap();
    assert_eq!(stranger.refused(&server, ToServer::Open { start_key: [0; 32], lists: theirs }), Refusal::StartKey);
    // Everything that only a member may send.
    for m in [ToServer::NoCode, ToServer::Withdraw, ToServer::List(lists), ToServer::State { to: [1; 32], sealed: vec![1] }] {
        assert_eq!(stranger.refused(&server, m), Refusal::Message);
    }
}

#[test]
fn someone_joins_with_a_code() {
    let server = Running::new();
    let (mut people, lists) = friends(&server, 2);
    let (party, newcomer) = (lists.party(), Person::new(9));
    let ask = |ticket| ToServer::Ask { party, ticket: [ticket; 32], sealed: b"let me in".to_vec() };
    assert_eq!(newcomer.refused(&server, ask(3)), Refusal::Code);
    let mut owner = people[0].enter(&server, party);
    owner.send(ToServer::Code { ticket: [3; 32], seconds: 1000 });
    assert_eq!(owner.all(), []);
    assert_eq!(newcomer.refused(&server, ask(4)), Refusal::Code);

    let mut app = newcomer.connect(&server);
    app.send(ask(3));
    assert_eq!(app.next(), ToApp::Waiting);
    assert_eq!(owner.next(), ToApp::Request { from: newcomer.key, sealed: b"let me in".to_vec() });
    // Until then it cannot do anything.
    assert_eq!(app.all(), []);
    drop(app);
    let mut app = newcomer.connect(&server);
    app.send(ToServer::Enter { party });
    assert_eq!(app.next(), ToApp::Waiting);

    // Someone else in the party already has something for everyone.
    people.push(newcomer);
    let lists = lists.next(0, members(&people), &people[0].sign).unwrap();
    owner.send(ToServer::List(lists.clone()));
    assert_eq!(owner.next(), ToApp::List(lists.clone()));
    assert_eq!(app.next(), ToApp::Party(lists));
    owner.state(&people[2], b"hello");
    assert_eq!(app.next(), state(&people[0], b"hello"));
}

#[test]
fn requests_wait_for_the_owner_and_can_be_declined() {
    let server = Running::new();
    let (people, lists) = friends(&server, 1);
    let party = lists.party();
    let ask = |n: u8| ToServer::Ask { party, ticket: [3; 32], sealed: vec![n] };
    let mut owner = people[0].enter(&server, party);
    owner.send(ToServer::Code { ticket: [3; 32], seconds: 1000 });
    owner.all();
    drop(owner);
    let asking: Vec<Person> = (10..20).map(Person::new).collect();
    let mut apps: Vec<App> = asking.iter().map(|p| p.connect(&server)).collect();
    for (n, app) in apps.iter_mut().enumerate() {
        app.send(ask(n as u8));
        assert_eq!(app.next(), ToApp::Waiting);
    }
    assert_eq!(Person::new(30).refused(&server, ask(1)), Refusal::WaitingFull);
    apps[9].send(ToServer::Withdraw);
    assert_eq!(apps[9].refusal(), Refusal::NotMember);

    let mut server = server.again();
    let mut owner = people[0].enter(&server, party);
    assert_eq!(owner.all().iter().filter(|m| matches!(m, ToApp::Request { .. })).count(), 9);
    // The same code again changes nothing, as the owner's app sends it on each connection.
    owner.send(ToServer::Code { ticket: [3; 32], seconds: 1000 });
    let mut app = asking[0].connect(&server);
    app.send(ToServer::Enter { party });
    assert_eq!(app.next(), ToApp::Waiting);
    owner.send(ToServer::Decline { who: asking[0].key });
    assert_eq!(app.refusal(), Refusal::Declined);
    assert_eq!(asking[0].refused(&server, ask(0)), Refusal::Declined);
    // Whoever still waits hears of a new code.
    let mut app = asking[1].connect(&server);
    app.send(ToServer::Enter { party });
    assert_eq!(app.next(), ToApp::Waiting);
    owner.send(ToServer::Code { ticket: [4; 32], seconds: 1000 });
    assert_eq!(app.refusal(), Refusal::Code);
    assert_eq!(asking[2].refused(&server, ToServer::Enter { party }), Refusal::NotMember);
    server.end();
}

#[test]
fn only_the_owner_lets_people_in() {
    let server = Running::new();
    let (people, lists) = friends(&server, 2);
    for m in [ToServer::Code { ticket: [1; 32], seconds: 9 }, ToServer::NoCode, ToServer::Decline { who: [1; 32] }] {
        assert_eq!(
            {
                let mut app = people[1].enter(&server, lists.party());
                app.send(m);
                app.refusal()
            },
            Refusal::NotOwner
        );
    }
}

#[test]
fn a_removed_member_is_out_at_once() {
    let server = Running::new();
    let (people, lists) = friends(&server, 3);
    let party = lists.party();
    let (mut owner, mut second, mut third) = (people[0].enter(&server, party), people[1].enter(&server, party), people[2].enter(&server, party));
    third.state(&people[1], b"from the removed one");
    assert_eq!(second.next(), state(&people[2], b"from the removed one"));
    drop(second);
    third.send(ToServer::Alive);
    assert_eq!(third.next(), ToApp::Alive);

    let fewer = lists.next(0, members(&people[..2]), &people[0].sign).unwrap();
    owner.send(ToServer::List(fewer.clone()));
    assert_eq!(owner.next(), ToApp::List(fewer.clone()));
    assert_eq!(third.refusal(), Refusal::NotMember);
    assert_eq!(people[2].refused(&server, ToServer::Enter { party }), Refusal::NotMember);
    // The old list does not bring them back, and what they sent is gone, also from the disk.
    assert_eq!(people[2].refused(&server, ToServer::Open { start_key: server.start_key(), lists: lists.clone() }), Refusal::NotMember);
    assert_eq!(people[1].enter(&server, party).all(), []);
    for f in fs::read_dir(server.folder.join("parties")).unwrap() {
        let bytes = fs::read(f.unwrap().path()).unwrap();
        assert!(!bytes.windows(8).any(|w| w == &b"from the removed one"[..8]) && !bytes.windows(32).any(|w| w == people[2].key));
    }
    // Sending something for them is not a mistake: the sender may not have heard of it yet.
    owner.state(&people[2], b"too late");
    assert_eq!(owner.all(), []);
}

#[test]
fn leaving_tells_the_owner() {
    let server = Running::new();
    let (people, lists) = friends(&server, 3);
    let party = lists.party();
    let mut app = people[2].enter(&server, party);
    app.state(&people[0], b"mine");
    app.send(ToServer::Leave { sealed: b"bye".to_vec() });
    assert_eq!(app.refusal(), Refusal::NotMember);
    assert_eq!(people[2].refused(&server, ToServer::Enter { party }), Refusal::NotMember);
    let server = server.again();
    let left = ToApp::Left { from: people[2].key, sealed: b"bye".to_vec() };
    for _ in 0..2 {
        assert_eq!(people[0].enter(&server, party).all(), std::slice::from_ref(&left));
    }
    assert_eq!(people[1].enter(&server, party).all(), [], "it is only for the owner");
    let mut owner = people[0].enter(&server, party);
    owner.send(ToServer::List(lists.next(0, members(&people[..2]), &people[0].sign).unwrap()));
    assert!(owner.all().iter().any(|m| matches!(m, ToApp::List(_))));
    drop(owner);
    assert_eq!(people[0].enter(&server, party).all(), []);
    // The owner has to hand it over or end it first.
    let mut owner = people[0].enter(&server, party);
    owner.send(ToServer::Leave { sealed: b"bye".to_vec() });
    assert_eq!(owner.refusal(), Refusal::Message);
}

#[test]
fn a_handover_while_someone_is_away() {
    let server = Running::new();
    let (people, lists) = friends(&server, 3);
    let party = lists.party();
    let (mut first, mut second) = (people[0].enter(&server, party), people[1].enter(&server, party));
    first.send(ToServer::Code { ticket: [3; 32], seconds: 1000 });
    let newcomer = Person::new(9);
    let mut waits = newcomer.connect(&server);
    waits.send(ToServer::Ask { party, ticket: [3; 32], sealed: vec![1] });
    assert_eq!(waits.next(), ToApp::Waiting);

    let handed = lists.next(0, vec![people[1].member(), people[0].member(), people[2].member()], &people[0].sign).unwrap();
    first.send(ToServer::List(handed.clone()));
    assert_eq!(second.next(), ToApp::List(handed.clone()));
    assert_eq!(waits.refusal(), Refusal::Code, "the request was sealed for the old owner");
    first.send(ToServer::NoCode);
    assert_eq!(first.refusal(), Refusal::NotOwner);
    second.send(ToServer::Code { ticket: [4; 32], seconds: 1000 });
    assert_eq!(second.all(), []);

    // The third one was away and gets the whole proof.
    let mut third = people[2].connect(&server);
    third.send(ToServer::Enter { party });
    let ToApp::Party(got) = third.next() else { panic!() };
    let mut mine = lists.clone();
    assert_eq!(mine.take(&got), Ok(true));
    assert_eq!(mine.owner(), Some(&people[1].member()));
    // What the old owner signs now changes nothing.
    let mut first = people[0].enter(&server, party);
    first.send(ToServer::List(lists.next(u64::MAX / 2, members(&people[..1]), &people[0].sign).unwrap()));
    assert_eq!(first.next(), ToApp::List(handed));
    // Two handovers contradict each other.
    let other = lists.next(5000, vec![people[2].member(), people[0].member()], &people[0].sign).unwrap();
    first.send(ToServer::List(other));
    assert_eq!(first.refusal(), Refusal::List);
}

#[test]
fn everyone_hears_that_a_party_ended() {
    let server = Running::new();
    let (people, lists) = friends(&server, 3);
    let party = lists.party();
    let (mut owner, mut second) = (people[0].enter(&server, party), people[1].enter(&server, party));
    let end = lists.next(0, vec![], &people[0].sign).unwrap();
    owner.send(ToServer::List(end.clone()));
    for app in [&mut owner, &mut second] {
        assert_eq!(app.next(), ToApp::List(end.clone()));
        assert_eq!(app.refusal(), Refusal::NotMember);
    }
    let server = server.again();
    let mut third = people[2].connect(&server);
    third.send(ToServer::Enter { party });
    assert_eq!(third.next(), ToApp::Party(end));
    assert_eq!(third.refusal(), Refusal::NotMember);
}

#[test]
fn a_server_without_its_files_gets_the_party_back() {
    let (server, empty) = (Running::new(), Running::new());
    let (people, lists) = friends(&server, 2);
    let handed = lists.next(0, vec![people[1].member(), people[0].member()], &people[0].sign).unwrap();
    assert_eq!(people[1].refused(&empty, ToServer::Enter { party: lists.party() }), Refusal::NotMember);
    // Any member who has the start key.
    let mut app = people[0].connect(&empty);
    app.send(ToServer::Open { start_key: empty.start_key(), lists: handed.clone() });
    assert_eq!(app.next(), ToApp::Party(handed));
    people[1].enter(&empty, lists.party());
    // A member with a newer list than the server needs no start key.
    let mut app = people[1].connect(&server);
    let newer = lists.next(0, members(&people), &people[0].sign).unwrap();
    app.send(ToServer::Open { start_key: [0; 32], lists: newer.clone() });
    assert_eq!(app.next(), ToApp::Party(newer));
}

#[test]
fn a_new_connection_replaces_the_old_one() {
    let server = Running::new();
    let (people, lists) = friends(&server, 2);
    let mut old = people[1].enter(&server, lists.party());
    let mut new = people[1].enter(&server, lists.party());
    assert_eq!(old.refusal(), Refusal::Replaced);
    people[0].enter(&server, lists.party()).state(&people[1], b"still here");
    assert_eq!(new.next(), state(&people[0], b"still here"));
}

#[test]
fn someone_who_does_not_read_holds_nobody_up() {
    let server = Running::new();
    let (people, lists) = friends(&server, 3);
    let party = lists.party();
    let (mut a, mut slow, mut c) = (people[0].enter(&server, party), people[1].enter(&server, party), people[2].enter(&server, party));
    // More than what fits on the way, so the server cannot get rid of all of it.
    for n in 0..60 {
        let text = [&[n][..], &vec![1; SEALED_STATE - 1]].concat();
        a.state(&people[1], &text);
        if n % 20 == 0 {
            a.state(&people[2], &text);
            assert_eq!(c.next(), state(&people[0], &text));
        }
    }
    assert_eq!(a.all(), []);
    // They get the newest in the end, and nothing twice.
    let got: Vec<u8> = slow.all().iter().map(|m| if let ToApp::State { sealed, .. } = m { sealed[0] } else { panic!() }).collect();
    assert!(got.is_sorted() && got.last() == Some(&59), "{got:?}");
}

#[test]
fn connections_that_do_not_sign_in_have_limits() {
    let server = Running::with(|s| (s.signing_in, s.sign_in_time) = (3, Duration::from_millis(600)));
    let (people, lists) = friends(&server, 1);
    let mut member = people[0].enter(&server, lists.party());
    sleep(Duration::from_millis(100));
    let ended = |mut s: TcpStream| {
        s.set_read_timeout(Some(SOON)).unwrap();
        matches!(s.read(&mut [0; 1]), Ok(0)) || matches!(s.read(&mut [0; 1]), Err(e) if e.kind() == ErrorKind::ConnectionReset)
    };
    let silent: Vec<TcpStream> = (0..3).map(|_| TcpStream::connect(server.at).unwrap()).collect();
    sleep(Duration::from_millis(100));
    // Every place is taken, so the next one waits until the silent ones have to go.
    let begin = Instant::now();
    let mut app = people[0].connect(&server);
    assert!((Duration::from_millis(300)..Duration::from_secs(2)).contains(&begin.elapsed()), "{:?}", begin.elapsed());
    app.send(ToServer::Alive);
    assert_eq!(app.next(), ToApp::Alive);
    assert_eq!(member.all(), [], "members do not notice");
    assert!(silent.into_iter().all(ended));
    // Signed in to the server but not to a party is no different.
    assert!(app.try_next().is_err());
    people[0].enter(&server, lists.party());
}

/// Whoever was refused keeps their place among those signing in until the connection is closed.
#[test]
fn a_refused_connection_still_counts() {
    let server = Running::with(|s| s.signing_in = 1);
    let (people, lists) = friends(&server, 2);
    let mut owner = people[0].enter(&server, lists.party());
    owner.send(ToServer::List(lists.next(0, vec![], &people[0].sign).unwrap()));
    assert_eq!(owner.refusal(), Refusal::NotMember);
    // Not closed on this side.
    let mut app = people[1].connect(&server);
    app.send(ToServer::Enter { party: lists.party() });
    assert_eq!(app.refusal(), Refusal::NotMember);
    // The next one waits until the server gives up on it, or it is closed.
    let begin = Instant::now();
    let _next = people[1].connect(&server);
    assert!(begin.elapsed() > Duration::from_secs(1), "{:?}", begin.elapsed());
    drop(app);
}

/// A member with a changed app who connects again and again, and closes none of it.
#[test]
fn there_is_a_limit_to_all_connections() {
    let server = Running::with(|s| (s.parties, s.signing_in) = (1, 2));
    let (people, lists) = friends(&server, 1);
    let mut open = vec![];
    while let Ok(mut app) = people[0].shake_hands(&server) {
        app.send(ToServer::Hello(Hello { format: FORMAT, version: Version(2, 0, 0) }));
        app.send(ToServer::Enter { party: lists.party() });
        app.next();
        assert!(matches!(app.next(), ToApp::Party(_)));
        open.push(app);
        assert!(open.len() < 60, "no limit");
    }
    drop(open);
    sleep(Duration::from_millis(200));
    people[0].enter(&server, lists.party());
}

#[test]
fn a_silent_member_is_let_go() {
    let server = Running::with(|s| s.silence = Duration::from_millis(500));
    let (people, lists) = friends(&server, 1);
    let mut app = people[0].enter(&server, lists.party());
    for _ in 0..4 {
        sleep(Duration::from_millis(250));
        assert_eq!(app.all(), []);
    }
    assert!(app.try_next().is_err());
}

#[test]
fn a_flood_is_only_read_slowly() {
    let server = Running::new();
    let (people, lists) = friends(&server, 1);
    let mut app = people[0].enter(&server, lists.party());
    let begin = Instant::now();
    for _ in 0..28 {
        app.send(ToServer::Alive);
    }
    // Several answers can become one, so they say nothing about how much was read. A second hello is refused, and that comes last.
    app.send(ToServer::Hello(Hello { format: FORMAT, version: Version(2, 0, 0) }));
    assert_eq!(app.refusal(), Refusal::Message);
    // 20 at once, and ten more at five a second before this one.
    assert!(begin.elapsed() >= Duration::from_millis(1900), "{:?}", begin.elapsed());
}

#[test]
fn garbage_ends_only_its_own_connection() {
    let server = Running::with(|s| s.sign_in_time = Duration::from_millis(500));
    let (people, lists) = friends(&server, 2);
    let mut member = people[0].enter(&server, lists.party());
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as u8
    };
    // Before the handshake: frames of any length with anything in them, also cut off, and other protocols.
    for n in 0..60 {
        let mut s = TcpStream::connect(server.at).unwrap();
        let bytes: Vec<u8> = (0..n * 7).map(|_| random()).collect();
        let _ = if n % 2 == 0 { s.write_all(&bytes) } else { s.write_all(&[&(bytes.len() as u16).to_be_bytes()[..], &bytes].concat()) };
    }
    for text in ["GET / HTTP/1.1\r\n\r\n", "\0\0", "\u{7f}\u{7f}"] {
        let mut s = TcpStream::connect(server.at).unwrap();
        s.write_all(text.as_bytes()).unwrap();
        s.set_read_timeout(Some(SOON)).unwrap();
        assert!(!matches!(s.read(&mut [0; 1]), Ok(1)));
    }
    sleep(Duration::from_millis(600));
    // Inside the encryption.
    // Without a number 11, as the member would really leave with that.
    for n in (0..40).filter(|n| n % 14 != 11) {
        let mut app = people[1].enter(&server, lists.party());
        let bytes: Vec<u8> = std::iter::once(n % 14).chain((0..n * 5).map(|_| random())).collect();
        app.send_bytes(&bytes);
        app.stream.shutdown(std::net::Shutdown::Write).unwrap();
        while app.try_next().is_ok() {}
    }
    // Changed on the way.
    let mut app = people[1].enter(&server, lists.party());
    write_frame(&mut app.stream, &[1; 40]).unwrap();
    assert!(app.try_next().is_err());
    assert!(member.all().iter().all(|m| matches!(m, ToApp::State { .. } | ToApp::Left { .. })));
}

#[test]
fn a_server_with_another_key_is_noticed() {
    let (mut server, other) = (Running::new(), Running::new());
    server.key = other.key;
    assert!(Person::new(1).shake_hands(&server).is_err());
}

#[test]
fn commands_for_the_host() {
    let server = Running::new();
    let (people, lists) = friends(&server, 2);
    let mut app = people[1].enter(&server, lists.party());
    let number = to_hex(&lists.party());
    assert_eq!(server.command("parties").unwrap(), format!("{}  2 members, last used today", &number[..16]));
    let address: Address = server.command("address party.example.org 9999").unwrap().parse().unwrap();
    assert_eq!((address.host(), address.port(), address.key), ("party.example.org", 9999, server.key));
    for bad in ["address", "address home 80", "address a/b", "delete", "delete zz", "delete 1", "nonsense", ""] {
        assert!(server.command(bad).is_err(), "{bad}");
    }
    let old = server.start_key();
    assert_ne!(server.command("new-start-key").unwrap(), to_hex(&old));
    let new = server.start_key();
    let server = server.again();
    assert_eq!(server.start_key(), new);
    assert_eq!(server.command("address home").unwrap().parse::<Address>().unwrap().key, address.key, "the address stays");
    assert_eq!(app.refusal(), Refusal::Stopping);

    let mut app = people[1].enter(&server, lists.party());
    server.command(&format!("delete {}", &number[..16])).unwrap();
    assert_eq!(app.refusal(), Refusal::NotMember);
    assert_eq!(server.command("parties").unwrap(), "There are no parties.");
    assert_eq!(fs::read_dir(server.folder.join("parties")).unwrap().count(), 0);
}

#[test]
fn nobody_else_can_read_its_files() {
    use std::os::unix::fs::PermissionsExt;
    let server = Running::new();
    friends(&server, 1);
    let mode = |p: PathBuf| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(server.folder.clone()), 0o700);
    for f in ["server.key", "start.key", "control"] {
        assert_eq!(mode(server.folder.join(f)), 0o600, "{f}");
    }
    assert!(fs::read_dir(server.folder.join("parties")).unwrap().all(|f| mode(f.unwrap().path()) == 0o600));
}

#[test]
fn two_servers_cannot_share_a_folder() {
    let server = Running::new();
    let settings = Settings { data: server.folder.clone(), ..Settings::default() };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build_local(Default::default()).unwrap();
    let (_keep, stop) = watch::channel(false);
    let end = runtime.block_on(server::run(TcpListener::bind("127.0.0.1:0").unwrap(), settings, stop));
    assert_eq!(end.unwrap_err().kind(), ErrorKind::AddrInUse);
    server.command("parties").unwrap();
}

#[test]
fn damaged_files_do_not_stop_it() {
    let mut server = Running::new();
    let (people, lists) = friends(&server, 2);
    server.end();
    let files = || fs::read_dir(server.folder.join("parties")).unwrap().map(|f| f.unwrap().path());
    let party = files().find(|f| f.extension().unwrap() == "party").unwrap();
    fs::write(party.with_extension("states"), [1, 200, 3]).unwrap();
    let mut server = Running::start(&server.folder, |_| {});
    people[1].enter(&server, lists.party());
    server.end();
    let whole = fs::read(&party).unwrap();
    for n in [0, 1, 40, whole.len() - 1] {
        fs::write(&party, &whole[..n]).unwrap();
        let mut server = Running::start(&server.folder, |_| {});
        assert_eq!(people[1].refused(&server, ToServer::Enter { party: lists.party() }), Refusal::NotMember);
        server.end();
    }
}
