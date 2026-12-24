//! Hosting a party in the app, with several apps on this computer. Also on Windows.

use super::*;
use crate::state::host::Gateway;
use crate::state::party::{Act, Linked, Now, Reach};
use crate::state::router::{Gate, Why, Wish};
use party_link::Code;
use std::net::{TcpListener, TcpStream};

fn act(s: &mut State, a: Act) {
    s.party_act(a);
    assert!(!s.party.said.1, "{}", s.party.said.0);
}
fn linked(s: &State) -> Option<&Linked> {
    if let Now::In(l) = &s.party.now { Some(l) } else { None }
}
/// Runs all of them until it is so.
fn when(apps: &mut [&mut State], what: &str, is: impl Fn(&[&mut State]) -> bool) {
    let began = Instant::now();
    loop {
        apps.iter_mut().for_each(|s| s.pump());
        if is(apps) {
            return;
        }
        assert!(began.elapsed() < Duration::from_secs(40), "never: {what}. {:?}", apps.iter().map(|s| (&s.party.said, &s.party.line)).collect::<Vec<_>>());
        thread::sleep(Duration::from_millis(5));
    }
}
fn level(s: &State, name: &str) -> Option<u8> {
    linked(s)?.party.members().iter().filter_map(|m| m.said.as_ref()).find(|m| m.name == name)?.level
}
fn at_level(home: &Home, level: u8) -> App<'_> {
    home.play(&[format!("2026/12/20 10:02:00 1234 [INFO Client 1] : Tester (Witch) is now level {level}\n")])
}
fn free_port() -> u16 {
    TcpListener::bind("0.0.0.0:0").unwrap().local_addr().unwrap().port()
}
fn host(s: &mut State, port: u16) {
    act(s, Act::Host { name: "Olive".into(), colour: 0, port });
    when(&mut [s], "a party", |a| linked(a[0]).is_some_and(|l| l.owner) && online(a[0]));
}
fn online(s: &State) -> bool {
    s.party.how() == ("", false, false)
}
/// The code that a click copies.
fn code(s: &mut State) -> String {
    act(s, Act::Copy);
    let now = |s: &State| linked(s)?.code.clone().filter(|_| s.party.said.0.starts_with("The code is copied"));
    when(&mut [s], "a code", |a| now(a[0]).is_some());
    now(s).unwrap()
}
fn join(owner: &mut State, s: &mut State, name: &str) {
    act(s, Act::Code(code(owner)));
    act(s, Act::Join { name: name.into(), colour: 1 });
    when(&mut [owner, s], "a request", |a| linked(a[0]).unwrap().requests.len() == 1);
    let key = linked(owner).unwrap().requests[0].key;
    act(owner, Act::LetIn(key));
    when(&mut [owner, s], "both in", |a| a.iter().all(|s| linked(s).is_some_and(|l| !l.party.members().is_empty())));
}

