use alder_domain::AppId;
use core::fmt;
use groves_core::kernel::GroveName;
use groves_core::location::{Location, Roots, locate};
use std::path::PathBuf;

use crate::catalog::MimeType;
use crate::door::{NewGroveDraft, Position, SettingsPage};

/// Whether a path is a file or a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// A file.
    File,
    /// A folder.
    Folder,
}

/// A path to open, with what is known about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathTarget {
    /// The absolute path on the host, which is where every app sees it: a grove's home is a host
    /// folder.
    pub path: PathBuf,
    /// Where `path` is, from [`locate`].
    pub location: Location,
    /// File or folder.
    pub kind: EntryKind,
    /// The line and column to open at, for a file.
    pub at: Option<Position>,
    /// The file's type, if the caller knows it (the default handler is chosen by it).
    pub mime: Option<MimeType>,
}

impl PathTarget {
    /// A path, located with `roots`.
    pub fn new(path: PathBuf, kind: EntryKind, roots: &Roots) -> Self {
        Self {
            location: locate(&path, roots),
            path,
            kind,
            at: None,
            mime: None,
        }
    }

    /// The same, opened at `at`.
    #[must_use]
    pub fn at(mut self, at: Position) -> Self {
        self.at = Some(at);
        self
    }

    /// The same, with its type.
    #[must_use]
    pub fn with_mime(mut self, mime: MimeType) -> Self {
        self.mime = Some(mime);
        self
    }
}

/// A URL: a scheme, a colon, and text with no white space or control characters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Url(String);

impl Url {
    /// `None` if `text` is not of that shape.
    pub fn parse(text: &str) -> Option<Self> {
        let (scheme, rest) = text.split_once(':')?;
        let mut sc = scheme.chars();
        let ok = sc.next().is_some_and(|c| c.is_ascii_lowercase())
            && sc.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c))
            && !rest.is_empty()
            && !text.chars().any(|c| c.is_whitespace() || c.is_control());
        ok.then(|| Self(text.to_owned()))
    }
    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the user wants to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A file or folder.
    Path(PathTarget),
    /// A link.
    Url(Url),
    /// An app (start it, or bring it forward).
    App(AppId),
    /// A grove.
    Grove(GroveName),
    /// A non-creating pre-fill for Groves' New grove sheet (#1085, 16g).
    NewGrove(NewGroveDraft),
    /// A page of Settings.
    Settings(SettingsPage),
}

/// What an app is for. A role is resolved to an app through the catalogue; no product name is in
/// this crate's decisions (the one command name is [`crate::open::CODE_COMMAND`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// A terminal.
    Terminal,
    /// Alder's editor.
    Editor,
    /// A code editor that can attach to a grove (the app that handles `x-scheme-handler/vscode`).
    Code,
    /// The file manager.
    Files,
    /// The web browser (the handler of `x-scheme-handler/https`).
    Browser,
    /// Groves.
    Groves,
    /// Monitor.
    Monitor,
    /// Settings.
    Settings,
}
