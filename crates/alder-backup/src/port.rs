//! The two ports. The client, the service and [`FakeBackup`](crate::FakeBackup) agree on each
//! method's contract as written here.

use std::fmt;

use alder_fileops::{Name, Path};

use crate::manifest::GroveRecord;
use crate::restore::{Choice, RestorePreview};
use crate::types::{BackupError, BackupId, Found, Location, Settings, Status, Suitability};

/// What `watch` announces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The settings changed (here or in another window).
    Settings,
    /// The status changed: read it with `status`.
    Status,
}

/// Keeps a `watch` alive. Dropping it ends the watch.
pub type Subscription = Box<dyn core::any::Any>;

/// Home backup, as Settings' Backup page and Welcome's restore see it. One backup per computer
/// and location; one job (a backup or a restore) at a time. Every method takes `&self`: an
/// implementation keeps its own state.
pub trait Backup {
    /// What is set up. Never fails for a missing setup: the default is no location.
    fn settings(&self) -> Result<Settings, BackupError>;

    /// Replaces the settings and announces [`Change::Settings`]. A location that fails
    /// [`check`](Backup::check) is refused with [`BackupError::Unsuitable`] and nothing changes.
    fn set_settings(&self, settings: Settings) -> Result<(), BackupError>;

    /// Whether the location can hold a faithful copy of Home. Asked when a location is chosen.
    /// [`BackupError::NotConnected`] if its drive is not there.
    fn check(&self, location: &Location) -> Result<Suitability, BackupError>;

    /// Where the one job stands.
    fn status(&self) -> Result<Status, BackupError>;

    /// Starts a run and returns at once; follow it with `watch` and `status`.
    /// [`BackupError::NoLocation`] without a location, [`BackupError::NotConnected`] if the drive
    /// is not there, [`BackupError::AlreadyRunning`] while a job runs. A failed or cancelled run
    /// leaves the previous backup as it was.
    fn back_up_now(&self) -> Result<(), BackupError>;

    /// Stops the running job; the status becomes a failure with [`Failure::Cancelled`](crate::Failure).
    /// [`BackupError::NotRunning`] when nothing runs.
    fn cancel(&self) -> Result<(), BackupError>;

    /// The backups at a location, newest first. Empty is not an error.
    fn find(&self, location: &Location) -> Result<Vec<Found>, BackupError>;

    /// What a restore of this backup would do. Writes nothing.
    /// [`BackupError::NoSuchBackup`] for an id that is not found.
    fn preview_restore(&self, id: BackupId) -> Result<RestorePreview, BackupError>;

    /// Starts a restore and returns at once. With `None` and any file that differs
    /// ([`RestorePreview::needs_choice`]) it is refused with [`BackupError::ChoiceRequired`] and
    /// nothing is written. A restore never removes a file; with
    /// [`Answer::UseBackup`](crate::Answer) it moves the files here that differ to the Trash first.
    fn restore(&self, id: BackupId, choice: Option<Choice>) -> Result<(), BackupError>;

    /// Calls `on_change` for every [`Change`] from now on, including those this instance caused,
    /// until the [`Subscription`] is dropped. The callback must not call back into this instance.
    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription;
}

/// Why Groves could not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceError {
    /// `rebuild` was asked for a name that a grove already has: it is never replaced.
    NameTaken(Name),
    /// Groves' own words.
    Failed(String),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::NameTaken(n) => write!(f, "a grove named {n} exists"),
            SourceError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for SourceError {}

/// What backup asks of Groves. Groves implements it (#570); nothing here knows where Groves keeps
/// anything, and only Groves creates a grove.
pub trait GroveSource {
    /// Every grove as a record, for the manifest.
    fn records(&self) -> Result<Vec<GroveRecord>, SourceError>;

    /// Paths under Home (relative, `/` is Home) that Groves rebuilds itself and asks backup to
    /// skip.
    fn leave_out(&self) -> Result<Vec<Path>, SourceError>;

    /// Creates the grove the record describes, from its image. Refused with
    /// [`SourceError::NameTaken`] when a grove of that name exists; never replaces, removes or
    /// writes into a grove's home.
    fn rebuild(&self, record: &GroveRecord) -> Result<(), SourceError>;
}
