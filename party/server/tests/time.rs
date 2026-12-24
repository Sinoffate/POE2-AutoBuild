//! What happens after minutes, days and weeks, and with a disk that does not work. Without a network.
#![cfg(target_os = "linux")]

use ed25519_dalek::SigningKey;
use party_messages::*;
use poe2_autobuild_party::{
    parties::{Parties, Session},
    settings::{Net, Settings},
    store::Store,
};
use std::fs;
use std::path::PathBuf;

const DAY: u64 = 24 * 60 * 60;
const NOW: u64 = 20_000 * DAY;

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let f = std::env::temp_dir().join(format!("party-time-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&f);
        Self(f)
    }
    fn open(&self) -> Parties {
        Parties::open(Store::open(&self.0).unwrap(), &Settings::default()).unwrap()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn net(text: &str) -> Net {
    text.parse::<std::net::IpAddr>().unwrap().into()
}
fn sign(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}
fn member(n: u8) -> Member {
    Member { key: [n; 32], sign: sign(n).verifying_key().to_bytes() }
}
fn lists(members: &[u8]) -> Lists {
    Lists::start([1; 32], 1, &sign(1)).unwrap().next(0, members.iter().map(|n| member(*n)).collect(), &sign(1)).unwrap()
}
/// Someone who said hello.
fn session(p: &mut Parties, n: u8, from: &str) -> Session {
    let mut s = Session::new([n; 32], net(from));
    p.receive(&mut s, ToServer::Hello(Hello { format: 1, version: Version(2, 0, 0) }), NOW).unwrap();
    s
}
fn all(p: &Parties, s: &Session) -> Vec<ToApp> {
    let mut got = vec![];
    while let Some((message, last)) = p.next(s) {
        got.push(message);
        if last {
            break;
        }
    }
    got
}
fn start(p: &mut Parties, l: &Lists) -> Session {
    let mut owner = session(p, 1, "10.0.0.1");
    let start_key = *p.start_key();
    p.receive(&mut owner, ToServer::Open { start_key, lists: l.clone() }, NOW).unwrap();
    owner
}
fn ask(p: &mut Parties, l: &Lists, n: u8, from: &str, now: u64) -> Result<Session, Refusal> {
    let mut s = session(p, n, from);
    p.receive(&mut s, ToServer::Ask { party: l.party(), ticket: [3; 32], sealed: vec![n] }, now).map(|()| s)
}

#[test]
fn an_unused_party_is_deleted_after_60_days() {
    let f = Folder::new("unused");
    let (mut p, l) = (f.open(), lists(&[1, 2]));
    let owner = start(&mut p, &l);
    p.look_after(NOW + 100 * DAY);
    assert_eq!(p.list(NOW + 101 * DAY), [(l.party(), 2, 1)], "someone is connected");
    p.gone(&owner);
    p.look_after(NOW + 160 * DAY);
    assert_eq!(p.list(NOW).len(), 1);
    let mut p = f.open();
    p.look_after(NOW + 161 * DAY);
    assert!(p.list(NOW).is_empty() && f.open().list(NOW).is_empty());
}

#[test]
fn a_code_counts_for_a_day_and_a_request_for_a_week() {
    let f = Folder::new("code");
    let (mut p, l) = (f.open(), lists(&[1]));
    let mut owner = start(&mut p, &l);
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: u32::MAX }, NOW).unwrap();
    all(&p, &owner);
    let waits = ask(&mut p, &l, 5, "10.0.0.5", NOW + DAY - 1).unwrap();
    assert_eq!(ask(&mut p, &l, 6, "10.0.0.6", NOW + DAY).err(), Some(Refusal::Code));
    // Sending the same code again does not make it count for longer.
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: 1000 }, NOW + DAY).unwrap();
    assert_eq!(ask(&mut p, &l, 6, "10.0.0.6", NOW + DAY).err(), Some(Refusal::Code));
    assert_eq!(all(&p, &owner), [ToApp::Request { from: [5; 32], sealed: vec![5] }]);
    p.look_after(NOW + 7 * DAY);
    assert_eq!(all(&p, &owner), []);
    p.look_after(NOW + 8 * DAY);
    assert_eq!(all(&p, &owner), [ToApp::Withdrawn { from: [5; 32] }]);
    assert_eq!(all(&p, &waits).pop(), Some(ToApp::Refused(Refusal::Code)));
}

