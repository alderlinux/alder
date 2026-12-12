//! Recent files: one list for Files' Continue row, the launcher's "Pick up where you left off"
//! and Editor's "Open recent". The adapter (#470) is the desktop's recent-files list, so a file
//! opened in any app shows in all of them.
//!
//! What is never recorded and how long entries are kept are the caller's: they travel in a
//! [`RecentsPolicy`] that is passed to [`Recents::note_opened`], not constants of this crate
//! (the Files RFC, #395, decides them).

use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender};

use alder_domain::AppId;

use crate::{Mtime, Path};

/// One recent file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub path: Path,
    /// When it was last opened.
    pub opened: Mtime,
    /// By which app.
    pub app: AppId,
    /// Whether the file is still there when the list was read.
    pub present: bool,
}

/// What the caller decides about recording.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentsPolicy {
    /// Paths (folders or files) under which nothing is ever recorded: a private grove, a
    /// temporary folder.
    pub never_under: Vec<Path>,
    /// How many entries are kept; the oldest go first.
    pub keep: usize,
    /// How long an entry is kept, in milliseconds; `None` for ever.
    pub max_age: Option<u64>,
}

impl RecentsPolicy {
    /// Records everything, keeping `keep` entries without an age limit.
    pub fn keep_last(keep: usize) -> Self {
        Self {
            never_under: Vec::new(),
            keep,
            max_age: None,
        }
    }

    /// Whether `path` may be recorded.
    pub fn allows(&self, path: &Path) -> bool {
        !self.never_under.iter().any(|p| path.starts_with(p))
    }
}

/// What [`Recents::note_opened`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noted {
    Recorded,
    /// The policy excludes the path; nothing changed.
    Skipped,
}

/// What changed in the list, for subscribers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecentsChange {
    Noted(Path),
    Forgotten(Path),
    Cleared,
}

/// Why a call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecentsError {
    /// The desktop's list cannot be reached.
    Unavailable,
    Io,
}

impl fmt::Display for RecentsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RecentsError::Unavailable => "the recent files list is unavailable",
            RecentsError::Io => "input/output error",
        })
    }
}

impl std::error::Error for RecentsError {}

/// The receiving end of a subscription to the list's changes. Dropping it stops it.
pub struct RecentsEvents {
    events: Receiver<RecentsChange>,
    /// Whatever the implementation needs dropped with it (a monitor thread's stop signal).
    _guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RecentsEvents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecentsEvents")
    }
}

/// The sending end an implementation keeps.
#[derive(Clone, Debug)]
pub struct RecentsPublisher {
    events: Sender<RecentsChange>,
}

impl RecentsEvents {
    pub fn channel() -> (RecentsPublisher, RecentsEvents) {
        RecentsEvents::channel_guarded(None)
    }

    /// A connected pair whose receiving end owns `guard`: dropping it drops the guard, so an
    /// adapter can stop its monitor with the subscription.
    pub fn channel_guarded(guard: Option<Box<dyn Send>>) -> (RecentsPublisher, RecentsEvents) {
        let (events, rx) = mpsc::channel();
        (
            RecentsPublisher { events },
            RecentsEvents {
                events: rx,
                _guard: guard,
            },
        )
    }

    pub fn next(&self) -> Option<RecentsChange> {
        self.events.try_recv().ok()
    }

    pub fn drain(&self) -> Vec<RecentsChange> {
        self.events.try_iter().collect()
    }
}

impl RecentsPublisher {
    /// `false` if the subscription was dropped.
    pub fn send(&self, change: RecentsChange) -> bool {
        self.events.send(change).is_ok()
    }
}

/// The list of recently opened files.
pub trait Recents {
    /// At most `limit` entries, newest first (ties by path). Entries whose file is gone are
    /// listed with `present: false`; the caller decides whether to show them.
    fn list(&self, limit: usize) -> Result<Vec<Recent>, RecentsError>;

    /// Notes that `app` opened `path` at `now`. Noting a path again keeps one entry, with the
    /// later of the two times and the latest app. After noting, entries beyond
    /// `policy.keep` or older than `policy.max_age` are dropped. A path the policy excludes is
    /// [`Noted::Skipped`].
    fn note_opened(
        &mut self,
        path: &Path,
        app: &AppId,
        now: Mtime,
        policy: &RecentsPolicy,
    ) -> Result<Noted, RecentsError>;

    /// Removes one entry; removing an absent one is not an error. It stays gone until opened
    /// again.
    fn forget(&mut self, path: &Path) -> Result<(), RecentsError>;

    /// Removes every entry.
    fn clear(&mut self) -> Result<(), RecentsError>;

    /// Changes to the list, from this program or any other.
    fn subscribe(&mut self) -> Result<RecentsEvents, RecentsError>;
}

/// A call recorded by the fake, so a test can say what was noted, forgotten and cleared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecentsCall {
    Noted { path: Path, app: AppId, now: Mtime },
    Skipped(Path),
    Forgotten(Path),
    Cleared,
}
