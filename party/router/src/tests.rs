//! With a made-up router on this computer, which can also be broken or dishonest.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::http::{self, Link};
use crate::search::{self, Network};
use crate::service;
use crate::{Door, PATIENCE, Why, find, reachable};

const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;
const OUTSIDE: Ipv4Addr = Ipv4Addr::new(93, 184, 216, 34);
const PORT: u16 = 7777;

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    to: Ipv4Addr,
    port: u16,
    seconds: u32,
}

struct State {
    outside: String,
    /// Its line in the description, which can be missing.
    id: String,
    entries: HashMap<u16, Entry>,
    /// Every action that was asked for, with the outside port.
    asked: Vec<(String, u16)>,
    /// Answers an action with this number instead.
    refuses: HashMap<&'static str, u16>,
    /// Does what these actions say, and gives no answer.
    silent: Vec<&'static str>,
    /// Gives no answer to a wish to open a port, and opens it only after this time.
    late: Option<Duration>,
    /// Keeps every entry for good, whatever was asked.
    ignores_time: bool,
    chunked: bool,
    /// What the link in the answer to a search is, when it is not the right one.
    link: Option<String>,
    /// The whole answer to every web request, when it is not the right one.
    raw: Option<Vec<u8>>,
    /// Sends a byte at a time.
    slow: bool,
}

struct Router {
    state: Arc<Mutex<State>>,
    network: Network,
}

impl Router {
    fn new() -> Self {
        let web = TcpListener::bind((HERE, 0)).unwrap();
        let questions = UdpSocket::bind((HERE, 0)).unwrap();
        let std::net::SocketAddr::V4(everyone) = questions.local_addr().unwrap() else { unreachable!() };
        let own = web.local_addr().unwrap();
        let state = State {
            outside: OUTSIDE.to_string(),
            id: "<UDN>uuid:home</UDN>".into(),
            silent: Vec::new(),
            late: None,
            entries: HashMap::new(),
            asked: Vec::new(),
            refuses: HashMap::new(),
            ignores_time: false,
            chunked: false,
            link: None,
            raw: None,
            slow: false,
        };
        let state = Arc::new(Mutex::new(state));
        let answering = state.clone();
        thread::spawn(move || {
            let mut buffer = [0; 2048];
            while let Ok((length, from)) = questions.recv_from(&mut buffer) {
                assert!(buffer[..length].starts_with(b"M-SEARCH * HTTP/1.1\r\n"));
                let link = answering.lock().unwrap().link.clone().unwrap_or(format!("http://{own}/desc/root.xml"));
                questions.send_to(format!("HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\nLocation: {link}\r\n\r\n").as_bytes(), from).unwrap();
            }
        });
        let serving = state.clone();
        thread::spawn(move || {
            for stream in web.incoming() {
                let state = serving.clone();
                thread::spawn(move || serve(stream.unwrap(), &state));
            }
        });
        Self { state, network: Network { own: HERE, everyone, listen: Duration::from_millis(500), inside: |ip| ip.is_loopback() } }
    }

