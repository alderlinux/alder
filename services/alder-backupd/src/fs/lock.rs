//! Exclusive destination lock (FH3): one backup or restore writer per destination folder.
//!
//! Acquires a non-blocking exclusive `flock(2)` on `<dest>/.alder-backup.lock` before `.incoming`
//! is created or `current` is exchanged, and holds it for the full lifecycle of the run. The
//! kernel releases the lock automatically on drop or process exit (including `SIGKILL`). The lock
//! file itself is never unlinked on drop, avoiding the classic lock-file unlink race.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use alder_backup::layout::LOCK;
use rustix::fs::{FlockOperation, OFlags, flock};

/// Why the destination lock could not be acquired.
#[derive(Debug)]
pub enum LockError {
    /// Another backup or restore already holds the lock on this destination.
    Busy(PathBuf),
    /// The lock file could not be opened or locked.
    Io(io::Error),
}

impl fmt::Display for LockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LockError::Busy(path) => {
                write!(
                    f,
                    "backup destination is already locked: {}",
                    path.display()
                )
            }
            LockError::Io(e) => write!(f, "could not lock backup destination: {e}"),
        }
    }
}

impl std::error::Error for LockError {}

/// An exclusive `flock(2)` held on `<dest>/.alder-backup.lock`. Dropping releases the lock.
#[derive(Debug)]
pub struct DestinationLock {
    _file: File,
    path: PathBuf,
}

impl DestinationLock {
    /// Acquires a non-blocking exclusive lock on `<dest>/.alder-backup.lock`.
    pub fn acquire(dest: &Path) -> Result<Self, LockError> {
        fs::create_dir_all(dest).map_err(LockError::Io)?;
        let path = dest.join(LOCK);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
            .open(&path)
            .map_err(LockError::Io)?;
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Self { _file: file, path }),
            Err(e) if e == rustix::io::Errno::WOULDBLOCK => Err(LockError::Busy(path)),
            Err(e) => Err(LockError::Io(e.into())),
        }
    }

    /// Path of the lock file held by this guard.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}
