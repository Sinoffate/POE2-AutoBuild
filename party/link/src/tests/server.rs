use crate::{Key, Refusal, Version};
use party_messages::{Hello, Lists, MEMBERS, Party, ToApp, ToServer};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone)]
pub struct Room {
    pub lists: Lists,
    pub states: BTreeMap<(Key, Key), Vec<u8>>,
    ticket: Option<[u8; 32]>,
    requests: Vec<(Key, Vec<u8>)>,
    left: Vec<(Key, Vec<u8>)>,
}
/// It answers as the real one does (`party/server`), but has one party at most and forgets nothing by itself.
#[derive(Clone)]
pub struct Server {
    pub start_key: [u8; 32],
    pub hello: Hello,
    pub room: Option<Room>,
    lines: HashMap<Key, Vec<ToApp>>,
    /// Newer lists from apps are not passed on, and not saved either.
    pub hides_lists: bool,
}
impl Server {
    pub fn new(start_key: [u8; 32]) -> Self {
        Self { start_key, hello: Hello { format: 1, version: Version(2, 0, 0) }, room: None, lines: HashMap::new(), hides_lists: false }
    }
    pub fn connect(&mut self, who: Key) {
        self.lines.insert(who, vec![ToApp::Hello(self.hello)]);
    }
    pub fn disconnect(&mut self, who: &Key) {
        self.lines.remove(who);
    }
    pub fn says(&mut self, who: &Key) -> Vec<ToApp> {
        self.lines.get_mut(who).map(std::mem::take).unwrap_or_default()
    }
    fn say(&mut self, who: &Key, message: ToApp) {
        if let Some(line) = self.lines.get_mut(who) {
            line.push(message);
        }
    }
    fn owner(&self) -> Option<Key> {
        self.room.as_ref()?.lists.owner().map(|o| o.key)
    }
    fn enter(&mut self, who: &Key, party: Party) {
        let Some(room) = self.room.as_ref().filter(|r| r.lists.party() == party) else { return self.say(who, ToApp::Refused(Refusal::NotMember)) };
        let gone = room.left.iter().any(|(k, _)| k == who);
        if room.requests.iter().any(|(k, _)| k == who) {
            return self.say(who, ToApp::Waiting);
        }
        if gone || !(room.lists.has(who) || room.lists.members().is_empty()) {
            return self.say(who, ToApp::Refused(Refusal::NotMember));
        }
        let mut all = vec![ToApp::Party(room.lists.clone())];
        all.extend(room.states.iter().filter(|((_, to), _)| to == who).map(|((from, _), sealed)| ToApp::State { from: *from, sealed: sealed.clone() }));
        if self.owner() == Some(*who) {
            all.extend(room.requests.iter().map(|(from, sealed)| ToApp::Request { from: *from, sealed: sealed.clone() }));
            all.extend(room.left.iter().map(|(from, sealed)| ToApp::Left { from: *from, sealed: sealed.clone() }));
        }
        if room.lists.members().is_empty() {
            all.push(ToApp::Refused(Refusal::NotMember));
        }
        all.into_iter().for_each(|m| self.say(who, m));
    }
    fn list(&mut self, who: &Key, new: &Lists) {
        let Some(room) = self.room.as_mut().filter(|_| !self.hides_lists) else { return };
        let before = room.lists.clone();
        match room.lists.take(new) {
            Err(_) => return self.say(who, ToApp::Refused(Refusal::List)),
            Ok(false) => {
                let lists = room.lists.clone();
                return self.say(who, ToApp::List(lists));
            }
            Ok(true) => {}
        }
        let lists = room.lists.clone();
        room.requests.retain(|(k, _)| !lists.has(k));
        room.left.retain(|(k, _)| lists.has(k));
        room.states.retain(|(from, to), _| lists.has(from) && lists.has(to));
        for m in before.members() {
            let ended = lists.members().is_empty();
            if ended || lists.has(&m.key) {
                self.say(&m.key, ToApp::List(lists.clone()));
            }
            if !lists.has(&m.key) {
                self.say(&m.key, ToApp::Refused(Refusal::NotMember));
            }
        }
        if lists.owner() != before.owner() {
            self.turn_away(None);
        }
        for m in lists.members().iter().filter(|m| !before.has(&m.key)) {
            self.say(&m.key, ToApp::Party(lists.clone()));
        }
    }
    fn turn_away(&mut self, only: Option<Key>) {
        let Some(room) = &mut self.room else { return };
        let (away, stay) = std::mem::take(&mut room.requests).into_iter().partition(|(k, _)| only.is_none_or(|o| o == *k));
        room.requests = stay;
        if only.is_none() {
            room.ticket = None;
        }
        for (k, _) in away {
            self.say(&k, ToApp::Refused(if only.is_some() { Refusal::Declined } else { Refusal::Code }));
        }
    }
    pub fn hear(&mut self, who: Key, message: ToServer) {
        let from_owner = self.owner() == Some(who);
        match message {
            ToServer::Hello(_) => {}
            ToServer::Open { start_key, lists } => {
                let party = lists.party();
                if self.room.is_none() {
                    if start_key != self.start_key {
                        return self.say(&who, ToApp::Refused(Refusal::StartKey));
                    }
                    self.room = Some(Room { lists: lists.clone(), states: BTreeMap::new(), ticket: None, requests: vec![], left: vec![] });
                }
                if let Some(room) = self.room.as_mut().filter(|r| r.lists.has(&who)) {
                    _ = room.lists.take(&lists);
                }
                self.enter(&who, party);
            }
            ToServer::Enter { party } => self.enter(&who, party),
            ToServer::Ask { party, .. } if self.room.as_ref().is_some_and(|r| r.lists.has(&who)) => self.enter(&who, party),
            ToServer::Ask { ticket, sealed, .. } => {
                let Some(room) = self.room.as_mut().filter(|r| r.ticket == Some(ticket)) else { return self.say(&who, ToApp::Refused(Refusal::Code)) };
                if room.lists.members().len() == MEMBERS {
                    return self.say(&who, ToApp::Refused(Refusal::PartyFull));
                }
                room.requests.push((who, sealed.clone()));
                self.say(&who, ToApp::Waiting);
                if let Some(owner) = self.owner() {
                    self.say(&owner, ToApp::Request { from: who, sealed });
                }
            }
            ToServer::Withdraw => {
                if let Some(room) = &mut self.room {
                    room.requests.retain(|(k, _)| *k != who);
                }
                if let Some(owner) = self.owner() {
                    self.say(&owner, ToApp::Withdrawn { from: who });
                }
                self.say(&who, ToApp::Refused(Refusal::NotMember));
            }
            ToServer::List(lists) => self.list(&who, &lists),
            ToServer::Code { ticket, .. } if from_owner => {
                if self.room.as_ref().is_some_and(|r| r.ticket != Some(ticket)) {
                    self.turn_away(None);
                }
                self.room.as_mut().unwrap().ticket = Some(ticket);
            }
            ToServer::NoCode if from_owner => self.turn_away(None),
            ToServer::Decline { who } if from_owner => self.turn_away(Some(who)),
            ToServer::Code { .. } | ToServer::NoCode | ToServer::Decline { .. } => self.say(&who, ToApp::Refused(Refusal::NotOwner)),
            ToServer::State { to, sealed } => {
                let Some(room) = self.room.as_mut().filter(|r| r.lists.has(&who) && r.lists.has(&to)) else { return };
                room.states.insert((who, to), sealed.clone());
                self.say(&to, ToApp::State { from: who, sealed });
            }
            ToServer::Leave { .. } if from_owner => self.say(&who, ToApp::Refused(Refusal::Message)),
            ToServer::Leave { sealed } => {
                if let Some(room) = &mut self.room {
                    room.states.retain(|(from, to), _| *from != who && *to != who);
                    room.left.push((who, sealed.clone()));
                }
                if let Some(owner) = self.owner() {
                    self.say(&owner, ToApp::Left { from: who, sealed });
                }
                self.say(&who, ToApp::Refused(Refusal::NotMember));
            }
            ToServer::Alive => self.say(&who, ToApp::Alive),
        }
    }
}
