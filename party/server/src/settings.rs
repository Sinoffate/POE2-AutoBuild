//! What the host can change, all with variables of the environment.

use std::net::{IpAddr, Ipv6Addr};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Settings {
    pub port: u16,
    pub data: PathBuf,
    /// Parties that have not ended.
    pub parties: usize,
    /// Connections that are not in a party yet.
    pub signing_in: usize,
    /// How many of those may come from one address. 0 turns all limits for one address off.
    pub per_address: usize,
    /// These are only here so that tests need not wait.
    pub sign_in_time: Duration,
    pub silence: Duration,
    pub save_every: Duration,
}
impl Default for Settings {
    fn default() -> Self {
        Self { port: 7777, data: "/data".into(), parties: 20, signing_in: 32, per_address: 4, sign_in_time: Duration::from_secs(10), silence: Duration::from_secs(100), save_every: Duration::from_secs(300) }
    }
}
impl Settings {
    /// Reads them with this function, which looks up a variable. The problem is for the host to read.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let number = |name: &str, usual: usize, least: usize, most: usize| match var(name) {
            None => Ok(usual),
            Some(v) => v.trim().parse().ok().filter(|n| (least..=most).contains(n)).ok_or(format!("{name} has to be a number from {least} to {most}.")),
        };
        let d = Self::default();
        Ok(Self {
            port: number("PARTY_PORT", d.port.into(), 1024, 65_535)? as u16,
            data: var("PARTY_DATA").map_or(d.data, PathBuf::from),
            parties: number("PARTY_LIMIT", d.parties, 1, 1000)?,
            signing_in: number("PARTY_SIGNING_IN", d.signing_in, 1, 1000)?,
            per_address: number("PARTY_PER_ADDRESS", d.per_address, 0, 1000)?,
            ..d
        })
    }
}

/// What counts as one address: a whole /64 network in IPv6, as one home has at least that much.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Net(IpAddr);
impl From<IpAddr> for Net {
    fn from(ip: IpAddr) -> Self {
        Net(match ip.to_canonical() {
            IpAddr::V6(v6) => {
                let [a, b, c, d, ..] = v6.segments();
                Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).into()
            }
            v4 => v4,
        })
    }
}
