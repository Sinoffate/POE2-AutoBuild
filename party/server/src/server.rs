//! The connections: encryption, frames, and limits for those who have not signed in.

#[cfg(unix)]
use crate::control;
use crate::log;
use crate::parties::{Parties, Session, WAITING};
use crate::settings::{Net, Settings};
use crate::store::Store;
use party_messages::{CONNECTION, FRAME, Key, MEMBERS, Purpose, Refusal, TAG, ToServer, frame_head, frame_length, prologue};
use snow::{Builder, StatelessTransportState};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::pin::pin;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{Notify, watch};
use tokio::time::{Instant, sleep, sleep_until, timeout, timeout_at};

/// Frames from one member: so many at once, and then so many a second. Whoever sends more is read more slowly.
const AT_ONCE: f64 = 20.0;
const A_SECOND: f64 = 5.0;
/// How long the last words to an app may take.
const GOODBYE: Duration = Duration::from_secs(2);

pub(crate) struct Server {
    pub parties: RefCell<Parties>,
    pub key: ServerKey,
    settings: Settings,
    /// Connections that are not in a party yet, by address.
    signing_in: RefCell<HashMap<Net, usize>>,
    /// Woken when one of them is done.
    place_free: Notify,
    /// All connections, also those that are about to be closed.
    open: Cell<usize>,
}
impl Server {
    pub fn open(store: Store, settings: Settings) -> io::Result<Rc<Self>> {
        let key = ServerKey::open(&store)?;
        let parties = RefCell::new(Parties::open(store, &settings)?);
        Ok(Rc::new(Server { parties, key, settings, signing_in: RefCell::default(), place_free: Notify::new(), open: Cell::new(0) }))
    }
    #[cfg(unix)]
    pub fn port(&self) -> u16 {
        self.settings.port
    }
}
pub(crate) struct ServerKey {
    private: [u8; 32],
    pub public: Key,
}
impl ServerKey {
    fn open(store: &Store) -> io::Result<Self> {
        let both: [u8; 64] = store.key("server.key", || {
            let pair = pattern().generate_keypair().map_err(io::Error::other)?;
            [pair.private, pair.public].concat().try_into().map_err(|_| io::Error::other("a key has a wrong length"))
        })?;
        let (private, public) = both.split_at(32);
        Ok(Self { private: private.try_into().expect("half of it"), public: public.try_into().expect("half of it") })
    }
}
fn pattern() -> Builder<'static> {
    Builder::new(CONNECTION.parse().expect("snow knows it"))
}
pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Runs until `stop` changes. It takes connections from this listener, and commands from a socket in its data folder.
#[cfg(unix)]
pub async fn run(listener: std::net::TcpListener, settings: Settings, stop: watch::Receiver<bool>) -> io::Result<()> {
    let store = Store::open(&settings.data)?;
    // First, because it fails if another server uses the folder.
    let commands = control::listen(store.folder())?;
    let server = Server::open(store, settings)?;
    tokio::task::spawn_local(control::answer(commands, server.clone()));
    serve(listener, server, stop).await
}
/// The same without commands.
pub(crate) async fn serve(listener: std::net::TcpListener, server: Rc<Server>, mut stop: watch::Receiver<bool>) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let listener = tokio::net::TcpListener::from_std(listener)?;
    let mut look_after = tokio::time::interval(server.settings.save_every);
    log(format_args!("The party server {} is ready.", crate::parties::VERSION));
    loop {
        let full = server.signing_in.borrow().values().sum::<usize>() >= server.settings.signing_in;
        tokio::select! {
            // While every place is taken, new ones wait in the system's own queue. After a restart everyone comes at once, and
            // whoever is closed only tries again seconds later.
            _ = server.place_free.notified(), if full => {}
            new = listener.accept(), if !full => match new {
                Ok((stream, from)) => {
                    // From an address with too many it is closed right away, before it can cost anything.
                    if let Some(open) = Open::take(&server) && let Some(place) = Place::take(&server, from.ip().into()) {
                        tokio::task::spawn_local(connection(server.clone(), stream, open, place));
                    }
                }
                // Such as too many open files. It passes.
                Err(_) => sleep(Duration::from_millis(100)).await,
            },
            _ = look_after.tick() => server.parties.borrow_mut().look_after(now()),
            _ = stop.changed() => break,
        }
    }
    server.parties.borrow_mut().stop();
    // So that the apps hear of it.
    sleep(Duration::from_millis(200)).await;
    log(format_args!("The party server has stopped."));
    Ok(())
}

/// Counts a connection until it is closed. There is room for everyone who can be in a party or wait, and some more for those who
/// are signing in or were just refused. Without this limit, a member who connects again and again could use up the memory.
struct Open(Rc<Server>);
impl Open {
    fn take(server: &Rc<Server>) -> Option<Self> {
        let most = server.settings.parties * (MEMBERS + WAITING) + 2 * server.settings.signing_in;
        let now = server.open.get();
        (now < most).then(|| {
            server.open.set(now + 1);
            Self(server.clone())
        })
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.set(self.0.open.get() - 1);
    }
}

/// One of the few places for connections that are not in a party yet.
struct Place {
    server: Rc<Server>,
    net: Net,
}
impl Place {
    fn take(server: &Rc<Server>, net: Net) -> Option<Self> {
        let mut all = server.signing_in.borrow_mut();
        let per_address = server.settings.per_address;
        if per_address > 0 && all.get(&net).is_some_and(|n| *n >= per_address) {
            return None;
        }
        *all.entry(net).or_default() += 1;
        Some(Self { server: server.clone(), net })
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let mut all = self.server.signing_in.borrow_mut();
        if let Some(n) = all.get_mut(&self.net) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.net);
            }
        }
        self.server.place_free.notify_one();
    }
}

