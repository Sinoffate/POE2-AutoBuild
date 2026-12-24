//! Several apps and the real server, on this computer.

use super::*;
use crate::state::party::{Act, Linked, Now};
use autobuild_core::own_copy::What;
use autobuild_core::party::Key;
use poe2_autobuild_party::{control, server, settings::Settings as Host};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use tokio::sync::watch;

struct Server {
    folder: PathBuf,
    port: u16,
    stop: watch::Sender<bool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Server {
    fn start(folder: PathBuf, port: u16) -> Self {
        let settings = Host { data: folder.clone(), per_address: 0, ..Host::default() };
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (stop, stopped) = watch::channel(false);
        let run = move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build_local(Default::default()).unwrap();
            runtime.block_on(server::run(listener, settings, stopped)).unwrap();
        };
        let it = Self { folder, port, stop, thread: Some(thread::spawn(run)) };
        let began = Instant::now();
        while it.ask(&["address", "127.0.0.1"]).is_err() {
            assert!(began.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(5));
        }
        it
    }
    fn ask(&self, words: &[&str]) -> Result<String, String> {
        control::ask(&self.folder, &words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>())
    }
    /// The one thing that the host gives to people.
    fn address(&self) -> String {
        let all = self.ask(&["address", "127.0.0.1"]).unwrap();
        let (_, key) = all.trim().split_once('/').unwrap();
        format!("127.0.0.1:{}/{key}", self.port)
    }
    fn end(&mut self) {
        let _ = self.stop.send(true);
        self.thread.take().unwrap().join().unwrap();
    }
}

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
        assert!(began.elapsed() < Duration::from_secs(30), "never: {what}. {:?}", apps.iter().map(|s| (&s.party.said, &s.party.line)).collect::<Vec<_>>());
        thread::sleep(Duration::from_millis(5));
    }
}
fn level(s: &State, name: &str) -> Option<u8> {
    linked(s)?.party.members().iter().filter_map(|m| m.said.as_ref()).find(|m| m.name == name)?.level
}
fn start(s: &mut State, server: &Server) {
    act(s, Act::Start { name: "Olive".into(), colour: 0, address: server.address(), key: server.ask(&["start-key"]).unwrap() });
    when(&mut [s], "a party", |a| linked(a[0]).is_some_and(|l| l.owner));
}
/// Someone asks with the owner's code, and is let in.
fn join(owner: &mut State, s: &mut State, name: &str) -> Key {
    if linked(owner).unwrap().code.is_none() {
        act(owner, Act::Copy);
        when(&mut [owner], "a code", |a| linked(a[0]).is_some_and(|l| l.code.is_some()));
    }
    let code = linked(owner).unwrap().code.clone().unwrap();
    act(s, Act::Code(code));
    assert!(matches!(&s.party.now, Now::Invited { address, near: true } if address.starts_with("127.0.0.1:")));
    act(s, Act::Join { name: name.into(), colour: 1 });
    when(&mut [owner, s], "a request", |a| linked(a[0]).unwrap().requests.len() == 1 && matches!(a[1].party.now, Now::Asking { .. }));
    let (key, digits) = linked(owner).map(|l| (l.requests[0].key, l.requests[0].digits.clone())).unwrap();
    assert!(digits.len() == 12 && matches!(&s.party.now, Now::Asking { digits: d } if *d == digits));
    act(owner, Act::LetIn(key));
    when(&mut [owner, s], "both in", |a| a.iter().all(|s| linked(s).is_some_and(|l| l.requests.is_empty() && !l.party.members().is_empty())));
    key
}
fn at_level(home: &Home, level: u8) -> App<'_> {
    home.play(&[format!("2026/12/20 10:02:00 1234 [INFO Client 1] : Tester (Witch) is now level {level}\n")])
}

