//! What happens in a party, without a network.

use super::*;
use crate::OLDEST_SERVER;
use crate::keys::Keys;
use crate::seal::{Opened, open, seal};
use party_messages::{FORMAT, Hello, Lists, Purpose, Refusal, SEALED_STATE};

fn lists(world: &World, app: usize) -> Lists {
    world.apps[app].seat.saved.lists.clone().unwrap()
}
fn keys(world: &World, app: usize) -> Keys {
    world.apps[app].seat.saved.keys.clone()
}
/// A state as a member would seal it, with anything in it.
fn forged(world: &World, from: usize, to: usize, counter: u64, lists: &Lists, content: &[u8]) -> ToApp {
    let list = lists.to_bytes();
    let all = [&counter.to_be_bytes()[..], &NOW.to_be_bytes(), &(list.len() as u16).to_be_bytes(), &list, content].concat();
    ToApp::State { from: world.key(from), sealed: seal(Purpose::State, &lists.party(), &keys(world, from), &world.key(to), &all).unwrap() }
}

#[test]
fn six_members_see_each_other() {
    let mut world = World::of(6);
    for i in 0..6 {
        assert_eq!(world.view(i).members.len(), 6);
        assert_eq!(world.view(i).status, Status::Online);
        (0..6).for_each(|j| assert_eq!(world.sees(i, j).unwrap(), format!("state of {j}"), "{i} sees {j}"));
    }
    // It is full, so the code is gone.
    assert!(world.view(0).code.is_none());
    world.act(0, |s, now| s.new_code(now));
    assert!(world.view(0).code.is_none());
}

#[test]
fn the_longest_state_with_the_longest_list_fits() {
    let mut world = World::of(6);
    for to in [1, 0, 1, 0, 1, 0, 1, 0] {
        world.wait(5000);
        let (from, key) = (1 - to, world.key(to));
        world.act(from, |s, now| s.hand_over(&key, now));
    }
    assert!(!world.view(0).can_hand_over);
    let long = vec![b'x'; crate::CONTENT];
    world.act(2, |s, now| assert!(s.share(long.clone(), now) && !s.share([&long[..], b"x"].concat(), now)));
    world.wait(5000);
    for i in [0, 1, 3, 4, 5] {
        assert_eq!(world.member(i, 2).state.unwrap().0.len(), crate::CONTENT);
    }
    assert!(world.server.room.as_ref().unwrap().states.values().all(|s| s.len() <= SEALED_STATE));
}

#[test]
fn both_sides_see_the_same_digits_and_the_name() {
    let mut world = World::new();
    let friend = world.ask("Friend");
    let (new, view) = (world.view(0).newcomers, world.view(friend));
    assert_eq!((new.len(), new[0].name.as_str(), new[0].key), (1, "Friend", view.me));
    assert_eq!(Some(&new[0].digits), view.digits.as_ref());
    assert_eq!(new[0].digits.len(), 14);
    assert_eq!((view.status, view.members.len()), (Status::Waiting, 0));
    world.let_in(friend);
    assert_eq!(world.view(friend).status, Status::Online);
    assert_eq!(world.member(0, friend).asked_as.as_deref(), Some("Friend"));
    assert_eq!(world.view(friend).digits, None);
    // Only the owner has the name, also after a restart.
    world.restart(0);
    assert_eq!(world.member(0, friend).asked_as.as_deref(), Some("Friend"));
    assert_eq!(world.member(friend, friend).asked_as, None);
}

#[test]
fn a_request_waits_until_the_owner_is_back() {
    let mut world = World::new();
    let code = world.code();
    world.disconnect(0);
    let friend = world.add(Saved::ask(&code, "Friend").unwrap());
    world.connect(friend);
    world.restart(friend);
    world.restart(0);
    world.connect(0);
    world.let_in(friend);
    // The answer comes when the friend is there again.
    world.connect(friend);
    assert!(world.is_in(friend, 0));
}

#[test]
fn a_declined_request_and_one_taken_back() {
    let mut world = World::new();
    let (a, b) = (world.ask("A"), world.ask("B"));
    let key = world.key(a);
    world.act(0, |s, _| s.decline(&key));
    assert_eq!(world.stopped(a), Some(Stop::Refused(Refusal::Declined)));
    world.act(b, |s, now| s.leave(now));
    assert_eq!(world.stopped(b), Some(Stop::Left));
    assert!(world.view(0).newcomers.is_empty());
}