#[test]
fn three_requests_from_one_address() {
    let f = Folder::new("address");
    let (mut p, l) = (f.open(), lists(&[1]));
    let mut owner = start(&mut p, &l);
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: 1000 }, NOW).unwrap();
    // A whole /64 network counts as one, and so does an IPv4 address that is written as IPv6.
    for (n, from) in [(5, "2001:db8::1"), (6, "2001:db8::2"), (7, "2001:db8:0:0:9::")] {
        ask(&mut p, &l, n, from, NOW).unwrap();
    }
    assert_eq!(ask(&mut p, &l, 8, "2001:db8::3", NOW).err(), Some(Refusal::WaitingFull));
    ask(&mut p, &l, 8, "2001:db8:0:1::3", NOW).unwrap();
    // The same one again is no other request.
    ask(&mut p, &l, 5, "2001:db8::1", NOW).unwrap();
    assert_eq!(net("::ffff:10.0.0.1"), net("10.0.0.1"));
}

#[test]
fn a_full_party_takes_no_requests() {
    let f = Folder::new("full");
    let (mut p, l) = (f.open(), lists(&[1, 2, 3, 4, 5, 6]));
    let mut owner = start(&mut p, &l);
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: 1000 }, NOW).unwrap();
    assert_eq!(ask(&mut p, &l, 8, "10.0.0.8", NOW).err(), Some(Refusal::PartyFull));
}

#[test]
fn wrong_start_keys_are_forgiven_after_a_while() {
    let f = Folder::new("wrong");
    let (mut p, l) = (f.open(), lists(&[1]));
    let open = |p: &mut Parties, right: bool, from: &str, now| {
        let mut s = session(p, 1, from);
        let start_key = if right { *p.start_key() } else { [0; 32] };
        p.receive(&mut s, ToServer::Open { start_key, lists: l.clone() }, now)
    };
    for n in 0..30 {
        assert_eq!(open(&mut p, false, "10.0.0.1", NOW + n * 61), Err(Refusal::StartKey), "one a minute is no attack");
    }
    let now = NOW + DAY;
    for _ in 0..10 {
        assert_eq!(open(&mut p, false, "10.0.0.1", now), Err(Refusal::StartKey));
    }
    assert_eq!(open(&mut p, true, "10.0.0.1", now + 599), Err(Refusal::Pause));
    assert_eq!(open(&mut p, false, "10.0.0.2", now + 599), Err(Refusal::StartKey), "others are not held up");
    assert_eq!(open(&mut p, true, "10.0.0.1", now + 600), Ok(()));
}

#[test]
fn nothing_changes_when_the_disk_does_not_work() {
    let f = Folder::new("disk");
    let (mut p, l) = (f.open(), lists(&[1, 2]));
    let mut owner = start(&mut p, &l);
    assert_eq!(all(&p, &owner).len(), 2);
    // A folder in the place of the new file cannot be written to, not even by root.
    let new = f.0.join("parties").join(format!("{}.party.new", to_hex(&l.party())));
    fs::create_dir(&new).unwrap();
    let next = l.next(0, vec![member(1)], &sign(1)).unwrap();
    assert_eq!(p.receive(&mut owner, ToServer::List(next.clone()), NOW), Err(Refusal::Stopping));
    assert_eq!(p.list(NOW), [(l.party(), 2, 0)]);
    // A member can still come in, on another day too.
    let mut second = session(&mut p, 2, "10.0.0.2");
    p.receive(&mut second, ToServer::Enter { party: l.party() }, NOW + DAY).unwrap();
    fs::remove_dir(&new).unwrap();
    p.receive(&mut owner, ToServer::List(next.clone()), NOW).unwrap();
    assert_eq!(all(&p, &owner), [ToApp::List(next)]);
    assert_eq!(f.open().list(NOW).first().map(|(_, n, _)| *n), Some(1));
}

#[test]
fn what_waits_for_a_slow_app_has_a_limit() {
    let f = Folder::new("slow");
    let (mut p, l) = (f.open(), lists(&[1, 2]));
    let mut owner = start(&mut p, &l);
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: 1000 }, NOW).unwrap();
    let mut second = session(&mut p, 2, "10.0.0.2");
    p.receive(&mut second, ToServer::Enter { party: l.party() }, NOW).unwrap();
    let mut newest = l.clone();
    for n in 0..500u16 {
        let mut s = ask(&mut p, &l, 10, "10.0.0.9", NOW).unwrap();
        p.receive(&mut s, ToServer::Withdraw, NOW).unwrap();
        p.gone(&s);
        p.receive(&mut second, ToServer::State { to: [1; 32], sealed: n.to_be_bytes().to_vec() }, NOW).unwrap();
        newest = newest.next(0, vec![member(1), member(2)], &sign(1)).unwrap();
        p.receive(&mut second, ToServer::List(newest.clone()), NOW).unwrap();
        p.receive(&mut owner, ToServer::Alive, NOW).unwrap();
    }
    let got = all(&p, &owner);
    let state = ToApp::State { from: [2; 32], sealed: 499u16.to_be_bytes().to_vec() };
    assert_eq!(got[1..], [ToApp::Party(newest.clone()), ToApp::List(newest), state, ToApp::Alive]);
}

