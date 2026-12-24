//! Reads fields from bytes that a stranger may have made. Nothing in here can panic or set aside more than it was given.

use crate::Bad;

/// What is left to read.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Bad> {
        let (now, rest) = self.0.split_at_checked(n).ok_or(Bad::Content)?;
        self.0 = rest;
        Ok(now)
    }
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Bad> {
        let (now, rest) = self.0.split_first_chunk().ok_or(Bad::Content)?;
        self.0 = rest;
        Ok(*now)
    }
    pub fn u8(&mut self) -> Result<u8, Bad> {
        self.array().map(u8::from_be_bytes)
    }
    pub fn u16(&mut self) -> Result<u16, Bad> {
        self.array().map(u16::from_be_bytes)
    }
    pub fn u32(&mut self) -> Result<u32, Bad> {
        self.array().map(u32::from_be_bytes)
    }
    pub fn u64(&mut self) -> Result<u64, Bad> {
        self.array().map(u64::from_be_bytes)
    }
    /// Everything that is left, which has to be something, and no longer than this.
    pub fn rest(&mut self, most: usize) -> Result<Vec<u8>, Bad> {
        match self.0.len() {
            0 => Err(Bad::Content),
            n if n > most => Err(Bad::Length),
            n => self.take(n).map(<[u8]>::to_vec),
        }
    }
    /// Nothing may be left over.
    pub fn end(&self) -> Result<(), Bad> {
        if self.0.is_empty() { Ok(()) } else { Err(Bad::Content) }
    }
}