#[test]
fn apps_meet_share_and_part() {
    let homes = [Home::new(), Home::new(), Home::new(), Home::new()];
    let mut server = Server::start(homes[3].0.join("server"), 0);
    let [mut a, mut b, mut c] = [(&homes[0], 11), (&homes[1], 22), (&homes[2], 33)].map(|(h, l)| at_level(h, l));
    assert!(!homes[0].own("party.json").exists());
    start(&mut a, &server);
    join(&mut a, &mut b, "Bo");
    when(&mut [&mut a, &mut b], "each other's level", |s| level(s[0], "Bo") == Some(22) && level(s[1], "Olive") == Some(11));
    let cy = join(&mut a, &mut c, "Cy");
    when(&mut [&mut a, &mut b, &mut c], "three", |s| level(s[1], "Cy") == Some(33) && level(s[2], "Bo") == Some(22) && level(s[2], "Olive") == Some(11));

    // A new level reaches the others by itself.
    homes[1].log("Client.txt", &["2026/12/20 10:03:00 1234 [INFO Client 1] : Tester (Witch) is now level 23\n".to_owned()]);
    when(&mut [&mut a, &mut b, &mut c], "the new level", |s| level(s[0], "Bo") == Some(23) && level(s[2], "Bo") == Some(23));

    // The keys are only in a file of their own, which nobody else can read.
    let file = homes[0].own("party.json");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    a.save_all();
    tell(&mut a, Msg::SaveBackup(homes[0].own("b.json")));
    a.open_report();
    let report = a.report.text.clone().unwrap();
    let kept = ["state.json", "log.json", "b.json"].map(|name| (name, homes[0].kept(name)));
    for (name, text) in kept.into_iter().chain([("report", report)]) {
        assert!(!text.is_empty(), "{name}");
        for secret in ["Olive", "Cy", &server.address()] {
            assert!(!text.contains(secret), "{name} has {secret}");
        }
    }

    // The server goes away and comes back.
    server.end();
    when(&mut [&mut a, &mut b, &mut c], "a word about it", |s| s.iter().all(|s| s.party.line.1 && s.party.again));
    assert_eq!(level(&a, "Bo"), Some(23), "what was known stays");
    a.party_act(Act::Remove(cy));
    assert!(a.party.said.1, "the owner has to be connected for this");
    let mut server = Server::start(server.folder.clone(), server.port);
    when(&mut [&mut a, &mut b, &mut c], "all back", |s| s.iter().all(|s| s.party.line.0.is_empty()));

    // An app starts again, with the party and what it muted.
    act(&mut b, Act::Mute(cy, true));
    b.save_all();
    b.party.end();
    drop(b);
    let mut b = homes[1].open();
    when(&mut [&mut a, &mut b, &mut c], "the party again", |s| level(s[1], "Cy") == Some(33) && s[1].party.line.0.is_empty());
    assert!(linked(&b).unwrap().party.members().iter().any(|m| m.key == cy && m.muted));

    // Removed, the app says so and keeps nothing.
    act(&mut a, Act::Remove(cy));
    when(&mut [&mut a, &mut b, &mut c], "without Cy", |s| [0, 1].iter().all(|i| linked(s[*i]).unwrap().party.members().len() == 1) && s[2].party.line.1);
    // That was only the server's word, so the place is kept until the player leaves.
    assert!(homes[2].own("party.json").exists());
    act(&mut c, Act::Leave);
    when(&mut [&mut c], "out", |s| matches!(s[0].party.now, Now::None));
    assert!(!homes[2].own("party.json").exists() && !homes[2].own("party.backup.json").exists());

    // Handed over, the first owner can leave and the other one can let people in.
    let bo = linked(&a).unwrap().party.members()[0].key;
    act(&mut a, Act::HandOver(bo));
    when(&mut [&mut a, &mut b], "a new owner", |s| !linked(s[0]).unwrap().owner && linked(s[1]).unwrap().owner);
    act(&mut a, Act::Leave);
    when(&mut [&mut a, &mut b], "alone", |s| matches!(s[0].party.now, Now::None) && linked(s[1]).unwrap().party.members().is_empty());
    join(&mut b, &mut c, "Cy");
    act(&mut b, Act::End);
    when(&mut [&mut b, &mut c], "the end", |s| s.iter().all(|s| matches!(s.party.now, Now::None)));
    assert!(!homes[1].own("party.json").exists() && c.party.said.0.contains("has ended"), "{}", c.party.said.0);
    server.end();
}