#[test]
fn a_new_code_turns_the_old_one_off() {
    let mut world = World::new();
    let old = world.code();
    let waits = world.ask("Waits");
    world.act(0, |s, now| s.new_code(now));
    assert_eq!(world.stopped(waits), Some(Stop::Refused(Refusal::Code)));
    let late = world.add(Saved::ask(&old, "Late").unwrap());
    world.connect(late);
    assert_eq!(world.stopped(late), Some(Stop::Refused(Refusal::Code)));
    // After a day it is not shown any more, but who asked in time can still be let in.
    let asked = world.ask("In time");
    world.wait(25 * 60 * 60 * 1000);
    assert!(world.view(0).code.is_none());
    world.restart(0);
    world.connect(0);
    world.let_in(asked);
}

#[test]
fn a_member_who_was_away_gets_the_newest_state() {
    let mut world = World::of(3);
    world.disconnect(2);
    for text in ["older", "newest"] {
        world.share(0, text);
        world.wait(5000);
    }
    assert_eq!(world.sees(2, 0).unwrap(), "state of 0");
    world.restart(2);
    assert_eq!(world.sees(2, 0).unwrap(), "state of 0", "what was there last is kept");
    world.connect(2);
    assert_eq!(world.sees(2, 0).unwrap(), "newest");
}

#[test]
fn states_go_out_at_most_every_two_seconds() {
    let mut world = World::of(2);
    let before = world.apps[1].heard.len();
    world.share(0, "a");
    world.share(0, "b");
    world.share(0, "c");
    world.wait(1999);
    world.wait(2);
    assert_eq!(world.sees(1, 0).unwrap(), "c");
    assert!(world.apps[1].heard.len() - before <= 2);
    // The same again says that the member is still there.
    let before = world.member(1, 0).state.unwrap();
    world.wait(60_000);
    world.share(0, "c");
    assert_eq!(world.member(1, 0).state.unwrap(), (before.0, world.now));
}

#[test]
fn a_clock_that_goes_back_stops_nothing() {
    let mut world = World::of(2);
    world.now -= 1_000_000_000;
    world.share(0, "after");
    world.wait(5000);
    assert_eq!(world.sees(1, 0).unwrap(), "after");
    // The owner's lists go on too.
    let friend = world.ask("Friend");
    world.let_in(friend);
}

#[test]
fn a_removed_member_gets_nothing_more() {
    let mut world = World::of(3);
    let code = world.code();
    let key = world.key(2);
    world.act(0, |s, now| s.remove(&key, now));
    assert_eq!((world.stopped(2), world.apps[2].there), (None, false), "it is only the server's word");
    assert!(!world.is_in(0, 2) && !world.is_in(1, 2));
    assert!(world.code() != code, "the member knew the old code");
    world.share(1, "secret");
    world.wait(5000);
    assert!(!world.server.room.as_ref().unwrap().states.keys().any(|(from, to)| *from == key || *to == key));
    // What the member still sends is not taken.
    let state = forged(&world, 2, 0, u64::MAX, &lists(&world, 2), b"me again");
    world.tell(0, state);
    assert!(!world.is_in(0, 2) && world.view(0).members.len() == 2);
    assert!(!world.apps[0].seat.saved.others.iter().any(|o| o.key == key));
    // The list itself proves it, wherever it comes from.
    let proof = forged(&world, 1, 2, NOW * 2, &lists(&world, 0), b"");
    world.apps[2].seat.hello(APP);
    world.tell(2, ToApp::Hello(Hello { format: FORMAT, version: APP }));
    world.tell(2, proof);
    assert_eq!(world.stopped(2), Some(Stop::Removed));
}

#[test]
fn a_member_leaves_also_while_the_owner_is_away() {
    let mut world = World::of(3);
    world.disconnect(0);
    world.act(2, |s, now| s.leave(now));
    assert_eq!(world.stopped(2), Some(Stop::Left));
    assert!(world.is_in(1, 2), "only the owner can take someone off");
    world.connect(0);
    assert!(!world.is_in(0, 2) && !world.is_in(1, 2));
}