#[test]
fn the_host_can_change_the_limits() {
    let read = |all: &'static [(&str, &str)]| Settings::read(|name| all.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string()));
    let s = read(&[("PARTY_PORT", "9000"), ("PARTY_PER_ADDRESS", "0"), ("PARTY_LIMIT", "3"), ("PARTY_DATA", "/x")]).unwrap();
    assert_eq!((s.port, s.per_address, s.parties, s.signing_in, s.data), (9000, 0, 3, 32, "/x".into()));
    assert!(read(&[("PARTY_PORT", "80")]).unwrap_err().contains("PARTY_PORT") && read(&[("PARTY_LIMIT", "many")]).is_err());
}

#[test]
fn someone_who_waits_hears_that_the_party_ended() {
    let f = Folder::new("ended");
    let (mut p, l) = (f.open(), lists(&[1]));
    let mut owner = start(&mut p, &l);
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: 1000 }, NOW).unwrap();
    let waits = ask(&mut p, &l, 5, "10.0.0.5", NOW).unwrap();
    assert_eq!(all(&p, &waits).last(), Some(&ToApp::Waiting));
    p.receive(&mut owner, ToServer::List(l.next(0, vec![], &sign(1)).unwrap()), NOW).unwrap();
    assert_eq!(all(&p, &waits), [ToApp::Refused(Refusal::Code)]);
}

#[test]
fn a_member_is_never_kept_waiting() {
    let f = Folder::new("let-in");
    let (mut p, l) = (f.open(), lists(&[1]));
    let mut owner = start(&mut p, &l);
    p.receive(&mut owner, ToServer::Code { ticket: [3; 32], seconds: 1000 }, NOW).unwrap();
    for n in [5, 6] {
        ask(&mut p, &l, n, "10.0.0.5", NOW).unwrap();
    }
    p.receive(&mut owner, ToServer::Decline { who: [6; 32] }, NOW).unwrap();
    p.look_after(NOW);
    let states = f.0.join("parties").join(format!("{}.states", to_hex(&l.party())));
    let before = fs::read(&states).unwrap();
    // This one is let in before it could hear that it waits.
    let slow = ask(&mut p, &l, 5, "10.0.0.5", NOW).unwrap();
    let l = l.next(0, [1, 5, 6].map(member).to_vec(), &sign(1)).unwrap();
    p.receive(&mut owner, ToServer::List(l.clone()), NOW).unwrap();
    assert_eq!(all(&p, &slow)[1..], [ToApp::Party(l.clone())]);
    // The power fails before the second file is on the disk, so the old one is still there.
    fs::write(&states, before).unwrap();
    let mut p = f.open();
    for n in [5, 6] {
        let mut s = session(&mut p, n, "10.0.0.5");
        p.receive(&mut s, ToServer::Enter { party: l.party() }, NOW).unwrap();
        assert_eq!(all(&p, &s)[1..], [ToApp::Party(l.clone())]);
    }
    let mut owner = session(&mut p, 1, "10.0.0.1");
    p.receive(&mut owner, ToServer::Enter { party: l.party() }, NOW).unwrap();
    assert_eq!(all(&p, &owner)[1..], [ToApp::Party(l)]);
}

#[test]
fn a_clock_that_starts_in_the_past_deletes_nothing() {
    let f = Folder::new("clock");
    let (mut p, l) = (f.open(), lists(&[1, 2]));
    let owner = start(&mut p, &l);
    p.gone(&owner);
    // Small computers without a battery begin in 1970, until they get the time from the network.
    let mut second = session(&mut p, 2, "10.0.0.2");
    p.receive(&mut second, ToServer::Enter { party: l.party() }, 5).unwrap();
    p.look_after(6);
    p.gone(&second);
    p.look_after(NOW + DAY);
    assert_eq!(p.list(NOW + DAY), [(l.party(), 2, 1)]);
}
