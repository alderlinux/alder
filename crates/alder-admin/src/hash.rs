//! SHA-256 in lower-case hexadecimal: how a caller says what it believes is on disk.

use sha2::{Digest, Sha256};

/// A SHA-256 as 64 lower-case hexadecimal digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hash(String);

impl Hash {
    pub fn of(bytes: &[u8]) -> Self {
        let digest = Sha256::digest(bytes);
        let mut s = String::with_capacity(64);
        for b in digest {
            s.push(nibble(b >> 4));
            s.push(nibble(b & 15));
        }
        Hash(s)
    }

    /// `Some` only for exactly 64 lower-case hexadecimal digits.
    pub fn parse(text: &str) -> Option<Hash> {
        let ok = text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        ok.then(|| Hash(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn nibble(n: u8) -> char {
    char::from(
        b"0123456789abcdef"
            .get(usize::from(n & 15))
            .copied()
            .unwrap_or(b'0'),
    )
}

/// What the caller believes is on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expected {
    /// `""`: the file must not exist, and is created.
    Absent,
    Hash(Hash),
}

impl Expected {
    /// `""` is [`Expected::Absent`]; a hash is a hash; anything else is `None`, which can never
    /// match what is on disk.
    pub fn parse(text: &str) -> Option<Expected> {
        if text.is_empty() {
            Some(Expected::Absent)
        } else {
            Hash::parse(text).map(Expected::Hash)
        }
    }
}
