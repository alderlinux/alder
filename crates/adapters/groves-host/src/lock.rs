//! The runtime lock: one writer per user, whatever bus a process is on (RFC "Groves authority").
//!
//! The name on a bus excludes a second owner only on that bus. A second bus, a private one or
//! another login's, could otherwise get a second Groves that writes the same definitions and
//! drives the same containers. So admission also needs an exclusive `flock` on a file in the
//! user's canonical runtime directory, taken before the name is requested and held until the
//! process ends: the kernel drops it on any exit, a crash included, and it is not inherited by
//! a child (`O_CLOEXEC`). A process that cannot take it does not serve and does not fall back to
//! writing locally.

use rustix::fs::{flock, FlockOperation};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The directory made under the runtime directory.
pub const DIRECTORY: &str = "groves";
/// The lock file in it.
pub const FILE: &str = "service.lock";

/// Why the lock was not taken.
#[derive(Debug)]
pub enum LockError {
    /// There is no usable runtime directory: log in to the user's session (or set
    /// `XDG_RUNTIME_DIR`).
    NoRuntimeDirectory(String),
    /// The directory or file is not the user's own, or is open to others.
    Unsafe(String),
    /// Another process holds it: Groves is already running for this user.
    Busy(PathBuf),
    /// The filesystem refused.
    Io(std::io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuntimeDirectory(why) => write!(
                f,
                "there is no runtime directory ({why}); run Groves in the logged-in user's session"
            ),
            Self::Unsafe(why) => write!(f, "the runtime directory is not safe to use: {why}"),
            Self::Busy(path) => write!(
                f,
                "another Groves service holds {}; one service runs for each user",
                path.display()
            ),
            Self::Io(e) => write!(f, "could not take the runtime lock: {e}"),
        }
    }
}

impl std::error::Error for LockError {}

/// The held lock. Dropping it (or the process ending) releases it.
#[derive(Debug)]
pub struct RuntimeLock {
    file: File,
    path: PathBuf,
    epoch: u64,
}

impl RuntimeLock {
    /// Take the lock under `runtime_dir` (the user's `XDG_RUNTIME_DIR`), without waiting.
    ///
    /// # Errors
    ///
    /// [`LockError`]: no usable directory, one that is not the user's own, a lock held by another
    /// process, or a filesystem error.
    pub fn acquire(runtime_dir: &Path) -> Result<Self, LockError> {
        if !runtime_dir.is_absolute() {
            return Err(LockError::NoRuntimeDirectory(format!(
                "{} is not an absolute path",
                runtime_dir.display()
            )));
        }
        let canonical = runtime_dir.canonicalize().map_err(|e| {
            LockError::NoRuntimeDirectory(format!("{}: {e}", runtime_dir.display()))
        })?;
        check_private(&canonical)?;
        let dir = canonical.join(DIRECTORY);
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(LockError::Io(e)),
        }
        // A symlink in place of the directory would send the lock somewhere else.
        let meta = std::fs::symlink_metadata(&dir).map_err(LockError::Io)?;
        if !meta.is_dir() {
            return Err(LockError::Unsafe(format!(
                "{} is not a directory",
                dir.display()
            )));
        }
        check_private(&dir)?;
        let path = dir.join(FILE);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed())
            .open(&path)
            .map_err(LockError::Io)?;
        let meta = file.metadata().map_err(LockError::Io)?;
        if meta.uid() != rustix::process::geteuid().as_raw() || !meta.is_file() {
            return Err(LockError::Unsafe(format!(
                "{} is not the user's own file",
                path.display()
            )));
        }
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => {}
            Err(e) if e == rustix::io::Errno::WOULDBLOCK => return Err(LockError::Busy(path)),
            Err(e) => return Err(LockError::Io(e.into())),
        }
        // The counter is read and written only under the lock, so every holder has a number no
        // earlier holder had: that is the owner epoch of the lifecycle reducer.
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(LockError::Io)?;
        let previous = text
            .trim()
            .parse::<u64>()
            .unwrap_or_else(|_| fallback_epoch());
        let epoch = previous
            .checked_add(1)
            .ok_or_else(|| LockError::Unsafe("the owner counter is exhausted".into()))?;
        file.seek(SeekFrom::Start(0)).map_err(LockError::Io)?;
        file.set_len(0).map_err(LockError::Io)?;
        file.write_all(epoch.to_string().as_bytes())
            .and_then(|()| file.sync_data())
            .map_err(LockError::Io)?;
        Ok(Self { file, path, epoch })
    }

    /// This holder's number: larger than every earlier holder's of the same directory.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Where the lock file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The lock's descriptor, kept so a test can show it is not inherited.
    #[must_use]
    pub fn file(&self) -> &File {
        &self.file
    }
}

/// The counter's start when the file holds nothing readable: the clock, which no earlier counter
/// from a working system exceeds.
fn fallback_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(0))
}

/// The user's own, and closed to group and others.
fn check_private(dir: &Path) -> Result<(), LockError> {
    let meta = std::fs::metadata(dir)
        .map_err(|e| LockError::NoRuntimeDirectory(format!("{}: {e}", dir.display())))?;
    if !meta.is_dir() {
        return Err(LockError::NoRuntimeDirectory(format!(
            "{} is not a directory",
            dir.display()
        )));
    }
    if meta.uid() != rustix::process::geteuid().as_raw() {
        return Err(LockError::Unsafe(format!(
            "{} belongs to another user",
            dir.display()
        )));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(LockError::Unsafe(format!(
            "{} is writable by others",
            dir.display()
        )));
    }
    Ok(())
}
