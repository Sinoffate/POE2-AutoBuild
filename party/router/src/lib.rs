//! Asks the router at home to let friends in to a party that this computer hosts. The rules are in `docs/PARTY-SECURITY.md`.
//!
//! It speaks UPnP, which many home routers understand: one search in the home network, then a few small web requests to the
//! router that answered. Everything blocks, so call it from a thread of its own.
//!
//! Any device in the home network can answer, so nothing that comes back is trusted: sizes and times are limited, and only an
//! address, a port, a fingerprint of the router's number or a [`Why`] ever leave this crate.
//!
//! Only the player's click on the Party page may lead to [`open`], and only a switch that the player turned on to [`open_again`].
//! Nothing in this crate runs by itself.
//!
//! This crate opens no files, starts no programs and looks up no names. A test looks for that in its code.

#![forbid(unsafe_code)]

mod http;
mod search;
mod service;
#[cfg(test)]
mod tests;

use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant, SystemTime};

use http::Link;
use search::Network;
use service::{Failed, Service};

/// How soon to call [`Door::renew`]. Two tries can fail before the router forgets the port.
pub const RENEW: Duration = Duration::from_secs(20 * 60);
/// How long the router keeps the port. So after a crash it is not open for longer.
const KEPT: u32 = 60 * 60;
/// How long opening or renewing takes at most, and [`CLOSING`] more if something has to be undone.
const PATIENCE: Duration = Duration::from_secs(15);
/// How long removing a port takes at most. It has a time of its own, because the other one can be over. The app may be closing too.
const CLOSING: Duration = Duration::from_secs(2);
/// How soon to look again whether a slow router has opened the port after all.
const LOOK: Duration = Duration::from_millis(400);
/// How many outside ports are tried when others in the home network have them already.
const TRIES: u16 = 5;

/// Why friends cannot get in through the router. The later ones say more, and win when several devices answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// No router answered. UPnP may be off in its settings, or a VPN is in the way.
    NoRouter,
    /// Something answered, but not in a way that makes sense.
    Nonsense,
    /// Only for [`Door::renew`]: the player's router is not here, or cannot be told from another one. This computer may be in
    /// another network now. Ask the player before opening a port again.
    AnotherRouter,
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
    /// It did not work, and a port may still be open for good. The player should look in the router's settings.
    MayBeOpen,
}

/// A port of the router that leads to this computer.
///
/// It has no `Debug`, so that nothing the router wrote gets into a message about a problem.
pub struct Door {
    place: Place,
    service: Service,
    /// This computer, as the router sees it.
    own: Ipv4Addr,
    port: u16,
    outside: SocketAddrV4,
    /// It was there before, so it is not ours to close. The player set it up in the router, for example.
    by_hand: bool,
    /// When the router said yes, if it cannot say who has the port. By the clock, which goes on while the computer sleeps.
    unseen: Option<SystemTime>,
}

/// The router that the player's click was for.
#[derive(Clone)]
struct Place {
    network: Network,
    page: Link,
    id: Option<String>,
}

/// Asks the router to lead friends to `port` on this computer. Takes 17 seconds at most.
pub fn open(port: u16) -> Result<Door, Why> {
    Network::home().ok_or(Why::NoRouter).and_then(|network| find(network, None, port, port, Instant::now() + PATIENCE))
}

/// The same without a click, but only at the router with this fingerprint, which [`Door::router`] gave. It asks for the outside port
/// from before first, so that friends find the same address.
pub fn open_again(port: u16, outside: u16, router: &str) -> Result<Door, Why> {
    Network::home().ok_or(Why::NoRouter).and_then(|network| find(network, Some(router), port, outside, Instant::now() + PATIENCE))
}

impl Door {
    /// A fingerprint of the router, if it says who it is.
    pub fn router(&self) -> Option<&str> {
        self.place.id.as_deref()
    }

    /// Where friends get in, says the router. Whether it works can only be seen from outside.
    pub fn address(&self) -> SocketAddrV4 {
        self.outside
    }

    /// Keeps the port open. Call it every [`RENEW`], and look at the address again, because it can change.
    /// After an error the old address may still work for a while, so try again a minute later.
    pub fn renew(&mut self) -> Result<(), Why> {
        let until = Instant::now() + PATIENCE;
        // The click was for one router. In another network, one with the same address can answer.
        let id = self.place.id.clone().ok_or(Why::AnotherRouter)?;
        if let Some(router) = service::describe(&self.place.page, until).filter(|router| router.id.as_ref() == Some(&id)) {
            match self.renew_at(&router.services, until) {
                Err(why) if why != Why::MayBeOpen => {}
                done => return done,
            }
        }
        // A router that was restarted can answer somewhere else.
        let network = self.place.network.again().ok_or(Why::NoRouter)?;
        *self = find(network, Some(&id), self.port, self.outside.port(), until)?;
        Ok(())
    }

