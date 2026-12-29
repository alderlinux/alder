//! The nominal types of a backup: where it goes, how it is going and what it did.

use std::fmt;

use alder_fileops::{Mtime, Name, Path, Size, VolumeId};

use crate::exclude::Exclusions;

/// Identity of one backup found at a location. Stable for as long as the backup is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BackupId(u64);

impl BackupId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A volume and a folder on it, so a drive is recognised at any mount point. `folder` is
/// absolute within the volume: `/` is the volume's own root.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Location {
    pub volume: VolumeId,
    pub folder: Path,
}

/// Why a location cannot hold a faithful copy of Home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// It cannot keep links (a run hard-links what has not changed; symbolic links are copied).
    CannotHoldLinks,
    /// It cannot keep permission bits.
    CannotHoldPermissions,
    /// It treats two names that differ only by case as one.
    CaseInsensitive,
    ReadOnly,
    /// It cannot swap two folders in one step (`renameat2` with `RENAME_EXCHANGE`), which is how a
    /// run replaces the last backup without ever leaving a half-updated one.
    CannotSwapFolders,
    /// It is inside Home: the backup would back itself up.
    InsideHome,
}

/// Whether a location can hold a backup, answered when it is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suitability {
    Suitable,
    Unsuitable(Reason),
}

/// What the user set up. Never touches the files themselves: it is the page's state.
#[tauten::persisted]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub location: Option<Location>,
    /// "Back up when this drive is connected."
    pub when_connected: bool,
    pub exclusions: Exclusions,
}

impl Default for Settings {
    /// Nothing chosen, the switch off, the default exclusions.
    fn default() -> Self {
        Self {
            location: None,
            when_connected: false,
            exclusions: Exclusions::defaults(),
        }
    }
}

/// A count of files and the bytes in them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub files: u64,
    pub bytes: Size,
}

/// What a run is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Walking Home to count what there is; the totals are not known yet.
    Scanning,
    Copying,
    /// The manifest is written and the trees change places.
    Finishing,
    /// A restore is adding files to Home.
    Restoring,
    /// A restore is asking Groves to rebuild each grove.
    Rebuilding,
}

/// How far a run is: what is done and, once the scan has finished, what is expected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub done: Counts,
    pub expected: Option<Counts>,
}

/// What a backup run did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub copied: Counts,
    /// Linked to the earlier backup: not copied again.
    pub unchanged: Counts,
    pub left_out: Counts,
    /// Files that could not be read. They are skipped, and the run goes on. Paths are under Home,
    /// with `/` as Home.
    pub unreadable: Vec<Path>,
}

/// Which job a status is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    BackingUp,
    Restoring,
}

/// Why a job did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    LocationRemoved,
    LocationFull,
    /// Home has no room for what a restore adds.
    HomeFull,
    Cancelled,
    /// The backup holds files this user cannot read (see `BackupError::NotReadable` for which).
    NotReadable,
    /// Any other failure the service could not classify.
    Io,
}

/// How a grove came out of a restore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroveState {
    Running,
    /// A grove of that name already exists, so nothing was done: a grove is never replaced.
    Skipped,
    /// Groves' own words.
    Failed(String),
}

/// What a restore did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub added: Counts,
    /// Files that differed and were kept as they were here.
    pub kept: Counts,
    /// Files that differed and were replaced, after the old ones went to the Trash.
    pub replaced: Counts,
    pub groves: Vec<(Name, GroveState)>,
}

/// Where the one backup job stands. The same value is what the page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    NeverBackedUp,
    /// A location is set and its drive is not there.
    LocationNotConnected,
    Running(Job, Progress),
    /// The last backup: when it finished and what it did.
    Done {
        at: Mtime,
        outcome: Outcome,
    },
    /// A restore finished.
    Restored(RestoreOutcome),
    /// A job did not finish. A failed or cancelled backup leaves the previous backup as it was;
    /// a failed or cancelled restore leaves what it had added, and `progress` says how far it got.
    Failed {
        job: Job,
        reason: Failure,
        progress: Option<Progress>,
    },
}

/// A backup found at a location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: BackupId,
    pub computer: Name,
    pub at: Mtime,
    pub size: Size,
    pub groves: Vec<Name>,
}

/// Why a call on the port failed. The same enum for `Backup`, the client and the fake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupError {
    /// There is no location in the settings.
    NoLocation,
    /// The location's drive is not connected.
    NotConnected,
    /// The location was refused: it cannot hold a faithful copy.
    Unsuitable(Reason),
    AlreadyRunning,
    NotRunning,
    NoSuchBackup(BackupId),
    /// `restore` was given no choice and the preview has files that differ.
    ChoiceRequired,
    /// The backup holds a file or folder this user cannot read, so a restore cannot be previewed or
    /// started (nothing was written). `path` is relative to the backup's Home, for the dialog to name.
    NotReadable(Path),
    /// The job failed.
    Failed(Failure),
    /// The settings file is kept by another tool (a link into a read-only place): nothing was changed.
    SettingsManaged,
    /// The settings file cannot be written: nothing was changed.
    SettingsUnwritable,
    /// The service did not answer.
    Unavailable,
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackupError::NoLocation => f.write_str("no location is set"),
            BackupError::NotConnected => f.write_str("the location is not connected"),
            BackupError::Unsuitable(r) => write!(f, "the location cannot hold a backup: {r:?}"),
            BackupError::AlreadyRunning => f.write_str("a backup or restore is already running"),
            BackupError::NotRunning => f.write_str("nothing is running"),
            BackupError::NoSuchBackup(id) => write!(f, "backup {} not found", id.get()),
            BackupError::ChoiceRequired => f.write_str("files differ: a choice is required"),
            BackupError::NotReadable(p) => {
                write!(f, "{p} in the backup cannot be read by this user")
            }
            BackupError::Failed(r) => write!(f, "the job failed: {r:?}"),
            BackupError::SettingsManaged => {
                f.write_str("the backup settings are kept by another tool")
            }
            BackupError::SettingsUnwritable => f.write_str("the backup settings cannot be written"),
            BackupError::Unavailable => f.write_str("the backup service did not answer"),
        }
    }
}

impl std::error::Error for BackupError {}
