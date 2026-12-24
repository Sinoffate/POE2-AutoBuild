//! What a member keeps secret, and how everything is written to `party.json`.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use ed25519_dalek::SigningKey;
use party_messages::{Address, Key, Lists, Member};
use serde::{Deserialize, Serialize};

/// 32 bytes that nobody else may see. It has no `Debug`, so it can't get into a message about a problem.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secret(#[serde(with = "text")] pub(crate) [u8; 32]);

impl Secret {
    /// None if the system has no random numbers to give.
    pub(crate) fn random() -> Option<Self> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).ok().map(|()| Self(bytes))
    }
    /// A start key, as its host gives it to people.
    pub fn from_hex(text: &str) -> Option<Self> {
        party_messages::from_hex(text.trim()).map(Self)
    }
}

/// The keys that an app makes for one party. They are never used for another.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Keys {
    pub secret: Secret,
    #[serde(with = "text")]
    pub public: Key,
    sign: Secret,
}
impl Keys {
    pub fn new() -> Option<Self> {
        let pair = snow::Builder::new(party_messages::CONNECTION.parse().ok()?).generate_keypair().ok()?;
        Some(Self { secret: Secret(pair.private.try_into().ok()?), public: pair.public.try_into().ok()?, sign: Secret::random()? })
    }
    pub fn signing(&self) -> SigningKey {
        SigningKey::from_bytes(&self.sign.0)
    }
    pub fn member(&self) -> Member {
        Member { key: self.public, sign: self.signing().verifying_key().to_bytes() }
    }
}

/// Something that is saved as text.
pub(crate) trait Text: Sized {
    fn write(&self) -> String;
    fn read(text: &str) -> Option<Self>;
}
impl Text for Vec<u8> {
    fn write(&self) -> String {
        BASE64.encode(self)
    }
    fn read(text: &str) -> Option<Self> {
        BASE64.decode(text).ok()
    }
}
impl<const N: usize> Text for [u8; N] {
    fn write(&self) -> String {
        BASE64.encode(self)
    }
    fn read(text: &str) -> Option<Self> {
        Vec::read(text)?.try_into().ok()
    }
}
impl Text for Lists {
    fn write(&self) -> String {
        self.to_bytes().write()
    }
    fn read(text: &str) -> Option<Self> {
        Lists::from_bytes(&Vec::read(text)?).ok()
    }
}
impl Text for Address {
    fn write(&self) -> String {
        self.to_string()
    }
    fn read(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}
impl<T: Text> Text for Option<T> {
    fn write(&self) -> String {
        self.as_ref().map(T::write).unwrap_or_default()
    }
    fn read(text: &str) -> Option<Self> {
        if text.is_empty() { Some(None) } else { T::read(text).map(Some) }
    }
}

pub(crate) mod text {
    use super::Text;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<T: Text, S: Serializer>(it: &T, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&it.write())
    }
    pub fn deserialize<'de, T: Text, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
        // It does not say what the text was, because it can be a key.
        T::read(&String::deserialize(from)?).ok_or_else(|| D::Error::custom("a value for the party is damaged"))
    }
}
