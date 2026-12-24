//! The party code: what a friend needs to ask to join.

use crate::keys::{Secret, Text};
use party_messages::{Address, FORMAT, Member, Party};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv6Addr};

/// In front of each code, so that people can see what it is.
const START: &str = "POE2PARTY-";
/// Longer than any code can be.
const MOST: usize = 1024;

/// Whoever has it can ask to join, so it has no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Code {
    pub address: Address,
    pub(crate) party: Party,
    pub(crate) owner: Member,
    pub(crate) secret: Secret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// It is something else than a party code.
    NoCode,
    /// It was not copied as a whole, or changed on the way.
    Damaged,
    /// It is from a newer version of the app.
    Newer,
}

impl Code {
    pub fn to_text(&self) -> String {
        let mut bytes = vec![FORMAT];
        for part in [&self.party, &self.owner.key, &self.owner.sign, &self.secret.0] {
            bytes.extend(part);
        }
        bytes.extend(self.address.to_string().as_bytes());
        bytes.extend(checksum(&bytes));
        format!("{START}{}", bytes.write())
    }
    pub fn read(text: &str) -> Result<Self, Wrong> {
        // A chat or a mail can break a long line.
        let text: String = text.chars().filter(|c| !c.is_whitespace()).take(MOST + 1).collect();
        let rest = text.strip_prefix(START).ok_or(Wrong::NoCode)?;
        let bytes = Vec::read(rest).filter(|_| text.len() <= MOST).ok_or(Wrong::Damaged)?;
        let (inner, sum) = bytes.split_last_chunk().ok_or(Wrong::Damaged)?;
        if *sum != checksum(inner) {
            return Err(Wrong::Damaged);
        }
        let read = || {
            let (keys, address) = inner.get(1..)?.split_at_checked(4 * 32)?;
            let part = |i: usize| <[u8; 32]>::try_from(&keys[i * 32..][..32]).ok();
            let address = std::str::from_utf8(address).ok()?.parse().ok()?;
            Some(Self { address, party: part(0)?, owner: Member { key: part(1)?, sign: part(2)? }, secret: Secret(part(3)?) })
        };
        match inner.first() {
            Some(&FORMAT) => read().ok_or(Wrong::Damaged),
            Some(n) if *n > FORMAT => Err(Wrong::Newer),
            _ => Err(Wrong::Damaged),
        }
    }
}

/// Against mistakes in copying, not against anyone.
fn checksum(bytes: &[u8]) -> [u8; 4] {
    *Sha256::digest(bytes).first_chunk().expect("a digest is longer")
}

/// What the server learns about a code: enough to know who has it, and no more.
pub(crate) fn ticket(secret: &Secret) -> [u8; 32] {
    Sha256::new().chain_update(b"POE2 AutoBuild party ticket").chain_update(secret.0).finalize().into()
}

/// Whether an address is inside the player's own network, which the page points out before it connects. A name that only leads
/// there is not seen, because looking it up would already ask someone.
pub fn is_own_network(address: &Address) -> bool {
    let host = address.host();
    let four = |ip: std::net::Ipv4Addr| {
        let [a, b, ..] = ip.octets();
        // The last one is for providers, and private networks such as Tailscale use it.
        ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || (a == 100 && (64..128).contains(&b))
    };
    let six = |ip: Ipv6Addr| ip.is_loopback() || ip.is_unspecified() || ip.is_unique_local() || ip.is_unicast_link_local();
    match host.parse() {
        Ok(IpAddr::V4(ip)) => four(ip),
        Ok(IpAddr::V6(ip)) => ip.to_ipv4_mapped().map_or_else(|| six(ip), four),
        // A name without a dot, and older ways to write a number, never belong to a server on the internet.
        Err(_) => !host.contains('.') || host.trim_end_matches('.').rsplit('.').next().is_some_and(|end| ["local", "localhost", "lan", "home", "internal"].contains(&end) || end.starts_with(|c: char| c.is_ascii_digit())),
    }
}
