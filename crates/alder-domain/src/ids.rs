//! Identifiers: apps, compositor handles and notifications.

use core::fmt;

/// One compositor connection. Handles issued on it carry it; a new connection gets the next
/// epoch, so a handle from the old one never equals a handle from the new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Epoch(u32);

impl Epoch {
    /// The first connection of a process.
    pub const FIRST: Epoch = Epoch(1);

    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
    /// The epoch of the connection after this one; saturates rather than wrapping, so it never
    /// returns an epoch already used.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

macro_rules! handle {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name {
            epoch: Epoch,
            raw: u32,
        }

        impl $name {
            /// A handle the compositor issued as `raw` on the connection `epoch`.
            pub const fn new(epoch: Epoch, raw: u32) -> Self {
                Self { epoch, raw }
            }
            /// The connection that issued this handle.
            pub const fn epoch(self) -> Epoch {
                self.epoch
            }
            /// The number the compositor used. Meaningful only on [`Self::epoch`].
            pub const fn raw(self) -> u32 {
                self.raw
            }
            /// Whether the connection `live` is the one that issued this handle. A request must
            /// be built only from a handle for which this holds.
            pub const fn valid_on(self, live: Epoch) -> bool {
                self.epoch.0 == live.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "{}"), self.raw)
            }
        }
    };
}

handle! {
    /// Identity of one toplevel window, as the adapter names it for the lifetime of the window.
    WindowId, "w"
}
handle! {
    /// Identity of one virtual desktop (a workspace), as the adapter names it.
    DesktopId, "d"
}
handle! {
    /// Identity of one output (a monitor), as the adapter names it.
    OutputId, "o"
}

/// Identity of an application: the desktop-file id without its `.desktop` suffix
/// (`org.kde.konsole`). Windows with the same `AppId` share one taskbar icon.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AppId(String);

impl AppId {
    /// Normalise what a client reports: trim, drop a trailing `.desktop`. An empty id becomes
    /// [`AppId::unknown`].
    pub fn new(raw: &str) -> Self {
        let t = raw.trim();
        let t = t.strip_suffix(".desktop").unwrap_or(t);
        if t.is_empty() {
            Self::unknown()
        } else {
            AppId(t.to_owned())
        }
    }
    /// Like [`AppId::new`], but `None` for an empty id instead of the placeholder.
    pub fn parse(raw: &str) -> Option<Self> {
        let id = Self::new(raw);
        (id != Self::unknown()).then_some(id)
    }
    /// Windows that report no application id.
    pub fn unknown() -> Self {
        AppId(String::from("(unknown)"))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The notification bus's id. Never 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NotificationId(u32);

impl NotificationId {
    pub fn new(raw: u32) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }
    pub fn get(self) -> u32 {
        self.0
    }
}
