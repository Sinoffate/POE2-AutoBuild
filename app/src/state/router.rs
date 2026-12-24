//! Asks the router to let friends in to a party that the player hosts, and keeps it that way while they do. Only the player's click
//! starts this, also after the app was closed or came into another network.

use super::{Msg, Post};
pub use party_router::Why;
use party_router::{Door, RENEW};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

/// How soon to try again when renewing did not work. The port stays open for an hour, so there is time.
const AGAIN: Duration = Duration::from_secs(60);
/// How long the app waits for the router when it closes. What is still open then closes by itself within an hour.
const AT_THE_END: Duration = Duration::from_secs(3);

/// A port of the router that is open.
pub(super) trait Gate {
    fn address(&self) -> (String, u16);
    fn renew(&mut self) -> Result<(), Why>;
    fn close(self: Box<Self>) -> bool;
}
impl Gate for Door {
    fn address(&self) -> (String, u16) {
        let at = Door::address(self);
        (at.ip().to_string(), at.port())
    }
    fn renew(&mut self) -> Result<(), Why> {
        Door::renew(self)
    }
    fn close(self: Box<Self>) -> bool {
        Door::close(*self)
    }
}
pub(super) type Open = fn(u16) -> Result<Box<dyn Gate>, Why>;
pub(super) fn open(port: u16) -> Result<Box<dyn Gate>, Why> {
    party_router::open(port).map(|d| Box::new(d) as _)
}

pub enum Heard {
    /// Friends get in here, says the router.
    Open((String, u16)),
    /// It could not be renewed this time, and is tried again.
    Shaky(Why),
    /// It is over, until the next click.
    Failed(Why),
    /// Whether the port is closed for sure.
    Closed(bool),
}

/// The thread that talks to the router. Dropping it closes the port, without waiting for that.
pub(super) struct Router {
    stop: Option<Sender<()>>,
    /// Ends with the thread.
    done: Receiver<()>,
}
impl Router {
    pub(super) fn ask(id: u64, port: u16, before: Option<Router>, open: Open, post: &Post) -> Self {
        let post = post.clone();
        Self::with(port, before, open, RENEW, AGAIN, move |h| post.send(Msg::Router(id, h)))
    }
    fn with(port: u16, before: Option<Router>, open: Open, renew: Duration, again: Duration, tell: impl Fn(Heard) + Send + 'static) -> Self {
        let ((stop, stopped), (end, done)) = (channel::<()>(), channel::<()>());
        thread::spawn(move || {
            let _end = end;
            // The one before must not close what this one opens.
            if let Some(mut b) = before {
                b.stop();
                let _ = b.done.recv();
            }
            // The player can have changed their mind meanwhile.
            if stopped.try_recv() != Err(std::sync::mpsc::TryRecvError::Empty) {
                return;
            }
            let mut gate = match open(port) {
                Ok(gate) => gate,
                Err(why) => return tell(Heard::Failed(why)),
            };
            tell(Heard::Open(gate.address()));
            let mut wait = renew;
            while stopped.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                wait = match gate.renew() {
                    Ok(()) => {
                        tell(Heard::Open(gate.address()));
                        renew
                    }
                    Err(why @ (Why::AnotherRouter | Why::MayBeOpen)) => return tell(Heard::Failed(why)),
                    Err(why) => {
                        tell(Heard::Shaky(why));
                        again
                    }
                };
            }
            tell(Heard::Closed(gate.close()));
        });
        Self { stop: Some(stop), done }
    }
    /// Has the port closed.
    pub(super) fn stop(&mut self) {
        self.stop = None;
    }
    /// Waits until that is done, but not for long.
    pub(super) fn finish(mut self) {
        self.stop();
        let _ = self.done.recv_timeout(AT_THE_END);
    }
}

/// What the page says when friends cannot get in this way.
pub fn says(why: Why) -> &'static str {
    match why {
        Why::NoRouter => "No router answered. UPnP may be turned off in its settings, or a VPN is in the way.",
        Why::Nonsense => "Your router answered in a way that the app does not understand.",
        Why::AnotherRouter => "The app cannot tell whether this is still the same router, so it no longer keeps the port open. Friends may lose the connection within the hour. Ask again to let them in.",
        Why::Offline => "Your router has no address that friends can reach. Your provider may share one between several homes.",
        Why::Taken => "Other devices use this port of your router and the ones after it. Choose another port.",
        Why::Refused => "Your router does not allow it. There is often a setting for that.",
        Why::NoTimeLimit => "Your router only opens ports for good, so the app leaves it alone. You can forward the port by hand in its settings.",
        Why::BehindRouter => "Your router is behind another one, so friends cannot reach it.",
        Why::SharedByProvider => "Your internet provider shares one address between many homes, so friends cannot reach yours.",
        Why::MayBeOpen => "It did not work, and the port may still be open. Look in your router's settings for \"POE2-AutoBuild party\" and delete it.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static OPEN: AtomicUsize = AtomicUsize::new(0);
    /// Renews with trouble, then with another address, and then the router is another one.
    struct Fake(u16, usize);
    impl Gate for Fake {
        fn address(&self) -> (String, u16) {
            ("203.0.113.7".into(), self.0 + self.1 as u16)
        }
        fn renew(&mut self) -> Result<(), Why> {
            self.1 += 1;
            match self.1 {
                1 => Err(Why::NoRouter),
                2 => Ok(()),
                _ => Err(Why::AnotherRouter),
            }
        }
        fn close(self: Box<Self>) -> bool {
            OPEN.fetch_sub(1, Ordering::SeqCst) == 1
        }
    }
    fn fake(port: u16) -> Result<Box<dyn Gate>, Why> {
        assert_eq!(OPEN.fetch_add(1, Ordering::SeqCst), 0, "the one before is still open");
        Ok(Box::new(Fake(port, 0)))
    }

    #[test]
    fn a_port_is_renewed_and_closed() {
        let start = |before, wait| {
            let (tell, heard) = channel();
            (Router::with(8000, before, fake, wait, wait, move |h| _ = tell.send(h)), heard)
        };
        let next = |heard: &Receiver<Heard>| heard.recv_timeout(Duration::from_secs(20)).ok();
        let (first, heard) = start(None, Duration::from_secs(600));
        assert!(matches!(next(&heard), Some(Heard::Open((_, 8000)))));
        // A second click waits until the first port is closed.
        let (second, later) = start(Some(first), Duration::from_secs(600));
        assert!(matches!(next(&heard), Some(Heard::Closed(true))));
        assert!(matches!(next(&later), Some(Heard::Open(_))));
        second.finish();
        assert!(matches!(next(&later), Some(Heard::Closed(true))) && OPEN.load(Ordering::SeqCst) == 0);

        let (_third, heard) = start(None, Duration::from_millis(5));
        assert!(matches!(next(&heard), Some(Heard::Open((_, 8000)))));
        assert!(matches!(next(&heard), Some(Heard::Shaky(Why::NoRouter))));
        assert!(matches!(next(&heard), Some(Heard::Open((_, 8002)))));
        assert!(matches!(next(&heard), Some(Heard::Failed(Why::AnotherRouter))));
        assert!(next(&heard).is_none(), "nothing is opened or renewed without a new click");
    }
}