#[test]
fn a_party_is_hosted_and_moves_and_ends() {
    let homes = [Home::new(), Home::new()];
    let [mut a, mut b] = [(&homes[0], 11), (&homes[1], 22)].map(|(h, l)| at_level(h, l));
    let files = homes[0].own("party-server");
    assert!(!files.exists());
    let port = free_port();
    host(&mut a, port);
    join(&mut a, &mut b, "Bo");
    when(&mut [&mut a, &mut b], "each other's level", |s| level(s[0], "Bo") == Some(22) && level(s[1], "Olive") == Some(11));

    // Nothing about it is where others could see it.
    a.save_all();
    tell(&mut a, Msg::SaveBackup(homes[0].own("b.json")));
    a.open_report();
    let address = a.party.host.as_ref().unwrap().set.address();
    let kept = ["state.json", "log.json", "b.json"].map(|name| homes[0].kept(name));
    for text in kept.into_iter().chain([a.report.text.clone().unwrap()]) {
        assert!(!text.is_empty() && !text.contains(&address) && !text.contains("party-server") && !text.contains("start_key"));
    }

    // The app closes, and the server with it. When it opens again, everyone is back without a click.
    a.party.end();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    drop(a);
    when(&mut [&mut b], "offline", |s| s[0].party.line.1);
    let mut a = at_level(&homes[0], 12);
    when(&mut [&mut a, &mut b], "both back", |s| level(s[1], "Olive") == Some(12) && s.iter().all(|s| online(s)));

    // For a while the player does not want to host.
    act(&mut a, Act::Hosting(false));
    when(&mut [&mut b], "offline again", |s| s[0].party.line.1);
    assert!(a.party.how().0.is_empty() && linked(&a).is_some());
    act(&mut a, Act::Hosting(true));
    when(&mut [&mut a, &mut b], "both back again", |s| s.iter().all(|s| online(s)));

    // With another port, friends follow the code. Before their click, nothing connects there.
    let old = code(&mut a);
    act(&mut b, Act::Code(old));
    assert!(linked(&b).unwrap().moves.is_none() && b.party.said.0.contains("still at this address"));
    let new = free_port();
    act(&mut a, Act::Port(new));
    when(&mut [&mut a, &mut b], "only the host", |s| online(s[0]) && s[0].party.host.as_ref().unwrap().server.is_some() && s[1].party.line.1);
    let set = &a.party.host.as_ref().unwrap().set;
    assert!(set.resend && set.given.1 == new);
    let moved = code(&mut a);
    assert_eq!(Code::read(&moved).ok().unwrap().address.port(), new);
    assert!(!a.party.host.as_ref().unwrap().set.resend);
    act(&mut b, Act::Code(moved));
    assert!(linked(&b).unwrap().moves.as_ref().is_some_and(|to| to.address.ends_with(&new.to_string())) && b.party.line.1);
    act(&mut b, Act::Move(true));
    when(&mut [&mut a, &mut b], "the friend followed", |s| s.iter().all(|s| online(s)));

    // It cannot be handed over, and the end reaches the friend and leaves nothing behind.
    let bo = linked(&a).unwrap().party.members()[0].key;
    a.party_act(Act::HandOver(bo));
    assert!(a.party.said.1 && a.party.said.0.contains("runs in this app"));
    act(&mut a, Act::End);
    when(&mut [&mut a, &mut b], "the end", |s| s.iter().all(|s| matches!(s.party.now, Now::None)));
    assert!(b.party.said.0.contains("has ended") && a.party.host.is_none(), "{}", b.party.said.0);
    a.party.end();
    assert!(!files.exists() && !homes[0].own("party.json").exists() && TcpStream::connect(("127.0.0.1", new)).is_err());

    // And another one can start right away.
    host(&mut a, port);
    act(&mut a, Act::End);
    when(&mut [&mut a], "the end again", |s| matches!(s[0].party.now, Now::None));
    host(&mut a, port);
}

#[test]
fn a_taken_port_is_said_and_costs_nothing() {
    let home = Home::new();
    let mut a = home.open();
    let taken = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    act(&mut a, Act::Host { name: "Olive".into(), colour: 0, port });
    when(&mut [&mut a], "a problem", |s| s[0].party.said.1);
    assert!(a.party.said.0.contains(&port.to_string()) && a.party.ask_port && a.party.host.is_none() && matches!(a.party.now, Now::None));
    a.party_act(Act::Host { name: "Olive".into(), colour: 0, port: 80 });
    assert!(a.party.said.1 && a.party.host.is_none());
    drop(taken);
    host(&mut a, port);
    a.party.end();
    drop(a);

    // At the next start another program has it. The party is there all the same, and goes on with another port.
    let taken = TcpListener::bind(("0.0.0.0", port)).unwrap();
    let mut a = home.open();
    let trouble = |s: &State| s.party.host.as_ref().and_then(|h| h.trouble().map(|(t, port)| (t.to_owned(), port)));
    when(&mut [&mut a], "the problem and the party", |s| trouble(s[0]).is_some_and(|(_, port)| port) && linked(s[0]).is_some());
    act(&mut a, Act::Port(free_port()));
    when(&mut [&mut a], "another port", |s| trouble(s[0]).is_none() && online(s[0]) && s[0].party.host.as_ref().unwrap().server.is_some());
    drop(taken);

    // What the player types goes into the code, and stays.
    act(&mut a, Act::Reach(Reach::Typed("home.example.org:9000".into())));
    a.party_act(Act::Reach(Reach::Typed("http://nonsense".into())));
    assert!(a.party.said.1);
    let address = |s: &mut State| Code::read(&code(s)).ok().unwrap().address;
    assert_eq!((address(&mut a).host(), address(&mut a).port()), ("home.example.org", 9000));
    a.party.end();
    drop(a);
    let mut a = home.open();
    when(&mut [&mut a], "back", |s| linked(s[0]).is_some_and(|l| l.owner) && online(s[0]));
    assert_eq!(address(&mut a).host(), "home.example.org");
    act(&mut a, Act::Reach(Reach::Home));
    assert!(address(&mut a).host().parse::<std::net::IpAddr>().is_ok());

    // Its files are gone, for whatever reason. The page says what to do.
    a.party.end();
    drop(a);
    fs::remove_dir_all(home.own("party-server")).unwrap();
    let mut a = home.open();
    when(&mut [&mut a], "that the files are gone", |s| trouble(s[0]).is_some_and(|(t, _)| t.contains("are gone")));
    act(&mut a, Act::Leave);
    when(&mut [&mut a], "leaving", |s| linked(s[0]).is_some_and(|l| l.leaving));
    act(&mut a, Act::Forget);
    assert!(a.party.host.is_none() && !home.own("party.json").exists());
}

