//! Finds routers in the home network. One question goes to everyone there, and the routers answer.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use crate::http::Link;

/// Where devices listen for questions, by the UPnP standard.
const EVERYONE: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900);
/// Newer routers answer to these too. Some old ones answer only to the last two.
const KINDS: [&str; 3] = ["device:InternetGatewayDevice:1", "service:WANIPConnection:1", "service:WANPPPConnection:1"];
/// Windows lets answers in for about as long.
const LISTEN: Duration = Duration::from_secs(4);
/// The question is asked again after this time, because it can get lost.
const AGAIN: Duration = Duration::from_secs(1);
const LARGEST: usize = 2048;
/// How many different answers are looked at.
const MOST: usize = 8;
/// How many packets are still looked at when the time is over. So a flood does not keep the search going.
const LATE: usize = 32;

/// The network that is searched.
#[derive(Clone, Copy, Debug)]
pub struct Network {
    /// This computer's address in it.
    pub own: Ipv4Addr,
    pub everyone: SocketAddrV4,
    /// How long answers are waited for.
    pub listen: Duration,
    /// Whether a router can have this address.
    pub inside: fn(Ipv4Addr) -> bool,
}

impl Network {
    /// The network that leads to the internet. A computer can have others, for virtual machines for example.
    pub fn home() -> Option<Self> {
        let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        // This sends nothing. It only makes the system choose the way to an address on the internet, which nobody has.
        probe.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        let SocketAddr::V4(own) = probe.local_addr().ok()? else { return None };
        Some(Self { own: *own.ip(), everyone: EVERYONE, listen: LISTEN, inside: |ip| ip.is_private() || ip.is_link_local() })
    }

    /// The same after some time, when this computer may have another address.
    pub fn again(self) -> Option<Self> {
        if self.everyone == EVERYONE { Self::home() } else { Some(self) }
    }

    /// Asks, and gives each answer as it comes.
    pub fn search(self, until: Instant) -> Option<Answers> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).ok()?;
        socket.bind(&SocketAddrV4::new(self.own, 0).into()).ok()?;
        socket.set_multicast_if_v4(&self.own).ok()?;
        // The question stays in the home network.
        socket.set_multicast_ttl_v4(1).ok()?;
        let now = Instant::now();
        let mut answers = Answers { network: self, socket: socket.into(), ask_again: Some(now + AGAIN), until: until.min(now + self.listen), late: 0, seen: Vec::new() };
        answers.ask().then_some(answers)
    }
}

pub struct Answers {
    network: Network,
    socket: UdpSocket,
    ask_again: Option<Instant>,
    until: Instant,
    /// How many packets were taken after that.
    late: usize,
    seen: Vec<Link>,
}

impl Answers {
    fn ask(&mut self) -> bool {
        let sent = KINDS.map(|kind| {
            let question = format!("M-SEARCH * HTTP/1.1\r\nHOST: {EVERYONE}\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: urn:schemas-upnp-org:{kind}\r\n\r\n");
            self.socket.send_to(question.as_bytes(), self.network.everyone).is_ok()
        });
        sent.contains(&true)
    }
}

impl Iterator for Answers {
    type Item = Link;

    fn next(&mut self) -> Option<Link> {
        let mut buffer = [0; LARGEST + 1];
        while self.seen.len() < MOST {
            let now = Instant::now();
            if self.ask_again.is_some_and(|at| at <= now) {
                self.ask_again = None;
                self.ask();
            }
            // Looking at one answer can take longer than the search. What came in meanwhile still counts, up to a limit.
            if now >= self.until {
                self.late += 1;
                if self.late > LATE {
                    return None;
                }
            }
            let wait = self.ask_again.unwrap_or(self.until).min(self.until).saturating_duration_since(now).max(Duration::from_millis(1));
            self.socket.set_read_timeout(Some(wait)).ok()?;
            match self.socket.recv_from(&mut buffer) {
                Ok((length, SocketAddr::V4(from))) if length <= LARGEST && (self.network.inside)(*from.ip()) => {
                    // Whoever answers can only speak for itself, so that nobody aims the app at another device.
                    if let Some(link) = link(&buffer[..length]).filter(|link| link.address.ip() == from.ip() && !self.seen.contains(link)) {
                        self.seen.push(link.clone());
                        return Some(link);
                    }
                }
                Ok(_) => {}
                Err(_) if now >= self.until => return None,
                // Windows also reports here that nobody listens at an address, and that an answer was too long.
                Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => {}
            }
        }
        None
    }
}

/// Where the router describes itself, out of its answer.
pub fn link(answer: &[u8]) -> Option<Link> {
    let mut lines = std::str::from_utf8(answer).ok()?.lines();
    let mut first = lines.next()?.split_ascii_whitespace();
    if !first.next()?.starts_with("HTTP/1.") || first.next()? != "200" {
        return None;
    }
    let (_, value) = lines.filter_map(|line| line.split_once(':')).find(|(name, _)| name.trim().eq_ignore_ascii_case("location"))?;
    Link::parse(value.trim())
}
