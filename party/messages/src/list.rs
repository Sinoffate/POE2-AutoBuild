//! The list of members, which the owner signs.

use crate::bytes::Reader;
use crate::{Bad, FORMAT, HANDOVERS, Key, MEMBERS, Party, SignKey};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

/// So that a signature of a list never fits anything else.
const FOR: &[u8] = b"POE2 AutoBuild party list";

/// The number of the party that someone starts with this key.
pub fn party_of(first_owner: &SignKey) -> Party {
    Sha256::digest(first_owner).into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: Key,
    /// Everyone has one, so that the party can be handed to them.
    pub sign: SignKey,
}

/// A list with a signature. Whose it is only shows once it is checked, with [`Signed::check`] or [`Lists::check`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    party: Party,
    number: u64,
    members: Vec<Member>,
    signature: [u8; 64],
}

impl Signed {
    /// The owner comes first. When that is someone else than who signs, it hands the party over. Nobody at all ends it.
    pub fn new(party: Party, number: u64, members: Vec<Member>, owner: &SigningKey) -> Result<Self, Bad> {
        let mut list = Self { party, number, members, signature: [0; 64] };
        list.sound()?;
        list.signature = owner.sign(&list.signed_part()).to_bytes();
        Ok(list)
    }
    pub fn party(&self) -> &Party {
        &self.party
    }
    /// Goes up with every list, from 1.
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    /// Who may sign the next list. None when this one ended the party.
    pub fn owner(&self) -> Option<&Member> {
        self.members.first()
    }
    pub fn has(&self, key: &Key) -> bool {
        self.members.iter().any(|m| m.key == *key)
    }

    /// Whether this owner signed it. It does not say if the list is the newest.
    pub fn check(&self, party: &Party, owner: &SignKey) -> Result<(), Bad> {
        let signature = Signature::from_bytes(&self.signature);
        let good = self.party == *party && VerifyingKey::from_bytes(owner).is_ok_and(|k| k.verify_strict(&self.signed_part(), &signature).is_ok());
        if good { Ok(()) } else { Err(Bad::List) }
    }
    /// Whether it can take the place of an older one that was checked. None for the same list again.
    ///
    /// It has to be signed by the owner in `old`. So one that comes after a handover needs the handover list first.
    pub fn after(&self, old: &Signed) -> Result<Option<()>, Bad> {
        if self == old {
            return Ok(None);
        }
        let owner = old.owner().ok_or(Bad::List)?;
        if self.number <= old.number {
            return Err(Bad::List);
        }
        self.check(&old.party, &owner.sign).map(Some)
    }

    fn sound(&self) -> Result<(), Bad> {
        let twice = self.members.iter().enumerate().any(|(i, m)| self.members[..i].iter().any(|o| o.key == m.key || o.sign == m.sign));
        if self.number == 0 || self.members.len() > MEMBERS || twice { Err(Bad::List) } else { Ok(()) }
    }
    fn signed_part(&self) -> Vec<u8> {
        let mut out = FOR.to_vec();
        self.write_unsigned(&mut out);
        out
    }
    fn write_unsigned(&self, out: &mut Vec<u8>) {
        out.push(FORMAT);
        out.extend(self.party);
        out.extend(self.number.to_be_bytes());
        out.push(self.members.len() as u8);
        for m in &self.members {
            out.extend(m.key);
            out.extend(m.sign);
        }
    }
    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        self.write_unsigned(out);
        out.extend(self.signature);
    }
    pub(crate) fn read(r: &mut Reader) -> Result<Self, Bad> {
        if r.u8()? != FORMAT {
            return Err(Bad::Content);
        }
        let (party, number, count) = (r.array()?, r.u64()?, r.u8()?);
        if usize::from(count) > MEMBERS {
            return Err(Bad::List);
        }
        let members = (0..count).map(|_| Ok(Member { key: r.array()?, sign: r.array()? })).collect::<Result<_, Bad>>()?;
        let list = Self { party, number, members, signature: r.array()? };
        list.sound()?;
        Ok(list)
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Bad> {
        let mut r = Reader(bytes);
        let list = Self::read(&mut r)?;
        r.end().map(|()| list)
    }
}

/// Everything that shows who owns a party: the key of the first owner, each list that handed it over, and the newest list.
///
/// With this, anyone who knows the party number can check the newest list, also a server that lost its files or an app that
/// was away during a handover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lists {
    first_owner: SignKey,
    lists: Vec<Signed>,
}

impl Lists {
    /// The first list of a new party.
    pub fn new(first: Signed, first_owner: SignKey) -> Result<Self, Bad> {
        let lists = Self { first_owner, lists: vec![first] };
        lists.check().map(|()| lists)
    }
    pub fn party(&self) -> Party {
        party_of(&self.first_owner)
    }
    pub fn newest(&self) -> &Signed {
        self.lists.last().expect("there is always one")
    }
    /// Whether the party can change hands once more.
    pub fn can_hand_over(&self) -> bool {
        self.handovers() < HANDOVERS
    }
    /// Takes the next list. True if it is new, false if it was already the newest. Nothing changes after an error.
    pub fn add(&mut self, next: Signed) -> Result<bool, Bad> {
        if next.after(self.newest())?.is_none() {
            return Ok(false);
        }
        let mut lists = self.clone();
        // A list is only kept if it handed the party over.
        if !lists.hands_over(lists.lists.len() - 1) {
            lists.lists.pop();
        }
        lists.lists.push(next);
        if lists.handovers() > HANDOVERS {
            return Err(Bad::List);
        }
        *self = lists;
        Ok(true)
    }
    /// Whether the list at this place names another owner than the one who had to sign it.
    fn hands_over(&self, at: usize) -> bool {
        let before = if at == 0 { Some(self.first_owner) } else { self.lists[at - 1].owner().map(|o| o.sign) };
        self.lists[at].owner().is_some_and(|o| Some(o.sign) != before)
    }
    fn handovers(&self) -> usize {
        (0..self.lists.len()).filter(|i| self.hands_over(*i)).count()
    }
    fn check(&self) -> Result<(), Bad> {
        let (first, rest) = self.lists.split_first().ok_or(Bad::List)?;
        first.check(&self.party(), &self.first_owner)?;
        let mut last = first;
        for next in rest {
            next.after(last)?.ok_or(Bad::List)?;
            last = next;
        }
        // Lists that hand nothing over are left out, or else there could be any number of them.
        let needed = (0..self.lists.len() - 1).all(|i| self.hands_over(i));
        if needed && self.handovers() <= HANDOVERS { Ok(()) } else { Err(Bad::List) }
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.first_owner);
        out.push(self.lists.len() as u8);
        self.lists.iter().for_each(|l| l.write(out));
    }
    /// Everything that is read this way has been checked.
    pub(crate) fn read(r: &mut Reader) -> Result<Self, Bad> {
        let (first_owner, count) = (r.array()?, r.u8()?);
        if usize::from(count) > HANDOVERS + 1 {
            return Err(Bad::List);
        }
        let lists = Self { first_owner, lists: (0..count).map(|_| Signed::read(r)).collect::<Result<_, _>>()? };
        lists.check().map(|()| lists)
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Bad> {
        let mut r = Reader(bytes);
        let lists = Self::read(&mut r)?;
        r.end().map(|()| lists)
    }
}
