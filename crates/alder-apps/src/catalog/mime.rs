use core::fmt;

/// A MIME type, `type/subtype`, as a desktop entry's `MimeType=` and `mimeapps.list` write it.
///
/// The grammar is RFC 6838's restricted names: each side starts with a letter or digit and
/// continues with letters, digits and `!#$&^_.+-`, at most 127 characters; no parameters, no
/// wildcard. The text is lower-cased, so two spellings of one type are equal. Scheme handlers
/// (`x-scheme-handler/https`) are MIME types too.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MimeType(String);

/// Why text is not a [`MimeType`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MimeError {
    /// There is no `/`, or more than one.
    NoSlash,
    /// A side is empty or longer than 127 characters.
    BadLength,
    /// A character the grammar does not allow, or a side starting with a punctuation mark.
    BadCharacter,
}

impl fmt::Display for MimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSlash => "a MIME type is `type/subtype`",
            Self::BadLength => "each side of a MIME type is 1 to 127 characters",
            Self::BadCharacter => "a MIME type has a character the grammar does not allow",
        })
    }
}

impl std::error::Error for MimeError {}

fn side_ok(side: &str) -> Result<(), MimeError> {
    let n = side.chars().count();
    if n == 0 || n > 127 {
        return Err(MimeError::BadLength);
    }
    let mut chars = side.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || "!#$&^_.+-".contains(c));
    if first_ok && rest_ok {
        Ok(())
    } else {
        Err(MimeError::BadCharacter)
    }
}

impl MimeType {
    /// Checks the grammar and lower-cases. Surrounding whitespace is not allowed.
    ///
    /// # Errors
    /// [`MimeError`] says which rule failed.
    pub fn parse(text: &str) -> Result<Self, MimeError> {
        let (kind, subtype) = text.split_once('/').ok_or(MimeError::NoSlash)?;
        if subtype.contains('/') {
            return Err(MimeError::NoSlash);
        }
        side_ok(kind)?;
        side_ok(subtype)?;
        Ok(Self(text.to_ascii_lowercase()))
    }

    /// The text, `type/subtype`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The part before the slash (`image` for `image/png`).
    pub fn kind(&self) -> &str {
        self.0.split_once('/').map_or("", |(k, _)| k)
    }
}

impl fmt::Display for MimeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::str::FromStr for MimeType {
    type Err = MimeError;
    fn from_str(s: &str) -> Result<Self, MimeError> {
        Self::parse(s)
    }
}