#[test]
fn a_party_can_be_left_without_its_server() {
    let homes = [Home::new(), Home::new()];
    let mut server = Server::start(homes[1].0.join("server"), 0);
    let mut a = at_level(&homes[0], 11);
    start(&mut a, &server);
    server.end();
    act(&mut a, Act::Pause(true));
    when(&mut [&mut a], "a pause", |s| linked(s[0]).unwrap().paused);
    act(&mut a, Act::Pause(false));
    act(&mut a, Act::End);
    when(&mut [&mut a], "it waits for the server", |s| linked(s[0]).unwrap().leaving && s[0].party.line.1);
    act(&mut a, Act::Forget);
    assert!(matches!(a.party.now, Now::None) && !homes[0].own("party.json").exists());
    // Nothing of the old connection comes back.
    thread::sleep(Duration::from_millis(100));
    a.pump();
    assert!(matches!(a.party.now, Now::None));
}

#[test]
fn a_damaged_party_costs_nothing_else() {
    let homes = [Home::new(), Home::new()];
    let server = Server::start(homes[1].0.join("server"), 0);
    let mut a = at_level(&homes[0], 11);
    start(&mut a, &server);
    a.set_modes(Modes { hardcore: true, ..Default::default() });
    a.save_all();
    a.party.end();
    drop(a);
    // While the file cannot be read, nothing is deleted or written over it. A folder in its place is such a case everywhere.
    let file = homes[0].own("party.json");
    let aside = homes[0].own("aside.json");
    fs::rename(&file, &aside).unwrap();
    fs::create_dir(&file).unwrap();
    let mut a = homes[0].open();
    until(&mut a, |s| s.tracker.live);
    assert!(matches!(a.party.now, Now::None) && a.party.line.1 && a.party.again);
    let start_again = || Act::Start { name: "Olive".into(), colour: 0, address: server.address(), key: server.ask(&["start-key"]).unwrap() };
    a.party_act(start_again());
    assert!(a.party.said.1 && matches!(a.party.now, Now::None) && homes[0].own("party.backup.json").exists());
    fs::remove_dir(&file).unwrap();
    fs::rename(&aside, &file).unwrap();
    act(&mut a, Act::Again);
    when(&mut [&mut a], "the party is back", |s| linked(s[0]).is_some_and(|l| l.owner));
    a.party.end();
    drop(a);
    // The last good copy still has it.
    fs::write(&file, "{ damaged").unwrap();
    let mut a = homes[0].open();
    when(&mut [&mut a], "from the copy", |s| linked(s[0]).is_some_and(|l| l.owner));
    a.party.end();
    drop(a);
    fs::write(&file, "{ damaged").unwrap();
    fs::write(homes[0].own("party.backup.json"), "").unwrap();
    let mut a = homes[0].open();
    until(&mut a, |s| s.tracker.live);
    assert!(matches!(a.party.now, Now::None) && a.party.said.1 && a.settings.modes.hardcore && a.tracker.level() == 11);
    assert!(!file.exists());
}

#[test]
fn what_is_wrong_with_a_code_or_an_address_is_said() {
    let home = Home::new();
    let mut a = home.open();
    let start = |address: &str, key: &str| Act::Start { name: "Olive".into(), colour: 0, address: address.into(), key: key.into() };
    let address = format!("party.example.org:7777/{}", "ab".repeat(32));
    for (a_click, says) in [
        (Act::Code("hello".into()), "not a party code"),
        (Act::Code("POE2PARTY-abc".into()), "not complete"),
        (start("example.org", "x"), "not the address"),
        (start(&address, "x"), "not a start key"),
        (Act::Join { name: "Olive".into(), colour: 0 }, "Paste the party code first"),
    ] {
        a.party_act(a_click);
        assert!(a.party.said.1 && a.party.said.0.contains(says), "{}", a.party.said.0);
    }
    assert!(!home.own("party.json").exists());
}

