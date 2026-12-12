//! The save protocol (F9): temporary file, sync, rename; refused when the file on disk is not
//! the one that was opened.
//!
//! ```
//! use alder_fileops::{FileSpec, MemFs, Path, Tree, save::{load, save}};
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut fs = MemFs::build().file("/notes.txt", FileSpec::text("old")).finish()?;
//! let path = Path::parse("/notes.txt")?;
//! let opened = load(&fs, &path)?;
//! let stamp = save(&mut fs, &path, b"new", &opened.stamp, None)?;
//! assert_eq!(String::from_utf8_lossy(&fs.read(&path)?), "new");
//! # let _ = stamp; Ok(()) }
//! ```

use crate::{ContentHash, FsError, Name, Path, RenameMode, Stamp, Tree, WriteMode};

/// What [`load`] returns: the bytes and the [`Stamp`] to hand back to [`save`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub bytes: Vec<u8>,
    /// Identity, size, modification time of what was read, with the content hash of `bytes`.
    pub stamp: Stamp,
}

/// Permission to overwrite a file that changed since it was opened. It is bound to the state the
/// user saw: the stamp of the file *on disk* when the "changed on disk" dialog was shown. If the
/// file changes again after that, the permit no longer fits and the save is refused again.
///
/// Only the interface's "Overwrite" handler constructs one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverwritePermit {
    disk: Stamp,
}

impl OverwritePermit {
    /// The user chose to overwrite the version whose stamp is `disk` (the `disk` of
    /// [`SaveError::Changed`]).
    pub fn for_disk_version(disk: Stamp) -> Self {
        Self { disk }
    }
}

/// Why a save did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// The file on disk is not the one that was opened. Nothing was written. `disk` is what is
    /// there now: load it to show the difference, or build an [`OverwritePermit`] from it.
    Changed { disk: Stamp },
    /// The file was deleted or moved away since it was opened. Nothing was written.
    Deleted,
    /// The port failed. The file at the destination is as it was before the call, unless the
    /// error is [`FsError::Interrupted`], where it is the old or the new text, never a mixture.
    /// `leftover` is the temporary file that could not be cleaned up, if one remains.
    Failed {
        error: FsError,
        leftover: Option<Path>,
    },
}

fn failed(error: FsError) -> SaveError {
    SaveError::Failed {
        error,
        leftover: None,
    }
}

/// Reads a file with the stamp it had. The stamp is checked after the read, so the bytes and
/// the stamp describe the same state: if the file changed meanwhile, [`FsError::Interrupted`]
/// (read again).
pub fn load<T: Tree>(tree: &T, path: &Path) -> Result<Loaded, FsError> {
    let before = tree.stat(path)?;
    let bytes = tree.read(path)?;
    let after = tree.stat(path)?;
    if !before.stamp.matches(&after.stamp) {
        return Err(FsError::Interrupted);
    }
    let mut stamp = after.stamp;
    stamp.hash = Some(ContentHash::of(bytes.iter().copied()));
    Ok(Loaded { bytes, stamp })
}

/// Whether the file at `path` may be replaced by a save that opened `expected`.
fn check<T: Tree>(
    tree: &T,
    path: &Path,
    expected: &Stamp,
    permit: Option<&OverwritePermit>,
) -> Result<(), SaveError> {
    match tree.stat(path) {
        Err(FsError::NotFound(_)) => Err(SaveError::Deleted),
        Err(e) => Err(failed(e)),
        Ok(entry) => {
            if entry.stamp.matches(expected) {
                return Ok(());
            }
            match permit {
                Some(p) if p.disk.matches(&entry.stamp) => Ok(()),
                _ => Err(SaveError::Changed { disk: entry.stamp }),
            }
        }
    }
}

/// How many temporary names to try before giving up (leftovers of earlier crashes).
const TEMP_ATTEMPTS: u32 = 16;

