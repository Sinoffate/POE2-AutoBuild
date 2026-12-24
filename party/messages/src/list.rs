//! The list of members, which the owner signs, and the proof of who the owner is.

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

/// What an owner signs. The members after the owner are only in it as a hash, so an old handover can be passed on without them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Signed {
    number: u64,
    /// None ends the party.
    owner: Option<Member>,
    others: [u8; 32],
}
impl Signed {
    fn of(number: u64, members: &[Member]) -> Self {
        let mut others = Sha256::new();
        for m in members.iter().skip(1) {
            others.update(m.key);
            others.update(m.sign);
        }
        Self { number, owner: members.first().copied(), others: others.finalize().into() }
    }
    fn bytes(&self, party: &Party) -> Vec<u8> {
        let owner = self.owner.map_or([[0; 32]; 2], |o| [o.key, o.sign]);
        [FOR, &[FORMAT], party, &self.number.to_be_bytes(), &[self.owner.is_some().into()], &owner[0], &owner[1], &self.others].concat()
    }
    fn check(&self, party: &Party, by: &SignKey, signature: &[u8; 64]) -> Result<(), Bad> {
        let good = VerifyingKey::from_bytes(by).is_ok_and(|k| k.verify_strict(&self.bytes(party), &Signature::from_bytes(signature)).is_ok());
        if good { Ok(()) } else { Err(Bad::List) }
    }
}

/// A list that named another owner than the one who signed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Handover {
    number: u64,
    owner: Member,
    others: [u8; 32],
    signature: [u8; 64],
}
impl Handover {
    fn signed(&self) -> Signed {
        Signed { number: self.number, owner: Some(self.owner), others: self.others }
    }
}

/// The newest list of members with its proof: the first owner's key and every handover since.
///
/// One of these is always valid, however it was made or read. Whoever knows the party number can trust it without anything else.
/// It may still not be the newest there is, see [`Lists::take`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lists {
    first_owner: SignKey,
    handovers: Vec<Handover>,
    number: u64,
    members: Vec<Member>,
    signature: [u8; 64],
}

impl Lists {
    /// Starts a party. The number is the time in milliseconds.
    pub fn start(key: Key, number: u64, sign: &SigningKey) -> Result<Self, Bad> {
        let first_owner = sign.verifying_key().to_bytes();
        let members = vec![Member { key, sign: first_owner }];
        Self { first_owner, handovers: vec![], number, members, signature: [0; 64] }.sign(sign)
    }
    /// The list that follows this one, signed by its owner. Whoever comes first owns the party from then on. Nobody at all ends it.
    ///
    /// The number is the time in milliseconds, or one more than that of this list if that is higher.
    pub fn next(&self, now: u64, members: Vec<Member>, sign: &SigningKey) -> Result<Self, Bad> {
        if self.members.is_empty() {
            return Err(Bad::List);
        }
        let handovers = self.steps();
        let number = now.max(self.number.checked_add(1).ok_or(Bad::List)?);
        Self { first_owner: self.first_owner, handovers, number, members, signature: [0; 64] }.sign(sign)
    }
    fn sign(mut self, sign: &SigningKey) -> Result<Self, Bad> {
        self.signature = sign.sign(&self.signed().bytes(&self.party())).to_bytes();
        self.check().map(|()| self)
    }

    pub fn party(&self) -> Party {
        party_of(&self.first_owner)
    }
    pub fn number(&self) -> u64 {
        self.number
    }
    /// The owner comes first.
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    /// None when the party has ended.
    pub fn owner(&self) -> Option<&Member> {
        self.members.first()
    }
    pub fn has(&self, key: &Key) -> bool {
        self.members.iter().any(|m| m.key == *key)
    }
    /// Whether this key is that of the first owner, or of one that a handover named. Someone with a party code can tell by it if the
    /// server hides a handover, because the code names the owner of that time.
    pub fn was_owned_by(&self, sign: &SignKey) -> bool {
        self.first_owner == *sign || self.steps().iter().any(|h| h.owner.sign == *sign)
    }
    /// Whether the party can change hands once more.
    pub fn can_hand_over(&self) -> bool {
        self.steps().len() < HANDOVERS
    }

