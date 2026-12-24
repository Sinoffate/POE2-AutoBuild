//! The server for a party of linked apps. The design is in `docs/PARTY-SECURITY.md`, and how to run it in `docs/PARTY-SERVER.md`.
//!
//! It keeps the signed list of members and the newest sealed state of each member for each other one, and cannot read them.
//!
//! - [`parties`] decides everything, without a network. [`store`] is its files.
//! - [`server`] has the connections: encryption, frames and their limits.
//! - [`control`] has the commands for whoever runs it as a program of its own, which is for Linux.
//! - [`host`] runs it inside the app, for a player who hosts a party on their own computer.

#![forbid(unsafe_code)]

#[cfg(unix)]
pub mod control;
pub mod host;
pub mod parties;
pub mod server;
pub mod settings;
pub mod store;

/// Says something in the log, which containers and the system keep. Never a key, an address, a party or a member.
fn log(what: std::fmt::Arguments) {
    eprintln!("{what}");
}
