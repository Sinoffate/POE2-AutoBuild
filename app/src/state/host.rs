//! Hosting a party: its server runs inside the app, while the app is open and the player wants it to. Everybody else is reached by the
//! address in the party code. The player's own app goes straight to its server on this computer.
//!
//! Without hosting there is no thread, no open port and no folder.

use super::router::{self, Heard, Open, Router, Why, Wish};
use super::{Msg, Post};
use autobuild_core::party::Party;
use party_link::{Address, Key};
use poe2_autobuild_party::host::{Host, Problem};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// The folder of the server's files, which hold keys. It is never in a backup or a report.
const FOLDER: &str = "party-server";
pub const PORT: u16 = 7777;
/// How long the server goes on after the party has ended, so that everyone who is there hears of it.
const LAST_WORDS: Duration = Duration::from_secs(5);
/// How long a start waits for the folder. After quick clicks, the server from the click before still has it for a moment.
const FOLDER_FREE: Duration = Duration::from_secs(3);

/// What the player chose. It is kept with the party.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hosting {
    pub on: bool,
    pub port: u16,
    /// Where friends find this computer, if the player entered it, with a port if theirs is another one. Otherwise it is the address
    /// in the home network.
    pub typed: Option<(String, Option<u16>)>,
    /// Friends come through the router, after a click.
    #[serde(default)]
    pub router: bool,
    /// The router that the app may ask again by itself, by its fingerprint. The player turned that on.
    #[serde(default)]
    pub again: Option<String>,
    /// What the party code says.
    pub given: (String, u16),
    /// The members have an older address.
    #[serde(default)]
    pub resend: bool,
}
impl Hosting {
    /// None without a network.
    pub(super) fn new(port: u16) -> Option<Self> {
        Some(Self { on: true, port, typed: None, router: false, again: None, given: (home_address()?, port), resend: false })
    }
    /// Looks for the address again, which can change. Whether it did.
    pub(super) fn look(&mut self) -> bool {
        let now = match &self.typed {
            // The router names it.
            _ if self.router => None,
            Some((host, port)) => Some((host.clone(), port.unwrap_or(self.port))),
            None => home_address().map(|h| (h, self.port)),
        };
        now.is_some_and(|n| self.give(n))
    }
    fn give(&mut self, new: (String, u16)) -> bool {
        let changed = new != self.given;
        if changed {
            (self.given, self.resend) = (new, true);
        }
        changed
    }
    pub fn address(&self) -> String {
        let (host, port) = &self.given;
        if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
    }
}

/// This computer in its own network. Nothing is sent for it: the system only looks up which way it would go.
fn home_address() -> Option<String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // An address that is only for examples, so it belongs to nobody.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}
/// Reads an address that the player typed, with or without a port.
pub(super) fn read_place(text: &str) -> Option<(String, Option<u16>)> {
    let text = text.trim();
    let (host, port) = match text.parse::<IpAddr>() {
        Ok(_) => (text, None),
        Err(_) => match text.rsplit_once(':') {
            Some((host, port)) => (host, Some(port.parse().ok()?)),
            None => (text, None),
        },
    };
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    let own = host.parse::<IpAddr>().map_or(host.eq_ignore_ascii_case("localhost"), |ip| ip.is_loopback() || ip.is_unspecified());
    let good = Address::new(host, port.unwrap_or(PORT), Key::default())?;
    (!own).then(|| (good.host().to_owned(), port))
}

/// How it stands with the router.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gateway {
    /// Nothing is asked before a click, or before the server is there.
    Shut,
    Asking,
    /// No router answered yet, and the app looks again without a click.
    Waiting(Why),
    Open,
    /// It was open, and is tried again.
    Shaky(Why),
    Failed(Why),
}