#[test]
fn leaving_without_a_connection_is_told_later() {
    let mut world = World::of(2);
    world.disconnect(1);
    world.act(1, |s, now| s.leave(now));
    assert_eq!(world.stopped(1), None);
    world.restart(1);
    world.connect(1);
    assert_eq!(world.stopped(1), Some(Stop::Left));
    assert!(!world.is_in(0, 1));
}

#[test]
fn the_owner_ends_the_party() {
    let mut world = World::of(3);
    world.disconnect(2);
    world.act(0, |s, now| s.leave(now));
    assert_eq!((world.stopped(0), world.stopped(1)), (Some(Stop::Ended), Some(Stop::Ended)));
    world.connect(2);
    assert_eq!(world.stopped(2), Some(Stop::Ended));
}

#[test]
fn a_party_is_handed_over() {
    let mut world = World::of(4);
    world.disconnect(3);
    let (old, new) = (world.key(0), world.key(1));
    world.act(0, |s, now| s.hand_over(&new, now));
    for i in 0..3 {
        assert_eq!(world.view(i).members[0].key, new);
    }
    assert!(!world.view(0).ready && world.view(1).ready);
    // The one before has no say any more.
    let key = world.key(2);
    world.act(0, |s, now| s.remove(&key, now));
    assert!(world.is_in(1, 2) && world.is_in(0, 2));
    world.act(0, |s, now| s.leave(now));
    assert_eq!(world.stopped(0), Some(Stop::Left));
    assert!(!world.view(1).members.iter().any(|m| m.key == old));
    // Who was away follows the proof.
    world.connect(3);
    assert_eq!(world.view(3).members[0].key, new);
    // The new owner lets people in with a code of their own.
    world.act(1, |s, now| s.new_code(now));
    let code = Code::read(&world.view(1).code.unwrap().0).unwrap();
    let friend = world.add(Saved::ask(&code, "Friend").unwrap());
    world.connect(friend);
    let key = world.key(friend);
    world.act(1, |s, now| s.let_in(&key, now));
    assert_eq!(world.view(friend).members.len(), 4);
}

#[test]
fn a_handover_that_the_server_hides_travels_with_the_states() {
    let mut world = World::of(3);
    world.server.hides_lists = true;
    let new = world.key(1);
    world.act(0, |s, now| s.hand_over(&new, now));
    world.wait(5000);
    assert_eq!(world.view(2).members[0].key, new);
}

#[test]
fn a_removed_member_that_the_server_hides_gets_nothing_either() {
    let mut world = World::of(3);
    world.server.hides_lists = true;
    let key = world.key(2);
    world.act(0, |s, now| s.remove(&key, now));
    world.wait(5000);
    assert!(!world.is_in(1, 2), "the owner's state has the newest list");
    world.share(1, "secret");
    world.wait(5000);
    assert_ne!(world.sees(2, 1), Some("secret".into()));
}

#[test]
fn a_member_comes_in_with_a_state_when_the_server_hides_the_list() {
    let mut world = World::of(2);
    let friend = world.ask("Friend");
    let key = world.key(friend);
    world.server.hides_lists = true;
    world.disconnect(1);
    world.act(0, |s, now| s.let_in(&key, now));
    // Not even the owner's state gets through, which has the list as well.
    world.server.room.as_mut().unwrap().states.clear();
    world.connect(1);
    assert!(!world.is_in(1, friend));
    let state = forged(&world, friend, 1, NOW, &lists(&world, 0), b"hello");
    world.tell(1, state);
    assert_eq!(world.sees(1, friend).unwrap(), "hello");
}

#[test]
fn an_owner_back_from_a_backup_learns_the_newest_list_first() {
    let mut world = World::of(3);
    let backup = serde_json::to_string(&world.apps[0].seat.saved).unwrap();
    let key = world.key(2);
    world.act(0, |s, now| s.remove(&key, now));
    let newest = lists(&world, 0);
    world.disconnect(0);
    world.apps[0].seat = Seat::new(serde_json::from_str(&backup).unwrap());
    assert!(world.is_in(0, 2));
    // Nothing is signed without a connection.
    let key = world.key(1);
    world.act(0, |s, now| s.remove(&key, now));
    assert!(world.is_in(0, 1));
    world.connect(0);
    assert_eq!(lists(&world, 0), newest);
    assert!(world.view(0).ready);
}

