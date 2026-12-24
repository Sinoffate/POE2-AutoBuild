//! Asks the router at home to let friends in to a party that this computer hosts. The rules are in `docs/PARTY-SECURITY.md`.
//!
//! It speaks UPnP, which many home routers understand: one search in the home network, then a few small web requests to the
//! router that answered. Everything blocks, so call it from a thread of its own.
//!
//! Any device in the home network can answer, so nothing that comes back is trusted: sizes and times are limited, and only an
//! address, a port or a [`Why`] ever leave this crate.
//!
//! Only the player's click on the Party page may lead here, and nothing in this crate runs by itself.
//!
//! This crate opens no files, starts no programs and looks up no names. A test looks for that in its code.

#![forbid(unsafe_code)]

mod http;
mod search;
mod service;
#[cfg(test)]
mod tests;

use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use search::Network;
use service::{Failed, Service};

/// How soon to call [`Door::renew`]. Two tries can fail before the router forgets the port.
pub const RENEW: Duration = Duration::from_secs(20 * 60);
/// How long the router keeps the port. So after a crash it is not open for longer.
const KEPT: u32 = 60 * 60;
/// How long opening or renewing takes at most.
const PATIENCE: Duration = Duration::from_secs(15);
/// The app may be closing, so this is shorter.
const CLOSING: Duration = Duration::from_secs(2);
/// How many outside ports are tried when others in the home network have them already.
const TRIES: u16 = 5;

/// Why friends cannot get in through the router. The later ones say more, and win when several devices answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// No router answered. UPnP may be off in its settings, or a VPN is in the way.
    NoRouter,
    /// Something answered, but not in a way that makes sense.
    Nonsense,
    /// The router names no address on the internet. It is not connected, or the provider shares one address and the router
    /// does not say so (miniupnpd, which many routers use, does this).
    Offline,
    /// Other devices have the port and the ones after it.
    Taken,
    /// The router does not allow it. Often a setting for this computer.
    Refused,
    /// The router only opens ports for good. That is refused, because the port would stay open after a crash.
    NoTimeLimit,
    /// The router has a private address itself: it is behind another router, or the provider shares one address.
    BehindRouter,
    /// The internet provider shares one address between many homes.
    SharedByProvider,
}

/// A port of the router that leads to this computer.
///
/// It has no `Debug`, so that nothing the router wrote gets into a message about a problem.
pub struct Door {
    network: Network,
    service: Service,
    /// This computer, as the router sees it.
    own: Ipv4Addr,
    port: u16,
    outside: SocketAddrV4,
    /// It was there before, so it is not ours to close. The player set it up in the router, for example.
    by_hand: bool,
}

/// Asks the router to lead friends to `port` on this computer. Takes 15 seconds at most.
pub fn open(port: u16) -> Result<Door, Why> {
    Network::home().ok_or(Why::NoRouter).and_then(|network| find(network, port, port, Instant::now() + PATIENCE))
}

impl Door {
    /// Where friends get in, says the router. Whether it works can only be seen from outside.
    pub fn address(&self) -> SocketAddrV4 {
        self.outside
    }

    /// Keeps the port open. Call it every [`RENEW`], and look at the address again, because it can change.
    /// After an error the old address may still work for a while, so try again a minute later.
    pub fn renew(&mut self) -> Result<(), Why> {
        let until = Instant::now() + PATIENCE;
        // With a new address of this computer, the port still leads to the old one, which another device can get.
        if self.service.outside(until).is_ok_and(|(_, own)| own != self.own) {
            self.shut(until);
        }
        let door = match enter(self.network, self.service.clone(), self.port, self.outside.port(), until) {
            Ok(door) => door,
            // A router that was restarted can answer somewhere else.
            Err(_) => find(self.network.again().ok_or(Why::NoRouter)?, self.port, self.outside.port(), until)?,
        };
        *self = door;
        Ok(())
    }

    /// Closes the port again, and says whether it is closed. Takes 2 seconds at most. What the player set up by hand stays.
    pub fn close(self) -> bool {
        self.shut(Instant::now() + CLOSING)
    }

    fn shut(&self, until: Instant) -> bool {
        if self.by_hand {
            return false;
        }
        // Someone else may have the port by now.
        match self.service.entry(self.outside.port(), until) {
            Ok(Some(entry)) if entry.leads_to(self.own, self.port) => self.service.remove(self.outside.port(), until).is_ok(),
            Ok(_) => true,
            Err(_) => false,
        }
    }
}

/// Goes through the routers that answer until one opens the port, `first` before others.
fn find(network: Network, port: u16, first: u16, until: Instant) -> Result<Door, Why> {
    if port < 1024 {
        return Err(Why::Refused);
    }
    let mut why = Why::NoRouter;
    for link in network.search(until).ok_or(Why::NoRouter)? {
        let services = match service::describe(&link, until) {
            Ok(services) => services,
            Err(_) => {
                why = why.max(Why::Nonsense);
                continue;
            }
        };
        for service in services {
            match enter(network, service, port, first, until) {
                Ok(door) => return Ok(door),
                Err(reason) => why = why.max(reason),
            }
        }
    }
    Err(why)
}

/// Opens the port at one router, if friends can reach that router at all.
fn enter(network: Network, service: Service, port: u16, first: u16, until: Instant) -> Result<Door, Why> {
    let (outside, own) = service.outside(until)?;
    reachable(outside)?;
    let door = |outside_port, by_hand| Door { network, service: service.clone(), own, port, outside: SocketAddrV4::new(outside, outside_port), by_hand };
    for number in (first..=u16::MAX).take(TRIES.into()) {
        match service.entry(number, until) {
            // What the player set up by hand has no time limit. With one it is from this app, which may have crashed since.
            Ok(Some(entry)) if entry.leads_to(own, port) && entry.stays => return Ok(door(number, true)),
            Ok(Some(entry)) if entry.leads_to(own, port) => {}
            Ok(Some(_)) => continue,
            // Not every router can say that nobody has the port. Then it says so when it is asked to open it.
            Ok(None) | Err(Failed::Code(_)) => {}
            Err(failed) => return Err(failed.into()),
        }
        match service.add(number, own, port, KEPT, until) {
            Err(Failed::TAKEN | Failed::TAKEN_OTHERWISE) => continue,
            added => added?,
        }
        // Some routers say yes and do something else.
        match service.entry(number, until) {
            Ok(Some(entry)) if !entry.leads_to(own, port) => continue,
            Ok(Some(entry)) if entry.stays => {
                door(number, false).shut(until);
                return Err(Why::NoTimeLimit);
            }
            _ => return Ok(door(number, false)),
        }
    }
    Err(Why::Taken)
}

/// Whether the router's own address is one that friends can reach.
fn reachable(outside: Ipv4Addr) -> Result<(), Why> {
    match outside.octets() {
        [0, ..] => Err(Why::Offline),
        // For providers that share an address, also with IPv6 in between.
        [100, 64..=127, ..] | [192, 0, 0, _] => Err(Why::SharedByProvider),
        _ if outside.is_private() || outside.is_link_local() => Err(Why::BehindRouter),
        // For tests, examples and groups.
        [127 | 224.., ..] | [198, 18 | 19, ..] => Err(Why::Nonsense),
        _ if outside.is_documentation() => Err(Why::Nonsense),
        _ => Ok(()),
    }
}