/// The player's side of hosting.
pub struct Hosted {
    pub set: Hosting,
    folder: PathBuf,
    pub(super) server: Option<Host>,
    /// The start that counts, so that an older one is not taken for it and gives up. 0 when none does.
    id: Arc<AtomicU64>,
    pub starting: bool,
    /// Why it does not run, and whether another port may help.
    pub problem: Option<(String, bool)>,
    /// The party that starts once the server is there.
    pub(super) new: Option<Party>,
    closing: Option<Closing>,
    pub gateway: Gateway,
    /// The router did not say that it closed the port.
    pub left_open: bool,
    /// The fingerprint of the router that opened the port, if it says who it is.
    pub known: Option<String>,
    router: Option<Router>,
    /// The router is asked without a click.
    by_itself: bool,
    router_id: u64,
    pub(super) open: Open,
}
static STARTS: AtomicU64 = AtomicU64::new(1);
impl Hosted {
    pub(super) fn new(set: Hosting, dir: &Path) -> Self {
        Self {
            set,
            folder: dir.join(FOLDER),
            server: None,
            id: Arc::default(),
            starting: false,
            problem: None,
            new: None,
            closing: None,
            gateway: Gateway::Shut,
            left_open: false,
            known: None,
            router: None,
            by_itself: false,
            router_id: 0,
            open: router::open,
        }
    }
    /// Starts it in the background, because its files can take a moment.
    pub(super) fn start(&mut self, before: Option<Closing>, post: &Post) {
        let (id, fresh, port) = (STARTS.fetch_add(1, Ordering::Relaxed), self.new.is_some(), self.set.port);
        self.id.store(id, Ordering::Relaxed);
        (self.starting, self.problem) = (true, None);
        self.shut_router();
        let (post, folder, closing, server) = (post.clone(), self.folder.clone(), self.closing.take(), self.server.take());
        let wanted = self.id.clone();
        thread::spawn(move || {
            [before, closing].into_iter().flatten().for_each(Closing::finish);
            drop(server);
            let go = || {
                // What is left of an older party would take the room of this one.
                if fresh {
                    Host::delete(&folder).map_err(|e| if e.kind() == ErrorKind::ResourceBusy { Problem::Folder } else { Problem::Files(e.kind()) })?;
                }
                Host::start(&folder, port)
            };
            let began = Instant::now();
            let mut went = go();
            while matches!(went, Err(Problem::Folder)) && began.elapsed() < FOLDER_FREE && wanted.load(Ordering::Relaxed) == id {
                thread::sleep(Duration::from_millis(20));
                went = go();
            }
            post.send(Msg::Hosted(id, Box::new(went)));
        });
    }
    /// Takes the server that was started. Whether it runs now.
    pub(super) fn started(&mut self, id: u64, went: Result<Host, Problem>) -> bool {
        if id != self.id.load(Ordering::Relaxed) || !self.set.on {
            // Saying goodbye takes a moment.
            thread::spawn(move || drop(went));
            return false;
        }
        self.starting = false;
        match went {
            Ok(host) => {
                self.set.port = host.port;
                self.server = Some(host);
            }
            Err(why) => self.problem = Some(says(why, self.set.port)),
        }
        self.server.is_some()
    }
    pub(super) fn runs(&self) -> bool {
        self.server.as_ref().is_some_and(Host::is_running)
    }
    /// Has the router let friends in, after a click.
    pub(super) fn ask_router(&mut self, post: &Post) {
        self.wish(None, post);
    }
    /// The same without a click, if the player wants that. Only the router from before is asked.
    pub(super) fn ask_again(&mut self, post: &Post) {
        if let Some(router) = self.set.again.clone().filter(|_| self.set.router && self.gateway == Gateway::Shut) {
            // Another port was chosen when they are far apart.
            let outside = if self.set.given.1.checked_sub(self.set.port).is_some_and(|d| d < 5) { self.set.given.1 } else { self.set.port };
            self.wish(Some((outside, router)), post);
        }
    }
    /// The player wants a click for it from now on. What is not open yet does not open any more, unless a click asked for it.
    pub(super) fn never_again(&mut self) {
        self.set.again = None;
        if self.by_itself && matches!(self.gateway, Gateway::Asking | Gateway::Waiting(_)) {
            self.shut_router();
        }
    }
    /// Only while the server is there: another program could have its port.
    fn wish(&mut self, again: Option<(u16, String)>, post: &Post) {
        self.by_itself = again.is_some();
        (self.router_id, self.gateway, self.left_open) = (STARTS.fetch_add(1, Ordering::Relaxed), Gateway::Asking, false);
        self.router = Some(Router::ask(self.router_id, Wish { port: self.set.port, again }, self.router.take(), self.open, post));
    }
    pub(super) fn shut_router(&mut self) {
        self.gateway = Gateway::Shut;
        // It stays, so that the next one waits for it.
        self.router.iter_mut().for_each(Router::stop);
    }
    /// Takes what the router said. Whether something changed that is kept.
    pub(super) fn heard(&mut self, id: u64, heard: Heard) -> bool {
        if id != self.router_id {
            return false;
        }
        if let Heard::Closed(sure) = heard {
            self.left_open = !sure;
            return false;
        }
        // Said before it knew that the player wants something else.
        if self.gateway == Gateway::Shut {
            return false;
        }
        self.gateway = match heard {
            Heard::Shaky(why) if matches!(self.gateway, Gateway::Asking | Gateway::Waiting(_)) => Gateway::Waiting(why),
            Heard::Shaky(why) => Gateway::Shaky(why),
            Heard::Failed(why) => Gateway::Failed(why),
            Heard::Open(at, router) => {
                (self.gateway, self.known) = (Gateway::Open, router);
                // The switch was for the router from before.
                let other = self.set.again.is_some() && self.set.again != self.known;
                if other {
                    self.set.again = None;
                }
                return self.set.give(at) || other;
            }
            Heard::Closed(_) => Gateway::Shut,
        };
        false
    }
    /// The player does not host for now.
    pub(super) fn stop(&mut self) {
        (self.set.on, self.starting, self.problem) = (false, false, None);
        self.id.store(0, Ordering::Relaxed);
        self.shut_router();
        if let Some(server) = self.server.take() {
            self.closing = Some(Closing::new(self.closing.take(), server, Duration::ZERO, None));
        }
    }
    /// The party is over, so nothing of its server is kept.
    pub(super) fn over(mut self) -> Option<Closing> {
        self.shut_router();
        match self.server.take() {
            Some(server) => Some(Closing::new(self.closing.take(), server, LAST_WORDS, Some(self.folder.clone())).with(self.router.take())),
            None => {
                self.closing.take().into_iter().for_each(Closing::finish);
                let _ = Host::delete(&self.folder);
                None
            }
        }
    }
    /// Where this app itself finds the server.
    pub(super) fn address(&self) -> Option<Address> {
        let s = self.server.as_ref()?;
        Address::new("127.0.0.1", s.port, s.key)
    }
    /// Notices when the server stopped because of a mistake in it.
    pub fn trouble(&self) -> Option<(&str, bool)> {
        if self.server.as_ref().is_some_and(|s| !s.is_running()) {
            return Some(("The party's server has stopped because of a fault in it.", false));
        }
        self.problem.as_ref().map(|(text, port)| (text.as_str(), *port))
    }
}
impl Drop for Hosted {
    fn drop(&mut self) {
        self.id.store(0, Ordering::Relaxed);
        // The app closes, or starts again with the same port and files.
        self.shut_router();
        self.server = None;
        self.router.take().into_iter().for_each(Router::finish);
        self.closing.take().into_iter().for_each(Closing::finish);
    }
}
/// Deletes what a server left behind that belongs to no party any more.
pub(super) fn clean(dir: &Path) {
    let _ = Host::delete(&dir.join(FOLDER));
}

