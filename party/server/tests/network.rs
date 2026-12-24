//! The app's own connection and the real server together, over a line that behaves like a bad one.
//!
//! Everything runs on this computer. The two that take long are left out of a normal run:
//! `cargo test -p poe2-autobuild-party --test network -- --ignored --nocapture --test-threads 1`
#![cfg(target_os = "linux")]

use party_link::{App, Checks, Code, Key, Link, Refusal, Saved, Secret, Status, Stop, Trouble, Version, View};
use party_messages::Address;
use poe2_autobuild_party::{control, server, settings::Settings};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tokio::sync::watch;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The real server, in a thread and with a folder of its own.
struct Server {
    at: SocketAddr,
    folder: PathBuf,
    settings: Settings,
    running: Option<(watch::Sender<bool>, JoinHandle<()>)>,
}
impl Server {
    /// With the usual limits, so everyone here has to share those for one address.
    fn new(change: impl FnOnce(&mut Settings)) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!("party-network-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst)));
        _ = std::fs::remove_dir_all(&folder);
        let mut settings = Settings { data: folder.clone(), ..Settings::default() };
        change(&mut settings);
        let mut it = Self { at: ([127, 0, 0, 1], 0).into(), folder, settings, running: None };
        it.start();
        it
    }
    /// On the same port as before, if there was one.
    fn start(&mut self) {
        let listener = TcpListener::bind(self.at).unwrap();
        self.at = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let settings = self.settings.clone();
        let thread = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build_local(Default::default()).unwrap();
            runtime.block_on(server::run(listener, settings, stopped)).unwrap();
        });
        self.running = Some((stop, thread));
        let begin = Instant::now();
        while control::ask(&self.folder, &["version".into()]).is_err_and(|e| e.contains("does not answer")) {
            assert!(begin.elapsed() < Duration::from_secs(20), "the server does not start");
            sleep(ms(5));
        }
    }
    fn stop(&mut self) {
        if let Some((stop, thread)) = self.running.take() {
            _ = stop.send(true);
            thread.join().unwrap();
        }
    }
    fn ask(&self, words: &[&str]) -> String {
        control::ask(&self.folder, &words.iter().map(|w| w.to_string()).collect::<Vec<_>>()).unwrap()
    }
    /// How apps reach it over this line.
    fn address(&self, line: &Line) -> Address {
        let key = self.ask(&["address", "home"]).parse::<Address>().unwrap().key;
        Address::new("127.0.0.1", line.at.port(), key).unwrap()
    }
    fn start_key(&self) -> Secret {
        Secret::from_hex(&self.ask(&["start-key"])).unwrap()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
        _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// What happens to everything on a line.
#[derive(Default)]
struct Weather {
    /// How long each piece takes in one direction, in milliseconds.
    delay: AtomicU64,
    /// Nothing gets through, and nobody is told.
    silent: AtomicBool,
    /// So many more bytes for the apps, and then the connection that carried them breaks. 0 means never.
    breaks_after: AtomicUsize,
    /// Connections that were made over it.
    count: AtomicUsize,
    open: Mutex<Vec<TcpStream>>,
}
/// Stands between apps and a server, and passes on what they send.
struct Line {
    at: SocketAddr,
    weather: Arc<Weather>,
}
impl Line {
    fn new(to: SocketAddr, delay: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let weather = Arc::new(Weather { delay: delay.into(), ..Weather::default() });
        let w = weather.clone();
        thread::spawn(move || {
            for app in listener.incoming().flatten() {
                let Ok(server) = TcpStream::connect(to) else { continue };
                w.count.fetch_add(1, SeqCst);
                for s in [&app, &server] {
                    s.set_nodelay(true).unwrap();
                    w.open.lock().unwrap().push(s.try_clone().unwrap());
                }
                pass(app.try_clone().unwrap(), server.try_clone().unwrap(), w.clone(), false);
                pass(server, app, w.clone(), true);
            }
        });
        Self { at, weather }
    }
    fn silent(&self, on: bool) {
        self.weather.silent.store(on, SeqCst);
    }
    fn breaks_after(&self, bytes: usize) {
        self.weather.breaks_after.store(bytes, SeqCst);
    }
    fn count(&self) -> usize {
        self.weather.count.load(SeqCst)
    }
    fn cut(&self) {
        self.weather.open.lock().unwrap().drain(..).for_each(|s| _ = s.shutdown(Shutdown::Both));
    }
}
/// One direction. A thread takes pieces, and another one hands them over when their time has come.
fn pass(mut from: TcpStream, mut to: TcpStream, w: Arc<Weather>, to_app: bool) {
    let (put, take) = channel::<(Instant, Vec<u8>)>();
    let weather = w.clone();
    thread::spawn(move || {
        let mut piece = [0; 4096];
        while let Ok(n @ 1..) = from.read(&mut piece) {
            _ = put.send((Instant::now() + ms(weather.delay.load(SeqCst)), piece[..n].to_vec()));
        }
    });
    thread::spawn(move || {
        for (at, mut piece) in take {
            sleep(at.saturating_duration_since(Instant::now()));
            while w.silent.load(SeqCst) {
                sleep(ms(5));
            }
            let left = w.breaks_after.load(SeqCst);
            let breaks = to_app && left > 0 && piece.len() >= left;
            if breaks {
                piece.truncate(left);
                w.breaks_after.store(0, SeqCst);
            } else if to_app && left > 0 {
                w.breaks_after.store(left - piece.len(), SeqCst);
            }
            if to.write_all(&piece).is_err() || breaks {
                break;
            }
        }
        // Both ways, as the other direction uses the same two connections.
        _ = to.shutdown(Shutdown::Both);
    });
}

struct Page {
    views: Sender<View>,
    file: Arc<Mutex<String>>,
}
impl Checks for Page {
    fn name(&self, _: &str) -> bool {
        true
    }
    fn state(&self, _: &[u8]) -> bool {
        true
    }
}
impl App for Page {
    fn save(&mut self, saved: &Saved) -> bool {
        *self.file.lock().unwrap() = serde_json::to_string(saved).unwrap();
        true
    }
    fn show(&mut self, view: View) {
        _ = self.views.send(view);
    }
}
struct Player {
    link: Link,
    views: Receiver<View>,
    now: Option<View>,
    file: Arc<Mutex<String>>,
}
impl Player {
    fn new(saved: Saved) -> Self {
        let (views, inbox) = channel();
        let file = Arc::new(Mutex::new(String::new()));
        let link = Link::new(saved, Version(2, 0, 0), Page { views, file: file.clone() }).unwrap();
        Self { link, views: inbox, now: None, file }
    }
    fn until_within(&mut self, time: Duration, what: &str, is: impl Fn(&View) -> bool) -> View {
        let end = Instant::now() + time;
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
    fn until(&mut self, what: &str, is: impl Fn(&View) -> bool) -> View {
        self.until_within(Duration::from_secs(40), what, is)
    }
    fn me(&mut self) -> Key {
        self.until("anything", |_| true).me
    }
    fn share(&self, text: &str) {
        self.link.share(text.into());
    }
    fn sees(&mut self, text: &str) {
        self.until(text, |v| v.members.iter().any(|m| m.state.as_ref().is_some_and(|(s, _)| s == text.as_bytes())));
    }
    /// Every status since the last look, without the same one twice in a row.
    fn went_through(&mut self) -> Vec<Status> {
        let mut all: Vec<_> = self.views.try_iter().inspect(|v| self.now = Some(v.clone())).map(|v| v.status).collect();
        all.dedup();
        all
    }
}
/// The owner first. Everyone is in, and the owner has the newest list.
fn party(server: &Server, line: &Line, size: usize) -> Vec<Player> {
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let mut owner = Player::new(Saved::start(server.address(line), server.start_key(), now).unwrap());
    owner.until("ready", |v| v.ready);
    owner.link.new_code();
    let code = Code::read(&owner.until("a code", |v| v.code.is_some()).code.unwrap().0).unwrap();
    let mut all = vec![owner];
    for i in 1..size {
        let mut friend = Player::new(Saved::ask(&code, &format!("Friend {i}")).unwrap());
        let key = friend.me();
        all[0].until("a request", |v| v.newcomers.iter().any(|n| n.key == key));
        all[0].link.let_in(key);
        friend.until("being let in", |v| v.status == Status::Online && v.members.len() == i + 1);
        all.push(friend);
    }
    all
}
/// What each of them shares now, and until all the others have it.
fn all_share(players: &mut [Player], what: &str) {
    let text = |i: usize| format!("{what} of {i}");
    players.iter().enumerate().for_each(|(i, p)| p.share(&text(i)));
    let count = players.len();
    for (i, p) in players.iter_mut().enumerate() {
        (0..count).filter(|other| *other != i).for_each(|other| p.sees(&text(other)));
    }
}

#[test]
fn a_far_away_server() {
    let server = Server::new(|_| {});
    let line = Line::new(server.at, 400);
    let mut all = party(&server, &line, 6);
    all_share(&mut all, "the state");
    assert_eq!(line.count(), 6, "somebody had to connect again");
}

#[test]
fn a_line_that_stalls_loses_nothing() {
    let server = Server::new(|_| {});
    let line = Line::new(server.at, 20);
    let mut all = party(&server, &line, 2);
    all_share(&mut all, "before");
    all.iter_mut().for_each(|p| _ = p.went_through());
    line.silent(true);
    all[0].share("meanwhile");
    sleep(Duration::from_secs(12));
    line.silent(false);
    all[1].sees("meanwhile");
    assert_eq!(line.count(), 2, "somebody had to connect again");
    assert!(all.iter_mut().flat_map(Player::went_through).all(|s| s == Status::Online));
}

#[test]
fn a_connection_that_breaks_in_the_middle_of_a_message() {
    let server = Server::new(|_| {});
    let (near, far) = (Line::new(server.at, 0), Line::new(server.at, 0));
    let mut all = party(&server, &near, 1);
    all[0].until("a code", |v| v.code.is_some());
    let mut code = Code::read(&all[0].now.as_ref().unwrap().code.as_ref().unwrap().0).unwrap();
    // Only the friend is on the line that breaks.
    code.address = server.address(&far);
    let mut friend = Player::new(Saved::ask(&code, "Friend").unwrap());
    let key = friend.me();
    all[0].until("a request", |v| !v.newcomers.is_empty());
    all[0].link.let_in(key);
    friend.until("being let in", |v| v.status == Status::Online);
    // In the length of a frame, right behind it, inside a short one and inside a long one.
    for bytes in [1, 2, 30, 3000] {
        let text = format!("{bytes} {}", "x".repeat(8000));
        far.breaks_after(bytes);
        all[0].share(&text);
        friend.until("offline", |v| matches!(v.status, Status::Offline { why: Trouble::Lost, .. }));
        friend.sees(&text);
    }
    assert_eq!((near.count(), far.count()), (1, 5));
}

/// The computer crashed or got another address, so the server still thinks that the old connection is there.
#[test]
fn a_member_comes_back_while_the_server_still_has_the_old_connection() {
    let server = Server::new(|_| {});
    let line = Line::new(server.at, 0);
    let mut all = party(&server, &line, 2);
    all_share(&mut all, "before");
    line.silent(true);
    let file = all[1].file.lock().unwrap().clone();
    // The same place, but with another line to it.
    let new = Line::new(server.at, 0);
    let moved = file.replace(&format!(":{}/", line.at.port()), &format!(":{}/", new.at.port()));
    assert_ne!(file, moved);
    let begin = Instant::now();
    let mut back = Player::new(serde_json::from_str(&moved).unwrap());
    back.until("back", |v| v.status == Status::Online);
    assert!(begin.elapsed() < Duration::from_secs(2), "{:?}", begin.elapsed());
    line.silent(false);
    // Whatever the old connection still had to say does not end the new one.
    all[1].until("replaced", |v| matches!(v.status, Status::Stopped(_)));
    all[0].share("after");
    back.sees("after");
    back.share("from the new place");
    all[0].sees("from the new place");
    assert_eq!(new.count(), 1);
}

#[test]
fn a_restarted_server_gets_six_from_one_address_back() {
    let mut server = Server::new(|_| {});
    let line = Line::new(server.at, 50);
    let mut all = party(&server, &line, 6);
    all_share(&mut all, "before");
    server.stop();
    all.iter_mut().for_each(|p| _ = p.until("offline", |v| matches!(v.status, Status::Offline { .. })));
    server.start();
    let begin = Instant::now();
    all.iter_mut().for_each(|p| _ = p.until("back", |v| v.status == Status::Online));
    println!("all six were back after {:.1?}", begin.elapsed());
    all_share(&mut all, "after");
}

/// Closes the app and opens it again from its file, after something else happened.
fn while_away(player: Player, happens: impl FnOnce()) -> Player {
    let Player { link, file, .. } = player;
    drop(link);
    happens();
    let saved = serde_json::from_str(&file.lock().unwrap()).unwrap();
    Player::new(saved)
}

#[test]
fn a_party_from_its_start_to_its_end() {
    let server = Server::new(|s| s.per_address = 0);
    let line = Line::new(server.at, 5);
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let wrong = Secret::from_hex(&"ab".repeat(32)).unwrap();
    let mut stranger = Player::new(Saved::start(server.address(&line), wrong, now).unwrap());
    stranger.until("refused", |v| v.status == Status::Stopped(Stop::Refused(Refusal::StartKey)));

    let mut all = party(&server, &line, 5);
    let code = Code::read(&all[0].until("a code", |v| v.code.is_some()).code.unwrap().0).unwrap();
    let mut declined = Player::new(Saved::ask(&code, "Stranger").unwrap());
    let key = declined.me();
    all[0].until("a request", |v| v.newcomers.iter().any(|n| n.key == key));
    all[0].link.decline(key);
    declined.until("declined", |v| v.status == Status::Stopped(Stop::Refused(Refusal::Declined)));
    all_share(&mut all, &"x".repeat(8000));

    let mut removed = all.pop().unwrap();
    all[0].link.remove(removed.me());
    removed.until("removed", |v| matches!(v.status, Status::Stopped(_) | Status::Offline { why: Trouble::Refused(Refusal::NotMember), .. }));
    all[1].until("four are left", |v| v.members.len() == 4);

    // Handed over while one of them is away, and the first owner leaves.
    let away = all.pop().unwrap();
    let new_owner = all[1].me();
    let mut back = while_away(away, || {
        all[0].link.hand_over(new_owner);
        all[1].until("the new owner", |v| v.ready && v.members[0].key == new_owner);
        all[0].link.leave();
        all[0].until("left", |v| v.status == Status::Stopped(Stop::Left));
        all[1].until("three are left", |v| v.members.len() == 3);
    });
    back.until("the new owner", |v| v.status == Status::Online && v.members.len() == 3 && v.members[0].key == new_owner);

    // The end, also for someone who was away.
    let mut back = while_away(back, || {
        all[1].link.leave();
        for p in &mut all[1..] {
            p.until("the end", |v| v.status == Status::Stopped(Stop::Ended));
        }
    });
    back.until("the end", |v| v.status == Status::Stopped(Stop::Ended));
}

#[test]
fn an_owner_brings_the_party_back_to_a_server_that_lost_it() {
    let mut server = Server::new(|_| {});
    let line = Line::new(server.at, 5);
    let mut all = party(&server, &line, 1);
    server.stop();
    all[0].until("offline", |v| matches!(v.status, Status::Offline { .. }));
    for entry in std::fs::read_dir(&server.folder).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_dir() {
            std::fs::remove_dir_all(entry.path()).unwrap();
        }
    }
    server.start();
    assert_eq!(server.ask(&["parties"]), "There are no parties.");
    all[0].until("ready", |v| v.ready);
    assert!(server.ask(&["parties"]).contains("1 member"));
}

#[test]
#[ignore = "takes a few minutes, and prints figures"]
fn a_full_server_restarts() {
    for (delay, per_address) in [(10, 0), (50, 0), (150, 0)] {
        let mut server = Server::new(|s| s.per_address = per_address);
        let line = Line::new(server.at, delay);
        let mut parties: Vec<_> = thread::scope(|s| {
            let all: Vec<_> = (0..20).map(|_| s.spawn(|| party(&server, &line, 6))).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let before = line.count();
        server.stop();
        parties.iter_mut().flatten().for_each(|p| _ = p.until("offline", |v| matches!(v.status, Status::Offline { .. })));
        server.start();
        let begin = Instant::now();
        let mut times: Vec<_> = vec![];
        while times.len() < 120 {
            for p in parties.iter_mut().flatten() {
                let was = p.now.as_ref().is_some_and(|v| v.status == Status::Online);
                p.went_through();
                if !was && p.now.as_ref().is_some_and(|v| v.status == Status::Online) {
                    times.push(begin.elapsed());
                }
            }
            assert!(begin.elapsed() < Duration::from_secs(400), "only {} came back", times.len());
            sleep(ms(5));
        }
        println!("{delay} ms each way, limit for one address {per_address}: half back after {:.1?}, all after {:.1?}, with {} tries for 120", times[60], times[119], line.count() - before);
    }
}

#[test]
#[ignore = "takes two minutes"]
fn a_line_that_went_silent_is_noticed() {
    let server = Server::new(|_| {});
    let line = Line::new(server.at, 0);
    let mut all = party(&server, &line, 2);
    line.silent(true);
    let begin = Instant::now();
    all[1].until_within(Duration::from_secs(90), "offline", |v| matches!(v.status, Status::Offline { .. }));
    println!("noticed after {:.0?}", begin.elapsed());
    line.cut();
    line.silent(false);
    all[1].until("back", |v| v.status == Status::Online);
}
