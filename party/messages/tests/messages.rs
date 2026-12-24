use ed25519_dalek::SigningKey;
use party_messages::*;

fn owner(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}
fn member(n: u8) -> Member {
    Member { key: [n; 32], sign: owner(n).verifying_key().to_bytes() }
}
fn party() -> Party {
    party_of(&member(1).sign)
}
fn list(number: u64, members: &[u8], by: u8) -> Signed {
    Signed::new(party(), number, members.iter().map(|n| member(*n)).collect(), &owner(by)).unwrap()
}
fn started() -> Lists {
    Lists::new(list(1, &[1], 1), member(1).sign).unwrap()
}
/// Handed over as often as it can be, to and fro between two of six members.
fn longest() -> Lists {
    let mut lists = started();
    for n in 0..HANDOVERS as u64 {
        let (by, to) = if n % 2 == 0 { (1, 2) } else { (2, 1) };
        assert!(lists.can_hand_over());
        lists.add(list(n + 2, &[to, by, 3, 4, 5, 6], by)).unwrap();
    }
    lists
}
fn to_server() -> Vec<ToServer> {
    let (party, ticket) = (party(), [7; 32]);
    vec![
        ToServer::Hello(Hello { format: FORMAT, version: Version(2, 0, 300) }),
        ToServer::Open { start_key: [9; 32], lists: longest() },
        ToServer::Enter { party },
        ToServer::Ask { party, ticket, sealed: vec![1; SEALED_NOTE] },
        ToServer::Withdraw,
        ToServer::List(list(5, &[1, 2, 3, 4, 5, 6], 1)),
        ToServer::Code { ticket, seconds: 86_400 },
        ToServer::NoCode,
        ToServer::Decline { who: [3; 32] },
        ToServer::State { to: [2; 32], sealed: vec![1; SEALED_STATE] },
        ToServer::Leave { sealed: vec![1; SEALED_NOTE] },
        ToServer::Alive,
    ]
}
const REFUSALS: [Refusal; 14] = {
    use Refusal::*;
    [Format, StartKey, Pause, ServerFull, NotMember, Code, WaitingFull, Declined, List, NotOwner, TooFast, Replaced, Stopping, Message]
};
fn to_app() -> Vec<ToApp> {
    let from = [3; 32];
    let mut all = vec![
        ToApp::Hello(Hello { format: FORMAT, version: Version(2, 0, 0) }),
        ToApp::Party(longest()),
        ToApp::List(list(9, &[], 1)),
        ToApp::Waiting,
        ToApp::State { from, sealed: vec![1; SEALED_STATE] },
        ToApp::Request { from, sealed: vec![1; SEALED_NOTE] },
        ToApp::Withdrawn { from },
        ToApp::Left { from, sealed: vec![1; SEALED_NOTE] },
        ToApp::Alive,
    ];
    all.extend(REFUSALS.map(ToApp::Refused));
    all
}

#[test]
fn every_message_arrives_as_it_was_sent_and_fits_a_frame() {
    for m in to_server() {
        let bytes = m.to_bytes();
        assert!(bytes.len() <= MESSAGE, "{} bytes: {m:?}", bytes.len());
        assert_eq!(ToServer::from_bytes(&bytes), Ok(m));
    }
    for m in to_app() {
        let bytes = m.to_bytes();
        assert!(bytes.len() <= MESSAGE, "{} bytes: {m:?}", bytes.len());
        assert_eq!(ToApp::from_bytes(&bytes), Ok(m));
    }
}

/// Numbers that look random, and are the same in each run.
struct Random(u64);
impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

/// What can be read has to be written the same way again, so that no two sides see something different in it.
fn read_both(bytes: &[u8]) {
    let is_hello = bytes.first() == Some(&1);
    if let Ok(m) = ToServer::from_bytes(bytes) {
        assert!(is_hello || m.to_bytes() == bytes);
    }
    if let Ok(m) = ToApp::from_bytes(bytes) {
        assert!(is_hello || m.to_bytes() == bytes);
    }
}

#[test]
fn cut_off_and_longer_messages_are_refused() {
    for bytes in to_server().iter().map(ToServer::to_bytes) {
        // Sealed ones end wherever they end, so only what is in front of that counts.
        let fixed = match bytes[0] {
            4 => 65,
            10 => 33,
            11 => 1,
            _ => bytes.len() - 1,
        };
        assert!((0..=fixed).all(|n| ToServer::from_bytes(&bytes[..n]).is_err()), "kind {}", bytes[0]);
        assert_eq!(ToServer::from_bytes(&[&bytes[..], &[0]].concat()).is_ok(), bytes[0] == 1, "kind {}", bytes[0]);
    }
    for bytes in to_app().iter().map(ToApp::to_bytes) {
        let fixed = if [5, 6, 8].contains(&bytes[0]) { 33 } else { bytes.len() - 1 };
        assert!((0..=fixed).all(|n| ToApp::from_bytes(&bytes[..n]).is_err()), "kind {}", bytes[0]);
        assert_eq!(ToApp::from_bytes(&[&bytes[..], &[0]].concat()).is_ok(), bytes[0] == 1, "kind {}", bytes[0]);
    }
}

