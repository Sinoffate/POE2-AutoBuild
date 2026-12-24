//! Sealing between members. The server passes these messages on and can't open them.

use crate::keys::{Keys, Secret};
use party_messages::{BETWEEN_MEMBERS, FORMAT, Key, Party, Purpose, REQUEST, SEALED_STATE, prologue};
use sha2::{Digest, Sha256};
use snow::{Builder, HandshakeState};

/// A sealed message that was received.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    Content(Vec<u8>),
    /// It is in a newer format than this app knows.
    Newer,
    /// Damaged, for someone else, or not from who it should be.
    Bad,
}

fn write(noise: Result<HandshakeState, snow::Error>, content: &[u8]) -> Option<Vec<u8>> {
    // The most that a pattern adds is one key, one sealed key and the tag of the content.
    let mut out = vec![0; 1 + 32 + 48 + 16 + content.len()];
    out[0] = FORMAT;
    let n = noise.ok()?.write_message(content, &mut out[1..]).ok()?;
    out.truncate(1 + n);
    Some(out)
}
/// Returns the content, and who sent it.
fn read(sealed: &[u8], noise: impl FnOnce() -> Result<HandshakeState, snow::Error>) -> (Opened, Option<Key>) {
    let Some((format, message)) = sealed.split_first() else { return (Opened::Bad, None) };
    if *format > FORMAT {
        return (Opened::Newer, None);
    }
    let mut out = vec![0; message.len().min(SEALED_STATE)];
    let Some(mut noise) = noise().ok().filter(|_| *format == FORMAT) else { return (Opened::Bad, None) };
    let Ok(n) = noise.read_message(message, &mut out) else { return (Opened::Bad, None) };
    out.truncate(n);
    (Opened::Content(out), noise.get_remote_static().and_then(|k| k.try_into().ok()))
}

/// From one member to another. Only `to` can open it.
pub(crate) fn seal(purpose: Purpose, party: &Party, me: &Keys, to: &Key, content: &[u8]) -> Option<Vec<u8>> {
    let about = prologue(purpose, party, FORMAT);
    let noise = Builder::new(BETWEEN_MEMBERS.parse().ok()?);
    let noise = noise.prologue(&about).and_then(|b| b.local_private_key(&me.secret.0)).and_then(|b| b.remote_public_key(to));
    write(noise.and_then(Builder::build_initiator), content)
}
pub(crate) fn open(purpose: Purpose, party: &Party, me: &Keys, from: &Key, sealed: &[u8]) -> Opened {
    let about = prologue(purpose, party, FORMAT);
    read(sealed, || Builder::new(BETWEEN_MEMBERS.parse()?).prologue(&about)?.local_private_key(&me.secret.0)?.remote_public_key(from)?.build_responder()).0
}

/// From someone with the party code to the owner, who does not know the sender's key yet.
pub(crate) fn seal_request(party: &Party, me: &Keys, owner: &Key, secret: &Secret, content: &[u8]) -> Option<Vec<u8>> {
    let about = prologue(Purpose::Request, party, FORMAT);
    let noise = Builder::new(REQUEST.parse().ok()?).psk(1, &secret.0);
    let noise = noise.and_then(|b| b.prologue(&about)).and_then(|b| b.local_private_key(&me.secret.0)).and_then(|b| b.remote_public_key(owner));
    write(noise.and_then(Builder::build_initiator), content)
}
pub(crate) fn open_request(party: &Party, me: &Keys, from: &Key, secret: &Secret, sealed: &[u8]) -> Opened {
    let about = prologue(Purpose::Request, party, FORMAT);
    let (it, sender) = read(sealed, || Builder::new(REQUEST.parse()?).psk(1, &secret.0)?.prologue(&about)?.local_private_key(&me.secret.0)?.build_responder());
    // The server says who it is from, and the seal proves it.
    if matches!(it, Opened::Content(_)) && sender != Some(*from) { Opened::Bad } else { it }
}

/// How often the hash for the digits is repeated.
const REPEATS: u32 = 1 << 18;

/// The 12 digits that the owner and the newcomer compare, worked out from the whole request.
///
/// 12 digits alone could be hit by trying a million million requests, which is within reach of someone who runs the server and
/// has the code. So each try is made slow. It takes a few hundredths of a second here.
pub(crate) fn digits(sealed: &[u8]) -> String {
    let mut hash = Sha256::new().chain_update(b"POE2 AutoBuild party digits").chain_update(sealed).finalize();
    for _ in 0..REPEATS {
        hash = Sha256::digest(hash);
    }
    let number = u64::from_be_bytes(*hash.first_chunk().expect("a digest is longer")) % 1_000_000_000_000;
    format!("{:04} {:04} {:04}", number / 100_000_000, number / 10_000 % 10_000, number % 10_000)
}
