//! The server inside the app, while a player hosts a party. It has a thread and a folder of its own, and no commands: the app gets
//! the two keys from here.

use crate::server::{Server, serve};
use crate::settings::Settings;
use crate::store::Store;
use party_messages::Key;
use socket2::{Domain, Socket, Type};
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use tokio::sync::watch;

/// Whoever holds a lock on it has the folder for itself.
const LOCK: &str = "lock";

/// Why it did not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Another program listens on this port.
    PortTaken,
    /// The system does not let the app have this port.
    Port(ErrorKind),
    /// Another copy of the app hosts with this folder.
    Folder,
    /// Its files cannot be read or written.
    Files(ErrorKind),
}

/// A running server. Dropping it says goodbye to everyone, saves, and waits until that is done, which takes a moment.
pub struct Host {
    pub port: u16,
    pub key: Key,
    /// Only this app needs it, to start its party. It has no `Debug` because of this.
    pub start_key: [u8; 32],
    stop: watch::Sender<bool>,
    thread: Option<JoinHandle<()>>,
}
impl Host {
    /// There is room for one party that has not ended. Comes back when the server is ready for connections, or cannot be.
    pub fn start(folder: &Path, port: u16) -> Result<Self, Problem> {
        let settings = Settings { port, data: folder.into(), parties: 1, ..Settings::default() };
        let (stop, stopped) = watch::channel(false);
        let (tell, told) = sync_channel(1);
        let thread = thread::Builder::new().name("party server".into()).spawn(move || run(settings, stopped, &tell)).map_err(|e| Problem::Files(e.kind()))?;
        // The other end is only gone when the thread is.
        let (port, key, start_key) = told.recv().unwrap_or(Err(Problem::Files(ErrorKind::Other)))?;
        Ok(Self { port, key, start_key, stop, thread: Some(thread) })
    }
    /// False after something went wrong in it.
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
    /// Deletes everything that a server kept in this folder. An error while one runs with it.
    pub fn delete(folder: &Path) -> io::Result<()> {
        if let Ok(lock) = File::open(folder.join(LOCK))
            && let Err(TryLockError::WouldBlock) = lock.try_lock()
        {
            return Err(ErrorKind::ResourceBusy.into());
        }
        match fs::remove_dir_all(folder) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

type Told = Result<(u16, Key, [u8; 32]), Problem>;
fn run(settings: Settings, stop: watch::Receiver<bool>, tell: &SyncSender<Told>) {
    let files = |e: io::Error| Problem::Files(e.kind());
    let open = || {
        let store = Store::open(&settings.data).map_err(files)?;
        let lock = File::create(settings.data.join(LOCK)).map_err(files)?;
        lock.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => Problem::Folder,
            TryLockError::Error(e) => files(e),
        })?;
        let listener = listen(settings.port).map_err(|e| if e.kind() == ErrorKind::AddrInUse { Problem::PortTaken } else { Problem::Port(e.kind()) })?;
        let port = listener.local_addr().map_err(|e| Problem::Port(e.kind()))?.port();
        let server = Server::open(store, settings.clone()).map_err(files)?;
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build_local(Default::default()).map_err(files)?;
        Ok((lock, listener, port, server, runtime))
    };
    let (_lock, listener, port, server, runtime) = match open() {
        Ok(all) => all,
        Err(why) => {
            let _ = tell.send(Err(why));
            return;
        }
    };
    let start_key = *server.parties.borrow().start_key();
    let _ = tell.send(Ok((port, server.key.public, start_key)));
    let _ = runtime.block_on(serve(listener, server, stop));
}

/// Takes both kinds of addresses, which Windows only does when it is asked to. Without IPv6 it takes the older kind alone.
fn listen(port: u16) -> io::Result<TcpListener> {
    let on = |domain, at: SocketAddr| {
        let socket = Socket::new(domain, Type::STREAM, None)?;
        if domain == Domain::IPV6 {
            socket.set_only_v6(false)?;
        }
        // So that the port is free again right after a restart. On Windows it is anyway, and there this would share the port.
        #[cfg(unix)]
        socket.set_reuse_address(true)?;
        socket.bind(&at.into())?;
        socket.listen(128)?;
        Ok(TcpListener::from(socket))
    };
    // Windows gives out a port for both kinds although another program has it for the older kind, and then that one gets the friends,
    // or this computer's own app.
    #[cfg(windows)]
    if port != 0 {
        for ip in [Ipv4Addr::UNSPECIFIED, Ipv4Addr::LOCALHOST] {
            drop(TcpListener::bind((ip, port))?);
        }
    }
    on(Domain::IPV6, (Ipv6Addr::UNSPECIFIED, port).into()).or_else(|e: io::Error| match e.kind() {
        ErrorKind::AddrInUse | ErrorKind::PermissionDenied => Err(e),
        _ => on(Domain::IPV4, (Ipv4Addr::UNSPECIFIED, port).into()),
    })
}