/// A router that opens the next port, and one that does not.
struct Fake(u16);
impl Gate for Fake {
    fn address(&self) -> (String, u16) {
        ("203.0.113.7".into(), self.0 + 1)
    }
    fn router(&self) -> Option<String> {
        Some("home".into())
    }
    fn renew(&mut self) -> Result<(), Why> {
        Ok(())
    }
    fn close(self: Box<Self>) -> bool {
        false
    }
}

#[test]
fn the_router_leads_only_to_the_partys_server() {
    let home = Home::new();
    let mut a = home.open();
    let port = free_port().min(65_000);
    host(&mut a, port);
    a.party.end();
    drop(a);
    // Another program has the port, so the router must not lead to it.
    let taken = TcpListener::bind(("0.0.0.0", port)).unwrap();
    let mut a = home.open();
    when(&mut [&mut a], "the problem", |s| s[0].party.host.as_ref().unwrap().problem.is_some() && linked(s[0]).is_some());
    let works = |wish: &Wish| -> Result<Box<dyn Gate>, Why> { Ok(Box::new(Fake(wish.port))) };
    a.party.host.as_mut().unwrap().open = works;
    a.party_act(Act::Reach(Reach::Router));
    let gateway = |s: &State| s.party.host.as_ref().unwrap().gateway;
    assert!(a.party.said.1 && gateway(&a) == Gateway::Shut && !a.party.host.as_ref().unwrap().set.router);
    drop(taken);
    act(&mut a, Act::Hosting(true));
    when(&mut [&mut a], "the server", |s| s[0].party.can_ask_router());
    act(&mut a, Act::Reach(Reach::Router));
    when(&mut [&mut a], "a yes", |s| gateway(s[0]) == Gateway::Open);
    // The server stops without the player.
    drop(a.party.host.as_mut().unwrap().server.take());
    a.pump();
    assert!(gateway(&a) == Gateway::Shut && !a.party.can_ask_router());
    when(&mut [&mut a], "that it was closed", |s| s[0].party.host.as_ref().unwrap().left_open);
}