#[test]
fn an_owner_signs_nothing_before_the_waiting_states_were_read() {
    let mut world = World::of(2);
    let key = world.key(1);
    world.restart(0);
    let seat = &mut world.apps[0].seat;
    seat.hello(APP);
    let old = seat.saved.lists.clone().unwrap();
    let mut say = |m| seat.receive(m, NOW, &Readable).unwrap();
    say(ToApp::Hello(Hello { format: FORMAT, version: APP }));
    say(ToApp::Party(old.clone()));
    seat.remove(&key, NOW);
    assert_eq!(seat.saved.lists.as_ref(), Some(&old));
    // It shares nothing either, because one of these states could take someone off the list.
    let states = |seat: &mut Seat| {
        seat.send_state(NOW * 2);
        seat.take_out().iter().filter(|m| matches!(m, ToServer::State { .. })).count()
    };
    assert_eq!(states(seat), 0);
    assert!(!seat.view(Status::Online, NOW).ready);
    seat.receive(ToApp::Alive, NOW, &Readable).unwrap();
    assert_eq!(states(seat), 1);
    seat.remove(&key, NOW);
    assert_ne!(seat.saved.lists.as_ref(), Some(&old));
}

#[test]
fn two_lists_that_contradict_each_other_stop_the_app() {
    let mut world = World::of(3);
    // The owner's file was copied, and both computers hand the party to somebody else.
    let (list, sign) = (lists(&world, 0), keys(&world, 0).signing());
    let to = |i: usize| {
        let mut members = list.members().to_vec();
        members.swap(0, i);
        list.next(NOW + 10_000_000, members, &sign).unwrap()
    };
    let (one, other) = (to(1), to(2));
    world.tell(1, ToApp::List(one));
    assert_eq!(world.stopped(1), None);
    world.tell(1, ToApp::List(other));
    assert_eq!(world.stopped(1), Some(Stop::TwoLists));
}

#[test]
fn a_server_cannot_make_up_a_party_or_a_member() {
    let mut world = World::of(2);
    let before = lists(&world, 1);
    let made_up = Keys::new().unwrap();
    let theirs = Lists::start(made_up.public, NOW * 2, &made_up.signing()).unwrap();
    world.tell(1, ToApp::List(theirs.clone()));
    assert_eq!(lists(&world, 1), before);
    assert!(!world.tell(1, ToApp::Party(theirs.clone())), "another party ends the connection");
    assert_eq!((lists(&world, 1), world.stopped(1)), (before.clone(), None));
    world.connect(1);
    let sealed = seal(Purpose::State, &before.party(), &made_up, &world.key(1), &[0; 64]).unwrap();
    world.tell(1, ToApp::State { from: made_up.public, sealed: sealed.clone() });
    world.tell(1, ToApp::State { from: world.key(0), sealed });
    assert_eq!(world.sees(1, 0).unwrap(), "state of 0");
    // Someone who waits is not let in by the server's own list.
    let waits = world.ask("Waits");
    let member = keys(&world, waits).member();
    let with = theirs.next(NOW, vec![made_up.member(), member], &made_up.signing()).unwrap();
    assert!(!world.tell(waits, ToApp::Party(with)));
    assert!(world.view(waits).members.is_empty());
}

#[test]
fn a_former_owner_cannot_take_in_who_asked_the_new_one() {
    let mut world = World::of(2);
    let (before, sign) = (lists(&world, 0), keys(&world, 0).signing());
    let new = world.key(1);
    world.act(0, |s, now| s.hand_over(&new, now));
    world.act(1, |s, now| s.new_code(now));
    let code = Code::read(&world.view(1).code.unwrap().0).unwrap();
    let friend = world.add(Saved::ask(&code, "Friend").unwrap());
    world.connect(friend);
    // Together with a server that hides the handover. This list is signed as it should be.
    let theirs = before.next(NOW * 2, [before.members(), &[keys(&world, friend).member()]].concat(), &sign).unwrap();
    assert!(!world.tell(friend, ToApp::Party(theirs)));
    assert!(world.view(friend).members.is_empty());
}

