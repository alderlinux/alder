//! The path rule (AD1): strictly below `/etc`, normalised, nothing else.

use crate::Refusal;

/// A path strictly below `/etc`, as the components after `/etc`. Built only by [`admit`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EtcPath(Vec<String>);

impl EtcPath {
    /// The components below `/etc`; never empty, none empty, `.` or `..`, none holding `/` or NUL.
    pub fn components(&self) -> &[String] {
        &self.0
    }

    /// The file's name.
    pub fn name(&self) -> Option<&str> {
        self.0.last().map(String::as_str)
    }

    /// The folder it is in: `None` for a file directly in `/etc`, which has `/etc` itself.
    pub fn parent(&self) -> Option<EtcPath> {
        let (_, rest) = self.0.split_last()?;
        if rest.is_empty() {
            None
        } else {
            Some(EtcPath(rest.to_vec()))
        }
    }

    /// `/etc/hosts`.
    pub fn display(&self) -> String {
        let mut s = String::from("/etc");
        for c in &self.0 {
            s.push('/');
            s.push_str(c);
        }
        s
    }
}

/// Longest path accepted, as the kernel's `PATH_MAX`.
const MAX_PATH: usize = 4096;

/// Accepts a path only if it is absolute, normalised and strictly below `/etc`: no empty, `.` or
/// `..` component (so no trailing or doubled `/`), no NUL, and not `/etc` itself. Total: any text
/// gives an answer. [`Refusal::OutsideEtc`] for a well-formed path elsewhere, including `/etcetera`;
/// [`Refusal::BadPath`] for anything malformed.
pub fn admit(path: &str) -> Result<EtcPath, Refusal> {
    if path.is_empty() || path.len() > MAX_PATH || path.contains('\0') || !path.starts_with('/') {
        return Err(Refusal::BadPath);
    }
    let mut parts = Vec::new();
    for (i, c) in path.split('/').enumerate() {
        if i == 0 {
            continue; // before the leading slash
        }
        if c.is_empty() || c == "." || c == ".." {
            return Err(Refusal::BadPath);
        }
        parts.push(c);
    }
    match parts.split_first() {
        Some((&"etc", rest)) if !rest.is_empty() => {
            Ok(EtcPath(rest.iter().map(|s| (*s).to_owned()).collect()))
        }
        Some((&"etc", _)) => Err(Refusal::BadPath),
        _ => Err(Refusal::OutsideEtc),
    }
}