#[test]
fn the_router_is_asked_with_a_click_only() {
    let home = Home::new();
    let mut a = home.open();
    let port = free_port().min(65_000);
    host(&mut a, port);
    let gateway = |s: &State| s.party.host.as_ref().unwrap().gateway;
    let given = |s: &State| s.party.host.as_ref().unwrap().set.given.clone();
    let before = given(&a);
    a.party.host.as_mut().unwrap().open = |_| Err(Why::SharedByProvider);
    act(&mut a, Act::Reach(Reach::Router));
    when(&mut [&mut a], "a no", |s| gateway(s[0]) == Gateway::Failed(Why::SharedByProvider));
    assert_eq!(given(&a), before, "the code only gets an address that works");
    a.party.host.as_mut().unwrap().open = |wish| Ok(Box::new(Fake(wish.port)));
    act(&mut a, Act::Reach(Reach::Router));
    when(&mut [&mut a], "a yes", |s| gateway(s[0]) == Gateway::Open);
    let address = |s: &mut State| Code::read(&code(s)).ok().unwrap().address;
    let at = address(&mut a);
    assert_eq!((at.host(), at.port()), ("203.0.113.7", port + 1));

    // Without hosting it is closed, and going on does not open it again. The page says when the router did not confirm it.
    act(&mut a, Act::Hosting(false));
    assert_eq!(gateway(&a), Gateway::Shut);
    when(&mut [&mut a], "that it may be open", |s| s[0].party.host.as_ref().unwrap().left_open);
    act(&mut a, Act::Hosting(true));
    when(&mut [&mut a], "hosting again", |s| online(s[0]));
    assert_eq!(gateway(&a), Gateway::Shut);
    a.party.end();
    drop(a);
    let mut a = home.open();
    when(&mut [&mut a], "back", |s| linked(s[0]).is_some() && online(s[0]));
    assert!(gateway(&a) == Gateway::Shut && a.party.host.as_ref().unwrap().set.router);
    assert_eq!(address(&mut a).host(), "203.0.113.7", "friends need no new code when it is the same");
    act(&mut a, Act::Reach(Reach::Home));
    assert_eq!(address(&mut a).host(), before.0);
}

