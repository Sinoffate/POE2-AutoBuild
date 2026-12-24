//! The little of the web's protocol that routers need. No names, no encryption, no redirects, and a limit on everything.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, TcpStream};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

/// How long one request takes at most.
const PATIENCE: Duration = Duration::from_secs(4);
const LARGEST_HEAD: usize = 8 * 1024;
const LONGEST_PATH: usize = 512;

/// A page of a device, by its number and never by a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub address: SocketAddrV4,
    pub path: String,
}

impl Link {
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.get(..7).filter(|start| start.eq_ignore_ascii_case("http://")).map(|_| &text[7..])?;
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let address = host.parse().ok().or_else(|| host.parse().ok().map(|ip| SocketAddrV4::new(ip, 80)))?;
        (address.port() != 0).then_some(())?;
        Self { address, path: "/".into() }.with_path(if path.is_empty() { "/" } else { path })
    }

    /// Follows a link that stands on this page. One that leads to another device is refused.
    pub fn follow(&self, text: &str) -> Option<Self> {
        if text.contains("://") {
            Self::parse(text).filter(|link| link.address.ip() == self.address.ip())
        } else if text.starts_with('/') {
            self.with_path(text)
        } else {
            let folder = self.path.split(['?', '#']).next()?.rsplit_once('/')?.0;
            self.with_path(&format!("{folder}/{text}"))
        }
    }

    /// Only what can stand in a request, so that a path cannot add lines to it.
    fn with_path(&self, path: &str) -> Option<Self> {
        (path.len() <= LONGEST_PATH && path.bytes().all(|b| b.is_ascii_graphic())).then(|| Self { address: self.address, path: path.into() })
    }
}

pub struct Answer {
    pub status: u16,
    pub body: String,
    /// This computer's address, as the router sees it.
    pub own: Ipv4Addr,
}

/// Asks for a page.
pub fn get(link: &Link, largest: usize, until: Instant) -> Option<Answer> {
    ask(link, "GET", "", "", largest, until)
}

/// Sends `body` with these additional lines, each with its end.
pub fn post(link: &Link, lines: &str, body: &str, largest: usize, until: Instant) -> Option<Answer> {
    ask(link, "POST", &format!("Content-Length: {}\r\n{lines}", body.len()), body, largest, until)
}

fn ask(link: &Link, method: &str, lines: &str, body: &str, largest: usize, until: Instant) -> Option<Answer> {
    let until = until.min(Instant::now() + PATIENCE);
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).ok()?;
    // No other router passes this on, so it only reaches devices in the home network itself.
    socket.set_ttl_v4(1).ok()?;
    socket.connect_timeout(&link.address.into(), left(until)?).ok()?;
    let mut stream = TcpStream::from(socket);
    let IpAddr::V4(own) = stream.local_addr().ok()?.ip() else { return None };
    stream.set_write_timeout(Some(left(until)?)).ok()?;
    // In one piece, because some routers only read the first packet.
    stream.write_all(format!("{method} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n{lines}\r\n{body}", link.path, link.address).as_bytes()).ok()?;

    let mut reader = Reader { stream, until, held: Vec::new(), ended: false };
    let head = reader.head()?;
    let mut head = head.lines();
    let mut first = head.next()?.split_ascii_whitespace();
    let status = first.next().filter(|version| version.starts_with("HTTP/1.")).and(first.next())?.parse().ok()?;
    let headers: Vec<_> = head.filter_map(|line| line.split_once(':')).map(|(name, value)| (name.trim(), value.trim())).collect();
    let header = |wanted: &str| headers.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, value)| *value);
    let body = if header("transfer-encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked")) {
        reader.chunks(largest)?
    } else if let Some(length) = header("content-length") {
        reader.exactly(length.parse().ok().filter(|length| *length <= largest)?)?
    } else {
        reader.rest(largest)?
    };
    Some(Answer { status, body: String::from_utf8_lossy(&body).into_owned(), own })
}

fn left(until: Instant) -> Option<Duration> {
    until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())
}

struct Reader {
    stream: TcpStream,
    until: Instant,
    /// Read from the router, and not used yet.
    held: Vec<u8>,
    ended: bool,
}

impl Reader {
    /// Reads what has come, 4 KiB at most. The time counts for the whole answer, so sending it bit by bit does not help.
    fn more(&mut self) -> Option<()> {
        self.stream.set_read_timeout(Some(left(self.until)?)).ok()?;
        let mut buffer = [0; 4096];
        let length = self.stream.read(&mut buffer).ok()?;
        self.ended = length == 0;
        self.held.extend_from_slice(&buffer[..length]);
        Some(())
    }

    /// Up to the end mark, and without it.
    fn up_to(&mut self, mark: &[u8], largest: usize) -> Option<Vec<u8>> {
        loop {
            if let Some(at) = self.held.windows(mark.len()).position(|part| part == mark) {
                let part = self.exactly(at)?;
                self.held.drain(..mark.len());
                return (part.len() <= largest).then_some(part);
            }
            if self.ended || self.held.len() > largest {
                return None;
            }
            self.more()?;
        }
    }

    fn head(&mut self) -> Option<String> {
        String::from_utf8(self.up_to(b"\r\n\r\n", LARGEST_HEAD)?).ok()
    }

    fn exactly(&mut self, length: usize) -> Option<Vec<u8>> {
        while self.held.len() < length {
            if self.ended {
                return None;
            }
            self.more()?;
        }
        Some(self.held.drain(..length).collect())
    }

    fn rest(&mut self, largest: usize) -> Option<Vec<u8>> {
        while !self.ended {
            if self.held.len() > largest {
                return None;
            }
            self.more()?;
        }
        (self.held.len() <= largest).then(|| std::mem::take(&mut self.held))
    }

    fn chunks(&mut self, largest: usize) -> Option<Vec<u8>> {
        let mut body = Vec::new();
        loop {
            let line = self.up_to(b"\r\n", 64)?;
            let length = usize::from_str_radix(std::str::from_utf8(&line).ok()?.split(';').next()?.trim(), 16).ok()?;
            if length == 0 {
                return Some(body);
            }
            if length > largest - body.len() {
                return None;
            }
            body.append(&mut self.exactly(length)?);
            (self.exactly(2)? == b"\r\n").then_some(())?;
        }
    }
}
