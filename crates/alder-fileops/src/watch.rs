//! Change events: the `Watch` port.
//!
//! Files' folders update when they change on disk (#399) and Editor says "changed on disk"
//! (#388) from the same event. The GIO adapter's monitor (#326) implements [`Watch`];
//! [`MemFs`](crate::MemFs) implements it for tests and fixtures.
//!
//! # What is promised
//!
//! - **What is watched.** A folder: its direct children (not their descendants). A file: that
//!   file alone. An event is delivered to every subscription whose place it
//!   [concerns](Change::concerns).
//! - **Order.** Events for one entry arrive in the order they happened. Between entries, no
//!   order is promised.
//! - **Coalescing is allowed.** Two writes may arrive as one [`Change::Changed`]; an entry that
//!   appeared and went away before the event was delivered may produce no event at all.
//! - **No content.** An event says what happened and, where there is one, the new [`Stamp`];
//!   the reader reads or stats if it wants more.
//! - **Atomic saves.** A file replaced by a rename (the save protocol's last step) arrives as
//!   [`Change::Renamed`] with the file's path as `to`, to subscriptions on that file and on its
//!   folder.
//! - **Stopping.** Dropping the [`Subscription`] stops the watch; nothing is delivered after.
//! - Events are delivered after the effect happened; a reader that calls
//!   [`Tree::stat`](crate::Tree::stat) on receiving one sees that state or a later one.

use std::sync::mpsc::{self, Receiver, Sender};

use crate::{FsError, Path, Stamp};

/// Something that happened to an entry or to a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// An entry was created, moved in, restored from the Trash, or appeared with a drive.
    Appeared { path: Path, stamp: Stamp },
    /// An entry's content or metadata changed. `stamp` is its state after.
    Changed { path: Path, stamp: Stamp },
    /// An entry was renamed or moved (a folder carries its contents; they get no events of
    /// their own). If `to` was occupied by a file, that file was replaced.
    Renamed { from: Path, to: Path },
    /// An entry was removed, or moved to the Trash.
    Gone { path: Path },
    /// The place itself went away: a drive was unplugged or ejected, a network place was lost.
    /// Everything below it is unreachable; no `Gone` follows for its entries.
    PlaceGone { place: Path },
}

impl Change {
    /// Whether a subscription on `place` is told of this change: a change to `place` itself or
    /// to a direct child of it (for a rename, either end); for [`Change::PlaceGone`], a place at
    /// or below the one that went.
    pub fn concerns(&self, place: &Path) -> bool {
        let touches = |p: &Path| p == place || p.parent().as_ref() == Some(place);
        match self {
            Change::Appeared { path, .. }
            | Change::Changed { path, .. }
            | Change::Gone { path } => touches(path),
            Change::Renamed { from, to } => touches(from) || touches(to),
            Change::PlaceGone { place: gone } => place.starts_with(gone),
        }
    }
}

/// The receiving end of a watch. Dropping it stops the watch.
pub struct Subscription {
    events: Receiver<Change>,
    /// Whatever the implementation needs dropped when the subscription is (a monitor thread's
    /// stop signal).
    _guard: Option<Box<dyn Send>>,
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Subscription")
    }
}

/// The sending end an implementation of [`Watch`] keeps. [`Publisher::send`] reports whether the
/// subscription is still there, so an implementation can forget the watch when it is not.
#[derive(Clone, Debug)]
pub struct Publisher {
    events: Sender<Change>,
}

impl Subscription {
    /// A connected pair, for implementations of [`Watch`].
    pub fn channel() -> (Publisher, Subscription) {
        Subscription::channel_guarded(None)
    }

    /// A connected pair whose subscription owns `guard`: dropping the subscription drops it, so an
    /// adapter can stop its monitor the moment the watch is dropped.
    pub fn channel_guarded(guard: Option<Box<dyn Send>>) -> (Publisher, Subscription) {
        let (events, rx) = mpsc::channel();
        (
            Publisher { events },
            Subscription {
                events: rx,
                _guard: guard,
            },
        )
    }

    /// The next event if one is waiting; never blocks.
    pub fn next(&self) -> Option<Change> {
        self.events.try_recv().ok()
    }

    /// Every event waiting, oldest first.
    pub fn drain(&self) -> Vec<Change> {
        self.events.try_iter().collect()
    }
}

impl Publisher {
    /// Delivers a change; `false` if the subscription was dropped.
    pub fn send(&self, change: Change) -> bool {
        self.events.send(change).is_ok()
    }
}

/// Subscribing to changes.
pub trait Watch {
    /// Starts watching `place` (a folder or a file; see the [module](self) documentation).
    /// [`FsError::NotFound`] if it does not exist. Events begin after this call returns.
    fn watch(&mut self, place: &Path) -> Result<Subscription, FsError>;
}