/// With the switch, only the router from the click is asked again, once the server is there.
#[test]
fn the_same_router_is_asked_again_if_the_player_wants_that() {
    /// Has the same fingerprint, or another one.
    struct Other(u16, &'static str);
    impl Gate for Other {
        fn address(&self) -> (String, u16) {
            ("203.0.113.9".into(), self.0)
        }
        fn router(&self) -> Option<String> {
            (!self.1.is_empty()).then(|| self.1.into())
        }
        fn renew(&mut self) -> Result<(), Why> {
            Ok(())
        }
        fn close(self: Box<Self>) -> bool {
            true
        }
    }
    let home = Home::new();
    let mut a = home.open();
    host(&mut a, free_port().min(65_000));
    let set = |s: &State| s.party.host.as_ref().unwrap().set.clone();
    let gateway = |s: &State| s.party.host.as_ref().unwrap().gateway;
    a.party_act(Act::SameRouter(true));
    assert!(a.party.said.1 && set(&a).again.is_none(), "not before a click has opened a port");
    a.party.host.as_mut().unwrap().open = |wish| if wish.again.is_none() { Ok(Box::new(Fake(wish.port))) } else { Err(Why::Refused) };
    act(&mut a, Act::Reach(Reach::Router));
    when(&mut [&mut a], "a yes", |s| gateway(s[0]) == Gateway::Open);
    act(&mut a, Act::SameRouter(true));
    assert_eq!(set(&a).again.as_deref(), Some("home"));

    // The app opens again. Nothing is asked before the server is there, and then only once, without a click.
    a.party.end();
    drop(a);
    let mut a = home.open();
    assert!(gateway(&a) == Gateway::Shut && set(&a).again.is_some());
    a.party.host.as_mut().unwrap().open = |wish| match &wish.again {
        Some((outside, router)) if router == "home" && *outside == wish.port + 1 => Ok(Box::new(Other(*outside, "home"))),
        _ => Err(Why::Refused),
    };
    when(&mut [&mut a], "the port without a click", |s| gateway(s[0]) == Gateway::Open);
    assert!(set(&a).given.0 == "203.0.113.9" && set(&a).resend, "the page says that the address is another one");

    // Another router: the app asks the player, and a connection that comes and goes changes nothing.
    a.party.host.as_mut().unwrap().open = |wish| if wish.again.is_some() { Err(Why::AnotherRouter) } else { Ok(Box::new(Other(wish.port, "hotel"))) };
    act(&mut a, Act::Hosting(false));
    act(&mut a, Act::Hosting(true));
    when(&mut [&mut a], "a no", |s| gateway(s[0]) == Gateway::Failed(Why::AnotherRouter));
    a.party.online = false;
    a.pump();
    a.party.online = true;
    a.pump();
    assert!(gateway(&a) == Gateway::Failed(Why::AnotherRouter) && set(&a).again.is_some());
    // After a click there, the switch is off, because it was for the other one.
    act(&mut a, Act::Reach(Reach::Router));
    when(&mut [&mut a], "a yes there", |s| gateway(s[0]) == Gateway::Open);
    assert!(set(&a).again.is_none());
    act(&mut a, Act::SameRouter(true));
    act(&mut a, Act::Reach(Reach::Home));
    assert!(set(&a).again.is_none() && !fs::read_to_string(home.own("party.json")).unwrap().contains("hotel"));
}

/// An attempt that runs without a click ends with the switch, and one after a click goes on.
#[test]
fn turning_the_switch_off_opens_nothing_any_more() {
    use std::sync::atomic::{AtomicBool, Ordering};
    /// Whether the router may answer.
    static ANSWER: AtomicBool = AtomicBool::new(false);
    static ASKED: AtomicBool = AtomicBool::new(false);
    fn slow(wish: &Wish) -> Result<Box<dyn Gate>, Why> {
        ASKED.store(true, Ordering::SeqCst);
        while !ANSWER.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        Ok(Box::new(Fake(wish.port)))
    }
    let home = Home::new();
    let mut a = home.open();
    host(&mut a, free_port().min(65_000));
    let gateway = |s: &State| s.party.host.as_ref().unwrap().gateway;
    let given = |s: &State| s.party.host.as_ref().unwrap().set.given.clone();
    let before = given(&a);
    let again = |s: &mut State, open: fn(&Wish) -> Result<Box<dyn Gate>, Why>| {
        let h = s.party.host.as_mut().unwrap();
        (h.open, h.set.router, h.set.again) = (open, true, Some("home".into()));
        s.pump();
    };
    again(&mut a, slow);
    when(&mut [&mut a], "asking", |_| ASKED.load(Ordering::SeqCst));
    assert_eq!(gateway(&a), Gateway::Asking);
    act(&mut a, Act::SameRouter(false));
    assert_eq!(gateway(&a), Gateway::Shut);
    ANSWER.store(true, Ordering::SeqCst);
    // The router said yes just then, so the port is closed again.
    when(&mut [&mut a], "that it was closed", |s| s[0].party.host.as_ref().unwrap().left_open);
    assert!(gateway(&a) == Gateway::Shut && given(&a) == before);

    again(&mut a, |_| Err(Why::NoRouter));
    when(&mut [&mut a], "waiting", |s| gateway(s[0]) == Gateway::Waiting(Why::NoRouter));
    act(&mut a, Act::SameRouter(false));
    a.pump();
    assert_eq!(gateway(&a), Gateway::Shut);

    // A click counts, whatever the switch says.
    ANSWER.store(false, Ordering::SeqCst);
    again(&mut a, |_| Err(Why::NoRouter));
    when(&mut [&mut a], "waiting", |s| gateway(s[0]) == Gateway::Waiting(Why::NoRouter));
    a.party.host.as_mut().unwrap().open = slow;
    act(&mut a, Act::Reach(Reach::Router));
    act(&mut a, Act::SameRouter(false));
    assert_eq!(gateway(&a), Gateway::Asking);
    ANSWER.store(true, Ordering::SeqCst);
    when(&mut [&mut a], "a yes", |s| gateway(s[0]) == Gateway::Open);
}

/// Several clicks in a row, while the server is still starting.
#[test]
fn quick_clicks_leave_one_server_that_runs() {
    let home = Home::new();
    let mut a = home.open();
    host(&mut a, free_port());
    for _ in 0..10 {
        let port = free_port();
        act(&mut a, Act::Hosting(true));
        act(&mut a, Act::Hosting(false));
        act(&mut a, Act::Hosting(true));
        act(&mut a, Act::Port(port));
        when(&mut [&mut a], "a server or a problem", |s| s[0].party.host.as_ref().is_some_and(|h| !h.starting));
        let h = a.party.host.as_ref().unwrap();
        assert_eq!(h.trouble(), None);
        assert!(h.server.as_ref().is_some_and(|s| s.port == port));
        when(&mut [&mut a], "the connection", |s| online(s[0]));
    }
}
