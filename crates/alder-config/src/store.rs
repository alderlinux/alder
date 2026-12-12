//! The port: what an app or a Settings page calls to read, change and follow an area.
//!
//! [`FakeConfig`](crate::FakeConfig) and the real store (`alder-config-gio`) both pass
//! [`conformance`](crate::conformance), which is the statement of what every method does.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use alder_fileops::Path;

use crate::config::{Config, Diagnostic};
use crate::edit::EditError;
use crate::schema::{Key, Schema};
use crate::value::Value;

/// What a subscriber is told when an area changes: when at least one key changed, or when the
/// diagnostics did (a file broke or was mended; `changed` is empty then).
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub config: Config,
    /// The paths of the keys whose value changed.
    pub changed: Vec<String>,
    /// All the diagnostics in force for the area now.
    pub diagnostics: Vec<Diagnostic>,
}

/// The receiving end of [`ConfigStore::watch`]. Dropping it stops the watch.
pub struct Subscription {
    events: Receiver<Update>,
    _guard: Option<Box<dyn Send>>,
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Subscription")
    }
}

/// The sending end an implementation keeps.
#[derive(Clone, Debug)]
pub struct Publisher {
    events: Sender<Update>,
}

impl Subscription {
    /// A connected pair, for implementations of [`ConfigStore`].
    pub fn channel() -> (Publisher, Subscription) {
        Subscription::channel_guarded(None)
    }

    /// A pair whose subscription owns `guard`, dropped with it (a monitor's stop signal).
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

    /// The next update if one is waiting; never blocks.
    pub fn next(&self) -> Option<Update> {
        self.events.try_recv().ok()
    }

    /// The next update, waiting up to `wait` for it.
    pub fn next_within(&self, wait: Duration) -> Option<Update> {
        self.events.recv_timeout(wait).ok()
    }

    /// Every update waiting, oldest first.
    pub fn drain(&self) -> Vec<Update> {
        self.events.try_iter().collect()
    }
}

impl Publisher {
    /// Delivers an update; `false` if the subscription was dropped.
    pub fn send(&self, update: Update) -> bool {
        self.events.send(update).is_ok()
    }
}

/// What [`ConfigStore::set`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// The key already had that value: no file was touched.
    Unchanged,
    /// The file now holds the value.
    Changed,
}

/// Why a write did not happen. In every case nothing was written anywhere.
#[derive(Clone, Debug, PartialEq)]
pub enum StoreError {
    /// The file is a link into a place that cannot be written (a dotfiles tool's store), or a
    /// link that leads nowhere. `link` is the file in the configuration folder.
    Managed { link: Path, target: Path },
    /// A file or folder that is not a link cannot be written.
    Unwritable(Path),
    /// The value or the file's text was refused.
    Edit(EditError),
    /// The disk said no.
    Io(String),
}

/// Where an area's file is, for a page that tells the person about it.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceInfo {
    /// There is no user file: the area is its defaults.
    Absent,
    /// A plain file at this path.
    File(Path),
    /// A link at `path`, leading (through any chain) to `target`; `writable` says whether a
    /// write would land there.
    Link {
        path: Path,
        target: Path,
        writable: bool,
    },
    /// A link whose target cannot be written: the file is kept by another tool.
    Managed { link: Path, target: Path },
}

/// An area's configuration, as every app and Settings page sees it.
///
/// - **`get`** returns the effective configuration (every key of the schema has a value) and the
///   diagnostics of every layer's text. It never fails: no file, a partial file, a file that does
///   not parse and a file with bad values are all answered. Unknown keys are notes.
/// - **`set`** changes one key in the user's file: the file is read again first, the text is
///   edited with [`edit`](crate::edit) (comments, order and unknown keys stay), and the result is
///   written atomically. A file that does not exist is created holding that key alone. A value
///   the key's kind refuses is [`StoreError::Edit`] and nothing is written. The key's current
///   value gives [`Written::Unchanged`]. A link is never replaced: the write lands on its final
///   target, or the call returns [`StoreError::Managed`].
/// - **`unset`** removes the key (and its earlier names) from the user's file, so the layers
///   below show through. The same rules as `set`.
/// - **`source`** describes the user's file.
/// - **`watch`** delivers an [`Update`] after the effective configuration or its diagnostics
///   changed, whoever changed it (this process, another, an editor, a dotfiles tool). It never
///   delivers one for an event that changed neither, and a subscriber that is dropped stops it.
pub trait ConfigStore {
    fn get(&self, schema: &Schema) -> (Config, Vec<Diagnostic>);
    fn set(&self, schema: &Schema, key: &Key, value: Value) -> Result<Written, StoreError>;
    fn unset(&self, schema: &Schema, key: &Key) -> Result<Written, StoreError>;
    fn source(&self, schema: &Schema) -> SourceInfo;
    fn watch(&self, schema: &Schema) -> Subscription;
}
