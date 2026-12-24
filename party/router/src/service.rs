//! What a router can do, and asking it to do that. Only numbers and one fixed text are sent.

use std::net::Ipv4Addr;
use std::time::Instant;

use roxmltree::{Document, ParsingOptions};
use sha2::{Digest, Sha256};

use crate::Why;
use crate::http::{self, Link};

/// Stands next to the port in the router's settings, for the player. Any device can write it, so it proves nothing here.
const NAME: &str = "POE2-AutoBuild party";
const KINDS: [&str; 3] = ["urn:schemas-upnp-org:service:WANIPConnection:1", "urn:schemas-upnp-org:service:WANIPConnection:2", "urn:schemas-upnp-org:service:WANPPPConnection:1"];
const LARGEST_DESCRIPTION: usize = 128 * 1024;
const LARGEST_ANSWER: usize = 16 * 1024;
const MOST_NODES: u32 = 8192;
const LONGEST_ID: usize = 256;
/// A router has one or two.
const MOST_SERVICES: usize = 4;

/// The part of a router that opens ports.
#[derive(Clone, PartialEq)]
pub struct Service {
    kind: &'static str,
    link: Link,
}

#[derive(Debug, PartialEq)]
pub enum Failed {
    /// No answer, or one that makes no sense.
    Nonsense,
    /// The router says no, with a number from the standard.
    Code(u16),
}

impl Failed {
    const NOT_ALLOWED: Self = Self::Code(606);
    pub const NOBODY_HAS_IT: Self = Self::Code(714);
    pub const TAKEN: Self = Self::Code(718);
    /// By something other than UPnP.
    pub const TAKEN_OTHERWISE: Self = Self::Code(729);
    const NO_TIME_LIMIT: Self = Self::Code(725);
}

impl From<Failed> for Why {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Nonsense => Self::Nonsense,
            Failed::NO_TIME_LIMIT => Self::NoTimeLimit,
            Failed::Code(_) => Self::Refused,
        }
    }
}

/// Whom a port of the router belongs to.
#[derive(Debug)]
pub struct Entry {
    to: Option<Ipv4Addr>,
    port: Option<u16>,
    on: bool,
    /// It has no time limit.
    pub stays: bool,
}

impl Entry {
    pub fn leads_to(&self, own: Ipv4Addr, port: u16) -> bool {
        self.on && self.to == Some(own) && self.port == Some(port)
    }
}

/// A router, by its description of itself.
pub struct Router {
    /// A fingerprint of its own number, which stays the same when it restarts. It tells the player's router from one in another
    /// network, and nothing that the router wrote has to be kept for that.
    pub id: Option<String>,
    pub services: Vec<Service>,
}

/// Reads a router's description of itself.
pub fn describe(link: &Link, until: Instant) -> Option<Router> {
    let answer = http::get(link, LARGEST_DESCRIPTION, until).filter(|answer| answer.status == 200)?;
    router(link, &answer.body)
}

