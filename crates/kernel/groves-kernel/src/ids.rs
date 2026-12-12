//! Nominal types. Each is parsed once, at the edge, and cannot be built
//! from an unchecked string afterwards.

use alloc::string::String;
use core::fmt;

/// Why a string was refused as an identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdError {
    /// Nothing was given.
    Empty,
    /// Longer than the type allows.
    TooLong,
    /// A character outside the type's alphabet.
    BadCharacter,
    /// A hyphen at the start or the end of a name.
    EdgeHyphen,
    /// A digest without the `sha256:` prefix or with the wrong length.
    BadDigest,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "it is empty",
            Self::TooLong => "it is too long",
            Self::BadCharacter => "it has a character that is not allowed",
            Self::EdgeHyphen => "it starts or ends with a hyphen",
            Self::BadDigest => "it is not a sha256 digest",
        })
    }
}

/// The user's name for a grove: lower-case letters, digits and hyphens, 1 to
/// 63 characters. It is also the container name and the host name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroveName(String);

impl GroveName {
    /// The longest name (a DNS label).
    pub const MAX_LEN: usize = 63;

    /// Parse a name.
    ///
    /// # Errors
    ///
    /// [`IdError`] says which rule the text broke.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        if text.is_empty() {
            return Err(IdError::Empty);
        }
        if text.len() > Self::MAX_LEN {
            return Err(IdError::TooLong);
        }
        if !text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(IdError::BadCharacter);
        }
        if text.starts_with('-') || text.ends_with('-') {
            return Err(IdError::EdgeHyphen);
        }
        Ok(Self(String::from(text)))
    }

    /// The name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The monogram: the first character, upper-cased.
    #[must_use]
    pub fn monogram(&self) -> char {
        self.0
            .chars()
            .next()
            .map_or('?', |c| c.to_ascii_uppercase())
    }
}

impl fmt::Display for GroveName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A grove's identity, which survives a rename and a reset: 1 to 64
/// lower-case hexadecimal digits. A new grove gets 32 random digits; an
/// adopted Distrobox box gets its container's ID.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroveId(String);

impl GroveId {
    /// Parse an identity.
    ///
    /// # Errors
    ///
    /// [`IdError`] says which rule the text broke.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        if text.is_empty() {
            return Err(IdError::Empty);
        }
        if text.len() > 64 {
            return Err(IdError::TooLong);
        }
        if !text.bytes().all(is_lower_hex) {
            return Err(IdError::BadCharacter);
        }
        Ok(Self(String::from(text)))
    }

    /// The identity as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for GroveId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_lower_hex(b: u8) -> bool {
    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
}

/// A reference to an image such as `registry.fedoraproject.org/fedora-toolbox:45`.
/// Never empty, never starting with `-` (so it cannot pass for a flag), no
/// whitespace or control characters.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageRef(String);

impl ImageRef {
    /// The longest reference.
    pub const MAX_LEN: usize = 255;

    /// Parse a reference.
    ///
    /// # Errors
    ///
    /// [`IdError`] says which rule the text broke.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        if text.is_empty() {
            return Err(IdError::Empty);
        }
        if text.len() > Self::MAX_LEN {
            return Err(IdError::TooLong);
        }
        if text.starts_with('-') {
            return Err(IdError::EdgeHyphen);
        }
        if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(IdError::BadCharacter);
        }
        Ok(Self(String::from(text)))
    }

    /// The reference as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The short form shown on a card: the last path component, as `ubuntu-toolbox:26.04`.
    #[must_use]
    pub fn short(&self) -> &str {
        match self.0.rsplit_once('/') {
            Some((_, tail)) if !tail.is_empty() => tail,
            _ => &self.0,
        }
    }
}

impl fmt::Display for ImageRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A content digest, `sha256:` and 64 lower-case hexadecimal digits.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageDigest(String);

impl ImageDigest {
    const PREFIX: &'static str = "sha256:";

    /// Parse a digest.
    ///
    /// # Errors
    ///
    /// [`IdError`] says which rule the text broke.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let Some(hex) = text.strip_prefix(Self::PREFIX) else {
            return Err(IdError::BadDigest);
        };
        if hex.len() != 64 || !hex.bytes().all(is_lower_hex) {
            return Err(IdError::BadDigest);
        }
        Ok(Self(String::from(text)))
    }

    /// The digest as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ImageDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