#[test]
fn a_server_cannot_change_repeat_or_mix_up_states() {
    let mut world = World::of(3);
    let old: Vec<_> = world.apps[1].heard.iter().filter(|m| matches!(m, ToApp::State { .. })).cloned().collect();
    world.share(0, "newest");
    world.wait(5000);
    for message in old {
        world.tell(1, message);
    }
    assert_eq!(world.sees(1, 0).unwrap(), "newest");
    // After a restart too.
    let again = world.apps[1].heard.iter().rfind(|m| matches!(m, ToApp::State { .. })).unwrap().clone();
    world.restart(1);
    world.connect(1);
    let before = world.apps[1].seat.saved.others[0].counter;
    world.tell(1, again.clone());
    assert_eq!(world.apps[1].seat.saved.others[0].counter, before);

    let ToApp::State { from, sealed } = again else { unreachable!() };
    for i in [0, 1, 40, sealed.len() - 1] {
        let mut changed = sealed.clone();
        changed[i] ^= 1;
        world.tell(1, ToApp::State { from, sealed: changed });
    }
    // Said to be from someone else, and to someone else.
    world.tell(1, ToApp::State { from: world.key(2), sealed: sealed.clone() });
    world.tell(2, ToApp::State { from, sealed: sealed.clone() });
    world.tell(1, ToApp::State { from: world.key(1), sealed });
    world.tell(1, ToApp::State { from, sealed: vec![] });
    assert_eq!((world.sees(1, 0).unwrap(), world.sees(1, 2).unwrap()), ("newest".into(), "state of 2".into()));
    assert_eq!((world.sees(2, 0).unwrap(), world.stopped(1)), ("newest".into(), None));
}

#[test]
fn a_member_cannot_send_what_the_app_cannot_read() {
    let mut world = World::of(2);
    let list = lists(&world, 0);
    let long = vec![b'x'; crate::CONTENT + 1];
    for content in [&b"nonsense"[..], &long] {
        let message = forged(&world, 0, 1, NOW * 2, &list, content);
        world.tell(1, message);
    }
    assert_eq!(world.sees(1, 0).unwrap(), "state of 0");
    let good = forged(&world, 0, 1, NOW * 2, &list, b"good");
    world.tell(1, good);
    assert_eq!(world.sees(1, 0).unwrap(), "good");
}

#[test]
fn the_word_of_the_server_removes_nobody() {
    let mut world = World::of(3);
    world.tell(0, ToApp::Left { from: world.key(1), sealed: vec![1; 100] });
    // A state is no goodbye either.
    let ToApp::State { from, sealed } = forged(&world, 1, 0, NOW * 2, &lists(&world, 1), b"leaves") else { unreachable!() };
    world.tell(0, ToApp::Left { from, sealed });
    assert!(world.is_in(0, 1));
    let (minute, hour) = (60_000, 3_600_000);
    // It asks again for a week, more and more rarely.
    for (after, wait) in [(0, 5 * minute), (hour - 1, 5 * minute), (1, hour), (6 * 24 * hour, hour)] {
        world.now += after;
        world.tell(1, ToApp::Refused(Refusal::NotMember));
        assert_eq!((world.stopped(1), world.apps[1].seat.asks_again_after(world.now)), (None, wait));
    }
    world.now += 23 * hour;
    world.restart(1);
    world.connect(1);
    assert_eq!(world.view(1).status, Status::Online, "one success, and the week begins again");
    world.tell(1, ToApp::Refused(Refusal::NotMember));
    assert_eq!(world.stopped(1), None);
    world.now += 7 * 24 * hour;
    world.tell(1, ToApp::Refused(Refusal::NotMember));
    assert_eq!(world.stopped(1), Some(Stop::Refused(Refusal::NotMember)));
    assert_eq!(world.view(1).members.len(), 3, "the keys and the list stay");
    world.act(1, |s, _| s.again());
    world.connect(1);
    assert_eq!(world.view(1).status, Status::Online);
}