/// Writes `bytes` to a new sibling temporary file, returning its path.
fn write_temp<T: Tree>(tree: &mut T, path: &Path, bytes: &[u8]) -> Result<Path, FsError> {
    let (Some(parent), Some(name)) = (path.parent(), path.name()) else {
        return Err(FsError::IsRoot);
    };
    let mut last = FsError::Io;
    for attempt in 0..TEMP_ATTEMPTS {
        // A name made of a valid name plus ASCII cannot be refused; if it ever is, say so.
        let Ok(temp_name) = Name::new(&format!(".{name}.alder-save-{attempt}")) else {
            return Err(FsError::Io);
        };
        let temp = parent.join(&temp_name);
        match tree.write(&temp, bytes, WriteMode::CreateNew) {
            Ok(_) => return Ok(temp),
            Err(FsError::Exists(p)) => last = FsError::Exists(p),
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Removes the temporary file after a failure; reports it if it could not be removed.
fn clean_up<T: Tree>(tree: &mut T, temp: &Path, error: FsError) -> SaveError {
    if error == FsError::Interrupted {
        // The filesystem is gone; whatever is left is for the next start to see.
        return SaveError::Failed {
            error,
            leftover: Some(temp.clone()),
        };
    }
    match tree.remove(temp) {
        Ok(()) => failed(error),
        Err(_) => SaveError::Failed {
            error,
            leftover: Some(temp.clone()),
        },
    }
}

/// Saves `bytes` over the file at `path`, which was opened with the stamp `expected`.
///
/// 1. The stamp on disk must [match](Stamp::matches) `expected`, else [`SaveError::Changed`]
///    (or [`SaveError::Deleted`]), unless `permit` was granted for exactly the version now on disk.
/// 2. The bytes go to a temporary sibling, which is synced.
/// 3. The check is made again, then the temporary file is renamed over the original.
///
/// So at any cut the file holds the old text or the new, whole (F9); a refusal changes nothing.
/// The returned stamp is the new file's, to be passed to the next save. The rename is atomic but
/// the port has no compare-and-rename, so a writer that lands between step 3's check and the
/// rename is still replaced: the window is two port calls, not the whole editing session.
/// The new file is a new entry (a new [`EntryId`](crate::EntryId)); permissions are the port's
/// default for a created file.
pub fn save<T: Tree>(
    tree: &mut T,
    path: &Path,
    bytes: &[u8],
    expected: &Stamp,
    permit: Option<&OverwritePermit>,
) -> Result<Stamp, SaveError> {
    check(tree, path, expected, permit)?;
    let temp = write_temp(tree, path, bytes).map_err(failed)?;
    if let Err(e) = tree.sync(&temp) {
        return Err(clean_up(tree, &temp, e));
    }
    if let Err(e) = check(tree, path, expected, permit) {
        return Err(match e {
            SaveError::Failed { error, .. } => clean_up(tree, &temp, error),
            refusal @ (SaveError::Changed { .. } | SaveError::Deleted) => {
                match tree.remove(&temp) {
                    Ok(()) => refusal,
                    Err(error) => SaveError::Failed {
                        error,
                        leftover: Some(temp),
                    },
                }
            }
        });
    }
    match tree.rename(&temp, path, RenameMode::ReplaceFile) {
        Ok(mut stamp) => {
            stamp.hash = Some(ContentHash::of(bytes.iter().copied()));
            Ok(stamp)
        }
        Err(e) => Err(clean_up(tree, &temp, e)),
    }
}

/// Saves a document that has no file yet (a new document's first save): the same protocol, with
/// nothing to replace. [`FsError::Exists`] (in [`SaveError::Failed`]) if something is at `path`,
/// so a new document never overwrites a file somebody made meanwhile.
pub fn save_new<T: Tree>(tree: &mut T, path: &Path, bytes: &[u8]) -> Result<Stamp, SaveError> {
    let temp = write_temp(tree, path, bytes).map_err(failed)?;
    if let Err(e) = tree.sync(&temp) {
        return Err(clean_up(tree, &temp, e));
    }
    match tree.rename(&temp, path, RenameMode::NoReplace) {
        Ok(mut stamp) => {
            stamp.hash = Some(ContentHash::of(bytes.iter().copied()));
            Ok(stamp)
        }
        Err(e) => Err(clean_up(tree, &temp, e)),
    }
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Changed { .. } => f.write_str("the file changed on disk"),
            SaveError::Deleted => f.write_str("the file was deleted"),
            SaveError::Failed { error, .. } => write!(f, "the save failed: {error}"),
        }
    }
}

impl std::error::Error for SaveError {}