/// What ends a connection without a word: it broke, went silent, or never spoke our language.
struct Gone;
impl<T: std::error::Error> From<T> for Gone {
    fn from(_: T) -> Self {
        Gone
    }
}
enum End {
    Gone,
    Refused(Refusal),
}
impl From<Gone> for End {
    fn from(_: Gone) -> Self {
        End::Gone
    }
}

type Input = BufReader<OwnedReadHalf>;
async fn read_frame(input: &mut Input) -> Result<Vec<u8>, Gone> {
    let mut head = [0; 2];
    input.read_exact(&mut head).await?;
    let mut frame = vec![0; frame_length(head)?];
    input.read_exact(&mut frame).await?;
    Ok(frame)
}
async fn shake_hands(server: &Server, input: &mut Input, output: &mut OwnedWriteHalf) -> Result<(StatelessTransportState, Key), Gone> {
    let prologue = prologue(Purpose::Connection, &[0; 32], 1);
    let mut noise = pattern().prologue(&prologue)?.local_private_key(&server.key.private)?.build_responder()?;
    let mut buffer = [0; 128];
    noise.read_message(&read_frame(input).await?, &mut buffer)?;
    let n = noise.write_message(&[], &mut buffer[2..])?;
    buffer[..2].copy_from_slice(&frame_head(n)?);
    output.write_all(&buffer[..n + 2]).await?;
    noise.read_message(&read_frame(input).await?, &mut buffer)?;
    let key = noise.get_remote_static().and_then(|k| k.try_into().ok()).ok_or(Gone)?;
    Ok((noise.into_stateless_transport_mode()?, key))
}

async fn connection(server: Rc<Server>, stream: TcpStream, _open: Open, place: Place) {
    let deadline = Instant::now() + server.settings.sign_in_time;
    let _ = stream.set_nodelay(true);
    let (input, mut output) = stream.into_split();
    // Most frames are small, and larger ones go around it.
    let mut input = BufReader::with_capacity(512, input);
    let Ok(Ok((noise, key))) = timeout_at(deadline, shake_hands(&server, &mut input, &mut output)).await else { return };
    let session = RefCell::new(Session::new(key, place.net));
    let mail = session.borrow().mail.clone();
    let mut place = Some(place);
    {
        let mut writing = pin!(write(&server, &noise, &session, &mut output));
        tokio::select! {
            // Woken for the last time by a refusal, or the connection broke.
            _ = &mut writing => {}
            end = read(&server, &noise, &session, &mut input, &mut place, deadline) => if let End::Refused(why) = end {
                mail.refuse(why);
                let _ = timeout(GOODBYE, writing).await;
            },
            // Someone else ended it, and this app may not even be reading.
            _ = async { mail.over.notified().await; sleep(GOODBYE).await } => {}
        }
    }
    server.parties.borrow_mut().gone(&session.borrow());
    // If anything it sent were still unread, the system would throw away our last words.
    let _ = output.shutdown().await;
    let _ = timeout(GOODBYE, tokio::io::copy(&mut input, &mut tokio::io::sink())).await;
}

async fn read(server: &Server, noise: &StatelessTransportState, session: &RefCell<Session>, input: &mut Input, place: &mut Option<Place>, deadline: Instant) -> End {
    let (mut allowed, mut last) = (AT_ONCE, Instant::now());
    let mut number = 0;
    loop {
        let until = if place.is_some() { deadline } else { Instant::now() + server.settings.silence };
        let Ok(Ok(frame)) = timeout_at(until, read_frame(input)).await else { return End::Gone };
        let mut message = vec![0; frame.len()];
        let Ok(n) = noise.read_message(number, &frame, &mut message) else { return End::Gone };
        drop(frame);
        number += 1;
        let Ok(message) = ToServer::from_bytes(&message[..n]) else { return End::Refused(Refusal::Message) };
        if let Err(why) = server.parties.borrow_mut().receive(&mut session.borrow_mut(), message, now()) {
            return End::Refused(why);
        }
        if session.borrow().signed_in() {
            *place = None;
        }
        allowed = (allowed + last.elapsed().as_secs_f64() * A_SECOND).min(AT_ONCE) - 1.0;
        last = Instant::now();
        if allowed < 0.0 {
            sleep_until(last + Duration::from_secs_f64(-allowed / A_SECOND)).await;
        }
    }
}

/// Sends whatever is new. Ends after a refusal, or when nothing got through for too long.
async fn write(server: &Server, noise: &StatelessTransportState, session: &RefCell<Session>, output: &mut OwnedWriteHalf) -> Result<(), Gone> {
    let mail = session.borrow().mail.clone();
    let mut number = 0;
    loop {
        let next = server.parties.borrow().next(&session.borrow());
        let Some((message, last)) = next else {
            mail.wake.notified().await;
            continue;
        };
        let message = message.to_bytes();
        let mut frame = vec![0; 2 + message.len() + TAG];
        debug_assert!(frame.len() <= 2 + FRAME);
        let n = noise.write_message(number, &message, &mut frame[2..])?;
        drop(message);
        frame[..2].copy_from_slice(&frame_head(n)?);
        number += 1;
        timeout(server.settings.silence, output.write_all(&frame)).await??;
        if last {
            return Ok(());
        }
    }
}