    fn with(change: impl FnOnce(&mut State)) -> Self {
        let router = Self::new();
        change(&mut router.state());
        router
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn open(&self) -> Result<Door, Why> {
        find(self.network, None, PORT, PORT, Instant::now() + PATIENCE)
    }

    fn why(&self) -> Option<Why> {
        self.open().err()
    }

    fn times(&self, action: &str) -> usize {
        self.state().asked.iter().filter(|(asked, _)| asked == action).count()
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) {
    let mut request = Vec::new();
    let mut buffer = [0; 4096];
    let text = loop {
        let Ok(length @ 1..) = stream.read(&mut buffer) else { return };
        request.extend_from_slice(&buffer[..length]);
        let text = String::from_utf8(request.clone()).unwrap();
        let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
        let length = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map_or(0, |l| l.parse().unwrap());
        if body.len() >= length {
            break text;
        }
    };
    let (raw, slow, chunked) = {
        let state = state.lock().unwrap();
        (state.raw.clone(), state.slow, state.chunked)
    };
    let late = state.lock().unwrap().late.filter(|_| text.contains("#AddPortMapping"));
    if let Some(late) = late {
        drop(stream);
        thread::sleep(late);
        answer(&text, &mut state.lock().unwrap());
        return;
    }
    let silent = state.lock().unwrap().silent.iter().any(|action| text.contains(&format!("#{action}\"")));
    let answer = raw.unwrap_or_else(|| {
        let (status, body) = answer(&text, &mut state.lock().unwrap());
        if silent {
            return Vec::new();
        }
        if chunked {
            let chunks: String = body.as_bytes().chunks(100).map(|part| format!("{:x};note\r\n{}\r\n", part.len(), std::str::from_utf8(part).unwrap())).collect();
            format!("HTTP/1.1 {status} X\r\ntransfer-encoding: Chunked\r\n\r\n{chunks}0\r\n\r\n").into_bytes()
        } else {
            format!("HTTP/1.1 {status} X\r\nCONTENT-LENGTH: {}\r\n\r\n{body}", body.len()).into_bytes()
        }
    });
    for part in answer.chunks(if slow { 1 } else { usize::MAX }) {
        if stream.write_all(part).is_err() {
            return;
        }
        if slow {
            thread::sleep(Duration::from_millis(100));
        }
    }
    // The connection stays open for a while, as with some routers.
    thread::sleep(Duration::from_millis(if text.starts_with("POST") { 300 } else { 0 }));
}

const DESCRIPTION: &str = r#"<?xml version="1.0"?>
<root xmlns="urn:schemas-upnp-org:device-1-0"><device><deviceType>urn:schemas-upnp-org:device:InternetGatewayDevice:1</deviceType><ID/>
<serviceList><service><serviceType>urn:schemas-upnp-org:service:Layer3Forwarding:1</serviceType><controlURL>/other</controlURL></service></serviceList>
<deviceList><device><deviceList><device><serviceList><service>
<serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>CONTROL</controlURL><SCPDURL>/x.xml</SCPDURL>
</service></serviceList></device></deviceList></device></deviceList></device></root>
"#;

fn answer(request: &str, state: &mut State) -> (u16, String) {
    if request.starts_with("GET /desc/root.xml HTTP/1.1\r\n") {
        return (200, DESCRIPTION.replace("CONTROL", "control?wan=1").replace("<ID/>", &state.id) + "\0\r\n");
    }
    assert!(request.starts_with("POST /desc/control?wan=1 HTTP/1.1\r\n"), "{request}");
    let action = request.split("SOAPAction: \"urn:schemas-upnp-org:service:WANIPConnection:1#").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let document = roxmltree::Document::parse(request.split_once("\r\n\r\n").unwrap().1.trim()).unwrap();
    let value = |name: &str| document.descendants().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).unwrap_or_default().to_owned();
    let outside = value("NewExternalPort").parse().unwrap_or(0);
    state.asked.push((action.clone(), outside));
    let fault = |code: u16| {
        (
            500,
            format!(
                "<s:Envelope xmlns:s=\"x\"><s:Body><s:Fault><detail><UPnPError xmlns=\"y\"><errorCode>{code}</errorCode><errorDescription>&lt;b&gt;No&lt;/b&gt;</errorDescription></UPnPError></detail></s:Fault></s:Body></s:Envelope>"
            ),
        )
    };
    if let Some(code) = state.refuses.get(action.as_str()) {
        return fault(*code);
    }
    let values = match action.as_str() {
        "GetExternalIPAddress" => format!("<NewExternalIPAddress>{}</NewExternalIPAddress>", state.outside),
        "GetSpecificPortMappingEntry" => match state.entries.get(&outside) {
            Some(Entry { to, port, seconds }) => format!(
                "<NewInternalPort>{port}</NewInternalPort><NewInternalClient>{to}</NewInternalClient><NewEnabled>1</NewEnabled><NewPortMappingDescription></NewPortMappingDescription><NewLeaseDuration>{seconds}</NewLeaseDuration>"
            ),
            None => return fault(714),
        },
        "AddPortMapping" => {
            assert_eq!((value("NewProtocol").as_str(), value("NewEnabled").as_str(), value("NewRemoteHost").as_str()), ("TCP", "1", ""));
            let seconds = if state.ignores_time { 0 } else { value("NewLeaseDuration").parse().unwrap() };
            let entry = Entry { to: value("NewInternalClient").parse().unwrap(), port: value("NewInternalPort").parse().unwrap(), seconds };
            state.entries.insert(outside, entry);
            String::new()
        }
        "DeletePortMapping" => {
            state.entries.remove(&outside);
            String::new()
        }
        _ => panic!("{action}"),
    };
    (200, format!("<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"x\"><s:Body><u:{action}Response xmlns:u=\"z\">{values}</u:{action}Response></s:Body></s:Envelope>"))
}

fn ours() -> Entry {
    Entry { to: HERE, port: PORT, seconds: 3600 }
}

fn others() -> Entry {
    Entry { to: Ipv4Addr::new(192, 168, 1, 9), port: PORT, seconds: 0 }
}

#[test]
fn a_port_opens_is_renewed_and_closes() {
    for chunked in [false, true] {
        let router = Router::with(|state| state.chunked = chunked);
        let mut door = router.open().ok().unwrap();
        assert_eq!(door.address(), SocketAddrV4::new(OUTSIDE, PORT));
        assert_eq!(router.state().entries, HashMap::from([(PORT, ours())]));

        router.state().entries.get_mut(&PORT).unwrap().seconds = 20;
        assert_eq!(door.renew(), Ok(()));
        assert_eq!(router.state().entries[&PORT], ours());

        // The router got a new address and forgot everything.
        router.state().outside = "93.184.216.35".into();
        router.state().entries.clear();
        assert_eq!(door.renew(), Ok(()));
        assert_eq!(door.address().to_string(), "93.184.216.35:7777");
        assert_eq!(router.state().entries[&PORT], ours());

        assert!(door.close());
        assert_eq!(router.state().entries, HashMap::new());
    }
}

#[test]
fn a_port_of_someone_else_is_never_replaced_or_closed() {
    let router = Router::with(|state| {
        state.entries.insert(PORT, others());
        // The same computer, but another program.
        state.entries.insert(PORT + 1, Entry { to: HERE, port: 80, seconds: 0 });
    });
    let door = router.open().ok().unwrap();
    assert_eq!(door.address().port(), PORT + 2);
    assert_eq!(router.state().entries[&(PORT + 2)], ours());
    // Another device got the port in the meantime.
    router.state().entries.insert(PORT + 2, others());
    assert!(door.close());
    assert_eq!(router.times("DeletePortMapping"), 0);

    for port in PORT..PORT + 5 {
        router.state().entries.insert(port, others());
    }
    let added = router.times("AddPortMapping");
    assert_eq!(router.why(), Some(Why::Taken));
    assert_eq!(router.times("AddPortMapping"), added);
}

#[test]
fn a_port_that_was_opened_by_hand_is_used_and_stays() {
    let router = Router::with(|state| {
        state.entries.insert(PORT, Entry { seconds: 0, ..ours() });
    });
    let mut door = router.open().ok().unwrap();
    assert_eq!(door.address().port(), PORT);
    assert_eq!(door.renew(), Ok(()));
    assert!(!door.close());
    assert_eq!((router.times("AddPortMapping"), router.times("DeletePortMapping")), (0, 0));
}

#[test]
fn a_port_from_before_a_crash_is_taken_over() {
    let router = Router::with(|state| {
        state.entries.insert(PORT, Entry { seconds: 100, ..ours() });
    });
    let door = router.open().ok().unwrap();
    assert_eq!(router.state().entries, HashMap::from([(PORT, ours())]));
    assert!(door.close());
    assert!(router.state().entries.is_empty());
}

#[test]
fn a_router_without_a_time_limit_is_refused_and_keeps_nothing() {
    let router = Router::with(|state| state.ignores_time = true);
    assert_eq!(router.why(), Some(Why::NoTimeLimit));
    assert!(router.state().entries.is_empty());

    let router = Router::with(|state| {
        state.refuses.insert("AddPortMapping", 725);
    });
    assert_eq!(router.why(), Some(Why::NoTimeLimit));
    assert_eq!(router.times("AddPortMapping"), 1);
}

#[test]
fn after_a_new_address_of_this_computer_the_old_entry_goes_first() {
    let router = Router::new();
    let mut door = router.open().ok().unwrap();
    let old = Ipv4Addr::new(127, 0, 0, 9);
    door.own = old;
    router.state().entries.insert(PORT, Entry { to: old, ..ours() });
    assert_eq!(door.renew(), Ok(()));
    assert_eq!(router.times("DeletePortMapping"), 1);
    assert_eq!(router.state().entries, HashMap::from([(PORT, ours())]));
}

#[test]
fn the_router_says_no() {
    for (action, code, why) in [
        ("AddPortMapping", 606, Why::Refused),
        ("AddPortMapping", 501, Why::Refused),
        ("AddPortMapping", 718, Why::Taken),
        ("AddPortMapping", 729, Why::Taken),
        ("GetExternalIPAddress", 606, Why::Refused),
        ("GetExternalIPAddress", 501, Why::Offline),
    ] {
        assert_eq!(
            Router::with(|state| {
                state.refuses.insert(action, code);
            })
            .why(),
            Some(why),
            "{action} {code}"
        );
    }
    // Some cannot say who has a port.
    let router = Router::with(|state| {
        state.refuses.insert("GetSpecificPortMappingEntry", 401);
    });
    assert_eq!(router.open().ok().unwrap().address().port(), PORT);
}

#[test]
fn nothing_opens_when_friends_cannot_reach_the_router() {
    for (outside, why) in [("192.168.0.2", Why::BehindRouter), ("100.64.1.2", Why::SharedByProvider), ("", Why::Offline), ("0.0.0.0", Why::Offline), ("hello", Why::Nonsense), ("::1", Why::Nonsense)] {
        let router = Router::with(|state| state.outside = outside.into());
        assert_eq!(router.why(), Some(why), "{outside}");
        assert_eq!(router.times("AddPortMapping"), 0);
    }
    let kinds = [
        ("10.1.2.3", Why::BehindRouter),
        ("172.31.0.1", Why::BehindRouter),
        ("169.254.1.1", Why::BehindRouter),
        ("100.127.255.255", Why::SharedByProvider),
        ("192.0.0.4", Why::SharedByProvider),
        ("0.1.2.3", Why::Offline),
        ("127.0.0.1", Why::Nonsense),
        ("224.0.0.1", Why::Nonsense),
        ("240.0.0.1", Why::Nonsense),
        ("255.255.255.255", Why::Nonsense),
        ("198.19.0.1", Why::Nonsense),
        ("203.0.113.5", Why::Nonsense),
    ];
    for (outside, why) in kinds {
        assert_eq!(reachable(outside.parse().unwrap()), Err(why), "{outside}");
    }
    for outside in ["100.63.0.1", "100.128.0.1", "172.32.0.1", "192.0.1.1", "93.184.216.34"] {
        assert_eq!(reachable(outside.parse().unwrap()), Ok(()), "{outside}");
    }
}

#[test]
fn a_dishonest_answer_leads_nowhere_else() {
    let other = TcpListener::bind((HERE, 0)).unwrap();
    other.set_nonblocking(true).unwrap();
    let port = other.local_addr().unwrap().port();
    // The link in the answer belongs to another device, or is not a number.
    for link in [format!("http://127.0.0.2:{port}/"), format!("http://localhost:{port}/"), format!("https://127.0.0.1:{port}/"), format!("http://me@127.0.0.1:{port}/")] {
        assert_eq!(Router::with(|state| state.link = Some(link.clone())).why(), Some(Why::NoRouter), "{link}");
    }
    // The page sends the app on.
    let router = Router::with(|state| state.raw = Some(format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/\r\nContent-Length: 0\r\n\r\n").into_bytes()));
    assert_eq!(router.why(), Some(Why::Nonsense));
    assert_eq!(other.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
}

#[test]
fn a_router_that_is_not_there_or_far_too_slow_takes_no_longer_than_promised() {
    let nobody = UdpSocket::bind((HERE, 0)).unwrap();
    let std::net::SocketAddr::V4(everyone) = nobody.local_addr().unwrap() else { unreachable!() };
    let network = Network { own: HERE, everyone, listen: Duration::from_millis(500), inside: |ip| ip.is_loopback() };
    let start = Instant::now();
    assert_eq!(find(network, None, PORT, PORT, start + PATIENCE).err(), Some(Why::NoRouter));
    assert!(start.elapsed() < Duration::from_secs(2));

    let router = Router::new();
    let door = router.open().ok().unwrap();
    router.state().slow = true;
    let start = Instant::now();
    assert!(!door.close());
    assert!(start.elapsed() < Duration::from_secs(3));
    let start = Instant::now();
    assert_eq!(router.why(), Some(Why::Nonsense));
    assert!(start.elapsed() < Duration::from_secs(7));
}

#[test]
fn a_flood_does_not_keep_the_search_going() {
    let everyone = UdpSocket::bind((HERE, 0)).unwrap();
    let std::net::SocketAddr::V4(address) = everyone.local_addr().unwrap() else { unreachable!() };
    let done = Arc::new(Mutex::new(false));
    let stop = done.clone();
    let flood = thread::spawn(move || {
        let (_, app) = everyone.recv_from(&mut [0; 2048]).unwrap();
        let start = Instant::now();
        while !*stop.lock().unwrap() && start.elapsed() < Duration::from_secs(10) {
            for _ in 0..50 {
                let _ = everyone.send_to(b"junk", app);
            }
        }
    });
    let network = Network { own: HERE, everyone: address, listen: Duration::from_millis(500), inside: |ip| ip.is_loopback() };
    let start = Instant::now();
    assert_eq!(find(network, None, PORT, PORT, start + PATIENCE).err(), Some(Why::NoRouter));
    let took = start.elapsed();
    *done.lock().unwrap() = true;
    flood.join().unwrap();
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[test]
fn a_port_is_closed_again_when_the_answer_was_lost() {
    for ignores_time in [false, true] {
        let router = Router::with(|state| {
            state.ignores_time = ignores_time;
            state.silent.push("AddPortMapping");
        });
        assert_eq!(router.why(), Some(Why::Nonsense));
        assert!(router.state().entries.is_empty());
    }
    // It opens the port when the app has already looked.
    let router = Router::with(|state| state.late = Some(Duration::from_millis(600)));
    assert_eq!(router.why(), Some(Why::Nonsense));
    thread::sleep(Duration::from_millis(700));
    assert_eq!((router.times("AddPortMapping"), router.times("DeletePortMapping")), (1, 1));
    assert!(router.state().entries.is_empty());
}

#[test]
fn a_port_that_may_still_be_open_is_said() {
    let refuses = Router::with(|state| {
        state.ignores_time = true;
        state.refuses.insert("DeletePortMapping", 606);
    });
    assert_eq!(refuses.why(), Some(Why::MayBeOpen));
    let silent = Router::with(|state| state.silent = vec!["AddPortMapping", "DeletePortMapping"]);
    assert_eq!(silent.why(), Some(Why::MayBeOpen));
}

#[test]
fn renewing_only_asks_the_router_of_the_click() {
    // Another network, where the router has the same address.
    let router = Router::new();
    let mut door = router.open().ok().unwrap();
    router.state().entries.clear();
    router.state().asked.clear();
    for id in ["<UDN>uuid:cafe</UDN>", "<UDN></UDN>", ""] {
        router.state().id = id.into();
        assert_eq!(door.renew(), Err(Why::AnotherRouter), "{id}");
    }
    assert!(router.state().asked.is_empty());

    // The same router, which answers somewhere else after a restart.
    let moved = Router::new();
    door.place.network = moved.network;
    assert_eq!(door.renew(), Ok(()));
    assert_eq!(moved.state().entries, HashMap::from([(PORT, ours())]));
    assert!(router.state().asked.is_empty());

    // One without a number cannot be told from others.
    let router = Router::with(|state| state.id.clear());
    let mut door = router.open().ok().unwrap();
    assert_eq!(door.renew(), Err(Why::AnotherRouter));
    assert!(door.close());
}

#[test]
fn without_a_click_only_the_same_router_is_asked() {
    let router = Router::new();
    let door = router.open().ok().unwrap();
    let id = door.router().unwrap().to_owned();
    assert!(id.len() == 64 && !id.contains("home"), "nothing that the router wrote is kept");
    assert!(door.close());
    let again = |router: &Router, id: &str| find(router.network, Some(id), PORT, PORT + 2, Instant::now() + PATIENCE);
    let door = again(&router, &id).ok().unwrap();
    assert_eq!((door.address().port(), door.router()), (PORT + 2, Some(id.as_str())), "friends find the same address");
    assert!(door.close());

    router.state().asked.clear();
    for other in ["<UDN>uuid:cafe</UDN>", "<UDN></UDN>", ""] {
        router.state().id = other.into();
        assert_eq!(again(&router, &id).err(), Some(Why::AnotherRouter), "{other}");
    }
    assert!(router.state().asked.is_empty() && router.open().ok().unwrap().router().is_none());
}

#[test]
fn ports_of_the_system_are_never_opened() {
    let router = Router::new();
    assert_eq!(find(router.network, None, 1023, 1023, Instant::now() + PATIENCE).err(), Some(Why::Refused));
    assert!(router.state().asked.is_empty());
}

#[test]
fn an_answer_that_is_too_long_or_broken_is_refused() {
    let get = |raw: Vec<u8>| {
        let web = TcpListener::bind((HERE, 0)).unwrap();
        let link = Link::parse(&format!("http://{}/", web.local_addr().unwrap())).unwrap();
        thread::spawn(move || {
            let (mut stream, _) = web.accept().unwrap();
            let _ = stream.read(&mut [0; 1024]);
            let _ = stream.write_all(&raw);
        });
        http::get(&link, 1000, Instant::now() + Duration::from_secs(5)).map(|answer| answer.body.len())
    };
    let page = |head: &str, body: usize| format!("HTTP/1.1 200 OK\r\n{head}\r\n{}", "a".repeat(body)).into_bytes();
    assert_eq!(get(page("", 1000)), Some(1000));
    assert_eq!(get(page("", 1001)), None);
    assert_eq!(get(page("Content-Length: 1000\r\n", 1000)), Some(1000));
    assert_eq!(get(page("Content-Length: 1001\r\n", 1001)), None);
    assert_eq!(get(page("Content-Length: 1000\r\n", 999)), None);
    assert_eq!(get(page("Content-Length: -1\r\n", 5)), None);
    assert_eq!(get(page(&format!("X: {}\r\n", "a".repeat(9000)), 1)), None);
    for chunks in ["3e9\r\n", "ffffffffffffffff\r\n", "-1\r\n", "zz\r\n", "2\r\naaXX0\r\n\r\n", "2\r\na"] {
        assert_eq!(get(format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{chunks}").into_bytes()), None, "{chunks:?}");
    }
    for start in ["", "HTTP/1.1\r\n\r\n", "HELLO 200\r\n\r\n", "HTTP/1.1 abc\r\n\r\n", "\r\n\r\n"] {
        assert_eq!(get(start.into()), None, "{start:?}");
    }
}

#[test]
fn links_stay_on_the_device() {
    let page = Link::parse("HTTP://192.168.1.1:5000/a/b.xml?x=/1").unwrap();
    assert_eq!((page.address.to_string().as_str(), page.path.as_str()), ("192.168.1.1:5000", "/a/b.xml?x=/1"));
    assert_eq!(Link::parse("http://192.168.1.1").unwrap(), Link { address: "192.168.1.1:80".parse().unwrap(), path: "/".into() });
    let follow = |to: &str| page.follow(to).map(|link| format!("{}{}", link.address, link.path));
    assert_eq!(follow("/c").as_deref(), Some("192.168.1.1:5000/c"));
    assert_eq!(follow("c").as_deref(), Some("192.168.1.1:5000/a/c"));
    assert_eq!(follow("http://192.168.1.1:49000/c").as_deref(), Some("192.168.1.1:49000/c"));
    for wrong in ["http://192.168.1.2/c", "https://192.168.1.1/c", "file:///c", "/a b", "/a\r\nX: y", "/ä", &format!("/{}", "a".repeat(600))] {
        assert_eq!(follow(wrong), None, "{wrong}");
    }
    for wrong in ["", "http://", "http://192.168.1.1:0/", "http://192.168.1.1:99999/", "http://router.home/", "http://[::1]/", "http://3232235777/", "ftp://192.168.1.1/", "httpü//192"] {
        assert_eq!(Link::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn answers_to_a_search_are_read_carefully() {
    let link = |text: &str| search::link(text.as_bytes()).map(|link| link.path);
    assert_eq!(link("HTTP/1.1 200 OK\r\nST: x\r\nLOCATION:http://192.168.1.1:80/a\r\n\r\n").as_deref(), Some("/a"));
    assert_eq!(link("HTTP/1.0 200\nlocation : http://192.168.1.1/b\n").as_deref(), Some("/b"));
    for wrong in ["", "\r\n", "HTTP/1.1", "HTTP/1.1 404 No\r\nLocation: http://192.168.1.1/\r\n", "NOTIFY * HTTP/1.1\r\nLocation: http://192.168.1.1/\r\n", "HTTP/1.1 200 OK\r\n\r\n"] {
        assert_eq!(link(wrong), None, "{wrong:?}");
    }
    assert_eq!(search::link(&[0xff; 40]), None);
}

#[test]
fn descriptions_and_answers_that_are_made_to_break_are_refused() {
    let page = Link::parse("http://192.168.1.1/desc/root.xml").unwrap();
    let services = |text: &str| service::router(&page, text).map(|found| found.services.len());
    assert_eq!(services(&DESCRIPTION.replace("CONTROL", "/c")), Some(1));
    assert_eq!(services(&DESCRIPTION.replace("CONTROL", "http://192.168.1.2/c")), None);
    assert_eq!(services(&DESCRIPTION.replace("WANIPConnection", "Printer")), None);
    // An address for all links, as older routers have it.
    let base = |base: &str| services(&DESCRIPTION.replace("CONTROL", "c").replace("<device>", &format!("<URLBase>{base}</URLBase><device>")));
    assert_eq!(base("http://192.168.1.1:5000/"), Some(1));

    let deep = |times: usize| format!("{}{}", "<a>".repeat(times), "</a>".repeat(times));
    for wrong in ["", "\0\0", "<", "<root>", &deep(18_000), &"<a>".repeat(40_000), "<!DOCTYPE a [<!ENTITY b \"c\">]><a>&b;</a>", &format!("<a>{}</a>", "<b/>".repeat(30_000))] {
        assert_eq!(services(wrong), None);
        assert!(service::read("AddPortMapping", 200, wrong).is_err());
    }
    // Deep, but not too many. Reading it must not use up the thread's memory.
    let inside = deep(8_000);
    assert!(thread::Builder::new().stack_size(256 * 1024).spawn(move || service::read("AddPortMapping", 200, &inside).is_err()).unwrap().join().unwrap());

    for wrong in ["<a/>", "<a><errorCode>99999</errorCode></a>", "<a><errorCode/></a>", "<a><AddPortMappingResponseX/></a>"] {
        assert!(matches!(service::read("AddPortMapping", 200, wrong), Err(service::Failed::Nonsense)), "{wrong}");
    }
    assert!(service::read("AddPortMapping", 500, "<a><AddPortMappingResponse/></a>").is_err());
}

/// So that nothing gets in unseen, like the part that talks to the party server.
#[test]
fn the_crate_uses_no_files_programs_or_names() {
    let sources = [include_str!("lib.rs"), include_str!("http.rs"), include_str!("search.rs"), include_str!("service.rs")];
    assert_eq!(sources[0].lines().filter(|l| l.starts_with("mod ")).count(), sources.len(), "a new file has to be looked at here too");
    for source in sources {
        for word in ["std::fs", "fs::", "File", "std::process", "Command", "std::env", "open::", "webbrowser", "ToSocketAddrs", "TcpStream::connect(", "println!", "dbg!", "unsafe {", "include"] {
            assert!(!source.contains(word), "{word}");
        }
    }
    assert!(sources[0].contains("#![forbid(unsafe_code)]"));
    for name in include_str!("../Cargo.toml").split("[dependencies]").nth(1).unwrap().lines().filter_map(|l| l.split_once(" =")) {
        assert!(["roxmltree", "sha2", "socket2"].contains(&name.0), "{} is new", name.0);
    }
}

/// Some routers open ports and cannot say who has one.
#[test]
fn a_port_closes_at_a_router_that_cannot_say_who_has_it() {
    for code in [401, 714] {
        let router = Router::with(|s| _ = s.refuses.insert("GetSpecificPortMappingEntry", code));
        let door = router.open().ok().unwrap();
        assert!(router.state().entries.contains_key(&PORT));
        let closed = door.close();
        assert!(closed && router.state().entries.is_empty(), "{code}: {closed}");
    }

    // It can say so later, and another device has the port by then.
    let router = Router::with(|s| _ = s.refuses.insert("GetSpecificPortMappingEntry", 401));
    let door = router.open().ok().unwrap();
    router.state().refuses.clear();
    router.state().entries.insert(PORT, others());
    assert!(door.close());
    // In another network, a router with the same address answers, or one that does not say which it is.
    for id in ["<UDN>uuid:cafe</UDN>", ""] {
        let router = Router::with(|s| _ = s.refuses.insert("GetSpecificPortMappingEntry", 401));
        let door = router.open().ok().unwrap();
        router.state().id = id.into();
        assert!(!door.close());
        assert_eq!(router.times("DeletePortMapping"), 0, "{id}");
    }
    // After an hour the router has forgotten the port, and it can be anyone's.
    router.state().entries.clear();
    router.state().refuses.insert("GetSpecificPortMappingEntry", 401);
    let mut door = router.open().ok().unwrap();
    door.unseen = Some(SystemTime::now() - Duration::from_secs(3601));
    router.state().entries.insert(PORT, others());
    assert!(!door.close());
    assert_eq!((router.times("DeletePortMapping"), &router.state().entries[&PORT]), (0, &others()));
}
