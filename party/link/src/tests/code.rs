//! The party code, the digits, and what the crate itself may contain.

use super::*;
use crate::code::Wrong;
use crate::is_own_network;

#[test]
fn a_code_survives_a_chat() {
    let code = World::new().code();
    let text = code.to_text();
    assert!(text.starts_with("POE2PARTY-"));
    let broken = format!(" {}\r\n  {} \n", &text[..50], &text[50..]);
    assert!(Code::read(&broken) == Ok(code));
}

#[test]
fn a_wrong_code_says_what_is_wrong() {
    let text = World::new().code().to_text();
    let wrong = |t: &str| Code::read(t).err();
    assert_eq!(wrong("https://example.org"), Some(Wrong::NoCode));
    assert_eq!(wrong(""), Some(Wrong::NoCode));
    assert_eq!(wrong(&text[..text.len() - 5]), Some(Wrong::Damaged));
    assert_eq!(wrong(&format!("{text}{}", "A".repeat(5000))), Some(Wrong::Damaged));
    // One other letter anywhere is noticed.
    for i in "POE2PARTY-".len()..text.len() {
        let other = if &text[i..=i] == "A" { "B" } else { "A" };
        assert_eq!(wrong(&format!("{}{other}{}", &text[..i], &text[i + 1..])), Some(Wrong::Damaged), "at {i}");
    }
    use crate::keys::Text;
    use sha2::{Digest, Sha256};
    let mut later = vec![2; 200];
    later.extend(&Sha256::digest(&later)[..4]);
    assert_eq!(wrong(&format!("POE2PARTY-{}", later.write())), Some(Wrong::Newer));
}

#[test]
fn addresses_in_the_own_network_are_seen() {
    let own = |host: &str| is_own_network(&Address::new(host, 7777, [1; 32]).unwrap());
    for host in ["127.0.0.1", "192.168.1.20", "10.0.0.1", "172.16.4.4", "100.64.0.1", "169.254.1.1", "::1", "fd00::1", "fe80::1", "::ffff:192.168.0.1", "localhost", "nas.local", "router.lan.", "127.1"] {
        assert!(own(host), "{host}");
    }
    for host in ["93.184.216.34", "172.32.0.1", "100.128.0.1", "2606:2800:220:1::1", "party.example.org"] {
        assert!(!own(host), "{host}");
    }
}

/// So that nothing gets in unseen: this part of the app talks to one server and does nothing else.
#[test]
fn the_crate_uses_no_files_programs_or_links() {
    let sources = [include_str!("../lib.rs"), include_str!("../code.rs"), include_str!("../keys.rs"), include_str!("../link.rs"), include_str!("../seal.rs"), include_str!("../seat.rs")];
    let modules = sources[0].lines().filter(|l| l.starts_with("mod ")).count();
    assert_eq!(modules, sources.len(), "a new file has to be looked at here too");
    for source in sources {
        for word in ["std::fs", "fs::", "File", "std::process", "Command", "std::env", "open::", "webbrowser", "http", "println!", "dbg!", "unsafe {", "include"] {
            assert!(!source.contains(word), "{word}");
        }
    }
    assert!(sources[0].contains("#![forbid(unsafe_code)]"));
    for name in include_str!("../../Cargo.toml").split("[dependencies]").nth(1).unwrap().split("[dev").next().unwrap().lines().filter_map(|l| l.split_once(" =")) {
        assert!(["base64", "ed25519-dalek", "getrandom", "party-messages", "serde", "sha2", "snow"].contains(&name.0), "{} is new", name.0);
    }
}

/// What has no `Debug` can't get into a message about a problem by mistake.
#[test]
fn secrets_cannot_be_printed() {
    struct Test<T>(std::marker::PhantomData<T>);
    trait No {
        const PRINTS: bool = false;
    }
    impl<T> No for Test<T> {}
    #[allow(dead_code)]
    impl<T: std::fmt::Debug> Test<T> {
        const PRINTS: bool = true;
    }
    const { assert!(Test::<Status>::PRINTS) };
    const { assert!(!Test::<Secret>::PRINTS && !Test::<Code>::PRINTS && !Test::<Saved>::PRINTS && !Test::<View>::PRINTS && !Test::<crate::keys::Keys>::PRINTS) };
}

#[test]
fn a_damaged_file_does_not_say_what_was_in_it() {
    let world = World::new();
    let file = serde_json::to_string(&world.apps[0].seat.saved).unwrap();
    let start = file.find("\"secret\":\"").unwrap() + 10;
    let secret = &file[start..start + 43];
    let damaged = file.replace(secret, &format!("{}!", &secret[..42]));
    let error = serde_json::from_str::<Saved>(&damaged).err().unwrap().to_string();
    assert!(!error.contains(&secret[..8]), "{error}");
}
