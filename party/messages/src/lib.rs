//! What the app and a party server say to each other, for both of them. The design is in `docs/PARTY-SECURITY.md`.
//!
//! There is no network, file or encryption in here, and nothing that could open what the members of a party send each other.
//!
//! A connection goes like this:
//!
//! 1. The Noise handshake [`CONNECTION`], with [`prologue`] of [`Purpose::Connection`]. Its three messages carry no payload.
//! 2. Both sides send a [`Hello`], without waiting for the other's.
//! 3. The app sends one of [`ToServer::Open`], [`ToServer::Enter`] or [`ToServer::Ask`], and then whatever it needs to.
//!
//! Everything travels in frames: two bytes with the length, the higher one first, and then one Noise message.
//! After the handshake each Noise message holds exactly one [`ToServer`] or [`ToApp`].

#![forbid(unsafe_code)]

mod address;
mod bytes;
mod list;
mod messages;

pub use address::{Address, from_hex, to_hex};
pub use bytes::Reader;
pub use list::{Lists, Member, party_of};
pub use messages::{Hello, Refusal, ToApp, ToServer, Version};

/// The number of this format. It goes up when an older app or server could no longer read a message.
pub const FORMAT: u8 = 1;

/// Members of a party, with its owner.
pub const MEMBERS: usize = 6;
/// How often a party can be handed over, because the proof of it goes along with every state.
pub const HANDOVERS: usize = 8;
/// The longest list of members with its proof.
pub const LISTS: usize = 2 * 1024;
/// The longest frame, without the two bytes for its length.
pub const FRAME: usize = 12 * 1024;
/// What Noise adds to each message.
pub const TAG: usize = 16;
/// The longest message in a frame.
pub const MESSAGE: usize = FRAME - TAG;
/// The longest state of a member, without the list of members that goes along with it.
pub const STATE: usize = 8 * 1024;
/// The longest sealed state: the format number, what `Noise_K` adds, the list, the state, and room for a counter and lengths.
pub const SEALED_STATE: usize = 1 + 32 + TAG + LISTS + STATE + 64;
/// The longest sealed request to join, and the longest sealed goodbye to the owner.
pub const SEALED_NOTE: usize = 512;

/// Between an app and the server. The app starts it and knows the server's key from its [`Address`].
pub const CONNECTION: &str = "Noise_XK_25519_ChaChaPoly_BLAKE2s";
/// From one member to another.
pub const BETWEEN_MEMBERS: &str = "Noise_K_25519_ChaChaPoly_BLAKE2s";
/// From someone who has the party code to the owner.
pub const REQUEST: &str = "Noise_Xpsk1_25519_ChaChaPoly_BLAKE2s";

/// A public X25519 key: that of a member, which also names them to the server, or that of a server.
pub type Key = [u8; 32];
/// A public Ed25519 key, which checks what an owner signed.
pub type SignKey = [u8; 32];
/// The SHA-256 of the public key that the party's first owner signs with.
pub type Party = [u8; 32];

/// What a Noise message is for. This is part of its prologue, so one kind never opens as another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Purpose {
    /// Between app and server. The party is not known yet, so its number is all zeros.
    Connection = 1,
    State = 2,
    Request = 3,
    Goodbye = 4,
}

/// The Noise prologue. For a connection the format is always 1, so that both sides can still tell each other their versions.
/// Sealed messages start with their format number in the open, which has to be the one in the prologue. Without it, an older
/// app could not tell a message in a newer format from a broken one.
pub fn prologue(purpose: Purpose, party: &Party, format: u8) -> Vec<u8> {
    [b"POE2 AutoBuild party".as_slice(), &[purpose as u8, format], party].concat()
}

/// Why something that was received cannot be used. There is nothing to repair: the connection ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// Empty, or longer than allowed.
    Length,
    /// Cut off, with something left over, or with a value that does not exist.
    Content,
    /// A list of members that its owner did not sign, that is of another party, or that cannot be.
    List,
    /// Two lists by the same owner that contradict each other. An app stops sharing then and says why.
    Split,
}
impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Bad::Length => "the message has a wrong length",
            Bad::Content => "the message is damaged",
            Bad::List => "the list of members is not valid",
            Bad::Split => "the owner of the party signed two different lists",
        })
    }
}
impl std::error::Error for Bad {}

/// How long the frame is that these two bytes announce. Check this before setting memory aside for it.
pub fn frame_length(head: [u8; 2]) -> Result<usize, Bad> {
    match u16::from_be_bytes(head).into() {
        n @ 1..=FRAME => Ok(n),
        _ => Err(Bad::Length),
    }
}
/// The two bytes in front of a frame.
pub fn frame_head(length: usize) -> Result<[u8; 2], Bad> {
    match length {
        1..=FRAME => Ok((length as u16).to_be_bytes()),
        _ => Err(Bad::Length),
    }
}
