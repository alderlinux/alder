//! OS and container image identity: digests, references and versions.

use core::fmt;

/// Why a string is not the value it was parsed as. The text says what was expected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError(&'static str);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl core::error::Error for ParseError {}

const DIGEST_PREFIX: &str = "sha256:";
const DIGEST_HEX: usize = 64;

/// The identity of an image: `sha256:` and 64 lowercase hex digits. A tag is never an identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageDigest(String);

impl ImageDigest {
    pub fn parse(s: &str) -> Result<Self, ParseError> {
        let hex = s
            .strip_prefix(DIGEST_PREFIX)
            .ok_or(ParseError("a digest starts with `sha256:`"))?;
        let ok =
            hex.len() == DIGEST_HEX && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if ok {
            Ok(Self(s.to_owned()))
        } else {
            Err(ParseError(
                "a digest is 64 lowercase hex digits after `sha256:`",
            ))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ImageDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A reference to an image: a repository, optionally a tag, optionally a digest
/// (`ghcr.io/alderlinux/alder:43@sha256:...`). Only the digest identifies; see
/// [`ImageRef::identity`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageRef {
    repository: String,
    tag: Option<String>,
    digest: Option<ImageDigest>,
}

fn repository_ok(r: &str) -> bool {
    // Lowercase path components of [a-z0-9._-], with an optional `host:port` first component.
    !r.is_empty()
        && r.split('/').enumerate().all(|(i, part)| {
            !part.is_empty()
                && part.bytes().all(|b| {
                    matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-')
                        || (i == 0 && b == b':')
                })
                && !part.starts_with(['.', '-', '_'])
        })
}

fn tag_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 128
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !t.starts_with(['.', '-'])
}

impl ImageRef {
    pub fn parse(s: &str) -> Result<Self, ParseError> {
        let (rest, digest) = match s.split_once('@') {
            Some((rest, d)) => (rest, Some(ImageDigest::parse(d)?)),
            None => (s, None),
        };
        // A tag is after the last `:` that follows the last `/` (a port is before it).
        let last_slash = rest.rfind('/').map_or(0, |i| i.saturating_add(1));
        let tail = rest.get(last_slash..).unwrap_or("");
        let (repository, tag) = match tail.rfind(':') {
            Some(i) => {
                let cut = last_slash.saturating_add(i);
                let repo = rest.get(..cut).unwrap_or("");
                let tag = rest.get(cut.saturating_add(1)..).unwrap_or("");
                if !tag_ok(tag) {
                    return Err(ParseError("a tag is letters, digits, `.`, `_` and `-`"));
                }
                (repo, Some(tag.to_owned()))
            }
            None => (rest, None),
        };
        if !repository_ok(repository) {
            return Err(ParseError("a repository is lowercase path components"));
        }
        Ok(Self {
            repository: repository.to_owned(),
            tag,
            digest,
        })
    }
    pub fn repository(&self) -> &str {
        &self.repository
    }
    pub fn tag(&self) -> Option<&str> {
        self.tag.as_deref()
    }
    pub fn digest(&self) -> Option<&ImageDigest> {
        self.digest.as_ref()
    }
    /// The image's identity: its digest, if the reference names one. A tag is never an identity,
    /// so a reference without a digest has none.
    pub fn identity(&self) -> Option<&ImageDigest> {
        self.digest.as_ref()
    }
}

impl fmt::Display for ImageRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.repository)?;
        if let Some(t) = &self.tag {
            write!(f, ":{t}")?;
        }
        if let Some(d) = &self.digest {
            write!(f, "@{d}")?;
        }
        Ok(())
    }
}

/// An OS image version: dot-separated numbers (`43.20261211.0`), ordered numerically, so `43.10`
/// is after `43.9`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version(Vec<u32>);

impl Version {
    pub fn parse(s: &str) -> Result<Self, ParseError> {
        let mut parts = Vec::new();
        for p in s.split('.') {
            let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            if !digits {
                return Err(ParseError("a version is numbers separated by `.`"));
            }
            let n = p.parse::<u32>().ok();
            parts.push(n.ok_or(ParseError("a version number is too large"))?);
        }
        Ok(Self(parts))
    }
    pub fn parts(&self) -> &[u32] {
        &self.0
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, p) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            write!(f, "{p}")?;
        }
        Ok(())
    }
}