#[test]
fn random_and_damaged_messages_never_crash_it() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let good: Vec<Vec<u8>> = to_server().iter().map(ToServer::to_bytes).chain(to_app().iter().map(ToApp::to_bytes)).collect();
    for n in 0..200_000 {
        let mut bytes: Vec<u8> = (0..random.next(600)).map(|_| random.next(256) as u8).collect();
        // The kinds that exist get further than others.
        if let Some(kind) = bytes.first_mut().filter(|_| n % 4 != 0) {
            *kind %= 14;
        }
        read_both(&bytes);
    }
    for _ in 0..1_500 {
        let mut bytes = good[random.next(good.len())].clone();
        for _ in 0..=random.next(3) {
            let at = random.next(bytes.len());
            bytes[at] = random.next(256) as u8;
        }
        bytes.truncate(1 + random.next(bytes.len() * 2));
        read_both(&bytes);
    }
}

#[test]
fn a_frame_is_never_empty_or_too_long() {
    for n in 0..=usize::from(u16::MAX) {
        let head = (n as u16).to_be_bytes();
        let fits = (1..=FRAME).contains(&n);
        assert_eq!(frame_length(head), if fits { Ok(n) } else { Err(Bad::Length) });
        assert_eq!(frame_head(n), if fits { Ok(head) } else { Err(Bad::Length) });
    }
    assert_eq!(frame_head(65_536 + 5), Err(Bad::Length));
}

#[test]
fn a_newer_hello_can_still_be_read() {
    let bytes = [1, 9, 0, 3, 0, 1, 0, 0, 42, 42];
    let newer = Hello { format: 9, version: Version(3, 1, 0) };
    assert_eq!(ToServer::from_bytes(&bytes), Ok(ToServer::Hello(newer)));
    assert_eq!(ToApp::from_bytes(&bytes), Ok(ToApp::Hello(newer)));
    assert!(Version(2, 0, 9) < Version(2, 0, 10) && Version(2, 0, 10).to_string() == "2.0.10");
}

#[test]
fn only_the_owner_can_change_the_list() {
    let mut lists = started();
    assert_eq!(lists.add(list(2, &[1, 2], 1)), Ok(true));
    assert_eq!(lists.add(list(2, &[1, 2], 1)), Ok(false), "the same one again is no problem");
    let before = lists.clone();
    for (what, bad) in [
        ("by a member", list(3, &[1, 2, 3], 2)),
        ("by a stranger", list(3, &[1, 2, 3], 9)),
        ("another one with the same number", list(2, &[1, 2, 3], 1)),
        ("an older one", list(1, &[1], 1)),
        ("of another party", Signed::new([5; 32], 3, vec![member(1)], &owner(1)).unwrap()),
    ] {
        assert_eq!(lists.add(bad), Err(Bad::List), "{what}");
        assert_eq!(lists, before);
    }
    // Every byte counts: whatever changes, the signature no longer fits.
    let good = list(3, &[1, 2, 3], 1).to_bytes();
    for at in 0..good.len() {
        let mut bytes = good.clone();
        bytes[at] ^= 1;
        assert!(Signed::from_bytes(&bytes).is_err() || lists.add(Signed::from_bytes(&bytes).unwrap()).is_err(), "byte {at}");
    }
}

#[test]
fn a_list_has_at_most_six_different_members() {
    let make = |number, members: Vec<Member>| Signed::new(party(), number, members, &owner(1));
    assert!(make(1, (1..=6).map(member).collect()).is_ok());
    assert_eq!(make(1, (1..=7).map(member).collect()), Err(Bad::List));
    assert_eq!(make(0, vec![member(1)]), Err(Bad::List));
    assert_eq!(make(1, vec![member(1), member(1)]), Err(Bad::List));
    assert_eq!(make(1, vec![member(1), Member { key: [2; 32], ..member(1) }]), Err(Bad::List));
    // Also when someone writes it themselves.
    let mut bytes = make(1, (1..=6).map(member).collect()).unwrap().to_bytes();
    bytes[41] = 7;
    bytes.extend([0; 64]);
    assert_eq!(Signed::from_bytes(&bytes), Err(Bad::List));
}

