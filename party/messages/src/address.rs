//! Where a server is, with its key: `party.example.org:7777/` and then the key in 64 hexadecimal digits.

use crate::{Bad, Key};
use std::fmt;
use std::str::FromStr;

/// What a host gives to those who may use the server. The key is what the app checks the server by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    host: String,
    port: u16,
    pub key: Key,
}

impl Address {
    /// The host is a name, an IPv4 address, or an IPv6 address without brackets. None for one that cannot be right, or for a
    /// port below 1024, where other kinds of services listen.
    pub fn new(host: &str, port: u16, key: Key) -> Option<Self> {
        let name = !host.is_empty() && host.len() <= 253 && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') && !host.starts_with(['-', '.']);
        let good = port >= 1024 && (name || host.parse::<std::net::Ipv6Addr>().is_ok());
        good.then(|| Self { host: host.to_ascii_lowercase(), port, key })
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn port(&self) -> u16 {
        self.port
    }
}
impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { host, port, key } = self;
        if host.contains(':') { write!(f, "[{host}]:{port}/{}", to_hex(key)) } else { write!(f, "{host}:{port}/{}", to_hex(key)) }
    }
}
impl FromStr for Address {
    type Err = Bad;
    fn from_str(s: &str) -> Result<Self, Bad> {
        let read = || {
            let (place, key) = s.trim().split_once('/')?;
            let (host, port) = place.rsplit_once(':')?;
            let inner = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
            if inner.is_some() != host.contains(':') || !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Address::new(inner.unwrap_or(host), port.parse().ok()?, from_hex(key)?)
        };
        read().ok_or(Bad::Content)
    }
}

/// How keys, also the start key, are shown to people.
pub fn to_hex(key: &[u8; 32]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn from_hex(text: &str) -> Option<[u8; 32]> {
    let digits: &[u8; 64] = text.as_bytes().try_into().ok()?;
    let digit = |d: u8| char::from(d).to_digit(16).map(|n| n as u8);
    let mut key = [0; 32];
    for (byte, pair) in key.iter_mut().zip(digits.chunks_exact(2)) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(key)
}