/// A server that is about to stop, in a thread of its own.
pub(super) struct Closing(Sender<()>, JoinHandle<()>, Option<Router>);
impl Closing {
    fn new(before: Option<Closing>, server: Host, after: Duration, delete: Option<PathBuf>) -> Self {
        let (hurry, wait) = channel::<()>();
        let work = move || {
            before.into_iter().for_each(Closing::finish);
            let _ = wait.recv_timeout(after);
            drop(server);
            if let Some(folder) = delete {
                let _ = Host::delete(&folder);
            }
        };
        Self(hurry, thread::spawn(work), None)
    }
    /// The port of the router that closes too.
    fn with(self, router: Option<Router>) -> Self {
        Self(self.0, self.1, router)
    }
    /// Now, and comes back when it is done.
    pub(super) fn finish(self) {
        drop(self.0);
        let _ = self.1.join();
        self.2.into_iter().for_each(Router::finish);
    }
}

/// What the page says, and whether another port may help.
fn says(why: Problem, port: u16) -> (String, bool) {
    match why {
        Problem::PortTaken => (format!("Another program uses port {port}. Close it, or choose another port."), true),
        Problem::Port(e) => (format!("Your system does not let the app use port {port}: {e}. Choose another one."), true),
        Problem::Folder => ("Another copy of the app hosts a party on this computer.".into(), false),
        Problem::Files(e) => (format!("The app cannot use its folder for the party's server, {FOLDER}: {e}."), false),
    }
}

/// To see and test the page without a server.
#[cfg(test)]
pub fn made_up_host() -> Option<Box<Hosted>> {
    let set = Hosting { on: true, port: PORT, typed: None, router: false, again: None, given: ("192.168.1.20".into(), PORT), resend: false };
    Some(Box::new(Hosted::new(set, Path::new("nowhere"))))
}

#[cfg(test)]
#[test]
fn typed_addresses_are_read() {
    let read = |t: &str| read_place(t).map(|(h, p)| format!("{h} {p:?}"));
    for (text, is) in [
        (" 203.0.113.7 ", "203.0.113.7 None"),
        ("203.0.113.7:9000", "203.0.113.7 Some(9000)"),
        ("Home.Example.org", "home.example.org None"),
        ("home.example.org:7778", "home.example.org Some(7778)"),
        ("2001:db8::7", "2001:db8::7 None"),
        ("[2001:db8::7]:9000", "2001:db8::7 Some(9000)"),
    ] {
        assert_eq!(read(text).as_deref(), Some(is), "{text}");
    }
    for bad in ["", "http://home.example.org", "home:80", "home:port", "home.example.org:99999", "a b", "127.0.0.1", "localhost", "[::1]:7777", "0.0.0.0"] {
        assert_eq!(read(bad), None, "{bad}");
    }
}