/// The rules and comments of the filter that the app saved.
fn filter(folder: &Path) -> String {
    fs::read_to_string(folder.join("POE2 AutoBuild.filter")).unwrap()
}

#[test]
fn a_saved_loot_filter_keeps_up_with_the_party() {
    let homes = [Home::new(), Home::new(), Home::new()];
    let server = Server::start(homes[2].0.join("server"), 0);
    let folder = homes[0].game("Documents");
    let [mut a, mut b] = [&homes[0], &homes[1]].map(|h| h.play(&levelled("Tester", 30)));
    a.save_filter();
    assert!(!a.loot.said.1 && !filter(&folder).contains("party member: Bo\n"), "{:?}", a.loot.said);
    let own = a.settings.loot.wants.clone();
    start(&mut a, &server);
    let bo = join(&mut a, &mut b, "Bo");
    let marks = |yes: bool| {
        let folder = folder.clone();
        move |s: &[&mut State]| !s[0].loot.keeping_now() && !s[0].party_marks_changed() && filter(&folder).contains("party member: Bo\n") == yes
    };
    when(&mut [&mut a, &mut b], "Bo's needs in the filter", marks(true));
    assert!(a.loot.load_until.is_none() && a.settings.loot.wants == own, "nothing over the game for the party's marks alone");
    assert!(a.loot.said.0.contains("/reloaditemfilter"));

    // They stay while the app starts again and does not know yet who is in the party, also without the server.
    a.save_all();
    a.party.end();
    drop(a);
    let mut a = homes[0].open();
    assert!(a.party.is_opening());
    a.touch();
    a.keep_filter(true);
    assert!(!a.loot.keeping_now());
    when(&mut [&mut a, &mut b], "the party again", |s| level(s[0], "Bo").is_some() && s[0].tracker.live);
    when(&mut [&mut a, &mut b], "the same marks", marks(true));

    // Nor does a file that cannot be read for a moment take them out.
    a.party.unread = true;
    let now = std::mem::replace(&mut a.party.now, Now::Asking { digits: String::new() });
    a.keep_filter(true);
    assert!(!a.loot.keeping_now() && a.party_marks_changed());
    (a.party.unread, a.party.now) = (false, now);

    // Whoever is muted leaves the filter, and leaving the party takes out the rest.
    act(&mut a, Act::Mute(bo, true));
    when(&mut [&mut a, &mut b], "a filter without Bo", marks(false));
    act(&mut a, Act::Mute(bo, false));
    when(&mut [&mut a, &mut b], "Bo again", marks(true));
    act(&mut a, Act::End);
    when(&mut [&mut a, &mut b], "a filter without a party", marks(false));
    assert!(a.settings.loot.party == 0 && a.settings.loot.wants == own);
}

/// What the player changed in their own copy is what the others mark for them, and nobody is named while names are hidden.
#[test]
fn a_changed_copy_reaches_the_filter_of_someone_who_hides_names() {
    let homes = [Home::new(), Home::new(), Home::new()];
    let server = Server::start(homes[2].0.join("server"), 0);
    let folder = homes[0].game("Documents");
    let [mut a, mut b] = [&homes[0], &homes[1]].map(|h| h.play(&levelled("Tester", 30)));
    a.hide_names(true);
    for s in [&mut a, &mut b] {
        s.set_modes(Modes { solo: true, hardcore: true });
        s.settings.controller = true;
    }
    a.save_filter();
    start(&mut a, &server);
    join(&mut a, &mut b, "Bo");
    let marks = |belt: bool| {
        let folder = folder.clone();
        move |s: &[&mut State]| {
            let text = filter(&folder);
            !s[0].loot.keeping_now() && text.contains("party member: Member 1\n") && text.contains("Heavy Belt") == belt
        }
    };
    when(&mut [&mut a, &mut b], "Bo's needs without a name", marks(false));
    b.change_build(What::Item { slot: "Belt".into(), name: "Headhunter".into(), base: "Heavy Belt".into() });
    when(&mut [&mut a, &mut b], "the belt of the copy", marks(true));
    assert!(!filter(&folder).contains("Bo\n") && !a.loot.said.0.contains("Bo"), "{}", a.loot.said.0);
    b.undo_change(None);
    when(&mut [&mut a, &mut b], "the build as its author made it", marks(false));
}