#[test]
fn a_handover_counts_for_good() {
    let mut lists = started();
    lists.add(list(2, &[1, 2, 3], 1)).unwrap();
    lists.add(list(3, &[2, 1, 3], 1)).unwrap();
    assert_eq!(lists.newest().owner(), Some(&member(2)));
    assert_eq!(lists.add(list(4, &[1, 2, 3], 1)), Err(Bad::List), "the old owner has no say any more");
    lists.add(list(4, &[2, 3], 2)).unwrap();
    lists.add(list(5, &[2, 3, 4], 2)).unwrap();

    // Someone who was away since the first list, or a server without files, can follow all of it.
    let read = Lists::from_bytes(&lists.to_bytes()).unwrap();
    assert_eq!((read.party(), read.newest().number()), (party(), 5));
    // Only the handover and the newest are left, and both are needed.
    let (handover, newest) = (list(3, &[2, 1, 3], 1), list(5, &[2, 3, 4], 2));
    let bytes = |lists: &[&Signed]| [&member(1).sign[..], &[lists.len() as u8], &lists.iter().flat_map(|l| l.to_bytes()).collect::<Vec<_>>()].concat();
    assert_eq!(lists.to_bytes(), bytes(&[&handover, &newest]));
    assert_eq!(Lists::from_bytes(&bytes(&[&newest])), Err(Bad::List));
    assert_eq!(Lists::from_bytes(&bytes(&[])), Err(Bad::List));
    assert_eq!(Lists::from_bytes(&bytes(&[&newest, &handover])), Err(Bad::List));
    assert_eq!(Lists::from_bytes(&bytes(&[&list(1, &[1], 1), &handover, &newest])), Err(Bad::List), "the first one is not needed");
}

#[test]
fn a_party_changes_hands_a_limited_number_of_times() {
    let mut lists = longest();
    assert!(!lists.can_hand_over());
    assert_eq!(Lists::from_bytes(&lists.to_bytes()), Ok(lists.clone()));
    let next = HANDOVERS as u64 + 2;
    lists.add(list(next, &[1, 2], 1)).unwrap();
    let before = lists.clone();
    assert_eq!(lists.add(list(next + 1, &[2, 1], 1)), Err(Bad::List));
    assert_eq!(lists, before);
    // Its last owner can still change who is in it, and end it.
    lists.add(list(next + 1, &[1], 1)).unwrap();
    lists.add(list(next + 2, &[], 1)).unwrap();
    assert_eq!(Lists::from_bytes(&lists.to_bytes()), Ok(lists));
}

#[test]
fn nothing_follows_the_end() {
    let mut lists = started();
    lists.add(list(2, &[], 1)).unwrap();
    assert_eq!(lists.newest().owner(), None);
    assert!(!lists.newest().has(&member(1).key));
    assert_eq!(Lists::from_bytes(&lists.to_bytes()), Ok(lists.clone()));
    assert_eq!(lists.add(list(3, &[1], 1)), Err(Bad::List));
}

#[test]
fn nobody_can_open_a_party_with_someone_elses_number() {
    let theirs = Signed::new(party(), 1, vec![member(9)], &owner(9)).unwrap();
    assert_eq!(Lists::new(theirs, member(9).sign), Err(Bad::List));
}

#[test]
fn an_address_survives_copying() {
    let key = std::array::from_fn(|n| n as u8 * 8);
    for (host, text) in [("party.Example.org", "party.example.org:7777/"), ("192.168.1.20", "192.168.1.20:7777/"), ("fd00::1", "[fd00::1]:7777/")] {
        let a = Address::new(host, 7777, key).unwrap();
        assert_eq!(a.to_string(), format!("{text}{}", to_hex(&key)));
        assert_eq!(format!(" {a}\n").parse(), Ok(a));
    }
    let hex = to_hex(&key);
    for bad in [
        String::new(),
        "home:7777".into(),
        format!("home/{hex}"),
        format!(":7777/{hex}"),
        format!("home:80/{hex}"),
        format!("home:+7777/{hex}"),
        format!("home:77777/{hex}"),
        format!("fd00::1:7777/{hex}"),
        format!("[home]:7777/{hex}"),
        format!("a b:7777/{hex}"),
        format!("me@home:7777/{hex}"),
        format!("home:7777/{}", &hex[1..]),
        format!("home:7777/{}é", &hex[2..]),
        format!("home:7777/{hex}/"),
    ] {
        assert_eq!(bad.parse::<Address>(), Err(Bad::Content), "{bad}");
    }
}

#[test]
fn a_seal_is_for_one_purpose_party_and_format() {
    let p = |purpose, party, format| prologue(purpose, &[party; 32], format);
    let all = [p(Purpose::Connection, 0, 1), p(Purpose::State, 0, 1), p(Purpose::State, 1, 1), p(Purpose::State, 1, 2), p(Purpose::Request, 1, 1), p(Purpose::Goodbye, 1, 1)];
    assert!(all.iter().enumerate().all(|(i, a)| all[..i].iter().all(|b| a != b)));
}