    fn renew_at(&mut self, services: &[Service], until: Instant) -> Result<(), Why> {
        let service = services.iter().find(|service| **service == self.service).ok_or(Why::Nonsense)?;
        // With a new address of this computer, the port still leads to the old one, which another device can get.
        if service.outside(until).is_ok_and(|(_, own)| own != self.own) {
            self.shut(Instant::now() + CLOSING);
        }
        *self = enter(&self.place, service, self.port, self.outside.port(), until)?;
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
        // The router opened it for us and would have kept it until now, so nobody else can have it, unless the router says so.
        if self.unseen.and_then(|at| at.elapsed().ok()).is_some_and(|past| past < Duration::from_secs(KEPT.into())) {
            // This computer may be in another network by now, where a router has the same address.
            let id = service::describe(&self.place.page, until).and_then(|router| router.id);
            if id.is_none() || id != self.place.id {
                return false;
            }
            return match self.service.entry(self.outside.port(), until) {
                Ok(Some(entry)) if !entry.leads_to(self.own, self.port) => true,
                Err(Failed::Nonsense) => false,
                _ => matches!(self.service.remove(self.outside.port(), until), Ok(()) | Err(Failed::NOBODY_HAS_IT)),
            };
        }
        remove(&self.service, self.outside.port(), self.own, self.port, until) != Removed::Unknown
    }
}

#[derive(PartialEq)]
enum Removed {
    Yes,
    /// It does not lead to this computer. Someone else may have the port by now.
    NotOurs,
    Unknown,
}

fn remove(service: &Service, outside: u16, own: Ipv4Addr, port: u16, until: Instant) -> Removed {
    match service.entry(outside, until) {
        Ok(Some(entry)) if entry.leads_to(own, port) => match service.remove(outside, until) {
            Ok(()) => Removed::Yes,
            Err(_) => Removed::Unknown,
        },
        Ok(_) => Removed::NotOurs,
        Err(_) => Removed::Unknown,
    }
}

/// Takes back what could not be finished, and passes on why.
fn undo(service: &Service, outside: u16, own: Ipv4Addr, port: u16, why: Why) -> Why {
    let until = Instant::now() + CLOSING;
    loop {
        match remove(service, outside, own, port, until) {
            Removed::Yes => return why,
            Removed::Unknown => return Why::MayBeOpen,
            // A slow router can still be about to open it.
            Removed::NotOurs if Instant::now() + LOOK * 2 >= until => return why,
            Removed::NotOurs => std::thread::sleep(LOOK),
        }
    }
}

/// Goes through the routers that answer until one opens the port, `first` before others. With `id`, only that router counts.
fn find(network: Network, id: Option<&str>, port: u16, first: u16, until: Instant) -> Result<Door, Why> {
    if port < 1024 {
        return Err(Why::Refused);
    }
    let mut why = Why::NoRouter;
    for page in network.search(until).ok_or(Why::NoRouter)? {
        let Some(router) = service::describe(&page, until) else {
            why = why.max(Why::Nonsense);
            continue;
        };
        if id.is_some() && router.id.as_deref() != id {
            why = why.max(Why::AnotherRouter);
            continue;
        }
        let place = Place { network, page, id: router.id };
        for service in &router.services {
            match enter(&place, service, port, first, until) {
                Err(reason) if reason != Why::MayBeOpen => why = why.max(reason),
                done => return done,
            }
        }
    }
    Err(why)
}

/// Opens the port at one router, if friends can reach that router at all.
fn enter(place: &Place, service: &Service, port: u16, first: u16, until: Instant) -> Result<Door, Why> {
    let (outside, own) = service.outside(until)?;
    reachable(outside)?;
    let door = |outside_port, by_hand, unseen| Door { place: place.clone(), service: service.clone(), own, port, outside: SocketAddrV4::new(outside, outside_port), by_hand, unseen };
    for number in (first..=u16::MAX).take(TRIES.into()) {
        match service.entry(number, until) {
            // What the player set up by hand has no time limit. With one it is from this app, which may have crashed since.
            Ok(Some(entry)) if entry.leads_to(own, port) && entry.stays => return Ok(door(number, true, None)),
            Ok(Some(entry)) if entry.leads_to(own, port) => {}
            Ok(Some(_)) => continue,
            // Not every router can say that nobody has the port. Then it says so when it is asked to open it.
            Ok(None) | Err(Failed::Code(_)) => {}
            Err(failed) => return Err(failed.into()),
        }
        match service.add(number, own, port, KEPT, until) {
            Ok(()) => {}
            Err(Failed::TAKEN | Failed::TAKEN_OTHERWISE) => continue,
            // The answer was lost, and the port may be open.
            Err(Failed::Nonsense) => return Err(undo(service, number, own, port, Why::Nonsense)),
            Err(refused) => return Err(refused.into()),
        }
        // Some routers say yes and do something else.
        match service.entry(number, until) {
            Ok(Some(entry)) if !entry.leads_to(own, port) => continue,
            Ok(Some(entry)) if entry.stays => return Err(undo(service, number, own, port, Why::NoTimeLimit)),
            Err(Failed::Nonsense) => return Err(undo(service, number, own, port, Why::Nonsense)),
            Ok(Some(_)) => return Ok(door(number, false, None)),
            Ok(None) | Err(Failed::Code(_)) => return Ok(door(number, false, Some(SystemTime::now()))),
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