#[test]
fn a_server_without_its_files_gets_them_back_from_the_owner() {
    let mut world = World::of(3);
    world.server = Server::new(START_KEY);
    // Whoever comes before the owner is not known, and is not stopped by that.
    world.connect(1);
    assert_eq!(world.stopped(1), None);
    world.connect(0);
    assert_eq!(world.stopped(0), None);
    world.connect(0);
    (1..3).for_each(|i| world.connect(i));
    world.share(0, "again");
    world.wait(5000);
    (1..3).for_each(|i| assert_eq!(world.sees(i, 0).unwrap(), "again"));
}

#[test]
fn a_server_with_an_older_copy_gets_the_newest_list_from_anyone() {
    let mut world = World::of(4);
    let copy = world.server.clone();
    let key = world.key(3);
    world.act(0, |s, now| s.remove(&key, now));
    world.wait(5000);
    (0..3).for_each(|i| world.disconnect(i));
    world.server = copy;
    world.connect(1);
    assert!(!world.server.room.as_ref().unwrap().lists.has(&key));
}

#[test]
fn a_wrong_start_key_is_said() {
    let mut world = World::new();
    world.server = Server::new([8; 32]);
    let app = world.add(Saved::start(address([1; 32]), Secret(START_KEY), NOW).unwrap());
    world.connect(app);
    assert_eq!(world.stopped(app), Some(Stop::Refused(Refusal::StartKey)));
}

#[test]
fn newer_formats_are_told_apart() {
    let mut world = World::of(2);
    let mut sealed = seal(Purpose::State, &lists(&world, 0).party(), &keys(&world, 0), &world.key(1), b"?").unwrap();
    sealed[0] = FORMAT + 1;
    world.tell(1, ToApp::State { from: world.key(0), sealed });
    assert!(world.member(1, 0).newer);
    assert_eq!(world.sees(1, 0).unwrap(), "state of 0", "the last one that can be read stays");
    world.share(0, "older again");
    world.wait(5000);
    assert!(!world.member(1, 0).newer);

    // A newer server still talks to this app, unless it says that it can't.
    world.server.hello = Hello { format: FORMAT + 1, version: Version(9, 0, 0) };
    world.connect(1);
    assert_eq!((world.view(1).status, world.view(1).server), (Status::Online, Some(Version(9, 0, 0))));
    world.tell(1, ToApp::Refused(Refusal::Format));
    assert_eq!(world.stopped(1), Some(Stop::OldApp));
    assert!(OLDEST_SERVER <= APP);
}

#[test]
fn a_server_that_talks_out_of_turn_is_left() {
    let mut world = World::of(2);
    let hello = ToApp::Hello(world.server.hello);
    assert!(!world.tell(1, hello), "a second greeting");
    world.apps[1].seat.hello(APP);
    assert!(!world.tell(1, ToApp::Alive), "anything before the greeting");
    world.connect(1);
    assert!(!world.tell(1, ToApp::Waiting), "it asked for nothing");
    assert_eq!(world.stopped(1), None);
}

#[test]
fn a_flood_of_requests_stays_small() {
    let mut world = World::new();
    let code = world.code();
    for i in 0..15 {
        let app = world.add(Saved::ask(&code, &format!("Friend {i}")).unwrap());
        world.connect(app);
    }
    assert_eq!(world.view(0).newcomers.len(), 10);
    // One that can't be opened, or has a name that can't be shown, is turned away.
    let mut world = World::new();
    let bad = world.ask("two\nlines");
    assert_eq!(world.stopped(bad), Some(Stop::Refused(Refusal::Declined)));
    assert!(Saved::ask(&code, "").is_none() && Saved::ask(&code, &"x".repeat(97)).is_none());
}

#[test]
fn seals_do_not_fit_another_purpose_or_party() {
    let (a, b) = (Keys::new().unwrap(), Keys::new().unwrap());
    let sealed = seal(Purpose::State, &[1; 32], &a, &b.public, b"text").unwrap();
    assert_eq!(open(Purpose::State, &[1; 32], &b, &a.public, &sealed), Opened::Content(b"text".to_vec()));
    assert_eq!(open(Purpose::Goodbye, &[1; 32], &b, &a.public, &sealed), Opened::Bad);
    assert_eq!(open(Purpose::State, &[2; 32], &b, &a.public, &sealed), Opened::Bad);
    assert_eq!(open(Purpose::State, &[1; 32], &a, &b.public, &sealed), Opened::Bad);
}

