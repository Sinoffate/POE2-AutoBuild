//! Connects the app to a party server. The design is in `docs/PARTY-SECURITY.md`.
//!
//! [`Saved`] is what has to stay on the computer: the keys, the list of members and what they shared last. A `Seat` decides
//! everything, and has no network and no clock. [`Link`] runs a seat in a thread of its own, with the connection.
//!
//! What a member shares is only bytes here. The app says through [`App`] whether it can read them, and shows them.
//!
//! This crate opens no files, starts no programs and opens no links. A test looks for that in its code.

#![forbid(unsafe_code)]

mod code;
mod keys;
mod link;
mod seal;
mod seat;
#[cfg(test)]
mod tests;

pub use code::{Code, Wrong, is_own_network};
pub use keys::Secret;
pub use link::{App, Link};
pub use party_messages::{Address, Key, Refusal, Version, to_hex};
pub use seat::{CONTENT, Checks, Home, Member, Moved, Newcomer, Saved, Status, Stop, Trouble, View};

/// The oldest server that this app talks to. It goes up after a security fix in the server.
pub const OLDEST_SERVER: Version = Version(0, 0, 0);