    /// Takes over another list of the same party if it is newer. False if it is the same or an older one.
    ///
    /// - A handover is newer than anything else that owner signed, whatever its number, and so is all that follows from it.
    /// - The end of a party is newer than every other list by the same owner, except for a handover.
    /// - Otherwise the higher number is newer.
    ///
    /// [`Bad::Split`] if the two contradict each other, which only an owner can cause. Nothing changes then.
    pub fn take(&mut self, other: &Lists) -> Result<bool, Bad> {
        if self.first_owner != other.first_owner {
            return Err(Bad::List);
        }
        let (mine, theirs) = (self.steps(), other.steps());
        if mine.iter().zip(&theirs).any(|(a, b)| a.signed() != b.signed()) {
            return Err(Bad::Split);
        }
        let rank = |l: &Lists, steps: usize| (steps, l.members.is_empty(), l.number);
        let newer = match rank(other, theirs.len()).cmp(&rank(self, mine.len())) {
            std::cmp::Ordering::Equal if self.members != other.members => return Err(Bad::Split),
            order => order.is_gt(),
        };
        if newer {
            *self = other.clone();
        }
        Ok(newer)
    }

    fn signed(&self) -> Signed {
        Signed::of(self.number, &self.members)
    }
    /// Who had to sign the newest list.
    fn signer(&self) -> SignKey {
        self.handovers.last().map_or(self.first_owner, |h| h.owner.sign)
    }
    /// All handovers, also when the newest list is one.
    fn steps(&self) -> Vec<Handover> {
        let mut all = self.handovers.clone();
        if let Signed { number, owner: Some(owner), others } = self.signed()
            && owner.sign != self.signer()
        {
            all.push(Handover { number, owner, others, signature: self.signature });
        }
        all
    }
    fn check(&self) -> Result<(), Bad> {
        let twice = self.members.iter().enumerate().any(|(i, m)| self.members[..i].iter().any(|o| o.key == m.key || o.sign == m.sign));
        if self.members.len() > MEMBERS || twice || self.steps().len() > HANDOVERS {
            return Err(Bad::List);
        }
        let party = self.party();
        let (mut by, mut last) = (self.first_owner, 0);
        for h in &self.handovers {
            if h.number <= last || h.owner.sign == by {
                return Err(Bad::List);
            }
            h.signed().check(&party, &by, &h.signature)?;
            (by, last) = (h.owner.sign, h.number);
        }
        if self.number <= last {
            return Err(Bad::List);
        }
        self.signed().check(&party, &by, &self.signature)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.first_owner.to_vec();
        out.push(self.handovers.len() as u8);
        for h in &self.handovers {
            out.extend(h.number.to_be_bytes());
            out.extend([h.owner.key, h.owner.sign, h.others].as_flattened());
            out.extend(h.signature);
        }
        out.extend(self.number.to_be_bytes());
        out.push(self.members.len() as u8);
        self.members.iter().for_each(|m| out.extend([m.key, m.sign].as_flattened()));
        out.extend(self.signature);
        out
    }
    pub fn read(r: &mut Reader) -> Result<Self, Bad> {
        let up_to = |r: &mut Reader, most: usize| r.u8().and_then(|n| if usize::from(n) > most { Err(Bad::List) } else { Ok(n) });
        let member = |r: &mut Reader| Ok(Member { key: r.array()?, sign: r.array()? });
        let first_owner = r.array()?;
        let handovers = (0..up_to(r, HANDOVERS)?).map(|_| Ok(Handover { number: r.u64()?, owner: member(r)?, others: r.array()?, signature: r.array()? })).collect::<Result<_, Bad>>()?;
        let number = r.u64()?;
        let members = (0..up_to(r, MEMBERS)?).map(|_| member(r)).collect::<Result<_, Bad>>()?;
        let lists = Self { first_owner, handovers, number, members, signature: r.array()? };
        lists.check().map(|()| lists)
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Bad> {
        let mut r = Reader(bytes);
        let lists = Self::read(&mut r)?;
        r.end().map(|()| lists)
    }
}