#[test]
fn someone_on_the_way_out_does_not_end_a_party_they_were_given() {
    let mut world = World::of(3);
    let me = world.key(1);
    world.disconnect(1);
    world.act(1, |s, now| s.leave(now));
    world.act(0, |s, now| s.hand_over(&me, now));
    world.restart(1);
    world.connect(1);
    assert_eq!(world.stopped(1), Some(Stop::Left));
    world.wait(5000);
    assert!(world.stopped(0).is_none() && world.stopped(2).is_none(), "{:?} {:?}", world.stopped(0), world.stopped(2));
    assert!(world.view(0).ready && !world.is_in(0, 1) && world.is_in(0, 2) && !world.is_in(2, 1));
}

#[test]
fn a_code_moves_only_a_member_of_this_party_to_the_same_server() {
    let mut world = World::of(2);
    let home = |w: &World, app: usize| -> Home { w.view(app).home.unwrap() };
    let mut code = world.code();
    assert_eq!(home(&world, 1).moved(&code), Moved::No);
    code.address = Address::new("new.example.org", 8000, [1; 32]).unwrap();
    assert_eq!(home(&world, 1).moved(&code), Moved::Yes);

    // Made up by someone who knows the party but not its owner, or for a server of their own.
    let mut by_friend = code.clone();
    by_friend.owner.sign = [9; 32];
    let mut other_party = code.clone();
    other_party.party = [9; 32];
    let mut other_server = code.clone();
    other_server.address.key = [2; 32];
    for (bad, what) in [(&by_friend, Moved::Other), (&other_party, Moved::Other), (&other_server, Moved::OtherServer)] {
        assert_eq!(home(&world, 1).moved(bad), what);
        for app in [0, 1] {
            world.act(app, |s, _| s.move_to(bad));
            assert_eq!(world.apps[app].seat.saved.address(), &address([1; 32]));
        }
    }
    // The owner has the start key, and nobody's code sends that app anywhere.
    world.act(0, |s, _| s.move_to(&code));
    assert_eq!(world.apps[0].seat.saved.address(), &address([1; 32]));

    world.act(1, |s, _| s.move_to(&code));
    let at = |w: &World| w.apps[1].seat.saved.address().host().to_owned();
    assert_eq!(at(&world), "new.example.org");
    // Until one of them answers, both have a turn, also after a restart.
    world.apps[1].seat.not_reached();
    assert_eq!(at(&world), "party.example.org");
    world.restart(1);
    world.apps[1].seat.not_reached();
    assert_eq!(at(&world), "new.example.org");
    world.apps[1].seat.reached();
    world.apps[1].seat.not_reached();
    assert_eq!(at(&world), "new.example.org");
    world.connect(1);
    assert_eq!(world.view(1).status, Status::Online);
}

#[test]
fn a_host_gives_another_address_than_their_own() {
    let mut world = World::of(2);
    world.act(0, |s, _| s.give("home.example.org", 9000));
    assert_eq!(world.code().address, Address::new("home.example.org", 9000, [1; 32]).unwrap());
    world.restart(0);
    world.connect(0);
    assert_eq!(world.code().address.host(), "home.example.org");
    assert_eq!(world.apps[0].seat.saved.address(), &address([1; 32]), "their own app goes on as before");
    // Members can follow it there also without a code that lets people ask.
    world.act(0, |s, _| s.stop_code());
    let v = world.view(0);
    let way = Code::read(&v.way.unwrap()).unwrap();
    assert!(v.code.is_none() && world.view(1).way.is_none() && world.view(1).home.unwrap().moved(&way) == Moved::Yes);
    let stranger = world.add(Saved::ask(&way, "Stranger").unwrap());
    world.connect(stranger);
    assert_eq!(world.stopped(stranger), Some(Stop::Refused(Refusal::Code)));
    // Something that is no address changes nothing.
    world.act(0, |s, _| s.give("no address", 9000));
    assert_eq!(world.code().address.host(), "home.example.org");
    // The start key is for one server only.
    let saved = &mut world.apps[0].seat.saved;
    assert!(!saved.reach_at(address([2; 32])) && saved.address().key == [1; 32]);
}
