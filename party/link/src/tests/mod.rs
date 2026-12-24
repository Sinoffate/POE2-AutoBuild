//! There is no real server in here: `server.rs` is a small one that does what the messages say, and also lies when asked to.

mod code;
mod link;
mod members;
mod server;

use crate::seat::{Checks, Home, Member, Moved, Save, Saved, Seat, Status, Stop, View};
use crate::{Address, Code, Key, Secret, Version};
use party_messages::{ToApp, ToServer};
use server::Server;

const START_KEY: [u8; 32] = [7; 32];
const APP: Version = Version(2, 0, 0);
const NOW: u64 = 1_800_000_000_000;

fn address(key: Key) -> Address {
    Address::new("party.example.org", 7777, key).expect("an address")
}
struct Readable;
impl Checks for Readable {
    fn name(&self, name: &str) -> bool {
        !name.contains('\n')
    }
    fn state(&self, content: &[u8]) -> bool {
        !content.starts_with(b"nonsense")
    }
}

/// Some apps and their server, with a clock that only moves when told to.
struct World {
    server: Server,
    now: u64,
    apps: Vec<App>,
}
struct App {
    seat: Seat,
    there: bool,
    /// Everything that the server sent to it, so that it can be sent again.
    heard: Vec<ToApp>,
}

impl World {
    /// A party with its owner, who is app 0.
    fn new() -> Self {
        let mut world = Self { server: Server::new(START_KEY), now: NOW, apps: vec![] };
        world.add(Saved::start(address([1; 32]), Secret(START_KEY), NOW).unwrap());
        world.connect(0);
        world
    }
    /// A party of this many, who are all there and share something.
    fn of(count: usize) -> Self {
        let mut world = Self::new();
        for i in 1..count {
            world.ask(&format!("Friend {i}"));
            world.let_in(i);
        }
        (0..count).for_each(|i| world.share(i, &format!("state of {i}")));
        world.wait(5000);
        world
    }
    fn add(&mut self, saved: Saved) -> usize {
        self.apps.push(App { seat: Seat::new(saved), there: false, heard: vec![] });
        self.apps.len() - 1
    }
    fn code(&mut self) -> Code {
        if self.view(0).code.is_none() {
            self.act(0, |s, now| s.new_code(now));
        }
        Code::read(&self.view(0).code.expect("a code").0).unwrap()
    }
    /// Someone asks to join and waits.
    fn ask(&mut self, name: &str) -> usize {
        let saved = Saved::ask(&self.code(), name).unwrap();
        let app = self.add(saved);
        self.connect(app);
        app
    }
    fn let_in(&mut self, app: usize) {
        let key = self.key(app);
        self.act(0, |s, now| s.let_in(&key, now));
        assert!(self.is_in(0, app), "the owner did not let {app} in");
    }
    fn key(&self, app: usize) -> Key {
        self.view(app).me
    }
    fn view(&self, app: usize) -> View {
        let seat = &self.apps[app].seat;
        seat.view(seat.stopped().map(Status::Stopped).or(seat.settled()).unwrap_or(Status::Connecting), self.now)
    }
    fn stopped(&self, app: usize) -> Option<Stop> {
        self.apps[app].seat.stopped()
    }
    fn is_in(&self, sees: usize, app: usize) -> bool {
        self.view(sees).members.iter().any(|m| m.key == self.key(app))
    }
    fn member(&self, sees: usize, app: usize) -> Member {
        self.view(sees).members.into_iter().find(|m| m.key == self.key(app)).expect("not on the list")
    }
    /// What one app has from another.
    fn sees(&self, sees: usize, app: usize) -> Option<String> {
        self.member(sees, app).state.map(|(content, _)| String::from_utf8(content).unwrap())
    }
    fn act(&mut self, app: usize, act: impl FnOnce(&mut Seat, u64)) {
        act(&mut self.apps[app].seat, self.now);
        self.run();
    }
    fn share(&mut self, app: usize, text: &str) {
        self.act(app, |s, now| assert!(s.share(text.into(), now)));
    }
    fn connect(&mut self, app: usize) {
        self.disconnect(app);
        if self.stopped(app).is_some() {
            return;
        }
        self.apps[app].there = true;
        let (key, first) = (self.key(app), self.apps[app].seat.hello(APP));
        self.server.connect(key);
        first.into_iter().for_each(|m| self.server.hear(key, m));
        self.run();
    }
    fn disconnect(&mut self, app: usize) {
        self.server.disconnect(&self.key(app));
        self.apps[app].there = false;
        self.apps[app].seat.disconnected();
    }
    fn wait(&mut self, time: u64) {
        self.now += time;
        self.run();
    }
    /// The app closes and starts again from its file.
    fn restart(&mut self, app: usize) {
        let file = serde_json::to_string(&self.apps[app].seat.saved).unwrap();
        self.disconnect(app);
        self.apps[app].seat = Seat::new(serde_json::from_str(&file).unwrap());
    }
    /// The server says something, and the app takes it. False if it ends the connection because of it.
    fn tell(&mut self, app: usize, message: ToApp) -> bool {
        let ok = self.apps[app].seat.receive(message, self.now, &Readable).is_ok();
        if !ok {
            self.disconnect(app);
        }
        self.run();
        ok
    }
    /// Until nobody has anything left to say.
    fn run(&mut self) {
        for _ in 0..1000 {
            let mut quiet = true;
            for i in 0..self.apps.len() {
                let key = self.key(i);
                if !self.apps[i].there {
                    continue;
                }
                let seat = &mut self.apps[i].seat;
                seat.send_state(self.now);
                seat.save = Save::No;
                let out: Vec<ToServer> = seat.take_out();
                quiet &= out.is_empty();
                out.into_iter().for_each(|m| self.server.hear(key, m));
                for message in self.server.says(&key) {
                    quiet = false;
                    let last = matches!(message, ToApp::Refused(_));
                    let app = &mut self.apps[i];
                    app.heard.push(message.clone());
                    if app.seat.receive(message, self.now, &Readable).is_err() || last {
                        self.disconnect(i);
                        break;
                    }
                }
                if self.stopped(i).is_some() && self.apps[i].there {
                    self.disconnect(i);
                }
            }
            if quiet {
                return;
            }
        }
        panic!("they never stop talking");
    }
}
