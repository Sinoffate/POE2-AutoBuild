//! The server as the app has it inside, with the app's own connection. Also on Windows.

use party_link::{Address, App, Checks, Code, Link, Saved, Secret, Status, Stop, Trouble, Version, View, to_hex};
use poe2_autobuild_party::host::{Host, Problem};
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let it = Self(std::env::temp_dir().join(format!("party-host-{name}-{}", std::process::id())));
        Host::delete(&it.0).unwrap();
        it
    }
    fn start(&self, port: u16) -> Host {
        Host::start(&self.0, port).unwrap_or_else(|e| panic!("{e:?}"))
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = Host::delete(&self.0);
    }
}

type File = Arc<Mutex<String>>;
struct Page(Sender<View>, File);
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
        *self.1.lock().unwrap() = serde_json::to_string(saved).unwrap();
        true
    }
    fn show(&mut self, view: View) {
        let _ = self.0.send(view);
    }
}
struct Player {
    link: Link,
    views: Receiver<View>,
    file: File,
}
impl Player {
    fn new(saved: Saved) -> Self {
        let ((tell, views), file) = (channel(), File::default());
        Self { link: Link::new(saved, Version(9, 0, 0), Page(tell, file.clone())).unwrap(), views, file }
    }
    /// Starts a party, as the one who hosts it.
    fn start(host: &Host) -> Self {
        let key = Secret::from_hex(&to_hex(&host.start_key)).unwrap();
        Self::new(Saved::start(at("127.0.0.1", host), key, 1_800_000_000_000).unwrap())
    }
    fn until(&self, what: &str, is: impl Fn(&View) -> bool) -> View {
        let began = Instant::now();
        let mut last = None;
        while let Ok(v) = self.views.recv_timeout(Duration::from_secs(30).saturating_sub(began.elapsed())) {
            if is(&v) {
                return v;
            }
            last = Some(v.status);
        }
        panic!("never: {what}, but {last:?}")
    }
}
fn at(place: &str, host: &Host) -> Address {
    Address::new(place, host.port, host.key).unwrap()
}
fn size(folder: &Path) -> usize {
    fs::read_dir(folder.join("parties")).unwrap().count()
}

#[test]
fn a_player_hosts_and_a_friend_joins() {
    let folder = Folder::new("join");
    let host = folder.start(0);
    assert!(host.is_running() && host.port >= 1024);
    let owner = Player::start(&host);
    owner.until("ready", |v| v.ready);
    owner.link.new_code();
    let code = Code::read(&owner.until("a code", |v| v.code.is_some()).code.unwrap().0).unwrap();
    let friend = Player::new(Saved::ask(&code, "Friend").unwrap());
    let new = owner.until("a request", |v| !v.newcomers.is_empty()).newcomers.remove(0);
    owner.link.let_in(new.key);
    friend.until("in", |v| v.status == Status::Online);
    friend.link.share(b"hello".to_vec());
    owner.until("hello", |v| v.members.iter().any(|m| m.state.as_ref().is_some_and(|(s, _)| s == b"hello")));

    // There is room for this party only.
    let other = Player::start(&host);
    other.until("no room", |v| matches!(v.status, Status::Offline { why: Trouble::Refused(party_link::Refusal::ServerFull), .. }));
    drop(other);

    // The app closes and opens again: the same key, and everyone comes back by themselves.
    let (port, key, start_key) = (host.port, host.key, host.start_key);
    drop(host);
    friend.until("offline", |v| matches!(v.status, Status::Offline { .. }));
    let host = folder.start(port);
    assert!((host.port, host.key, host.start_key) == (port, key, start_key));
    friend.link.again();
    friend.until("back", |v| v.status == Status::Online);
    owner.link.again();
    owner.until("ready again", |v| v.ready);

    // The end reaches the friend, although the server stops soon after.
    owner.link.leave();
    owner.until("ended", |v| matches!(v.status, Status::Stopped(Stop::Ended | Stop::Left)));
    drop(host);
    friend.until("ended for the friend", |v| v.status == Status::Stopped(Stop::Ended));
    assert!(!friend.file.lock().unwrap().is_empty() && size(&folder.0) > 0);
    Host::delete(&folder.0).unwrap();
    assert!(!folder.0.exists());
    Host::delete(&folder.0).unwrap();
}

#[test]
fn it_says_why_it_does_not_start() {
    let folder = Folder::new("why");
    let taken = TcpListener::bind("0.0.0.0:0").unwrap();
    let problem = |folder: &Path, port| Host::start(folder, port).err();
    assert_eq!(problem(&folder.0, taken.local_addr().unwrap().port()), Some(Problem::PortTaken));
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    assert_eq!(problem(&folder.0, taken.local_addr().unwrap().port()), Some(Problem::PortTaken));
    let host = folder.start(0);
    assert_eq!(problem(&folder.0, 0), Some(Problem::Folder));
    // The one that runs has lost nothing by that, and nobody can delete its files.
    assert!(Host::delete(&folder.0).is_err() && host.is_running() && folder.0.join("server.key").exists());
    drop(host);
    drop(folder.start(0));
    fs::write(folder.0.join("server.key"), "damaged").unwrap();
    assert!(matches!(problem(&folder.0, 0), Some(Problem::Files(_))));
    let file = folder.0.join("a file");
    fs::write(&file, "").unwrap();
    assert!(matches!(problem(&file, 0), Some(Problem::Files(_))));
}

#[test]
fn both_kinds_of_addresses_reach_it() {
    let folder = Folder::new("kinds");
    let host = folder.start(0);
    Player::start(&host).until("ready", |v| v.ready);
    if TcpListener::bind("[::1]:0").is_ok() {
        std::net::TcpStream::connect(("::1", host.port)).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn nobody_else_can_read_its_files() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("rights");
    drop(folder.start(0));
    let rights = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(rights(&folder.0), 0o700);
    for key in ["server.key", "start.key"] {
        assert_eq!(rights(&folder.0.join(key)), 0o600, "{key}");
    }
}