fn fingerprint(number: &str) -> String {
    Sha256::digest(number.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn router(link: &Link, description: &str) -> Option<Router> {
    let document = parse(description)?;
    let base = text(document.root(), "URLBase").and_then(|base| link.follow(base)).unwrap_or_else(|| link.clone());
    let services = document.descendants().filter(|node| node.tag_name().name() == "service").filter_map(|node| {
        let kind = text(node, "serviceType")?;
        Some(Service { kind: KINDS.into_iter().find(|known| *known == kind)?, link: base.follow(text(node, "controlURL")?)? })
    });
    let services: Vec<_> = services.take(MOST_SERVICES).collect();
    let id = text(document.root(), "UDN").filter(|id| !id.is_empty() && id.len() <= LONGEST_ID).map(fingerprint);
    (!services.is_empty()).then_some(Router { id, services })
}

impl Service {
    /// The router's address on the internet, and this computer's at home.
    pub fn outside(&self, until: Instant) -> Result<(Ipv4Addr, Ipv4Addr), Why> {
        let (answer, own) = self.ask("GetExternalIPAddress", &[], until).map_err(|failed| match failed {
            Failed::NOT_ALLOWED => Why::Refused,
            // A router with two ways out says this for the one that is not in use.
            Failed::Code(_) => Why::Offline,
            Failed::Nonsense => Why::Nonsense,
        })?;
        let address = answer.get("NewExternalIPAddress").unwrap_or_default();
        // Some leave it empty without a connection.
        if address.is_empty() { Err(Why::Offline) } else { address.parse().map(|ip| (ip, own)).map_err(|_| Why::Nonsense) }
    }

    /// Who has an outside port, or nobody.
    pub fn entry(&self, outside: u16, until: Instant) -> Result<Option<Entry>, Failed> {
        match self.ask("GetSpecificPortMappingEntry", &[("NewRemoteHost", ""), ("NewExternalPort", &outside.to_string()), ("NewProtocol", "TCP")], until) {
            Ok((answer, _)) => {
                let value = |name| answer.get(name).unwrap_or_default();
                Ok(Some(Entry {
                    to: value("NewInternalClient").parse().ok(),
                    port: value("NewInternalPort").parse().ok(),
                    on: !matches!(value("NewEnabled").as_str(), "0" | "false" | "no"),
                    stays: value("NewLeaseDuration").parse() == Ok(0u32),
                }))
            }
            Err(Failed::NOBODY_HAS_IT) => Ok(None),
            Err(failed) => Err(failed),
        }
    }

    /// Opens an outside port for some seconds.
    pub fn add(&self, outside: u16, own: Ipv4Addr, port: u16, seconds: u32, until: Instant) -> Result<(), Failed> {
        let values = [
            ("NewRemoteHost", ""),
            ("NewExternalPort", &outside.to_string()),
            ("NewProtocol", "TCP"),
            ("NewInternalPort", &port.to_string()),
            ("NewInternalClient", &own.to_string()),
            ("NewEnabled", "1"),
            ("NewPortMappingDescription", NAME),
            ("NewLeaseDuration", &seconds.to_string()),
        ];
        self.ask("AddPortMapping", &values, until).map(|_| ())
    }

    pub fn remove(&self, outside: u16, until: Instant) -> Result<(), Failed> {
        self.ask("DeletePortMapping", &[("NewRemoteHost", ""), ("NewExternalPort", &outside.to_string()), ("NewProtocol", "TCP")], until).map(|_| ())
    }

    fn ask(&self, action: &str, values: &[(&str, &str)], until: Instant) -> Result<(Values, Ipv4Addr), Failed> {
        let kind = self.kind;
        // Nothing here has to be escaped: these are numbers, addresses and our own texts.
        let values: String = values.iter().map(|(name, value)| format!("<{name}>{value}</{name}>")).collect();
        let body = format!(
            "<?xml version=\"1.0\"?>\r\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{kind}\">{values}</u:{action}></s:Body></s:Envelope>\r\n"
        );
        let lines = format!("Content-Type: text/xml; charset=\"utf-8\"\r\nSOAPAction: \"{kind}#{action}\"\r\n");
        let answer = http::post(&self.link, &lines, &body, LARGEST_ANSWER, until).ok_or(Failed::Nonsense)?;
        read(action, answer.status, &answer.body).map(|values| (values, answer.own))
    }
}

/// The values in an answer, by their names.
#[derive(Debug, Default)]
pub struct Values(Vec<(String, String)>);

impl Values {
    fn get(&self, name: &str) -> Option<String> {
        self.0.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone())
    }
}

pub fn read(action: &str, status: u16, body: &str) -> Result<Values, Failed> {
    let document = parse(body).ok_or(Failed::Nonsense)?;
    if let Some(code) = text(document.root(), "errorCode") {
        return Err(code.parse().map_or(Failed::Nonsense, Failed::Code));
    }
    let done = document.descendants().find(|node| node.tag_name().name().strip_suffix("Response") == Some(action)).filter(|_| status == 200).ok_or(Failed::Nonsense)?;
    Ok(Values(done.children().filter(|node| node.is_element()).map(|node| (node.tag_name().name().to_owned(), node.text().unwrap_or_default().trim().to_owned())).collect()))
}

/// Some routers put empty lines or zeros around it.
fn parse(text: &str) -> Option<Document<'_>> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{feff}');
    Document::parse_with_options(text, ParsingOptions { allow_dtd: false, nodes_limit: MOST_NODES, ..ParsingOptions::default() }).ok()
}

fn text<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.descendants().find(|child| child.tag_name().name() == name)?.text().map(str::trim)
}