#[test]
fn a_friend_who_needs_what_was_copied_is_named() {
    let homes = [Home::new(), Home::new(), Home::new()];
    let server = Server::start(homes[2].0.join("server"), 0);
    let [mut a, mut b] = [&homes[0], &homes[1]].map(|h| h.play(&levelled("Tester", 30)));
    let copy = |s: &mut State, name: &str| {
        s.items.compared = None; // or the one from before would do for the answer
        s.compare(Some(format!("Item Class: Belts\nRarity: Unique\n{name}\nHeavy Belt\n--------\nItem Level: 70\n--------\n+50 to maximum Life\n")));
        until(s, |s| s.items.compared.as_ref().is_some_and(|r| r.gear.name == name));
        s.friends().into_iter().map(|f| f.0).collect::<Vec<_>>()
    };
    b.change_build(What::Item { slot: "Belt".into(), name: "Headhunter".into(), base: "Heavy Belt".into() });
    assert!(copy(&mut a, "Headhunter").is_empty(), "there is no party");
    start(&mut a, &server);
    let bo = join(&mut a, &mut b, "Bo");
    // The card is still there when the need arrives.
    when(&mut [&mut a, &mut b], "Bo needs it", |s| !s[0].friends().is_empty());
    assert_eq!(copy(&mut a, "Headhunter"), ["Bo's build needs this"]);
    assert!(copy(&mut a, "Meginord's Girdle").is_empty(), "another unique on the same base");
    copy(&mut a, "Headhunter");
    act(&mut a, Act::Mute(bo, true));
    assert!(a.friends().is_empty());
    act(&mut a, Act::Mute(bo, false));
    b.undo_change(None);
    when(&mut [&mut a, &mut b], "Bo needs it no more", |s| s[0].friends().is_empty());
    // Whoever leaves gives nothing any more.
    b.change_build(What::Item { slot: "Belt".into(), name: "Headhunter".into(), base: "Heavy Belt".into() });
    when(&mut [&mut a, &mut b], "Bo needs it again", |s| !s[0].friends().is_empty());
    act(&mut a, Act::End);
    when(&mut [&mut a], "no party", |s| matches!(s[0].party.now, Now::None));
    assert!(a.friends().is_empty());
}

/// Checks nothing: `cargo test --release -p poe2-autobuild what_a_party_costs -- --ignored --nocapture`.
#[test]
#[ignore = "only measures, and takes a while"]
fn what_a_party_costs() {
    let homes = [Home::new(), Home::new(), Home::new()];
    let [mut a, mut b] = [&homes[0], &homes[1]].map(|h| h.play(&levelled("Tester", 60)));
    let pumps = |s: &mut State| {
        let t = Instant::now();
        (0..10_000).for_each(|_| s.pump());
        t.elapsed().as_secs_f64() * 1e6 / 10_000.0
    };
    println!("Outside of a party, before each drawing: {:.1} µs", pumps(&mut a));
    let server = Server::start(homes[2].0.join("server"), 0);
    start(&mut a, &server);
    join(&mut a, &mut b, "Bo");
    when(&mut [&mut a, &mut b], "each other", |s| level(s[0], "Bo").is_some() && level(s[1], "Olive").is_some());
    println!("In a party, before each drawing: {:.1} µs", pumps(&mut a));
    let t = Instant::now();
    for _ in 0..100 {
        assert!(autobuild_core::party::Shared::of(&a.tracker, "Olive", 0).is_some());
    }
    println!("Work out what to tell, at most every 2 seconds: {:.2} ms", t.elapsed().as_secs_f64() * 10.0);
}
